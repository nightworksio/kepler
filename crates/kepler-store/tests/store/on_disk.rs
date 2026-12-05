use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use jiff::Timestamp;
use kepler_model::{
    Cause, CloseReason, Endpoint, Finding, FindingState, JsonType, Node, PathTemplate, Registry,
    Run, RunError, RunId, Severity, Shape, Signal, SignalSource, Stats, StatusClass, VendorId,
};
use kepler_store::{
    Closing, Cursors, Findings, Month, Recorded, Scrubbed, SpecVersion, Store, StoreError,
    Templates,
};
use lunarlight_cassette::{Answered, Asked, Body, Cassette, Exchange, Refused, Scrub};
use lunarlight_secret::Secret;
use lunarlight_testkit::FakeClock;
use serde_json::json;
use tempfile::TempDir;

/// What the run holds. Made up for the tests, and no credential anywhere.
const SECRET: &str = "kepler-fake-secret-5f3c9a1e";

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn vendor(id: &str) -> VendorId {
    VendorId::new(id).unwrap()
}

fn endpoint(text: &str) -> Endpoint {
    text.parse().unwrap()
}

fn run_id(text: &str) -> RunId {
    RunId::new(text).unwrap()
}

struct Fixture {
    /// Removed when the test ends.
    _directory: TempDir,
    clock: FakeClock,
    store: Store<FakeClock>,
}

fn fixture() -> Fixture {
    let directory = tempfile::tempdir().unwrap();
    let clock = FakeClock::at(at("2026-12-05T05:00:00Z"));
    let store = Store::open(directory.path().join(".kepler"), clock.clone())
        .unwrap()
        .knowing([Secret::new(SECRET)])
        .unwrap();
    Fixture {
        _directory: directory,
        clock,
        store,
    }
}

impl Fixture {
    fn root(&self) -> &Path {
        self.store.root()
    }

    fn bytes(&self, path: &str) -> Option<String> {
        let mut file = File::open(self.root().join(path)).ok()?;
        let mut text = String::new();
        file.read_to_string(&mut text).unwrap();
        Some(text)
    }

    /// Writes `text` to `path` as a person editing the store would.
    fn edit(&self, path: &str, text: &str) {
        let path = self.root().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    /// Every file under the root, as paths from it, sorted.
    fn files(&self) -> Vec<String> {
        fn walk(directory: &Path, root: &Path, found: &mut Vec<String>) {
            let Ok(listing) = std::fs::read_dir(directory) else {
                return;
            };
            for entry in listing {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, root, found);
                } else {
                    let relative = path.strip_prefix(root).unwrap();
                    found.push(relative.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut found = Vec::new();
        walk(self.root(), self.root(), &mut found);
        found.sort();
        found
    }
}

fn leaf(kind: JsonType, count: u64) -> Node {
    let mut stats = Stats {
        seen: count,
        present: count,
        ..Stats::default()
    };
    match kind {
        JsonType::String => stats.types.string = count,
        _ => stats.types.integer = count,
    }
    Node {
        types: [kind].into_iter().collect(),
        stats,
        ..Node::default()
    }
}

/// A shape whose properties are added in `order`.
fn shape(order: &[&str]) -> Shape {
    let mut properties = BTreeMap::new();
    for name in order {
        let kind = if *name == "amount" {
            JsonType::Integer
        } else {
            JsonType::String
        };
        properties.insert((*name).to_owned(), leaf(kind, 20));
    }
    Shape {
        vendor: vendor("mollie"),
        endpoint: endpoint("GET /payments/{id}"),
        status_class: StatusClass::Success,
        media_types: BTreeMap::from([("application/json".to_owned(), 20)]),
        rate_limit_headers: BTreeSet::new(),
        schema: Node {
            types: [JsonType::Object].into_iter().collect(),
            required: order.iter().map(|name| (*name).to_owned()).collect(),
            properties,
            stats: Stats {
                seen: 20,
                present: 20,
                ..Stats::default()
            },
            ..Node::default()
        },
    }
}

fn exchange(body: &str, latency_ms: Option<u32>) -> Exchange {
    Exchange {
        request: Asked {
            method: "GET".to_owned(),
            url: "https://api.mollie.com/v2/payments/tr_1".to_owned(),
            headers: vec![("Authorization".to_owned(), format!("Bearer {SECRET}"))],
            body: Body::new(""),
        },
        answer: Ok(Answered {
            status: 200,
            headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
            body: Body::new(body),
        }),
        latency_ms,
    }
}

fn cassette(body: &str, recorded_at: &str, latency_ms: Option<u32>) -> Cassette {
    Cassette {
        recorded_at: Some(at(recorded_at)),
        exchanges: vec![exchange(body, latency_ms)],
    }
}

fn scrub() -> Scrub {
    Scrub::default().knowing([Secret::new(SECRET)])
}

fn sunset(date: &str) -> Finding {
    Finding::open(
        vendor("mollie"),
        Severity::Breaking,
        Cause::Signal(Signal::Sunset {
            endpoint: endpoint("GET /payments"),
            date: at(date),
            link: None,
            exchange: None,
        }),
        BTreeSet::new(),
    )
}

fn status_page() -> SignalSource {
    SignalSource::Status {
        url: "https://status.mollie.com".to_owned(),
    }
}

/// Writes one of every file the store holds.
fn write_everything(fixture: &Fixture) {
    let store = &fixture.store;
    store
        .write_shape(&shape(&["status", "amount", "id"]))
        .unwrap();
    let run = store.start(run_id("20261205T050000Z"));
    let recorded = cassette("{\"id\": \"tr_1\"}", "2026-12-05T05:00:01Z", Some(120));
    store
        .write_cassette(
            &run,
            &vendor("mollie"),
            Scrubbed::gate(&scrub(), &recorded).unwrap(),
        )
        .unwrap();
    store
        .write_spec(
            &vendor("mollie"),
            &SpecVersion::new("2026-12-05").unwrap(),
            &json!({"openapi": "3.1.0", "paths": {"/payments": {}}, "info": {"version": "2.0", "title": "Mollie"}}),
        )
        .unwrap();
    let mut cursors = Cursors::default();
    cursors
        .set(status_page(), &json!({"seen": ["p31zjtct2jer"]}))
        .unwrap();
    store.write_cursors(&vendor("mollie"), &cursors).unwrap();
    let mut templates = Templates::default();
    templates.insert(
        vendor("mollie"),
        PathTemplate::new("/payments/{id}").unwrap(),
    );
    store.write_templates(&templates).unwrap();
    let mut findings = Findings::default();
    findings.record(sunset("2027-01-01T00:00:00Z")).unwrap();
    store.write_findings(&findings).unwrap();
    store.finish(run).unwrap();
}

// Layout.

#[test]
fn every_file_is_where_spec_3_8_puts_it_and_nothing_else_is_left() {
    let fixture = fixture();
    write_everything(&fixture);
    assert_eq!(
        fixture.files(),
        [
            "cassettes/mollie/2026-12/20261205T050000Z.json",
            "findings.json",
            "runs/20261205T050000Z.json",
            "shapes/mollie/GET +payments+{id}/2xx.json",
            "signals/mollie/cursors.json",
            "specs/mollie/2026-12-05.json",
            "templates.toml",
        ],
        "no temp file is left behind"
    );
}

#[test]
fn a_store_that_does_not_exist_reads_as_empty() {
    let fixture = fixture();
    let mollie = vendor("mollie");
    let store = &fixture.store;
    assert!(store.findings().unwrap().is_empty());
    assert!(store.cursors(&mollie).unwrap().is_empty());
    assert!(store.templates().unwrap().is_empty());
    assert_eq!(store.shapes(&mollie).unwrap(), Vec::new());
    assert_eq!(store.cassettes(&mollie).unwrap(), Vec::new());
    assert_eq!(store.spec_versions(&mollie).unwrap(), Vec::new());
    assert_eq!(store.run(&run_id("x")).unwrap(), None);
    assert_eq!(store.rotate().unwrap(), Vec::new());
    assert!(!fixture.root().exists(), "reading makes nothing");
}

// Rule 3: the same value is the same bytes.

#[test]
fn writing_everything_again_gives_byte_identical_files() {
    let one = fixture();
    let two = fixture();
    write_everything(&one);
    write_everything(&two);
    write_everything(&two);
    let files = one.files();
    assert_eq!(files, two.files());
    for file in &files {
        assert_eq!(one.bytes(file), two.bytes(file), "{file}");
    }
}

#[test]
fn every_file_reads_back_and_writes_again_as_the_same_bytes() {
    let fixture = fixture();
    write_everything(&fixture);
    let before: Vec<Option<String>> = fixture.files().iter().map(|f| fixture.bytes(f)).collect();
    let store = &fixture.store;
    let mollie = vendor("mollie");
    for shape in store.shapes(&mollie).unwrap() {
        store.write_shape(&shape).unwrap();
    }
    let version = SpecVersion::new("2026-12-05").unwrap();
    let document = store.spec(&mollie, &version).unwrap().unwrap();
    store.write_spec(&mollie, &version, &document).unwrap();
    store
        .write_cursors(&mollie, &store.cursors(&mollie).unwrap())
        .unwrap();
    store.write_templates(&store.templates().unwrap()).unwrap();
    store.write_findings(&store.findings().unwrap()).unwrap();
    let after: Vec<Option<String>> = fixture.files().iter().map(|f| fixture.bytes(f)).collect();
    assert_eq!(before, after);
}

#[test]
fn a_shape_is_the_same_bytes_whatever_order_it_was_learned_in() {
    let one = fixture();
    let two = fixture();
    one.store
        .write_shape(&shape(&["status", "amount", "id"]))
        .unwrap();
    two.store
        .write_shape(&shape(&["id", "status", "amount"]))
        .unwrap();
    let file = "shapes/mollie/GET +payments+{id}/2xx.json";
    assert_eq!(one.bytes(file), two.bytes(file));
}

#[test]
fn a_json_file_has_sorted_keys_two_space_indents_and_one_final_newline() {
    let fixture = fixture();
    fixture
        .store
        .write_spec(
            &vendor("mollie"),
            &SpecVersion::new("v2").unwrap(),
            &json!({"paths": {}, "info": {"version": "2", "title": "M"}, "openapi": "3.1.0"}),
        )
        .unwrap();
    assert_eq!(
        fixture.bytes("specs/mollie/v2.json").unwrap(),
        "{\n  \"info\": {\n    \"title\": \"M\",\n    \"version\": \"2\"\n  },\n  \"openapi\": \"3.1.0\",\n  \"paths\": {}\n}\n"
    );
    let shape = fixture.store.write_shape(&shape(&["status"])).unwrap();
    let text = fixture.bytes(&shape.to_string()).unwrap();
    let keys: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("  \"") && !line.starts_with("   "))
        .filter_map(|line| line.trim().split('"').nth(1))
        .collect();
    assert_eq!(
        keys,
        [
            "endpoint",
            "media_types",
            "schema",
            "status_class",
            "vendor"
        ],
        "the struct declares vendor first; the file sorts it"
    );
    assert!(text.ends_with("}\n") && !text.ends_with("\n\n"));
}

#[test]
fn a_recording_made_again_that_differs_only_in_its_timing_leaves_the_file_as_it_was() {
    let fixture = fixture();
    let run = fixture.store.start(run_id("r1"));
    let mollie = vendor("mollie");
    let first = cassette("{\"id\": \"tr_1\"}", "2026-12-05T05:00:01Z", Some(120));
    let path = fixture
        .store
        .write_cassette(&run, &mollie, Scrubbed::gate(&scrub(), &first).unwrap())
        .unwrap();
    let written = fixture.bytes(&path.to_string()).unwrap();
    let again = cassette("{\"id\": \"tr_1\"}", "2026-12-05T06:30:00Z", Some(95));
    fixture
        .store
        .write_cassette(&run, &mollie, Scrubbed::gate(&scrub(), &again).unwrap())
        .unwrap();
    assert_eq!(fixture.bytes(&path.to_string()).unwrap(), written);
    let changed = cassette("{\"id\": \"tr_2\"}", "2026-12-05T06:30:00Z", Some(95));
    fixture
        .store
        .write_cassette(&run, &mollie, Scrubbed::gate(&scrub(), &changed).unwrap())
        .unwrap();
    let rewritten = fixture.bytes(&path.to_string()).unwrap();
    assert!(rewritten.contains("tr_2") && rewritten.contains("06:30:00Z"));
}

// Rule 1: nothing reaches disk unscrubbed.

#[test]
fn a_cassette_with_a_secret_the_scrub_cannot_remove_is_refused_by_the_gate() {
    // The secret, written as XML writes `/` and so hidden from redaction;
    // the leak gate reads it.
    let known = "hunt/er2-kepler-fake";
    let leaky = cassette(
        "note: hunt&#47;er2-kepler-fake",
        "2026-12-05T05:00:01Z",
        None,
    );
    let gate = Scrub::default().knowing([Secret::new(known)]);
    let refused = Scrubbed::gate(&gate, &leaky).unwrap_err();
    assert!(matches!(refused, Refused::Leak(_)), "{refused}");
    assert!(
        !refused.to_string().contains("hunt"),
        "the refusal names no secret"
    );
    // There is no other way to a `Scrubbed`, so nothing reaches the store.
    let fixture = fixture();
    assert_eq!(fixture.files(), Vec::<String>::new());
}

#[test]
fn a_cassette_that_passes_the_gate_is_written_without_its_secrets() {
    let fixture = fixture();
    let run = fixture.store.start(run_id("r1"));
    let body = format!("{{\"echo\": \"{SECRET}\", \"password\": \"hunter2\"}}");
    let recorded = cassette(&body, "2026-12-05T05:00:01Z", None);
    let path = fixture
        .store
        .write_cassette(
            &run,
            &vendor("mollie"),
            Scrubbed::gate(&scrub(), &recorded).unwrap(),
        )
        .unwrap();
    let written = fixture.bytes(&path.to_string()).unwrap();
    assert!(!written.contains(SECRET), "{written}");
    assert!(!written.contains("hunter2"), "{written}");
    assert!(written.contains("[REDACTED]"));
}

#[test]
fn a_file_that_would_hold_a_known_secret_is_refused_whole() {
    let fixture = fixture();
    let store = &fixture.store;
    let mollie = vendor("mollie");
    let version = SpecVersion::new("v1").unwrap();
    store
        .write_spec(&mollie, &version, &json!({"openapi": "3.1.0"}))
        .unwrap();
    let before = fixture.bytes("specs/mollie/v1.json");

    let leaky = json!({"servers": [{"url": format!("https://api.mollie.com?key={SECRET}")}]});
    let refused = store.write_spec(&mollie, &version, &leaky).unwrap_err();
    assert!(matches!(refused, StoreError::Leak { .. }), "{refused}");
    assert!(
        refused
            .to_string()
            .starts_with("specs/mollie/v1.json was not written")
    );
    assert!(!refused.to_string().contains(SECRET));
    assert_eq!(
        fixture.bytes("specs/mollie/v1.json"),
        before,
        "the old file stays"
    );

    let mut cursors = Cursors::default();
    cursors
        .set(status_page(), &json!({"etag": SECRET}))
        .unwrap();
    let refused = store.write_cursors(&mollie, &cursors).unwrap_err();
    assert!(matches!(refused, StoreError::Leak { .. }));

    let mut findings = Findings::default();
    let changelog = Finding::open(
        mollie.clone(),
        Severity::Risky,
        Cause::Signal(Signal::Changelog {
            url: "https://docs.mollie.com/changelog".to_owned(),
            entry: "e1".to_owned(),
            title: format!("rotated key {SECRET}"),
            link: None,
            mentions: BTreeSet::new(),
        }),
        BTreeSet::new(),
    );
    findings.record(changelog).unwrap();
    assert!(matches!(
        store.write_findings(&findings),
        Err(StoreError::Leak { .. })
    ));

    let mut templates = Templates::default();
    let path = PathTemplate::new(format!("/keys/{SECRET}")).unwrap();
    templates.insert(mollie.clone(), path);
    assert!(matches!(
        store.write_templates(&templates),
        Err(StoreError::Leak { .. })
    ));

    let mut leaky_shape = shape(&["id"]);
    leaky_shape.media_types.insert(SECRET.to_owned(), 1);
    assert!(matches!(
        store.write_shape(&leaky_shape),
        Err(StoreError::Leak { .. })
    ));

    assert_eq!(
        fixture.files(),
        ["specs/mollie/v1.json"],
        "nothing else was written"
    );
}

#[test]
fn a_secret_escaped_in_json_is_still_found() {
    let directory = tempfile::tempdir().unwrap();
    let quoted = "kepler\"fake\\secret";
    let store = Store::open(directory.path(), FakeClock::default())
        .unwrap()
        .knowing([Secret::new(quoted)])
        .unwrap();
    let version = SpecVersion::new("v1").unwrap();
    let refused = store.write_spec(&vendor("x"), &version, &json!({"note": quoted}));
    assert!(matches!(refused, Err(StoreError::Leak { .. })));
}

#[test]
fn a_run_record_is_stamped_by_the_clock_and_its_errors_are_scrubbed() {
    let fixture = fixture();
    let mut run = fixture.store.start(run_id("20261205T050000Z"));
    assert_eq!(run.started, at("2026-12-05T05:00:00Z"));
    fixture.clock.set(at("2026-12-05T05:03:20Z"));
    run.errors.push(RunError {
        vendor: Some(vendor("mollie")),
        message: format!("GET https://api.mollie.com/v2/payments?api_key={SECRET} timed out"),
    });
    run.errors.push(RunError {
        vendor: None,
        message: "password: hunter2 was refused".to_owned(),
    });
    let written = fixture.store.finish(run).unwrap();
    assert_eq!(written.finished, at("2026-12-05T05:03:20Z"));
    let read: Run = fixture.store.run(&written.id).unwrap().unwrap();
    assert_eq!(read, written);
    let text = fixture.bytes("runs/20261205T050000Z.json").unwrap();
    assert!(
        !text.contains(SECRET) && !text.contains("hunter2"),
        "{text}"
    );
    assert_eq!(
        read.errors[0].message,
        "GET https://api.mollie.com/v2/payments?api_key=[REDACTED] timed out"
    );
}

/// `Scrubbed` is made by the gate and in no other way; its documentation
/// holds the example that does not compile.
#[test]
fn a_scrubbed_cassette_is_made_by_the_gate_only() {
    let made = Scrubbed::gate(&Scrub::default(), &Cassette::default()).unwrap();
    assert_eq!(made.cassette(), &Cassette::default());
}

// Findings.

#[test]
fn an_open_finding_is_not_reported_again_in_a_later_run() {
    let fixture = fixture();
    let store = &fixture.store;
    let finding = sunset("2027-01-01T00:00:00Z");

    let mut first = store.findings().unwrap();
    assert_eq!(first.record(finding.clone()), Ok(Recorded::New));
    store.write_findings(&first).unwrap();

    let mut second = store.findings().unwrap();
    assert_eq!(second.record(finding.clone()), Ok(Recorded::AlreadyOpen));
    assert_eq!(
        second.close(&finding.id, CloseReason::Accepted),
        Closing::Closed
    );
    store.write_findings(&second).unwrap();

    let third = store.findings().unwrap();
    assert_eq!(
        third.get(&finding.id).unwrap().state,
        FindingState::Closed(CloseReason::Accepted),
        "the reason is kept"
    );
    assert_eq!(third.open().count(), 0);
    let text = fixture.bytes("findings.json").unwrap();
    assert!(
        text.starts_with(&format!("{{\n  \"{}\": {{", finding.id)),
        "{text}"
    );
    assert!(text.contains("\"closed\": \"accepted\""), "{text}");
}

#[test]
fn a_finding_filed_under_another_id_is_refused_when_read() {
    let fixture = fixture();
    let finding = sunset("2027-01-01T00:00:00Z");
    let mut findings = Findings::default();
    findings.record(finding.clone()).unwrap();
    fixture.store.write_findings(&findings).unwrap();
    let text = fixture.bytes("findings.json").unwrap();
    fixture.edit(
        "findings.json",
        &text.replacen(finding.id.as_str(), "0123456789abcdef", 1),
    );
    let refused = fixture.store.findings().unwrap_err();
    assert!(matches!(refused, StoreError::Invalid { .. }), "{refused}");
    assert!(
        refused.to_string().contains("0123456789abcdef"),
        "{refused}"
    );
}

// Shapes.

#[test]
fn a_shape_is_read_back_from_its_place() {
    let fixture = fixture();
    let written = shape(&["id", "amount"]);
    fixture.store.write_shape(&written).unwrap();
    let mut other = shape(&["id"]);
    other.endpoint = endpoint("GET /payments");
    other.status_class = StatusClass::ClientError;
    fixture.store.write_shape(&other).unwrap();
    let mollie = vendor("mollie");
    assert_eq!(
        fixture
            .store
            .shape(&mollie, &written.endpoint, StatusClass::Success)
            .unwrap(),
        Some(written.clone())
    );
    assert_eq!(
        fixture
            .store
            .shape(&mollie, &written.endpoint, StatusClass::ClientError)
            .unwrap(),
        None
    );
    assert_eq!(fixture.store.shapes(&mollie).unwrap(), [other, written]);
}

#[test]
fn a_shape_is_not_written_over_one_whose_endpoint_differs_only_in_case() {
    // On a file system that ignores case, `GET /Payments/{id}` has the
    // directory of `GET /payments/{id}`; this places it there by hand, as
    // such a file system would.
    let fixture = fixture();
    let mut upper = shape(&["id"]);
    upper.endpoint = endpoint("GET /Payments/{id}");
    let text = kepler_store::to_json(&upper).unwrap();
    fixture.edit("shapes/mollie/GET +payments+{id}/2xx.json", &text);
    let refused = fixture.store.write_shape(&shape(&["id"])).unwrap_err();
    let StoreError::Collision { held, wanted, .. } = &refused else {
        panic!("{refused}");
    };
    assert_eq!(held, &endpoint("GET /Payments/{id}"));
    assert_eq!(wanted, &endpoint("GET /payments/{id}"));
    assert!(refused.to_string().contains("ignores case"), "{refused}");
}

#[test]
fn a_stray_directory_among_the_shapes_is_named() {
    let fixture = fixture();
    fixture.store.write_shape(&shape(&["id"])).unwrap();
    fixture.edit("shapes/mollie/payments/2xx.json", "{}");
    let refused = fixture.store.shapes(&vendor("mollie")).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "shapes/mollie/payments: is not the directory of an endpoint; correct the file, or remove it and let the next run write it again"
    );
}

// Cursors, specs and templates.

#[test]
fn cursors_are_kept_per_vendor() {
    let fixture = fixture();
    let store = &fixture.store;
    let mut mollie = Cursors::default();
    mollie.set(status_page(), &json!({"seen": ["a"]})).unwrap();
    store.write_cursors(&vendor("mollie"), &mollie).unwrap();
    let mut discord = Cursors::default();
    let sdk = SignalSource::Sdk {
        registry: Registry::CratesIo,
        package: "twilight-http".to_owned(),
    };
    discord.set(sdk.clone(), &"0.16.0").unwrap();
    store.write_cursors(&vendor("discord"), &discord).unwrap();
    assert_eq!(store.cursors(&vendor("mollie")).unwrap(), mollie);
    let read = store.cursors(&vendor("discord")).unwrap();
    assert_eq!(read.get::<String>(&sdk).unwrap().as_deref(), Some("0.16.0"));
    assert_eq!(read.get::<String>(&status_page()).unwrap(), None);
}

#[test]
fn spec_versions_are_listed_in_order() {
    let fixture = fixture();
    for version in ["2026-12-05", "2026-11-01"] {
        fixture
            .store
            .write_spec(
                &vendor("mollie"),
                &SpecVersion::new(version).unwrap(),
                &json!({}),
            )
            .unwrap();
    }
    let versions: Vec<String> = fixture
        .store
        .spec_versions(&vendor("mollie"))
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(versions, ["2026-11-01", "2026-12-05"]);
}

#[test]
fn templates_toml_is_written_for_review_and_read_back() {
    let fixture = fixture();
    let mut templates = Templates::default();
    templates.insert(
        vendor("mollie"),
        PathTemplate::new("/payments/{id}").unwrap(),
    );
    fixture.store.write_templates(&templates).unwrap();
    let text = fixture.bytes("templates.toml").unwrap();
    assert!(
        text.starts_with("# Path templates Kepler inferred"),
        "{text}"
    );
    assert!(
        text.ends_with("[mollie]\npaths = [\"/payments/{id}\"]\n"),
        "{text}"
    );
    assert_eq!(fixture.store.templates().unwrap(), templates);
}

// Rotation.

fn record_in(fixture: &Fixture, started: &str, id: &str) {
    let mut run = fixture.store.start(run_id(id));
    run.started = at(started);
    let recorded = cassette("{}", started, None);
    fixture
        .store
        .write_cassette(
            &run,
            &vendor("mollie"),
            Scrubbed::gate(&scrub(), &recorded).unwrap(),
        )
        .unwrap();
}

#[test]
fn rotation_keeps_three_months_by_the_clock() {
    let fixture = fixture();
    record_in(&fixture, "2026-07-31T23:00:00Z", "july");
    record_in(&fixture, "2026-08-15T05:00:00Z", "august");
    record_in(&fixture, "2026-09-01T00:00:00Z", "september");
    record_in(&fixture, "2026-12-05T05:00:00Z", "december");
    // A temp file left by a crash does not keep its month.
    fixture.edit("cassettes/mollie/2026-08/.august.json.1.0.tmp", "half");

    let removed: Vec<String> = fixture
        .store
        .rotate()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        removed,
        ["cassettes/mollie/2026-07", "cassettes/mollie/2026-08"]
    );
    let kept: Vec<String> = fixture
        .store
        .cassettes(&vendor("mollie"))
        .unwrap()
        .iter()
        .map(|(month, run)| format!("{month}/{run}"))
        .collect();
    assert_eq!(kept, ["2026-09/september", "2026-12/december"]);
    assert_eq!(
        fixture.store.rotate().unwrap(),
        Vec::new(),
        "nothing more to remove"
    );

    fixture.clock.set(at("2027-01-01T00:00:00Z"));
    let removed = fixture.store.rotate().unwrap();
    assert_eq!(removed.len(), 1);
    assert_eq!(removed[0].to_string(), "cassettes/mollie/2026-09");
    assert_eq!(fixture.files(), ["cassettes/mollie/2026-12/december.json"]);
    let read = fixture
        .store
        .cassette(
            &vendor("mollie"),
            Month::new(2026, 12).unwrap(),
            &run_id("december"),
        )
        .unwrap();
    assert!(read.is_some());
}

#[test]
fn rotation_names_what_it_does_not_recognise_and_removes_nothing_of_it() {
    let fixture = fixture();
    record_in(&fixture, "2026-01-01T00:00:00Z", "old");
    fixture.edit("cassettes/mollie/notes/readme.md", "mine");
    let refused = fixture.store.rotate().unwrap_err();
    assert!(
        refused
            .to_string()
            .starts_with("cassettes/mollie/notes: is not the directory of a month"),
        "{refused}"
    );
}

// Secrets an escape hides from a file's text.

#[test]
fn a_cassette_whose_text_escapes_a_known_secret_is_refused() {
    // JSON writes `"` and `\` escaped, so the text never shows the secret
    // as it is. The gate did not know it; the store does.
    let quoted = "kepler\"fake\\secret-2c7d";
    let directory = tempfile::tempdir().unwrap();
    let store = Store::open(directory.path().join(".kepler"), FakeClock::default())
        .unwrap()
        .knowing([Secret::new(quoted)])
        .unwrap();
    let recorded = cassette(&format!("note: {quoted}"), "2026-12-05T05:00:01Z", None);
    let scrubbed = Scrubbed::gate(&Scrub::default(), &recorded).unwrap();
    let text = scrubbed.cassette().to_json().unwrap();
    assert!(!text.contains(quoted), "the text escapes it");
    let run = store.start(run_id("r1"));
    let refused = store.write_cassette(&run, &vendor("mollie"), scrubbed);
    assert!(
        matches!(refused, Err(StoreError::Leak { .. })),
        "{refused:?}"
    );
    assert!(
        !directory.path().join(".kepler").exists(),
        "nothing was written"
    );
}

#[test]
fn templates_whose_toml_escapes_a_known_secret_are_refused() {
    // With both `"""` and `'''` in it, TOML has no quoting that writes the
    // text as it is, so it escapes a `"` (a template holds no control
    // character or backslash to hide behind).
    let hidden = "kepler\"\"\"fake'''secret-9b4e";
    let directory = tempfile::tempdir().unwrap();
    let store = Store::open(directory.path().join(".kepler"), FakeClock::default())
        .unwrap()
        .knowing([Secret::new(hidden)])
        .unwrap();
    let mut templates = Templates::default();
    templates.insert(
        vendor("mollie"),
        PathTemplate::new(format!("/keys/{hidden}")).unwrap(),
    );
    let text = toml::to_string_pretty(&templates).unwrap();
    assert!(!text.contains(hidden), "the text escapes it: {text}");
    let refused = store.write_templates(&templates);
    assert!(
        matches!(refused, Err(StoreError::Leak { .. })),
        "{refused:?}"
    );
    assert!(
        !directory.path().join(".kepler").exists(),
        "nothing was written"
    );
}

// Symbolic links: nothing is written or removed through one.

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    /// Every file under `directory`, as paths from it, sorted.
    fn files_in(directory: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut pending = vec![directory.to_path_buf()];
        while let Some(next) = pending.pop() {
            for entry in std::fs::read_dir(&next).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else {
                    let relative = path.strip_prefix(directory).unwrap();
                    found.push(relative.to_string_lossy().into_owned());
                }
            }
        }
        found.sort();
        found
    }

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        File::create(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    #[test]
    fn a_write_through_a_linked_directory_is_refused() {
        let fixture = fixture();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(fixture.root()).unwrap();
        symlink(outside.path(), fixture.root().join("specs")).unwrap();
        let version = SpecVersion::new("v1").unwrap();
        let refused = fixture
            .store
            .write_spec(&vendor("mollie"), &version, &json!({}))
            .unwrap_err();
        let StoreError::Link { path } = &refused else {
            panic!("{refused}");
        };
        assert_eq!(path.to_string(), "specs");
        assert_eq!(
            refused.to_string(),
            "specs is a symbolic link, and the store writes and removes nothing through one; replace it with the directory or file itself"
        );
        assert_eq!(files_in(outside.path()), Vec::<String>::new());
    }

    #[test]
    fn a_write_over_a_linked_file_is_refused() {
        let fixture = fixture();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("mine.json");
        put(&target, "mine\n");
        std::fs::create_dir_all(fixture.root()).unwrap();
        symlink(&target, fixture.root().join("findings.json")).unwrap();
        let refused = fixture.store.write_findings(&Findings::default());
        assert!(
            matches!(refused, Err(StoreError::Link { .. })),
            "{refused:?}"
        );
        assert_eq!(fixture.bytes("findings.json").as_deref(), Some("mine\n"));
    }

    #[test]
    fn a_store_whose_root_is_a_link_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let real = directory.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        let root = directory.path().join(".kepler");
        symlink(&real, &root).unwrap();
        let store = Store::open(&root, FakeClock::default()).unwrap();
        let refused = store.write_findings(&Findings::default()).unwrap_err();
        assert!(
            refused
                .to_string()
                .starts_with("the store's root is a symbolic link"),
            "{refused}"
        );
        assert_eq!(files_in(&real), Vec::<String>::new());
        assert!(matches!(store.rotate(), Err(StoreError::Link { .. })));
    }

    #[test]
    fn rotation_removes_nothing_through_a_linked_month() {
        let fixture = fixture();
        let outside = tempfile::tempdir().unwrap();
        put(&outside.path().join("keep.json"), "{}");
        std::fs::create_dir_all(fixture.root().join("cassettes/mollie")).unwrap();
        symlink(
            outside.path(),
            fixture.root().join("cassettes/mollie/2026-01"),
        )
        .unwrap();
        let refused = fixture.store.rotate().unwrap_err();
        let StoreError::Link { path } = &refused else {
            panic!("{refused}");
        };
        assert_eq!(path.to_string(), "cassettes/mollie/2026-01");
        assert_eq!(files_in(outside.path()), ["keep.json"]);
    }

    #[test]
    fn rotation_removes_nothing_through_a_linked_cassettes_directory() {
        let fixture = fixture();
        let outside = tempfile::tempdir().unwrap();
        put(&outside.path().join("mollie/2026-01/old.json"), "{}");
        std::fs::create_dir_all(fixture.root()).unwrap();
        symlink(outside.path(), fixture.root().join("cassettes")).unwrap();
        let refused = fixture.store.rotate().unwrap_err();
        assert!(
            matches!(&refused, StoreError::Link { path } if path.to_string() == "cassettes"),
            "{refused}"
        );
        assert_eq!(files_in(outside.path()), ["mollie/2026-01/old.json"]);
    }

    #[test]
    fn rotation_does_not_remove_a_linked_file_or_what_it_points_to() {
        let fixture = fixture();
        let outside = tempfile::tempdir().unwrap();
        let target = outside.path().join("keep.json");
        put(&target, "{}");
        record_in(&fixture, "2026-01-15T00:00:00Z", "old");
        symlink(
            &target,
            fixture.root().join("cassettes/mollie/2026-01/linked.json"),
        )
        .unwrap();
        let refused = fixture.store.rotate().unwrap_err();
        assert!(
            matches!(&refused, StoreError::Link { path } if path.to_string() == "cassettes/mollie/2026-01/linked.json"),
            "{refused}"
        );
        assert_eq!(files_in(outside.path()), ["keep.json"]);
    }
}
