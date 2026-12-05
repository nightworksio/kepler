//! The `kepler` binary.
//!
//! Until TODO S1.4 it answers `--help` and `--version` and nothing else: the
//! commands it lists are planned, and each says which package builds it. It
//! reads its argv through `std::env::args_os`, the one ban its clippy.toml
//! lifts.

#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::Write;
use std::process::ExitCode;

/// What `--version` prints, and the first line of `--help`.
const VERSION: &str = concat!("kepler ", env!("CARGO_PKG_VERSION"));

/// The commands of SPEC 1.3 and 3, with the package that builds each.
const PLANNED: &[(&str, &str)] = &[
    (
        "init",
        "write an example kepler.toml and an Action workflow (S1.4)",
    ),
    (
        "doctor",
        "check kepler.toml and every secret it names (S1.4)",
    ),
    ("learn", "infer shapes from captured exchanges (S3.4)"),
    (
        "diff",
        "compare observations with the committed shapes (S3.4)",
    ),
    ("record", "capture exchanges through a local proxy (S2.3)"),
    (
        "watch",
        "probe, diff and collect every vendor signal (S4.6)",
    ),
    ("report", "print findings as Markdown and JSON (S5.1)"),
    (
        "export",
        "write fixtures for Rust, PHP and TypeScript tests (S5.5)",
    ),
    (
        "serve",
        "answer from recordings as a local mock server (S5.6)",
    ),
];

/// What the binary was asked to do.
#[derive(Debug, PartialEq, Eq)]
enum Asked {
    Help,
    Version,
    Unknown(String),
}

/// Reads the arguments after the binary's own name.
fn asked(arguments: &[OsString]) -> Asked {
    match arguments.first().map(|argument| argument.to_string_lossy()) {
        None => Asked::Help,
        Some(first) => match first.as_ref() {
            "-h" | "--help" | "help" => Asked::Help,
            "-V" | "--version" => Asked::Version,
            other => Asked::Unknown(other.to_owned()),
        },
    }
}

/// The text of `--help`.
fn help() -> String {
    let width = PLANNED
        .iter()
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or_default();
    let mut text = format!(
        "{VERSION}\nWatches the APIs you depend on but don't own.\n\n\
         Usage: kepler [--help | --version]\n\n\
         Planned commands (none is built yet; the TODO package that builds each is in parentheses):\n"
    );
    for (name, what) in PLANNED {
        // Writing to a `String` cannot fail.
        let _ = writeln!(text, "  {name:<width$}  {what}");
    }
    text
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (text, code) = match asked(&arguments) {
        Asked::Help => (help(), ExitCode::SUCCESS),
        Asked::Version => (format!("{VERSION}\n"), ExitCode::SUCCESS),
        Asked::Unknown(argument) => {
            let said = format!(
                "kepler: `{argument}` is not a command yet; `kepler --help` lists what is planned\n"
            );
            // Nothing is left to do when the reason cannot be written.
            let _ = std::io::stderr().write_all(said.as_bytes());
            return ExitCode::from(2);
        }
    };
    // A help text that was cut short is no help: the caller sees a failure.
    match std::io::stdout().write_all(text.as_bytes()) {
        Ok(()) => code,
        Err(_) => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Asked {
        let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
        asked(&arguments)
    }

    #[test]
    fn no_argument_and_each_spelling_of_help_ask_for_help() {
        for arguments in [&[][..], &["-h"], &["--help"], &["help"]] {
            assert_eq!(read(arguments), Asked::Help);
        }
    }

    #[test]
    fn each_spelling_of_version_asks_for_the_version() {
        assert_eq!(read(&["-V"]), Asked::Version);
        assert_eq!(read(&["--version"]), Asked::Version);
    }

    #[test]
    fn anything_else_is_unknown() {
        assert_eq!(read(&["watch"]), Asked::Unknown("watch".to_owned()));
    }

    #[test]
    fn the_help_lists_every_planned_command_once() {
        let text = help();
        assert!(text.starts_with(VERSION));
        for (name, _) in PLANNED {
            let listed = text
                .lines()
                .filter(|line| line.trim_start().starts_with(&format!("{name} ")))
                .count();
            assert_eq!(listed, 1, "{name}");
        }
    }
}
