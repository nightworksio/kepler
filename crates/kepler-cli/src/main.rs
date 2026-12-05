//! The `kepler` binary.
//!
//! It is the caller every crate below it is handed its I/O by, and it does
//! that I/O here and nowhere else:
//!
//! - its argv, through `std::env::args_os`;
//! - `kepler init` writes `kepler.toml` and `.github/workflows/kepler.yml`
//!   into the current directory ([`init`]);
//! - `kepler doctor` reads the configuration with `std::fs::read_to_string`,
//!   the secrets through `lunarlight_secret::EnvSecrets`, and reaches each
//!   surface through `kepler_config::doctor::Reqwest`, on tokio's
//!   current-thread runtime, the one runtime of the workspace ([`doctor`]);
//! - standard output and error, with `write_all`, so no `print!` is needed
//!   and none is allowed.
//!
//! Its `clippy.toml` lifts exactly those of the workspace's bans, and its row
//! in `kepler-arch`'s table says why. Every other command of v0.1 is listed
//! in `--help`, and says which TODO package builds it when it is run. The
//! exit codes are in [`exit`].

#![forbid(unsafe_code)]

mod command;
mod doctor;
mod exit;
mod init;

use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use kepler_config::doctor::Reqwest;
use lunarlight_secret::EnvSecrets;

use crate::command::{Command, Format, Usage};

/// What a run said, and the code it ends with.
struct Outcome {
    out: String,
    err: String,
    code: u8,
}

impl Outcome {
    fn out(out: String, code: u8) -> Self {
        Self {
            out,
            err: String::new(),
            code,
        }
    }

    fn err(err: String, code: u8) -> Self {
        Self {
            out: String::new(),
            err,
            code,
        }
    }
}

fn run(command: Command) -> Outcome {
    match command {
        Command::Help => Outcome::out(command::help(), exit::DONE),
        Command::Version => Outcome::out(format!("{}\n", command::VERSION), exit::DONE),
        Command::HelpFor(entry) => Outcome::out(command::help_for(entry), exit::DONE),
        Command::Planned(entry) => Outcome::err(command::not_built(entry), exit::NOT_BUILT),
        Command::Init { force } => initialised(force),
        Command::Doctor { config, format } => doctored(&config, format),
    }
}

fn initialised(force: bool) -> Outcome {
    match init::init(Path::new("."), force) {
        Ok(written) => {
            let mut out = String::new();
            for file in written {
                out.push_str("kepler: wrote ");
                out.push_str(file);
                out.push('\n');
            }
            out.push_str(
                "Both are examples: replace the vendor, its secret, the consumer and the import \
                 in kepler.toml, give .github/workflows/kepler.yml a line for each secret, \
                 then run `kepler doctor`.\n",
            );
            Outcome::out(out, exit::DONE)
        }
        Err(refused) => {
            let code = match refused {
                init::Refused::InTheWay(_) => exit::IN_THE_WAY,
                init::Refused::Io { .. } => exit::IO,
            };
            Outcome::err(format!("kepler: {refused}\n"), code)
        }
    }
}

fn doctored(config: &Path, format: Format) -> Outcome {
    let text = match std::fs::read_to_string(config) {
        Ok(text) => text,
        Err(error) => {
            return Outcome::err(
                format!(
                    "kepler: {} could not be read: {error}; `kepler init` writes an example, and --config names another file\n",
                    config.display()
                ),
                exit::IO,
            );
        }
    };
    // tokio's current-thread runtime, with the I/O and timer drivers reqwest
    // and the resolver need; the checks run one after another on it.
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            return Outcome::err(
                format!("kepler: the doctor could not start: {error}\n"),
                exit::IO,
            );
        }
    };
    let secrets = EnvSecrets::from_env().with_directory_variable(doctor::SECRETS_DIRECTORY);
    let report = runtime.block_on(doctor::report(config, &text, &secrets, &Reqwest));
    Outcome::out(
        doctor::rendered(&report, format),
        report.exit_code(exit::DOCTOR),
    )
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let outcome = match command::parse(&arguments) {
        Ok(command) => run(command),
        Err(Usage(said)) => Outcome::err(format!("kepler: {said}\n"), exit::USAGE),
    };
    // A report or a help text cut short is no report: the caller sees that
    // it failed. Nothing is left to do where the reason cannot be written.
    let written = std::io::stdout()
        .lock()
        .write_all(outcome.out.as_bytes())
        .and_then(|()| std::io::stdout().lock().flush());
    let _ = std::io::stderr().lock().write_all(outcome.err.as_bytes());
    match written {
        Ok(()) => ExitCode::from(outcome.code),
        Err(_) => ExitCode::from(exit::IO),
    }
}
