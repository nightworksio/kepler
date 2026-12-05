//! Every check, and the report they make together.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use kepler_config::doctor::{Connect, Directories, NAME, Reqwest, doctor};
use lunarlight_doctor::{Report, Status};
use lunarlight_egress::{Egress, Policy};
use lunarlight_egress_reqwest::BuildError;
use lunarlight_http::{Headers, Method, Response};
use lunarlight_secret::SecretError;
use lunarlight_testkit::{FakeResolver, FakeSecrets, ScriptedHttp};

/// What a future answers, for one made of fakes that answer at once.
fn finished<F: Future>(future: F) -> F::Output {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..1_000 {
        if let Poll::Ready(answer) = future.as_mut().poll(&mut context) {
            return answer;
        }
    }
    panic!("the doctor did not finish, and every fake answers at once");
}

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

fn answer(status: u16) -> Response {
    Response::new(status, Headers::new(), "")
}

fn crate_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn repository_root() -> PathBuf {
    crate_root()
        .parent()
        .and_then(Path::parent)
        .expect("the crate is two levels below the repository's root")
        .to_path_buf()
}

const CONFIG: &str = r#"
[[vendor]]
id = "mollie"

  [[vendor.surface]]
  id = "sandbox"
  base = "https://api.mollie.com/v2"
  environment = "sandbox"
  auth = { scheme = "bearer", secret = "MOLLIE_TEST_KEY" }

  [[vendor.surface]]
  id = "live"
  base = "https://live.mollie.example/v2"
  environment = "live"
  auth = { scheme = "bearer", secret = "MOLLIE_LIVE_KEY" }

  [[vendor.endpoint]]
  path = "/payments"
  method = "GET"

  [[vendor.probe]]
  surface = "sandbox"
  endpoint = "GET /payments"

[[vendor]]
id = "sonarr"

  [[vendor.surface]]
  id = "local"
  base = "http://sonarr.lan:8989/api/v3"
  environment = "live"
  internal = true
  auth = { scheme = "header", header = "X-Api-Key", secret = "SONARR_API_KEY" }

  [[vendor.surface]]
  id = "nas"
  base = "https://nas.lan/api"
  environment = "live"

  [[vendor.endpoint]]
  path = "/system/status"
  method = "GET"

  [[vendor.probe]]
  surface = "local"
  endpoint = "GET /system/status"

[[consumer]]
repo = "nightworksio/kepler"
path = "crates/kepler-config/src"
uses = ["mollie:GET /payments"]

[[consumer]]
repo = "nightworksio/kepler"
path = "crates/kepler-nothing/src"
uses = ["mollie:GET /payments"]

[[consumer]]
repo = "conversiemeester/euclid"
path = "packages/integrations/checkout-*/src"
uses = ["mollie:GET /payments"]

[[import]]
glob = "../kepler-config/src/*.rs"
vendor_by_host = { "api.mollie.com" = "mollie" }

[[import]]
glob = "cassettes/**/*.json"
"#;

/// The token of the sandbox, assembled so no credential-shaped value sits
/// in this source.
fn token() -> String {
    ["test_", "dHar4XY7", "LxsDOtmn"].concat()
}

fn run(text: &str, http: ScriptedHttp, resolver: FakeResolver) -> (Report, Arc<ScriptedHttp>) {
    let secrets = FakeSecrets::default()
        .with("MOLLIE_TEST_KEY", &token())
        .failing(SecretError::Clashing {
            name: "SONARR_API_KEY".to_owned(),
        });
    let http = Arc::new(http);
    let connect = Scripted {
        http: Arc::clone(&http),
        resolver: Arc::new(resolver),
    };
    let directories =
        Directories::new(crate_root()).with_checkout("nightworksio/kepler", repository_root());
    let report = finished(doctor(
        "kepler.toml",
        text,
        &secrets,
        &connect,
        &directories,
    ));
    (report, http)
}

/// Each check as `id status title: what`.
fn lines(report: &Report) -> Vec<String> {
    report
        .checks()
        .iter()
        .map(|checked| {
            format!(
                "{} {} {}: {}",
                checked.id(),
                checked.finding().status().as_str(),
                checked.title(),
                checked.finding().what()
            )
        })
        .collect()
}

#[test]
fn every_check_reports_on_a_valid_file() {
    let http = ScriptedHttp::default()
        .answering(Method::Get, "https://api.mollie.com/v2", answer(404))
        .answering(Method::Get, "https://live.mollie.example/v2", answer(503))
        .answering(Method::Get, "http://sonarr.lan:8989/api/v3", answer(401));
    let resolver = FakeResolver::default()
        .with("api.mollie.com", [[151, 101, 1, 1]])
        .with("live.mollie.example", [[151, 101, 1, 2]])
        .with("nas.lan", [[192, 168, 1, 10]]);
    let (report, http) = run(CONFIG, http, resolver);
    assert_eq!(report.name(), NAME);
    let lines = lines(&report);
    assert_eq!(
        lines,
        [
            "config.valid ok kepler.toml: kepler.toml is valid: 2 vendors, 4 surfaces, 2 probes, 3 consumers and 2 imports.",
            "secrets.resolvable warn The secret MOLLIE_LIVE_KEY: No secret is named MOLLIE_LIVE_KEY.",
            "secrets.resolvable ok The secret MOLLIE_TEST_KEY: The secret MOLLIE_TEST_KEY is set.",
            "secrets.resolvable fail The secret SONARR_API_KEY: The secret SONARR_API_KEY is given more than one way.",
            "surfaces.reachable ok The surface mollie/sandbox: https://api.mollie.com/v2 answers, with 404.",
            "surfaces.reachable warn The surface mollie/live: https://live.mollie.example/v2 answers with 503, a server error.",
            "surfaces.reachable ok The surface sonarr/local: http://sonarr.lan:8989/api/v3 answers, with 401.",
            "surfaces.reachable fail The surface sonarr/nas: https://nas.lan/api may not be reached from here.",
            "imports.match ok The import ../kepler-config/src/*.rs: The import `../kepler-config/src/*.rs` matches 8 files.",
            "imports.match warn The import cassettes/**/*.json: The import `cassettes/**/*.json` matches no file.",
            "consumers.match ok The consumer nightworksio/kepler:crates/kepler-config/src: The path `crates/kepler-config/src` matches 1 path in nightworksio/kepler.",
            "consumers.match warn The consumer nightworksio/kepler:crates/kepler-nothing/src: The path `crates/kepler-nothing/src` matches nothing in nightworksio/kepler.",
            "consumers.match skip The consumer conversiemeester/euclid:packages/integrations/checkout-*/src: conversiemeester/euclid is not checked out here, so `packages/integrations/checkout-*/src` was not looked for.",
        ],
        "\n{}",
        lines.join("\n")
    );
    assert_eq!(report.status(), Status::Fail);
    // The internal address was refused before anything was sent, and the
    // three that were sent carried no credential.
    http.finish().unwrap();
    for request in http.sent() {
        assert_eq!(request.method, Method::Get);
        assert!(request.headers.iter().next().is_none(), "{request:?}");
        assert_eq!(request.body, b"");
    }
}

#[test]
fn a_finding_says_where_and_what_to_do_and_never_shows_a_secret() {
    let http = ScriptedHttp::default()
        .answering(Method::Get, "https://api.mollie.com/v2", answer(404))
        .answering(Method::Get, "https://live.mollie.example/v2", answer(200))
        .answering(Method::Get, "http://sonarr.lan:8989/api/v3", answer(200));
    let resolver = FakeResolver::default()
        .with("api.mollie.com", [[151, 101, 1, 1]])
        .with("live.mollie.example", [[151, 101, 1, 2]])
        .with("nas.lan", [[192, 168, 1, 10]]);
    let (report, _) = run(CONFIG, http, resolver);
    let json = report.json().to_string();
    assert!(!json.contains(&token()), "{json}");
    let document: serde_json::Value = serde_json::from_str(&json).unwrap();
    let checks = document["checks"].as_array().unwrap();
    let of = |title: &str| {
        checks
            .iter()
            .find(|check| check["title"] == title)
            .unwrap_or_else(|| panic!("no check is titled {title}"))
    };

    let set = of("The secret MOLLIE_TEST_KEY");
    assert_eq!(
        set["evidence"][0],
        serde_json::json!({ "name": "MOLLIE_TEST_KEY", "value": null })
    );
    assert_eq!(set["evidence"][1]["value"], "mollie/sandbox");

    let clashing = of("The secret SONARR_API_KEY");
    assert_eq!(
        clashing["location"],
        serde_json::json!({ "file": "kepler.toml", "line": 33, "column": 62 })
    );
    assert_eq!(clashing["evidence"][0]["value"], "KEPLER-C011");
    assert!(
        clashing["todo"]
            .as_str()
            .unwrap()
            .starts_with("Keep one of SONARR_API_KEY")
    );

    let unneeded = of("The secret MOLLIE_LIVE_KEY");
    assert_eq!(unneeded["status"], "warn");
    assert!(
        unneeded["means"]
            .as_str()
            .unwrap()
            .starts_with("No probe uses it yet")
    );

    let refused = of("The surface sonarr/nas");
    assert_eq!(refused["location"]["line"], 36);
    assert_eq!(refused["evidence"][0]["value"], "KEPLER-C012");
    assert_eq!(
        refused["todo"],
        "If the surface is on your own network, set `internal = true` on it; otherwise check its base."
    );

    let unmatched = of("The import cassettes/**/*.json");
    assert_eq!(unmatched["evidence"][0]["value"], "KEPLER-C013");
    assert_eq!(unmatched["location"]["line"], 68);
}

#[test]
fn an_invalid_file_fails_where_it_is_wrong_and_skips_the_rest() {
    let text = "[[vendor]]\nid = \"Mollie\"\n\n[[vendor]]\nid = \"x\"\n  [[vendor.surface]]\n  id = \"s\"\n  base = \"https://x.example\"\n  environment = \"production\"\n";
    let (report, http) = run(text, ScriptedHttp::default(), FakeResolver::default());
    let lines = lines(&report);
    assert_eq!(
        lines,
        [
            "config.valid fail kepler.toml: `Mollie` is not a valid vendor id: it must start with a lowercase ASCII letter or a digit.",
            "config.valid fail kepler.toml: The environment `production` is neither `live` nor `sandbox`.",
            "secrets.resolvable skip The secrets: The secrets were not checked, because kepler.toml is not valid.",
            "surfaces.reachable skip The surfaces: The surfaces were not checked, because kepler.toml is not valid.",
            "imports.match skip The imports: The imports were not checked, because kepler.toml is not valid.",
            "consumers.match skip The consumers: The consumers were not checked, because kepler.toml is not valid.",
        ],
        "\n{}",
        lines.join("\n")
    );
    let first = report.checks()[0].finding();
    let location = first.location().unwrap();
    assert_eq!((location.line(), location.column()), (Some(2), Some(6)));
    assert!(
        http.sent().is_empty(),
        "nothing is reached for a file that is not valid"
    );
}

#[test]
fn the_same_file_gives_the_same_report() {
    let script = || {
        let http = ScriptedHttp::default()
            .answering(Method::Get, "https://api.mollie.com/v2", answer(404))
            .answering(Method::Get, "https://live.mollie.example/v2", answer(503))
            .answering(Method::Get, "http://sonarr.lan:8989/api/v3", answer(401));
        let resolver = FakeResolver::default()
            .with("api.mollie.com", [[151, 101, 1, 1]])
            .with("live.mollie.example", [[151, 101, 1, 2]])
            .with("nas.lan", [[192, 168, 1, 10]]);
        run(CONFIG, http, resolver).0.json().to_string()
    };
    assert_eq!(script(), script());
}

#[test]
fn the_real_client_is_built_for_either_policy_without_sending_anything() {
    assert!(Reqwest.connect(Policy::STANDARD).is_ok());
    assert!(Reqwest.connect(Policy::STANDARD.internal_allowed()).is_ok());
    assert!(Reqwest.connect(Policy::STANDARD.names_unchecked()).is_err());
}
