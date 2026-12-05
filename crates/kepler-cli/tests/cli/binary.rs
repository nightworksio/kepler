use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The files `kepler init` writes, and what it writes in them.
const WRITTEN: [(&str, &str); 2] = [
    ("kepler.toml", include_str!("../../src/init/kepler.toml")),
    (
        ".github/workflows/kepler.yml",
        include_str!("../../src/init/kepler.yml"),
    ),
];

fn kepler_in(directory: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kepler"))
        .args(arguments)
        .current_dir(directory)
        .output()
        .expect("the binary runs")
}

fn kepler(arguments: &[&str]) -> Output {
    kepler_in(Path::new(env!("CARGO_TARGET_TMPDIR")), arguments)
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).expect("the binary writes text")
}

/// A directory of the test's own, holding none of the files `init` writes,
/// nor what it writes beside them.
fn empty(test: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("kepler-cli")
        .join(test);
    std::fs::create_dir_all(&directory).unwrap();
    for (file, _) in WRITTEN {
        for name in [file.to_owned(), format!("{file}.kepler-init")] {
            match std::fs::remove_file(directory.join(name)) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => panic!("{error}"),
                _ => {}
            }
        }
    }
    directory
}

fn read(directory: &Path, file: &str) -> String {
    std::fs::read_to_string(directory.join(file)).unwrap()
}

#[test]
fn version_prints_the_name_and_the_version() {
    let output = kepler(&["--version"]);
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout),
        format!("kepler {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(output.stderr, b"");
}

#[test]
fn help_prints_the_usage_the_commands_and_the_exit_codes() {
    for arguments in [&[][..], &["--help"]] {
        let output = kepler(arguments);
        assert!(output.status.success());
        let said = text(&output.stdout);
        for expected in [
            "Usage: kepler",
            "Commands:",
            "  init ",
            "  watch ",
            "Exit codes:",
        ] {
            assert!(said.contains(expected), "{expected}: {said}");
        }
        assert_eq!(output.stderr, b"");
    }
}

#[test]
fn an_unknown_command_fails_with_a_usage_error() {
    let output = kepler(&["describe"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    assert_eq!(
        text(&output.stderr),
        "kepler: `describe` is not a command; `kepler --help` lists them\n"
    );
}

#[test]
fn every_command_not_built_yet_says_so_and_names_its_package() {
    for (command, package) in [
        ("learn", "S3.4"),
        ("diff", "S3.4"),
        ("record", "S2.3"),
        ("watch", "S4.6"),
        ("report", "S5.1"),
        ("export", "S5.5"),
        ("serve", "S5.6"),
    ] {
        let output = kepler(&[command]);
        assert_eq!(output.status.code(), Some(5), "{command}");
        assert_eq!(output.stdout, b"", "{command}");
        let said = text(&output.stderr);
        assert!(
            said.starts_with(&format!(
                "kepler: `kepler {command}` is not built yet; TODO {package} builds it"
            )),
            "{said}"
        );
    }
}

#[test]
fn init_writes_the_example_and_the_workflow() {
    let directory = empty("init-writes");
    let output = kepler_in(&directory, &["init"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(
        text(&output.stdout)
            .starts_with("kepler: wrote kepler.toml\nkepler: wrote .github/workflows/kepler.yml\n")
    );
    for (file, written) in WRITTEN {
        assert_eq!(read(&directory, file), written, "{file}");
        assert!(
            !directory.join(format!("{file}.kepler-init")).exists(),
            "{file}"
        );
    }
}

#[test]
fn init_refuses_to_replace_a_file_and_names_it() {
    let directory = empty("init-refuses");
    std::fs::create_dir_all(directory.join(".github/workflows")).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join(".github/workflows/kepler.yml"))
        .unwrap();

    let output = kepler_in(&directory, &["init"]);
    assert_eq!(output.status.code(), Some(3));
    assert_eq!(output.stdout, b"");
    assert_eq!(
        text(&output.stderr),
        "kepler: .github/workflows/kepler.yml is already there, so nothing was written; `kepler init --force` replaces it\n"
    );
    assert!(
        !directory.join("kepler.toml").exists(),
        "nothing is written"
    );
    assert_eq!(read(&directory, ".github/workflows/kepler.yml"), "");

    let forced = kepler_in(&directory, &["init", "--force"]);
    assert_eq!(forced.status.code(), Some(0), "{}", text(&forced.stderr));
    for (file, written) in WRITTEN {
        assert_eq!(read(&directory, file), written, "{file}");
    }

    let again = kepler_in(&directory, &["init"]);
    assert_eq!(again.status.code(), Some(3));
    assert!(
        text(&again.stderr)
            .starts_with("kepler: kepler.toml and .github/workflows/kepler.yml are already there")
    );
}

/// Removes `path` if it is there: a file, or a link (and not what it
/// points at).
fn gone(path: &Path) {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => panic!("{error}"),
        _ => {}
    }
}

/// A link where `init` writes beside a file is removed, never written
/// through, so what it points at is untouched.
#[cfg(unix)]
#[test]
fn init_writes_nothing_through_a_link_beside_a_file() {
    use std::io::Write as _;
    let directory = empty("init-link-beside");
    let outside = directory.join("outside.txt");
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&outside)
        .unwrap()
        .write_all(b"keep")
        .unwrap();
    std::os::unix::fs::symlink(&outside, directory.join("kepler.toml.kepler-init")).unwrap();
    let output = kepler_in(&directory, &["init"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(read(&directory, "outside.txt"), "keep");
    assert_eq!(read(&directory, "kepler.toml"), WRITTEN[0].1);
}

/// A directory on the way that is a link is refused, forced or not, and
/// nothing lands where it points.
#[cfg(unix)]
#[test]
fn init_refuses_a_directory_that_is_a_link() {
    let directory = empty("init-link-directory");
    // A directory of this run's own, so a leftover of an earlier run can
    // decide nothing (the bans leave a test no way to remove a directory).
    let elsewhere = directory.join(format!("elsewhere-{}", std::process::id()));
    std::fs::create_dir_all(&elsewhere).unwrap();
    gone(&directory.join(".github"));
    std::os::unix::fs::symlink(&elsewhere, directory.join(".github")).unwrap();
    let output = kepler_in(&directory, &["init", "--force"]);
    assert_eq!(output.status.code(), Some(4), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).contains("is a link"),
        "{}",
        text(&output.stderr)
    );
    assert!(
        !elsewhere.join("workflows").exists(),
        "nothing is made where the link points"
    );
}

#[test]
fn init_writes_the_same_bytes_every_time() {
    let directory = empty("init-again");
    assert!(kepler_in(&directory, &["init"]).status.success());
    let first: Vec<String> = WRITTEN
        .iter()
        .map(|(file, _)| read(&directory, file))
        .collect();
    assert!(kepler_in(&directory, &["init", "--force"]).status.success());
    let second: Vec<String> = WRITTEN
        .iter()
        .map(|(file, _)| read(&directory, file))
        .collect();
    assert_eq!(first, second);
}

#[test]
fn doctor_ends_with_a_code_of_its_own_when_there_is_no_file() {
    let directory = empty("doctor-no-file");
    let output = kepler_in(&directory, &["doctor"]);
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(output.stdout, b"");
    assert!(
        text(&output.stderr).starts_with("kepler: kepler.toml could not be read:"),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn doctor_reports_an_invalid_file_and_fails_without_reaching_anything() {
    let directory = empty("doctor-invalid");
    std::fs::create_dir_all(directory.join("watch")).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(directory.join("watch/kepler.toml"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"[kepler]\nschedule = \"daily\"\n").unwrap();

    let output = kepler_in(&directory, &["doctor", "--config", "watch/kepler.toml"]);
    assert_eq!(output.status.code(), Some(1));
    let said = text(&output.stdout);
    assert!(said.contains("config.valid: kepler.toml"), "{said}");
    assert!(said.contains("at:    watch/kepler.toml:2:"), "{said}");
    assert_eq!(output.stderr, b"");

    let json = kepler_in(
        &directory,
        &["doctor", "--config=watch/kepler.toml", "--format=json"],
    );
    assert_eq!(json.status.code(), Some(1));
    let document: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(document["status"], "fail");

    let github = kepler_in(
        &directory,
        &[
            "doctor",
            "--config",
            "watch/kepler.toml",
            "--format",
            "github",
        ],
    );
    assert_eq!(github.status.code(), Some(1));
    let annotations = text(&github.stdout);
    assert!(annotations.starts_with("::error "), "{annotations}");
    assert!(
        annotations.contains(",file=watch/kepler.toml,line=2,"),
        "{annotations}"
    );
}

#[test]
fn doctor_holds_a_file_with_nothing_to_reach() {
    let directory = empty("doctor-holds");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(directory.join("kepler.toml"))
        .unwrap();
    std::io::Write::write_all(&mut file, b"[kepler]\nstore = \".kepler\"\n").unwrap();

    let output = kepler_in(&directory, &["doctor"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stdout));
    assert!(text(&output.stdout).contains("config.valid: kepler.toml"));
    let github = kepler_in(&directory, &["doctor", "--format", "github"]);
    assert_eq!(github.status.code(), Some(0));
    assert_eq!(github.stdout, b"", "a check that holds is no annotation");
}

#[test]
fn doctor_refuses_a_format_it_does_not_print() {
    let output = kepler(&["doctor", "--format", "yaml"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        text(&output.stderr),
        "kepler: `yaml` is not a format; `kepler doctor` prints text, json or github\n"
    );
}
