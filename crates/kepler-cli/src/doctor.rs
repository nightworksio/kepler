//! `kepler doctor`: the checks of `kepler-config`, run on the file's text
//! with the secrets, the way to reach a surface and the directory the
//! caller hands in, and the report rendered in the format asked for.
//!
//! Reading the file, the environment and the network is `main`'s: it hands
//! in `lunarlight_secret::EnvSecrets` and `kepler_config::doctor::Reqwest`,
//! and the tests hand in Lunarlight's fakes.

use std::path::{Path, PathBuf};

use kepler_config::doctor::{Connect, Directories, doctor};
use lunarlight_doctor::Report;
use lunarlight_secret::Secrets;

use crate::command::Format;

/// The variable that names the directory holding one file per secret
/// (SPEC 3.9).
pub(crate) const SECRETS_DIRECTORY: &str = "KEPLER_SECRETS_DIR";

/// Runs every check on `text`, the file at `config`.
///
/// The import globs are matched in the directory the file is in. No
/// repository is checked out beside it, so each consumer is skipped.
pub(crate) async fn report<S, C>(config: &Path, text: &str, secrets: &S, connect: &C) -> Report
where
    S: Secrets + ?Sized,
    C: Connect + ?Sized,
{
    let file = config.to_string_lossy();
    doctor(
        &file,
        text,
        secrets,
        connect,
        &Directories::new(directory(config)),
    )
    .await
}

/// The directory `config` is in, as a path a glob can start from: `.` for
/// a file named without one.
fn directory(config: &Path) -> PathBuf {
    match config.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// The report as `format` writes it, ending with a line break where it
/// says anything.
pub(crate) fn rendered(report: &Report, format: Format) -> String {
    let mut text = match format {
        Format::Text => report.text().to_string(),
        Format::Json => report.json().to_string(),
        Format::Github => report.github().to_string(),
    };
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kepler_config::doctor::Connect;
    use lunarlight_doctor::{ExitCodes, Status};
    use lunarlight_egress::{Egress, Policy};
    use lunarlight_egress_reqwest::BuildError;
    use lunarlight_http::{Headers, Method, Response};
    use lunarlight_testkit::{FakeResolver, FakeSecrets, ScriptedHttp};

    use super::*;
    use crate::exit;

    /// A client held to the surface's policy, in front of the script.
    struct Scripted {
        http: Arc<ScriptedHttp>,
        resolver: Arc<FakeResolver>,
    }

    impl Connect for Scripted {
        type Client = Egress<Arc<ScriptedHttp>, Arc<FakeResolver>>;

        fn connect(&self, policy: Policy) -> Result<Self::Client, BuildError> {
            Ok(Egress::new(
                Arc::clone(&self.http),
                Arc::clone(&self.resolver),
                policy,
            ))
        }
    }

    /// The example `kepler init` writes.
    const EXAMPLE: &str = include_str!("init/kepler.toml");

    /// The example's one surface, answering.
    fn mollie(status: u16) -> Scripted {
        Scripted {
            http: Arc::new(ScriptedHttp::default().answering(
                Method::Get,
                "https://api.mollie.com/v2",
                Response::new(status, Headers::new(), ""),
            )),
            resolver: Arc::new(FakeResolver::default().with("api.mollie.com", [[151, 101, 1, 1]])),
        }
    }

    /// Runs the doctor on the runtime `main` builds.
    fn run(text: &str, secrets: &FakeSecrets, connect: &Scripted) -> Report {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(report(Path::new("kepler.toml"), text, secrets, connect))
    }

    /// Each check as `id status`.
    fn statuses(report: &Report) -> Vec<String> {
        report
            .checks()
            .iter()
            .map(|checked| format!("{} {}", checked.id(), checked.finding().status().as_str()))
            .collect()
    }

    /// A value shaped like a key, assembled so none sits in this source.
    fn key() -> String {
        ["test_", "q7Wz2", "Lm9Kx"].concat()
    }

    #[test]
    fn the_example_holds_where_its_secret_is_set_and_its_surface_answers() {
        let secrets = FakeSecrets::default().with("MOLLIE_TEST_KEY", &key());
        let connect = mollie(401);
        let report = run(EXAMPLE, &secrets, &connect);
        assert_eq!(
            statuses(&report),
            [
                "config.valid ok",
                "secrets.resolvable ok",
                "surfaces.reachable ok",
                // No test records cassettes beside the example.
                "imports.match warn",
                "consumers.match skip",
            ]
        );
        assert_eq!(report.exit_code(exit::DOCTOR), exit::DONE);
        connect.http.finish().unwrap();
        for format in [Format::Text, Format::Json, Format::Github] {
            let printed = rendered(&report, format);
            assert!(!printed.contains(&key()), "{format:?}: {printed}");
            assert!(printed.ends_with('\n'), "{format:?}");
        }
    }

    #[test]
    fn a_missing_secret_a_probe_needs_fails_with_code_one() {
        let report = run(EXAMPLE, &FakeSecrets::default(), &mollie(200));
        assert_eq!(report.status(), Status::Fail);
        assert_eq!(report.exit_code(exit::DOCTOR), 1);
        assert_eq!(report.exit_code(ExitCodes::FAILURES), 1);
        let github = rendered(&report, Format::Github);
        assert!(github.starts_with("::error "), "{github}");
        assert!(github.contains(",file=kepler.toml,line="), "{github}");
        assert!(github.contains("MOLLIE_TEST_KEY"), "{github}");
    }

    #[test]
    fn an_invalid_file_sends_nothing_and_skips_the_rest() {
        let connect = mollie(200);
        let report = run(
            "[kepler]\nschedule = \"daily\"\n",
            &FakeSecrets::default(),
            &connect,
        );
        assert_eq!(
            statuses(&report),
            [
                "config.valid fail",
                "secrets.resolvable skip",
                "surfaces.reachable skip",
                "imports.match skip",
                "consumers.match skip",
            ]
        );
        assert_eq!(connect.http.sent().len(), 0);
        let json: serde_json::Value =
            serde_json::from_str(&rendered(&report, Format::Json)).unwrap();
        assert_eq!(json["name"], "kepler doctor");
        assert_eq!(json["status"], "fail");
        let text = rendered(&report, Format::Text);
        assert!(text.contains("config.valid: kepler.toml"), "{text}");
    }

    #[test]
    fn globs_are_matched_in_the_directory_of_the_file() {
        assert_eq!(directory(Path::new("kepler.toml")), PathBuf::from("."));
        assert_eq!(
            directory(Path::new("watch/kepler.toml")),
            PathBuf::from("watch")
        );
        assert_eq!(directory(Path::new("/kepler.toml")), PathBuf::from("/"));
    }
}
