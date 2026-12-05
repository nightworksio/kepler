//! What `kepler` was asked: its arguments read into a [`Command`], and the
//! texts of `--help`.
//!
//! The arguments are `OsString`s, as `std::env::args_os` hands them over, so
//! a path that is not Unicode is still a path. Nothing here reads, writes or
//! prints.

use std::ffi::{OsStr, OsString};
use std::fmt::Write as _;
use std::path::PathBuf;

use crate::exit;

/// What `--version` prints, and the first line of `--help`.
pub(crate) const VERSION: &str = concat!("kepler ", env!("CARGO_PKG_VERSION"));

/// One command of `kepler`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// What it is called on the command line.
    pub(crate) name: &'static str,
    /// What it does, in one line.
    pub(crate) what: &'static str,
    /// Its usage and options, as its own `--help` gives them, for a command
    /// that is built.
    pub(crate) usage: &'static str,
    /// The TODO package that builds it, for a command that is not built
    /// yet.
    pub(crate) planned: Option<&'static str>,
}

const fn planned(name: &'static str, what: &'static str, package: &'static str) -> Entry {
    Entry {
        name,
        what,
        usage: "",
        planned: Some(package),
    }
}

/// The `init` command.
const INIT: Entry = Entry {
    name: "init",
    what: "write an example kepler.toml and an Action workflow",
    usage: "Usage: kepler init [--force]\n\n\
            Writes kepler.toml and .github/workflows/kepler.yml in the current directory.\n\
            Both are examples, marked as such: edit them, then run `kepler doctor`.\n\n\
            Options:\n  \
            --force  replace either file where it is already there\n",
    planned: None,
};

/// The `doctor` command.
const DOCTOR: Entry = Entry {
    name: "doctor",
    what: "check kepler.toml, every secret it names, and that each surface answers",
    usage: "Usage: kepler doctor [--config <path>] [--format text|json|github]\n\n\
            Checks the file, reads every secret it names (and never shows one), sends one\n\
            GET to each surface, and matches the import and consumer globs. A secret is\n\
            read from the environment variable of its name, the file NAME_FILE names, or\n\
            the file NAME in the directory KEPLER_SECRETS_DIR names.\n\n\
            Options:\n  \
            --config <path>              the file to check [default: kepler.toml]\n  \
            --format text|json|github    how to print the report [default: text]\n",
    planned: None,
};

/// Every command of v0.1 (SPEC 1.3), the planned ones with the TODO package
/// that builds each.
pub(crate) const COMMANDS: &[Entry] = &[
    INIT,
    DOCTOR,
    planned("learn", "infer shapes from captured exchanges", "S3.4"),
    planned(
        "diff",
        "compare observations with the committed shapes",
        "S3.4",
    ),
    planned("record", "capture exchanges through a local proxy", "S2.3"),
    planned(
        "watch",
        "probe, diff and collect every vendor signal",
        "S4.6",
    ),
    planned("report", "print findings as Markdown and JSON", "S5.1"),
    planned(
        "export",
        "write fixtures for Rust, PHP and TypeScript tests",
        "S5.5",
    ),
    planned(
        "serve",
        "answer from recordings as a local mock server",
        "S5.6",
    ),
];

/// How `kepler doctor` prints its report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    /// Lines for a person.
    Text,
    /// One JSON document, in the shared doctor schema.
    Json,
    /// GitHub Actions workflow commands, one annotation per check that did
    /// not simply hold.
    Github,
}

/// What `kepler` was asked to do.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// `kepler`, `kepler --help`.
    Help,
    /// `kepler --version`.
    Version,
    /// `kepler <command> --help`, `kepler help <command>`.
    HelpFor(&'static Entry),
    /// `kepler init`.
    Init {
        /// Whether a file in the way is replaced.
        force: bool,
    },
    /// `kepler doctor`.
    Doctor {
        /// The file to check.
        config: PathBuf,
        /// How to print the report.
        format: Format,
    },
    /// A command that is not built yet.
    Planned(&'static Entry),
}

/// Why the command line was not understood, as it is said to the user.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Usage(pub(crate) String);

fn entry(name: &str) -> Option<&'static Entry> {
    COMMANDS.iter().find(|entry| entry.name == name)
}

fn is_help(argument: &OsStr) -> bool {
    matches!(argument.to_str(), Some("-h" | "--help"))
}

/// Reads the arguments after the binary's own name.
pub(crate) fn parse(arguments: &[OsString]) -> Result<Command, Usage> {
    let Some((first, rest)) = arguments.split_first() else {
        return Ok(Command::Help);
    };
    match first.to_str() {
        Some("-h" | "--help") => Ok(Command::Help),
        Some("help") => match rest.first() {
            None => Ok(Command::Help),
            Some(name) => name
                .to_str()
                .and_then(entry)
                .map(Command::HelpFor)
                .ok_or_else(|| unknown(name)),
        },
        Some("-V" | "--version") => Ok(Command::Version),
        Some(name) => {
            let entry = entry(name).ok_or_else(|| unknown(first))?;
            // `kepler record -- <command>` hands what follows `--` on.
            let own = rest
                .split(|argument| argument == "--")
                .next()
                .unwrap_or(&[]);
            if own.iter().any(|argument| is_help(argument)) {
                return Ok(Command::HelpFor(entry));
            }
            match entry.name {
                "init" => init(rest),
                "doctor" => doctor(rest),
                _ => Ok(Command::Planned(entry)),
            }
        }
        None => Err(unknown(first)),
    }
}

fn unknown(argument: &OsStr) -> Usage {
    Usage(format!(
        "`{}` is not a command; `kepler --help` lists them",
        argument.to_string_lossy()
    ))
}

fn unexpected(command: &str, argument: &OsStr) -> Usage {
    Usage(format!(
        "`kepler {command}` takes no `{}`; `kepler {command} --help` lists what it takes",
        argument.to_string_lossy()
    ))
}

fn init(arguments: &[OsString]) -> Result<Command, Usage> {
    let mut force = false;
    for argument in arguments {
        match argument.to_str() {
            Some("--force") if !force => force = true,
            Some("--force") => return Err(twice("init", "--force")),
            _ => return Err(unexpected("init", argument)),
        }
    }
    Ok(Command::Init { force })
}

fn twice(command: &str, option: &str) -> Usage {
    Usage(format!("`kepler {command}` was given {option} twice"))
}

fn doctor(arguments: &[OsString]) -> Result<Command, Usage> {
    let mut config: Option<PathBuf> = None;
    let mut format: Option<Format> = None;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let text = argument.to_str().unwrap_or_default();
        // `--config=<path>` and `--config <path>` are the same.
        let (option, inline): (&str, Option<OsString>) = match text.split_once('=') {
            Some((option @ ("--config" | "--format"), value)) => (option, Some(value.into())),
            _ => (text, None),
        };
        if !matches!(option, "--config" | "--format") {
            return Err(unexpected("doctor", argument));
        }
        let value = inline
            .or_else(|| arguments.next().cloned())
            .ok_or_else(|| Usage(format!("`kepler doctor {option}` needs a value")))?;
        match option {
            "--config" if config.is_none() => config = Some(value.into()),
            "--format" if format.is_none() => format = Some(format_named(&value)?),
            _ => return Err(twice("doctor", option)),
        }
    }
    Ok(Command::Doctor {
        config: config.unwrap_or_else(|| PathBuf::from("kepler.toml")),
        format: format.unwrap_or(Format::Text),
    })
}

fn format_named(name: &OsStr) -> Result<Format, Usage> {
    match name.to_str() {
        Some("text") => Ok(Format::Text),
        Some("json") => Ok(Format::Json),
        Some("github") => Ok(Format::Github),
        _ => Err(Usage(format!(
            "`{}` is not a format; `kepler doctor` prints text, json or github",
            name.to_string_lossy()
        ))),
    }
}

/// The text of `kepler --help`.
pub(crate) fn help() -> String {
    let width = COMMANDS
        .iter()
        .map(|entry| entry.name.len())
        .max()
        .unwrap_or_default();
    let mut text = format!(
        "{VERSION}\nWatches the APIs you depend on but don't own.\n\n\
         Usage: kepler <command> [options]\n       kepler [--help | --version]\n\n\
         Commands:\n"
    );
    // Writing to a `String` cannot fail.
    for entry in COMMANDS.iter().filter(|entry| entry.planned.is_none()) {
        let _ = writeln!(text, "  {:<width$}  {}", entry.name, entry.what);
    }
    text.push_str(
        "\nNot built yet (each says so when run; the TODO package that builds it is in parentheses):\n",
    );
    for entry in COMMANDS {
        if let Some(package) = entry.planned {
            let _ = writeln!(text, "  {:<width$}  {} ({package})", entry.name, entry.what);
        }
    }
    text.push_str("\nExit codes:\n");
    for (code, meaning) in exit::MEANINGS {
        let _ = writeln!(text, "  {code}  {meaning}");
    }
    text.push_str("\n`kepler <command> --help` says what a command takes.\n");
    text
}

/// The text of `kepler <command> --help`.
pub(crate) fn help_for(entry: &Entry) -> String {
    match entry.planned {
        None => format!("kepler {}: {}.\n\n{}", entry.name, entry.what, entry.usage),
        Some(package) => format!(
            "kepler {}: {}.\n\nNot built yet: TODO {package} builds it.\n",
            entry.name, entry.what
        ),
    }
}

/// What a planned command says when it is run.
pub(crate) fn not_built(entry: &Entry) -> String {
    let package = entry.planned.unwrap_or_default();
    format!(
        "kepler: `kepler {}` is not built yet; TODO {package} builds it ({})\n",
        entry.name, entry.what
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Command, Usage> {
        let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
        parse(&arguments)
    }

    fn named(name: &str) -> &'static Entry {
        entry(name).unwrap()
    }

    #[test]
    fn no_argument_and_each_spelling_of_help_ask_for_help() {
        for arguments in [&[][..], &["-h"], &["--help"], &["help"]] {
            assert_eq!(read(arguments), Ok(Command::Help));
        }
    }

    #[test]
    fn each_spelling_of_version_asks_for_the_version() {
        assert_eq!(read(&["-V"]), Ok(Command::Version));
        assert_eq!(read(&["--version"]), Ok(Command::Version));
    }

    #[test]
    fn each_command_answers_its_own_help() {
        for entry in COMMANDS {
            assert_eq!(
                read(&[entry.name, "--help"]),
                Ok(Command::HelpFor(entry)),
                "{}",
                entry.name
            );
            assert_eq!(read(&["help", entry.name]), Ok(Command::HelpFor(entry)));
        }
        assert_eq!(
            read(&["doctor", "--config", "a.toml", "-h"]),
            Ok(Command::HelpFor(named("doctor")))
        );
    }

    #[test]
    fn init_takes_force_and_nothing_else() {
        assert_eq!(read(&["init"]), Ok(Command::Init { force: false }));
        assert_eq!(
            read(&["init", "--force"]),
            Ok(Command::Init { force: true })
        );
        assert_eq!(
            read(&["init", "--overwrite"]),
            Err(Usage(
                "`kepler init` takes no `--overwrite`; `kepler init --help` lists what it takes"
                    .to_owned()
            ))
        );
        assert!(read(&["init", "--force", "--force"]).is_err());
    }

    #[test]
    fn doctor_reads_kepler_toml_as_text_unless_told_otherwise() {
        assert_eq!(
            read(&["doctor"]),
            Ok(Command::Doctor {
                config: PathBuf::from("kepler.toml"),
                format: Format::Text,
            })
        );
        for arguments in [
            &["doctor", "--config", "watch/k.toml", "--format", "github"][..],
            &["doctor", "--format=github", "--config=watch/k.toml"],
        ] {
            assert_eq!(
                read(arguments),
                Ok(Command::Doctor {
                    config: PathBuf::from("watch/k.toml"),
                    format: Format::Github,
                }),
                "{arguments:?}"
            );
        }
        assert_eq!(
            read(&["doctor", "--format", "json"]),
            Ok(Command::Doctor {
                config: PathBuf::from("kepler.toml"),
                format: Format::Json,
            })
        );
    }

    #[test]
    fn doctor_refuses_what_it_cannot_read() {
        let said = |arguments: &[&str]| read(arguments).unwrap_err().0;
        assert_eq!(
            said(&["doctor", "--format", "yaml"]),
            "`yaml` is not a format; `kepler doctor` prints text, json or github"
        );
        assert_eq!(
            said(&["doctor", "--config"]),
            "`kepler doctor --config` needs a value"
        );
        assert_eq!(
            said(&["doctor", "--config", "a", "--config", "b"]),
            "`kepler doctor` was given --config twice"
        );
        assert_eq!(
            said(&["doctor", "kepler.toml"]),
            "`kepler doctor` takes no `kepler.toml`; `kepler doctor --help` lists what it takes"
        );
    }

    #[test]
    fn a_planned_command_is_planned_whatever_it_is_given() {
        for entry in COMMANDS.iter().filter(|entry| entry.planned.is_some()) {
            assert_eq!(read(&[entry.name]), Ok(Command::Planned(entry)));
            assert_eq!(
                read(&[entry.name, "--anything"]),
                Ok(Command::Planned(entry))
            );
        }
        // What follows `--` is the recorded command's, help included.
        assert_eq!(
            read(&["record", "--", "curl", "--help"]),
            Ok(Command::Planned(named("record")))
        );
    }

    #[test]
    fn anything_else_is_not_a_command() {
        assert_eq!(
            read(&["describe"]),
            Err(Usage(
                "`describe` is not a command; `kepler --help` lists them".to_owned()
            ))
        );
        assert!(read(&["help", "describe"]).is_err());
    }

    #[test]
    fn the_help_lists_every_command_once_and_every_exit_code() {
        let text = help();
        assert!(text.starts_with(VERSION));
        for entry in COMMANDS {
            let listed = text
                .lines()
                .filter(|line| line.trim_start().starts_with(&format!("{} ", entry.name)))
                .count();
            assert_eq!(listed, 1, "{}", entry.name);
        }
        for (code, meaning) in exit::MEANINGS {
            assert!(text.contains(&format!("  {code}  {meaning}\n")), "{code}");
        }
    }

    #[test]
    fn every_planned_command_names_its_package() {
        for entry in COMMANDS {
            match entry.planned {
                Some(package) => {
                    assert!(entry.usage.is_empty(), "{}", entry.name);
                    assert!(not_built(entry).contains(&format!("TODO {package} builds it")));
                    assert!(help_for(entry).contains(&format!("TODO {package} builds it")));
                }
                None => assert!(help_for(entry).contains(&format!("Usage: kepler {}", entry.name))),
            }
        }
    }
}
