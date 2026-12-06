//! The disk: the one module of the workspace that writes a file.
//!
//! A write is atomic: the bytes go to a new file beside the target, which
//! is flushed to the disk and then renamed over the target, and on Unix the
//! directory is flushed too, so the rename survives a crash. A reader sees
//! the old file whole or the new one whole, never part of either, and a
//! write that fails leaves the old file as it was and removes its own.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Tells the temp files of one process apart.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// How many names a write tries for its temp file before it gives up.
const ATTEMPTS: u32 = 16;

/// What a temp file's name ends in. A listing of the store passes over it,
/// as it does over every name that starts with `.`.
pub(crate) const TEMP_SUFFIX: &str = ".tmp";

/// Writes `bytes` to `path` atomically, making the directories it needs.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_with(path, bytes, |_| Ok(()))
}

/// [`write`], with `before_rename` called on the temp file once it holds
/// every byte and before it takes the target's place: for a test to look at
/// the moment between, or to fail there.
pub(crate) fn write_with(
    path: &Path,
    bytes: &[u8],
    before_rename: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let (Some(directory), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a file of the store has a directory and a name",
        ));
    };
    fs::create_dir_all(directory)?;
    let (temp, mut file) = temp_file(directory, &name.to_string_lossy())?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| {
            drop(file);
            before_rename(&temp)
        })
        .and_then(|()| fs::rename(&temp, path));
    if let Err(error) = written {
        // The write's own error is the one to report; a temp file that
        // cannot be removed either is left for the next listing to pass over.
        drop(fs::remove_file(&temp));
        return Err(error);
    }
    sync_directory(directory)
}

/// A new file in `directory` whose name no other write is using.
fn temp_file(directory: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    for _ in 0..ATTEMPTS {
        let write = WRITES.fetch_add(1, Ordering::Relaxed);
        let temp = directory.join(format!(
            ".{name}.{}.{write}{TEMP_SUFFIX}",
            std::process::id()
        ));
        match File::create_new(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "every name tried for a temp file is taken",
    ))
}

/// Flushes a directory's entries, so a rename in it survives a crash. Only
/// Unix opens a directory as a file to do so.
#[cfg(unix)]
fn sync_directory(directory: &Path) -> io::Result<()> {
    File::open(directory)?.sync_all()
}

#[cfg(not(unix))]
fn sync_directory(_: &Path) -> io::Result<()> {
    Ok(())
}

/// The text of the file at `path`, or nothing where there is no file.
pub(crate) fn read(path: &Path) -> io::Result<Option<String>> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(Some(text))
}

/// One entry of a directory of the store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its name.
    pub(crate) name: String,
    /// Whether it is a directory.
    pub(crate) directory: bool,
}

/// What `directory` holds, sorted by name, without the names that start
/// with `.`: temp files, and what the operating system leaves. Nothing where
/// there is no directory.
pub(crate) fn entries(directory: &Path) -> io::Result<Vec<Entry>> {
    let mut found = every_entry(directory)?;
    found.retain(|entry| !entry.name.starts_with('.'));
    Ok(found)
}

/// What `directory` holds, sorted by name, the hidden names among it: for
/// removing all of it. Nothing where there is no directory.
pub(crate) fn every_entry(directory: &Path) -> io::Result<Vec<Entry>> {
    let listing = match fs::read_dir(directory) {
        Ok(listing) => listing,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut found = Vec::new();
    for entry in listing {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a name in the store is not Unicode, and no name the store writes is",
            ));
        };
        let directory = entry.file_type()?.is_dir();
        found.push(Entry { name, directory });
    }
    found.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(found)
}

/// How deep under `root` the first symbolic link on the way to `segments`
/// is: 0 for `root` itself, 1 for its entry `segments[0]`, and so on.
/// Nothing where there is none. Each step is read without following it,
/// and the walk stops at the first step that does not exist, since what is
/// made below it is made by the store, as a directory.
///
/// A link made between this walk and the write or the removal it guards is
/// not seen. That window is accepted: Kepler is a command run in a checkout,
/// and what it defends against is a link committed to the repository, which
/// is there before the run starts.
pub(crate) fn first_link<'a>(
    root: &Path,
    segments: impl IntoIterator<Item = &'a str>,
) -> io::Result<Option<usize>> {
    let mut path = root.to_path_buf();
    let steps = std::iter::once(None).chain(segments.into_iter().map(Some));
    for (depth, segment) in steps.enumerate() {
        if let Some(segment) = segment {
            path.push(segment);
        }
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.file_type().is_symlink() => return Ok(Some(depth)),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

/// Removes the file at `path`.
pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

/// Removes the directory at `path`, which is empty.
pub(crate) fn remove_directory(path: &Path) -> io::Result<()> {
    fs::remove_dir(path)
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn names(directory: &Path) -> Vec<String> {
        fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    #[test]
    fn a_write_makes_its_directories_and_leaves_only_the_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a/b/c.json");
        write(&path, b"one\n").unwrap();
        assert_eq!(read(&path).unwrap().as_deref(), Some("one\n"));
        assert_eq!(names(&root.path().join("a/b")), ["c.json"]);
    }

    #[test]
    fn the_bytes_go_to_a_temp_file_beside_the_target_which_is_untouched_until_the_rename() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("findings.json");
        write(&path, b"old\n").unwrap();
        write_with(&path, b"new\n", |temp| {
            assert_eq!(temp.parent(), path.parent(), "the same directory");
            assert!(temp.file_name().unwrap().to_string_lossy().starts_with('.'));
            assert_eq!(read(temp).unwrap().as_deref(), Some("new\n"), "every byte");
            assert_eq!(read(&path).unwrap().as_deref(), Some("old\n"), "untouched");
            Ok(())
        })
        .unwrap();
        assert_eq!(read(&path).unwrap().as_deref(), Some("new\n"));
        assert_eq!(names(root.path()), ["findings.json"]);
    }

    #[test]
    fn a_write_that_fails_leaves_the_old_file_whole_and_no_temp_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("findings.json");
        write(&path, b"old\n").unwrap();
        let failed = write_with(&path, b"half", |_| {
            Err(io::Error::other("the disk is full"))
        });
        assert_eq!(failed.unwrap_err().to_string(), "the disk is full");
        assert_eq!(read(&path).unwrap().as_deref(), Some("old\n"));
        assert_eq!(names(root.path()), ["findings.json"]);
    }

    #[test]
    fn a_rename_that_fails_removes_the_temp_file() {
        let root = tempfile::tempdir().unwrap();
        // A non-empty directory where the file would go: no rename replaces it.
        let path = root.path().join("taken");
        fs::create_dir_all(path.join("inside")).unwrap();
        assert!(write(&path, b"new\n").is_err());
        assert_eq!(names(root.path()), ["taken"]);
    }

    #[test]
    fn a_reader_never_sees_part_of_a_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("big.json");
        let one = vec![b'1'; 1 << 20];
        let two = vec![b'2'; 1 << 20];
        write(&path, &one).unwrap();
        thread::scope(|scope| {
            let writer = scope.spawn(|| {
                for round in 0..20 {
                    write(&path, if round % 2 == 0 { &two } else { &one }).unwrap();
                }
            });
            while !writer.is_finished() {
                let seen = read(&path).unwrap().unwrap().into_bytes();
                assert!(
                    seen == one || seen == two,
                    "a part of a file: {} bytes",
                    seen.len()
                );
            }
        });
    }

    #[test]
    fn a_listing_is_sorted_and_passes_over_hidden_names() {
        let root = tempfile::tempdir().unwrap();
        for name in ["b.json", "a.json", ".a.json.1.0.tmp", ".DS_Store"] {
            write(&root.path().join(name), b"").unwrap();
        }
        fs::create_dir_all(root.path().join("c")).unwrap();
        let listed = entries(root.path()).unwrap();
        let listed: Vec<(&str, bool)> = listed
            .iter()
            .map(|entry| (entry.name.as_str(), entry.directory))
            .collect();
        assert_eq!(listed, [("a.json", false), ("b.json", false), ("c", true)]);
        assert_eq!(entries(&root.path().join("absent")).unwrap(), Vec::new());
    }

    #[cfg(unix)]
    #[test]
    fn the_first_link_on_the_way_is_found_by_its_depth() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("real/deeper")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("real/link")).unwrap();
        assert_eq!(
            first_link(root.path(), ["real", "deeper", "x"]).unwrap(),
            None
        );
        assert_eq!(first_link(root.path(), ["absent", "x"]).unwrap(), None);
        assert_eq!(
            first_link(root.path(), ["real", "link", "x"]).unwrap(),
            Some(2)
        );
        assert_eq!(first_link(root.path(), ["real", "link"]).unwrap(), Some(2));
        let linked_root = root.path().join("root-link");
        std::os::unix::fs::symlink(root.path().join("real"), &linked_root).unwrap();
        assert_eq!(first_link(&linked_root, ["deeper"]).unwrap(), Some(0));
    }

    #[test]
    fn a_missing_file_reads_as_nothing() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(read(&root.path().join("absent.json")).unwrap(), None);
    }
}
