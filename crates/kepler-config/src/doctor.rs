//! `kepler doctor`, as a library: the checks, and the report they make in
//! the doctor format every NightWorks tool shares (`lunarlight-doctor`).
//!
//! [`doctor`] runs them all in order, and is what the CLI calls:
//!
//! | Check | Finds | Fails | Warns | Skips |
//! |---|---|---|---|---|
//! | `config.valid` | one finding per error, at its line and column | each error | | never |
//! | `secrets.resolvable` | one per secret named | a secret a probe needs is missing, given twice or unreadable | the same, for a secret no probe needs yet | the config is invalid |
//! | `surfaces.reachable` | one per surface | nothing answered, or the egress policy refused | the surface answered with a 5xx | the config is invalid |
//! | `imports.match` | one per import | | the glob matches no file, or a path under it could not be read | the config is invalid |
//! | `consumers.match` | one per consumer | | the path matches nothing in the checkout | the config is invalid, or the repository is not checked out here |
//!
//! What each check reaches:
//!
//! - `secrets.resolvable` asks the [`Secrets`] port it is handed for each
//!   secret, and drops the value at once. A report names the secret and
//!   never shows its value: the evidence is withheld.
//! - `surfaces.reachable` sends one `GET` to each surface's base, with no
//!   credential and no body read, through a client the [`Connect`] it is
//!   handed builds for the surface's egress policy: the internet alone, or
//!   anywhere for a surface marked `internal`. [`Reqwest`] is the real one.
//! - `imports.match` and `consumers.match` read directories, below the
//!   directories [`Directories`] names, through the `glob` crate.

use std::collections::BTreeMap;
use std::future::{Future, ready};
use std::path::{Path, PathBuf};

use kepler_model::SecretName;
use lunarlight_doctor::{Check, Finding, Location, Report, Status};
use lunarlight_egress::{Egress, Policy};
use lunarlight_egress_reqwest::{BuildError, ReqwestHttp, SystemResolver};
use lunarlight_http::{Http, Method, Request, Unanswered};
use lunarlight_problem::plural::s;
use lunarlight_problem::{Explain, Problem};
use lunarlight_secret::{SecretText, Secrets};

use crate::codes;
use crate::config::{Config, ConsumerConfig, Import, SurfaceConfig};
use crate::validate::parse;

/// The name every report of this doctor carries.
pub const NAME: &str = "kepler doctor";

/// The id of each check, the same in every report and every release.
pub mod ids {
    /// `kepler.toml` reads, and every rule of it holds.
    pub const CONFIG_VALID: &str = "config.valid";
    /// Each secret a surface names can be read.
    pub const SECRETS_RESOLVABLE: &str = "secrets.resolvable";
    /// Each surface answers.
    pub const SURFACES_REACHABLE: &str = "surfaces.reachable";
    /// Each import's glob matches cassettes.
    pub const IMPORTS_MATCH: &str = "imports.match";
    /// Each consumer's path matches something in its checkout.
    pub const CONSUMERS_MATCH: &str = "consumers.match";
}

/// Reads `text` as the `kepler.toml` named `file`, and runs every check on
/// it, in the order of the table in this module's documentation.
///
/// Nothing here prints, reads the environment or ends the process: the
/// caller hands in the file's text, the secrets, the way to reach a surface
/// and the directories globs are matched in, and renders the report.
pub async fn doctor<S, C>(
    file: &str,
    text: &str,
    secrets: &S,
    connect: &C,
    directories: &Directories,
) -> Report
where
    S: Secrets + ?Sized,
    C: Connect + ?Sized,
{
    let mut report = Report::new(NAME);
    let config = match parse(file, text) {
        Ok(config) => config,
        Err(invalid) => {
            for error in invalid.errors() {
                report.push(ids::CONFIG_VALID, TITLE, error.finding());
            }
            for (id, title) in [
                (ids::SECRETS_RESOLVABLE, "The secrets"),
                (ids::SURFACES_REACHABLE, "The surfaces"),
                (ids::IMPORTS_MATCH, "The imports"),
                (ids::CONSUMERS_MATCH, "The consumers"),
            ] {
                let skipped = Finding::skip(format!(
                    "{title} were not checked, because kepler.toml is not valid."
                ))
                .with_todo("Repair kepler.toml as its findings say, then run the doctor again.")
                .at(Location::in_file(file));
                report.push(id, title, skipped);
            }
            return report;
        }
    };
    report.push(ids::CONFIG_VALID, TITLE, valid(&config));
    for check in SecretResolvable::all(&config, secrets) {
        ran(&mut report, &check).await;
    }
    for check in SurfaceReachable::all(&config, connect) {
        ran(&mut report, &check).await;
    }
    for check in ImportMatches::all(&config, directories) {
        ran(&mut report, &check).await;
    }
    for check in ConsumerMatches::all(&config, directories) {
        ran(&mut report, &check).await;
    }
    report
}

const TITLE: &str = "kepler.toml";

async fn ran(report: &mut Report, check: &impl Check) {
    let finding = check.run().await;
    report.push(check.id(), check.title(), finding);
}

/// The finding of a valid file: what it declares, counted.
fn valid(config: &Config) -> Finding {
    let vendors = config.vendors.len();
    let surfaces: usize = config
        .vendors
        .iter()
        .map(|vendor| vendor.surfaces.len())
        .sum();
    let probes: usize = config
        .vendors
        .iter()
        .map(|vendor| vendor.probes.len())
        .sum();
    let consumers = config.consumers.len();
    let imports = config.imports.len();
    Finding::ok(format!(
        "kepler.toml is valid: {vendors} vendor{}, {surfaces} surface{}, {probes} probe{}, {consumers} consumer{} and {imports} import{}.",
        s(vendors),
        s(surfaces),
        s(probes),
        s(consumers),
        s(imports),
    ))
    .at(Location::in_file(config.file()))
}

/// Checks that one secret can be read, without ever showing it.
///
/// It fails where a probe needs the secret, and warns where no probe does
/// yet: nothing fails today, and the first probe of the surface will.
pub struct SecretResolvable<'a, S: ?Sized> {
    name: SecretName,
    title: String,
    users: String,
    needed: bool,
    location: Location,
    port: &'a S,
}

impl<'a, S: Secrets + ?Sized> SecretResolvable<'a, S> {
    /// One check for each secret `config` names, in the order of their
    /// names, each read through `port`.
    #[must_use]
    pub fn all(config: &Config, port: &'a S) -> Vec<Self> {
        let mut named: BTreeMap<&SecretName, Vec<(String, bool, Location)>> = BTreeMap::new();
        for vendor in &config.vendors {
            for surface in &vendor.surfaces {
                let Some(auth) = &surface.surface.auth else {
                    continue;
                };
                let needed = vendor.probes_of(&surface.surface.id).next().is_some();
                let place = surface.auth_place.unwrap_or(surface.place);
                named.entry(auth.secret_name()).or_default().push((
                    format!("{}/{}", vendor.id, surface.surface.id),
                    needed,
                    config.location(place),
                ));
            }
        }
        named
            .into_iter()
            .filter_map(|(name, users)| {
                let location = users.first()?.2.clone();
                Some(Self {
                    title: format!("The secret {name}"),
                    needed: users.iter().any(|(_, needed, _)| *needed),
                    users: users
                        .into_iter()
                        .map(|(user, _, _)| user)
                        .collect::<Vec<_>>()
                        .join(", "),
                    name: name.clone(),
                    location,
                    port,
                })
            })
            .collect()
    }
}

impl<S: Secrets + ?Sized> Check for SecretResolvable<'_, S> {
    fn id(&self) -> &str {
        ids::SECRETS_RESOLVABLE
    }

    fn title(&self) -> &str {
        &self.title
    }

    async fn run(&self) -> Finding {
        let name = self.name.as_str();
        match self.port.get(name).await {
            // The value is dropped here, unread, and zeroed as it goes.
            Ok(_) => Finding::ok(format!("The secret {name} is set."))
                .withheld(name)
                .shown("used by", self.users.as_str()),
            Err(error) => {
                let problem = error.explain(codes::SECRET);
                let (status, problem) = if self.needed {
                    (Status::Fail, problem)
                } else {
                    let unneeded = Problem::new(
                        problem.code(),
                        problem.what(),
                        "No probe uses it yet, so nothing fails today; the first probe of its surface will.",
                        problem.todo(),
                    );
                    (Status::Warn, with_detail(unneeded, &problem))
                };
                Finding::from_problem(status, &problem)
                    .at(self.location.clone())
                    .shown("used by", self.users.as_str())
            }
        }
    }
}

/// How the reachability check reaches a surface: a client held to the
/// surface's egress policy.
pub trait Connect: Sync {
    /// The client.
    type Client: Http + Send;

    /// A client that sends what `policy` allows and nothing else.
    ///
    /// # Errors
    ///
    /// When no client can keep the policy, as [`BuildError`] says.
    fn connect(&self, policy: Policy) -> Result<Self::Client, BuildError>;
}

/// The real way: `lunarlight-egress-reqwest`'s client, which looks names up
/// as this machine does and connects only where the policy allows.
#[derive(Debug, Clone, Copy, Default)]
pub struct Reqwest;

impl Connect for Reqwest {
    type Client = Egress<ReqwestHttp, SystemResolver>;

    fn connect(&self, policy: Policy) -> Result<Self::Client, BuildError> {
        lunarlight_egress_reqwest::client(policy)
    }
}

/// Checks that one surface answers one read-only request.
pub struct SurfaceReachable<'a, C: ?Sized> {
    surface: &'a SurfaceConfig,
    title: String,
    location: Location,
    connect: &'a C,
}

impl<'a, C: Connect + ?Sized> SurfaceReachable<'a, C> {
    /// One check for each surface of `config`, in the order of the file,
    /// each reached through `connect`.
    #[must_use]
    pub fn all(config: &'a Config, connect: &'a C) -> Vec<Self> {
        config
            .vendors
            .iter()
            .flat_map(|vendor| {
                vendor.surfaces.iter().map(move |surface| Self {
                    surface,
                    title: format!("The surface {}/{}", vendor.id, surface.surface.id),
                    location: config.location(surface.place),
                    connect,
                })
            })
            .collect()
    }
}

impl<C: Connect + ?Sized> Check for SurfaceReachable<'_, C> {
    fn id(&self) -> &str {
        ids::SURFACES_REACHABLE
    }

    fn title(&self) -> &str {
        &self.title
    }

    async fn run(&self) -> Finding {
        let base = self.surface.surface.base.as_str();
        let client = match self.connect.connect(self.surface.policy()) {
            Ok(client) => client,
            Err(error) => {
                return Finding::from_problem(Status::Fail, &error.explain(codes::UNREACHABLE))
                    .at(self.location.clone());
            }
        };
        // A GET is read-only (AGENTS.md rule 2), carries no credential,
        // and reads no body: any status is an answer.
        let request = Request::new(Method::Get, SecretText::plain(base)).at_most(0);
        match client.send(request).await {
                Ok(response) if response.status >= 500 => Finding::warn(
                    format!("{base} answers with {}, a server error.", response.status),
                    "The vendor's side is failing now, so probes of this surface fail until it recovers.",
                    "Check the vendor's status page, and run the doctor again later.",
                )
                .at(self.location.clone())
                .displayed("status", &response.status),
                Ok(response) => Finding::ok(format!("{base} answers, with {}.", response.status))
                    .displayed("status", &response.status),
                Err(error) => {
                    let mut problem = error.explain(codes::UNREACHABLE);
                    if error.unanswered() == Unanswered::Refused && !self.surface.internal {
                        let inward = Problem::new(
                            problem.code(),
                            problem.what(),
                            problem.means(),
                            "If the surface is on your own network, set `internal = true` on it; otherwise check its base.",
                        );
                        problem = with_detail(inward, &problem);
                    }
                    Finding::from_problem(Status::Fail, &problem)
                        .at(self.location.clone())
                        .shown("base", base)
                }
            }
    }
}

/// `problem`, with the detail of `from`.
fn with_detail(problem: Problem, from: &Problem) -> Problem {
    match from.detail() {
        Some(detail) => problem.with_detail(detail),
        None => problem,
    }
}

/// Where the globs of `kepler.toml` are matched: the directory the file is
/// in, for the imports, and each repository's checkout, for the consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directories {
    root: PathBuf,
    checkouts: BTreeMap<String, PathBuf>,
}

impl Directories {
    /// The directory `kepler.toml` is in, with no repository checked out.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            checkouts: BTreeMap::new(),
        }
    }

    /// The same, with the repository `repo` (`owner/name`) checked out at
    /// `path`.
    #[must_use]
    pub fn with_checkout(mut self, repo: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        self.checkouts.insert(repo.into(), path.into());
        self
    }

    /// The directory `kepler.toml` is in.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where `repo` is checked out, where it is.
    #[must_use]
    pub fn checkout(&self, repo: &str) -> Option<&Path> {
        self.checkouts.get(repo).map(PathBuf::as_path)
    }
}

/// What a glob matched below a directory.
struct Matched {
    found: usize,
    unreadable: usize,
}

/// Matches `glob` below `directory`. The directory is escaped, so a
/// character of it that a glob would read is matched as itself.
fn matched(directory: &Path, glob: &str) -> Result<Matched, String> {
    let root = glob::Pattern::escape(&directory.to_string_lossy());
    let pattern = format!("{}/{glob}", root.trim_end_matches(['/', '\\']));
    let paths = glob::glob(&pattern).map_err(|error| error.msg.to_owned())?;
    let mut matched = Matched {
        found: 0,
        unreadable: 0,
    };
    for path in paths {
        match path {
            Ok(_) => matched.found += 1,
            Err(_) => matched.unreadable += 1,
        }
    }
    Ok(matched)
}

/// Checks that one import's glob matches cassettes.
pub struct ImportMatches<'a> {
    import: &'a Import,
    title: String,
    location: Location,
    root: &'a Path,
}

impl<'a> ImportMatches<'a> {
    /// One check for each import of `config`, matched below the directory
    /// `kepler.toml` is in.
    #[must_use]
    pub fn all(config: &'a Config, directories: &'a Directories) -> Vec<Self> {
        config
            .imports
            .iter()
            .map(|import| Self {
                import,
                title: format!("The import {}", import.glob),
                location: config.location(import.place),
                root: directories.root(),
            })
            .collect()
    }

    fn finding(&self) -> Finding {
        let glob = self.import.glob.as_str();
        match matched(self.root, glob) {
            Err(why) => Finding::fail(
                format!("The import's glob `{glob}` could not be matched: {why}."),
                "Nothing is imported from it.",
                "Correct the glob.",
            )
            .at(self.location.clone()),
            Ok(Matched { found: 0, unreadable: 0 }) => Finding::from_problem(
                Status::Warn,
                &Problem::new(
                    codes::UNMATCHED,
                    format!("The import `{glob}` matches no file."),
                    "Nothing is learned from it until it matches the cassettes the tests record.",
                    "Correct the glob, relative to the directory kepler.toml is in, or record the cassettes first.",
                ),
            )
            .at(self.location.clone()),
            Ok(Matched { found, unreadable: 0 }) => {
                Finding::ok(format!("The import `{glob}` matches {found} file{}.", s(found)))
                    .displayed("files", &found)
            }
            Ok(Matched { found, unreadable }) => Finding::warn(
                format!(
                    "The import `{glob}` matches {found} file{}, and {unreadable} path{} below it could not be read.",
                    s(found),
                    s(unreadable)
                ),
                "A cassette in what could not be read is not imported.",
                "Check that Kepler may read every directory the glob walks.",
            )
            .at(self.location.clone())
            .displayed("files", &found)
            .displayed("unreadable", &unreadable),
        }
    }
}

impl Check for ImportMatches<'_> {
    fn id(&self) -> &str {
        ids::IMPORTS_MATCH
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn run(&self) -> impl Future<Output = Finding> + Send {
        ready(self.finding())
    }
}

/// Checks that one consumer's path matches something in its checkout.
pub struct ConsumerMatches<'a> {
    consumer: &'a ConsumerConfig,
    title: String,
    location: Location,
    checkout: Option<&'a Path>,
}

impl<'a> ConsumerMatches<'a> {
    /// One check for each consumer of `config`, matched in the checkout
    /// `directories` names for its repository.
    #[must_use]
    pub fn all(config: &'a Config, directories: &'a Directories) -> Vec<Self> {
        config
            .consumers
            .iter()
            .map(|consumer| Self {
                consumer,
                title: format!(
                    "The consumer {}:{}",
                    consumer.consumer.repo, consumer.consumer.path
                ),
                location: config.location(consumer.place),
                checkout: directories.checkout(&consumer.consumer.repo),
            })
            .collect()
    }

    fn finding(&self) -> Finding {
        let repo = self.consumer.consumer.repo.as_str();
        let path = self.consumer.consumer.path.as_str();
        let Some(checkout) = self.checkout else {
            return Finding::skip(format!(
                "{repo} is not checked out here, so `{path}` was not looked for."
            ))
            .with_todo(format!(
                "Name the doctor a checkout of {repo} to have the path looked for."
            ))
            .at(self.location.clone());
        };
        match matched(checkout, path) {
            Err(why) => Finding::fail(
                format!("The consumer's path `{path}` could not be matched: {why}."),
                "Findings cannot name this consumer at its code.",
                "Correct the path.",
            )
            .at(self.location.clone()),
            Ok(Matched { found: 0, .. }) => Finding::from_problem(
                Status::Warn,
                &Problem::new(
                    codes::UNMATCHED,
                    format!("The path `{path}` matches nothing in {repo}."),
                    "Findings send their reader to code that is not there.",
                    format!("Correct the path, relative to the root of {repo}."),
                ),
            )
            .at(self.location.clone()),
            Ok(Matched { found, .. }) => Finding::ok(format!(
                "The path `{path}` matches {found} path{} in {repo}.",
                s(found)
            ))
            .displayed("paths", &found),
        }
    }
}

impl Check for ConsumerMatches<'_> {
    fn id(&self) -> &str {
        ids::CONSUMERS_MATCH
    }

    fn title(&self) -> &str {
        &self.title
    }

    fn run(&self) -> impl Future<Output = Finding> + Send {
        ready(self.finding())
    }
}
