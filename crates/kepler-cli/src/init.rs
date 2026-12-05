//! `kepler init`: an example `kepler.toml` and the Action workflow that runs
//! Kepler on its schedule, written into a directory.
//!
//! Both files are compiled into the binary (`src/init/`), so the same
//! binary writes the same bytes every time. Neither is written while either
//! is in the way, unless the caller forces it: a refusal names every file
//! that blocked it, and writes nothing.
//!
//! Each file is written beside its place under a name of its own, flushed
//! to the disk, and renamed over its place, so a reader sees the old file or
//! the new one and never part of one. This is the one place the binary
//! writes, through the bans its `clippy.toml` lifts (`create_dir_all`,
//! `OpenOptions`, `rename`, `remove_file`). Whether a file is in the way is
//! asked with `std::fs::symlink_metadata`, which no ban covers, so that a
//! link is in the way too, even one that points nowhere.
//!
//! Nothing is written through a link, forced or not: a directory on the way
//! that is a link is refused, a leftover beside a file (a link included) is
//! removed, not followed, and the file beside is created only where nothing
//! is (`create_new`, which follows no link). A link could appear between the
//! look and the write; for a command run by hand that window is accepted.

use std::fmt;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// The example configuration, as `init` writes it.
pub(crate) const CONFIG: &str = include_str!("init/kepler.toml");

/// The Action workflow, as `init` writes it.
pub(crate) const WORKFLOW: &str = include_str!("init/kepler.yml");

/// Every file `init` writes: where, relative to the directory, and what.
pub(crate) const FILES: [(&str, &str); 2] = [
    ("kepler.toml", CONFIG),
    (".github/workflows/kepler.yml", WORKFLOW),
];

/// Why `init` wrote nothing, or not everything.
#[derive(Debug)]
pub(crate) enum Refused {
    /// These files are already there, and nothing was written.
    InTheWay(Vec<&'static str>),
    /// A file could not be looked at or written.
    Io {
        /// The file, relative to the directory.
        file: &'static str,
        /// What the operating system said.
        error: io::Error,
    },
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InTheWay(files) => {
                let (them, are) = match files.as_slice() {
                    [one] => (format!("{one} is"), "it"),
                    _ => (format!("{} are", files.join(" and ")), "them"),
                };
                write!(
                    f,
                    "{them} already there, so nothing was written; `kepler init --force` replaces {are}"
                )
            }
            Self::Io { file, error } => write!(f, "{file} could not be written: {error}"),
        }
    }
}

/// Writes every file of [`FILES`] below `directory`, and answers what it
/// wrote, in order.
///
/// # Errors
///
/// Without `force`, [`Refused::InTheWay`] where any of them is already
/// there, before anything is written. [`Refused::Io`] where a file could not
/// be looked at or written; a file written before it stays written.
pub(crate) fn init(directory: &Path, force: bool) -> Result<Vec<&'static str>, Refused> {
    if !force {
        let mut in_the_way = Vec::new();
        for (file, _) in FILES {
            match std::fs::symlink_metadata(directory.join(file)) {
                Ok(_) => in_the_way.push(file),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(Refused::Io { file, error }),
            }
        }
        if !in_the_way.is_empty() {
            return Err(Refused::InTheWay(in_the_way));
        }
    }
    let mut written = Vec::new();
    for (file, text) in FILES {
        replace(directory, file, text.as_bytes()).map_err(|error| Refused::Io { file, error })?;
        written.push(file);
    }
    Ok(written)
}

/// Writes `bytes` to `file` below `directory` at once: beside it first,
/// then renamed over it, and never through a link.
fn replace(directory: &Path, file: &str, bytes: &[u8]) -> io::Result<()> {
    let path = directory.join(file);
    if let Some(parent) = Path::new(file)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        // Every directory on the way, from the top, looked at before the
        // next one is made in it: a link would carry the write somewhere
        // else.
        let mut below = directory.to_path_buf();
        for part in parent.components() {
            below.push(part);
            match std::fs::symlink_metadata(&below) {
                Ok(found) if found.file_type().is_symlink() => {
                    return Err(io::Error::other(format!(
                        "{} is a link, and init writes nothing through one",
                        below.display()
                    )));
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    std::fs::create_dir_all(&below)?;
                }
                Err(error) => return Err(error),
            }
        }
    }
    let beside = beside(&path);
    // A leftover of an earlier run, or a link put there: removed, which
    // removes a link itself and not what it points at.
    match std::fs::symlink_metadata(&beside) {
        Ok(_) => std::fs::remove_file(&beside)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let path = path.as_path();
    let written = write(&beside, bytes).and_then(|()| std::fs::rename(&beside, path));
    if written.is_err() {
        // What was left beside is of no use; the error that matters is the
        // one that stopped the write.
        let _ = std::fs::remove_file(&beside);
    }
    written
}

/// The name a file is written under before it is renamed into its place:
/// beside it, so the rename stays on one filesystem.
fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".kepler-init");
    path.with_file_name(name)
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // `create_new` refuses a file, or a link, that is already there.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `actions/checkout` pin of Kepler's own CI.
    fn checkout_of_kepler_ci() -> &'static str {
        include_str!("../../../.github/workflows/ci.yml")
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("- uses: actions/checkout@"))
            .unwrap()
    }

    #[test]
    fn the_example_configuration_reads() {
        let config = kepler_config::parse("kepler.toml", CONFIG).unwrap();
        assert_eq!(config.vendors.len(), 1);
    }

    #[test]
    fn the_example_marks_its_vendor_and_its_secret_as_examples() {
        assert!(CONFIG.contains("EVERYTHING BELOW IS AN EXAMPLE"));
        assert!(CONFIG.contains("# EXAMPLE vendor"));
        assert!(CONFIG.contains("# EXAMPLE secret"));
        assert!(WORKFLOW.contains("# EXAMPLE secret"));
    }

    #[test]
    fn the_workflow_runs_on_the_configuration_s_schedule_and_by_hand() {
        let config = kepler_config::parse("kepler.toml", CONFIG).unwrap();
        let cron = format!(
            "\n  schedule:\n    - cron: \"{}\"\n",
            config.settings.schedule.as_str()
        );
        assert!(WORKFLOW.contains(&cron), "{WORKFLOW}");
        assert!(WORKFLOW.contains("\n  workflow_dispatch:\n"));
    }

    #[test]
    fn the_workflow_grants_nothing_but_reading_the_checkout() {
        assert!(WORKFLOW.contains("\npermissions: {}\n"));
        let granted: Vec<&str> = WORKFLOW
            .lines()
            .skip_while(|line| line.trim() != "permissions:")
            .skip(1)
            .take_while(|line| line.starts_with("      "))
            .map(str::trim)
            .collect();
        assert_eq!(granted, ["contents: read"]);
        assert_eq!(WORKFLOW.matches("permissions:").count(), 2);
        assert!(WORKFLOW.contains("persist-credentials: false"));
    }

    #[test]
    fn every_action_is_pinned_as_kepler_s_own_ci_pins_it() {
        let uses: Vec<&str> = WORKFLOW
            .lines()
            .map(str::trim)
            .filter(|line| line.contains("uses:") && !line.starts_with('#'))
            .collect();
        assert_eq!(uses, [checkout_of_kepler_ci()]);
        for line in uses {
            let (_, pin) = line.split_once('@').unwrap();
            let sha = pin.split_whitespace().next().unwrap();
            assert_eq!(sha.len(), 40, "{line}");
            assert!(sha.chars().all(|c| c.is_ascii_hexdigit()), "{line}");
        }
    }

    #[test]
    fn the_workflow_passes_every_secret_the_example_names() {
        let config = kepler_config::parse("kepler.toml", CONFIG).unwrap();
        let mut named = 0;
        for vendor in &config.vendors {
            for surface in &vendor.surfaces {
                let Some(auth) = &surface.surface.auth else {
                    continue;
                };
                let name = auth.secret_name();
                let line = format!("{name}: ${{{{ secrets.{name} }}}}");
                assert!(WORKFLOW.contains(&line), "{line}");
                named += 1;
            }
        }
        assert_eq!(named, 1);
    }

    #[test]
    fn the_placeholder_says_what_replaces_it() {
        assert!(WORKFLOW.contains("PLACEHOLDER"));
        assert!(WORKFLOW.contains("TODO S5.3"));
        assert!(WORKFLOW.contains("run: kepler doctor --format github"));
    }

    #[test]
    fn a_refusal_names_every_file_in_the_way() {
        assert_eq!(
            Refused::InTheWay(vec!["kepler.toml"]).to_string(),
            "kepler.toml is already there, so nothing was written; `kepler init --force` replaces it"
        );
        assert_eq!(
            Refused::InTheWay(FILES.iter().map(|(file, _)| *file).collect()).to_string(),
            "kepler.toml and .github/workflows/kepler.yml are already there, so nothing was written; `kepler init --force` replaces them"
        );
    }

    #[test]
    fn a_file_is_written_beside_its_place() {
        assert_eq!(
            beside(Path::new("a/.github/workflows/kepler.yml")),
            Path::new("a/.github/workflows/kepler.yml.kepler-init")
        );
    }
}
