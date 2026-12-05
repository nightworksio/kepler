//! Round trips, determinism and the finding-id vector, over specimens that
//! use every type.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::*;

fn vendor_id(text: &str) -> VendorId {
    VendorId::new(text).unwrap()
}

fn endpoint(text: &str) -> Endpoint {
    text.parse().unwrap()
}

fn pointer(text: &str) -> JsonPointer {
    JsonPointer::new(text).unwrap()
}

fn instant(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn leaf(seen: u64, present: u64, null: u64, kind: JsonType) -> Node {
    let mut types: TypeSet = [kind].into_iter().collect();
    if null > 0 {
        types.insert(JsonType::Null);
    }
    let mut stats = Stats {
        seen,
        present,
        null,
        ..Stats::default()
    };
    match kind {
        JsonType::String => stats.types.string = present - null,
        JsonType::Integer => stats.types.integer = present - null,
        JsonType::Boolean => stats.types.boolean = present - null,
        _ => {}
    }
    Node {
        types,
        stats,
        ..Node::default()
    }
}

/// An array of objects, merged into one items node.
fn lines() -> Node {
    let line = Node {
        types: [JsonType::Object].into_iter().collect(),
        properties: BTreeMap::from([("sku".to_owned(), leaf(44, 44, 0, JsonType::String))]),
        required: BTreeSet::from(["sku".to_owned()]),
        stats: Stats {
            seen: 44,
            present: 44,
            types: TypeCounts {
                object: 44,
                ..TypeCounts::default()
            },
            ..Stats::default()
        },
        ..Node::default()
    };
    Node {
        types: [JsonType::Array].into_iter().collect(),
        items: Some(Box::new(line)),
        stats: Stats {
            seen: 20,
            present: 20,
            types: TypeCounts {
                array: 20,
                ..TypeCounts::default()
            },
            ..Stats::default()
        },
        ..Node::default()
    }
}

pub(crate) fn shape() -> Shape {
    let id = Node {
        format: Some(Format::Uuid),
        stats: Stats {
            cardinality: CARDINALITY_CAP,
            ..leaf(20, 20, 0, JsonType::String).stats
        },
        ..leaf(20, 20, 0, JsonType::String)
    };
    let status = Node {
        values: ["open", "paid", "expired"]
            .into_iter()
            .map(|value| Literal::String(value.to_owned()))
            .collect(),
        stats: Stats {
            cardinality: 3,
            enum_candidate: true,
            ..leaf(20, 20, 0, JsonType::String).stats
        },
        ..leaf(20, 20, 0, JsonType::String)
    };
    let channel_type = Node {
        values: [Literal::Integer(0), Literal::Integer(2)].into(),
        ..leaf(20, 20, 0, JsonType::Integer)
    };
    let paid_at = Node {
        format: Some(Format::DateTime),
        ..leaf(20, 18, 6, JsonType::String)
    };
    let metadata = Node {
        types: [JsonType::Object, JsonType::Null].into_iter().collect(),
        additional_properties: Some(Box::new(leaf(31, 31, 0, JsonType::String))),
        stats: Stats {
            seen: 20,
            present: 20,
            null: 4,
            types: TypeCounts {
                object: 16,
                ..TypeCounts::default()
            },
            ..Stats::default()
        },
        ..Node::default()
    };
    let root = Node {
        types: [JsonType::Object].into_iter().collect(),
        properties: BTreeMap::from([
            ("id".to_owned(), id),
            ("status".to_owned(), status),
            ("type".to_owned(), channel_type),
            ("paidAt".to_owned(), paid_at),
            ("metadata".to_owned(), metadata),
            ("lines".to_owned(), lines()),
        ]),
        required: ["id", "status", "type", "metadata", "lines"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        stats: Stats {
            seen: 20,
            present: 20,
            types: TypeCounts {
                object: 20,
                ..TypeCounts::default()
            },
            ..Stats::default()
        },
        ..Node::default()
    };
    Shape {
        vendor: vendor_id("mollie"),
        endpoint: endpoint("GET /payments/{id}"),
        status_class: StatusClass::Success,
        media_types: BTreeMap::from([("application/hal+json".to_owned(), 20)]),
        rate_limit_headers: BTreeSet::from(["x-ratelimit-remaining".to_owned()]),
        schema: root,
    }
}

fn consumer() -> Consumer {
    Consumer {
        repo: "conversiemeester/euclid".to_owned(),
        path: "packages/integrations/checkout-*/src".to_owned(),
        symbol: None,
        origin: Origin::Declared,
    }
}

fn drift() -> Drift {
    Drift {
        endpoint: endpoint("GET /payments/{id}"),
        status_class: StatusClass::Success,
        kind: DriftKind::TypeChanged,
        pointer: pointer("/amount/value"),
        before: "string".to_owned(),
        after: "number".to_owned(),
        exchange: Some(ExchangeRef {
            cassette: "cassettes/mollie/2026-12/20261205T050000Z.json".to_owned(),
            index: 3,
        }),
    }
}

fn causes() -> Vec<Cause> {
    vec![
        Cause::Drift(drift()),
        Cause::Signal(Signal::Deprecation {
            endpoint: endpoint("GET /payments"),
            date: Some(instant("2026-11-01T00:00:00Z")),
            link: Some("https://docs.mollie.com/changelog".to_owned()),
            exchange: None,
        }),
        Cause::Signal(Signal::Deprecation {
            endpoint: endpoint("GET /payments"),
            date: None,
            link: None,
            exchange: None,
        }),
        Cause::Signal(Signal::Sunset {
            endpoint: endpoint("GET /payments"),
            date: instant("2027-03-01T00:00:00Z"),
            link: None,
            exchange: None,
        }),
        Cause::Signal(Signal::Spec {
            document: "https://api.example.com/openapi.json".to_owned(),
            pointer: pointer("/paths/~1payments/get"),
            change: SpecChange::RemovedOperation,
            before: "GET /payments".to_owned(),
            after: "absent".to_owned(),
        }),
        Cause::Signal(Signal::Changelog {
            url: "https://docs.mollie.com/changelog".to_owned(),
            entry: "sha256:5d41402abc4b2a76".to_owned(),
            title: "Payments API v1 retired".to_owned(),
            link: None,
            mentions: BTreeSet::from(["GET /payments".to_owned(), "status".to_owned()]),
        }),
        Cause::Signal(Signal::Sdk {
            registry: Registry::Packagist,
            package: "mollie/mollie-api-php".to_owned(),
            version: "3.0.0".to_owned(),
            previous: Some("2.79.1".to_owned()),
        }),
        Cause::Signal(Signal::Status {
            page: "https://status.mollie.com".to_owned(),
            item: StatusItem::Incident,
            id: "p31zjtct2jer".to_owned(),
            title: "Elevated error rates".to_owned(),
        }),
        Cause::ProbeAuth(ProbeAuth {
            surface: SurfaceId::new("sandbox").unwrap(),
            endpoint: endpoint("GET /payments"),
            status: 401,
        }),
    ]
}

pub(crate) fn findings() -> Vec<Finding> {
    causes()
        .into_iter()
        .enumerate()
        .map(|(index, cause)| {
            let mut finding = Finding::open(
                vendor_id("mollie"),
                Severity::ALL[index % Severity::ALL.len()],
                cause,
                BTreeSet::from([consumer()]),
            );
            if index % 3 == 1 {
                finding.state = FindingState::Closed(CloseReason::Accepted);
            }
            finding
        })
        .collect()
}

fn vendor() -> Vendor {
    Vendor {
        id: vendor_id("mollie"),
        docs: Some("https://docs.mollie.com".to_owned()),
        surfaces: vec![Surface {
            id: SurfaceId::new("sandbox").unwrap(),
            base: "https://api.mollie.com/v2".to_owned(),
            environment: Environment::Sandbox,
            auth: Some(Auth::Bearer {
                secret: SecretName::new("MOLLIE_TEST_KEY").unwrap(),
            }),
        }],
        endpoints: vec![WatchedEndpoint {
            method: Method::Get,
            path: PathTemplate::new("/payments/{id}").unwrap(),
            enum_like: BTreeSet::from(["method".to_owned(), "status".to_owned()]),
        }],
        signals: vec![
            SignalSource::Changelog {
                url: "https://docs.mollie.com/changelog".to_owned(),
                select: Some("main article".to_owned()),
            },
            SignalSource::Sdk {
                registry: Registry::Packagist,
                package: "mollie/mollie-api-php".to_owned(),
            },
            SignalSource::Status {
                url: "https://status.mollie.com".to_owned(),
            },
        ],
    }
}

pub(crate) fn run() -> Run {
    Run {
        id: RunId::new("20261205T050000Z").unwrap(),
        started: instant("2026-12-05T05:00:00Z"),
        finished: instant("2026-12-05T05:01:30.25Z"),
        probes: vec![
            ProbeOutcome {
                vendor: vendor_id("mollie"),
                surface: SurfaceId::new("sandbox").unwrap(),
                endpoint: endpoint("GET /payments"),
                status: Some(200),
            },
            ProbeOutcome {
                vendor: vendor_id("mollie"),
                surface: SurfaceId::new("sandbox").unwrap(),
                endpoint: endpoint("GET /payments/{id}"),
                status: None,
            },
        ],
        sources: vec![SourceOutcome {
            vendor: vendor_id("mollie"),
            source: SignalSource::Status {
                url: "https://status.mollie.com".to_owned(),
            },
            signals: 1,
        }],
        budget: BTreeMap::from([
            (vendor_id("mollie"), Budget { used: 2, limit: 30 }),
            (vendor_id("discord"), Budget { used: 0, limit: 30 }),
        ]),
        errors: vec![RunError {
            vendor: Some(vendor_id("mollie")),
            message: "GET /payments/{id}: no answer within 10 s".to_owned(),
        }],
    }
}

/// Writes `value`, reads it back, and writes it again: the value and the
/// bytes must both survive.
fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) -> String {
    let first = serde_json::to_string_pretty(value).unwrap();
    let back: T = serde_json::from_str(&first).unwrap();
    assert_eq!(&back, value);
    let second = serde_json::to_string_pretty(&back).unwrap();
    assert_eq!(first, second);
    assert_eq!(first, serde_json::to_string_pretty(value).unwrap());
    first
}

#[test]
fn every_specimen_survives_a_round_trip_byte_for_byte() {
    round_trip(&shape());
    round_trip(&vendor());
    round_trip(&run());
    for finding in findings() {
        round_trip(&finding);
    }
}

#[test]
fn the_order_things_are_added_in_does_not_change_the_bytes() {
    let mut forward = shape();
    let mut backward = shape();
    let names: Vec<String> = forward.schema.properties.keys().cloned().collect();
    forward.schema.properties.clear();
    backward.schema.properties.clear();
    let original = shape().schema.properties;
    for name in &names {
        forward
            .schema
            .properties
            .insert(name.clone(), original[name].clone());
    }
    for name in names.iter().rev() {
        backward
            .schema
            .properties
            .insert(name.clone(), original[name].clone());
    }
    let mut finding_a = findings().remove(5);
    let mut finding_b = finding_a.clone();
    let other = Consumer {
        repo: "nightworksio/herald".to_owned(),
        path: "crates".to_owned(),
        symbol: Some("Client".to_owned()),
        origin: Origin::Discovered,
    };
    finding_a.consumers = BTreeSet::from([consumer(), other.clone()]);
    finding_b.consumers = BTreeSet::from([other, consumer()]);
    assert_eq!(
        serde_json::to_string(&forward).unwrap(),
        serde_json::to_string(&backward).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&finding_a).unwrap(),
        serde_json::to_string(&finding_b).unwrap()
    );
}

#[test]
fn a_shape_is_written_as_json_schema_with_its_statistics() {
    let written = serde_json::to_value(shape()).unwrap();
    let schema = &written["schema"];
    assert_eq!(schema["type"], "object");
    assert_eq!(
        schema["required"],
        json!(["id", "lines", "metadata", "status", "type"])
    );
    assert_eq!(
        schema["properties"]["paidAt"]["type"],
        json!(["null", "string"])
    );
    assert_eq!(schema["properties"]["paidAt"]["format"], "date-time");
    assert_eq!(
        schema["properties"]["paidAt"]["x-kepler"],
        json!({ "seen": 20, "present": 18, "null": 6, "types": { "string": 12 } })
    );
    assert_eq!(
        schema["properties"]["status"]["enum"],
        json!(["expired", "open", "paid"])
    );
    assert_eq!(
        schema["properties"]["status"]["x-kepler"]["enum_candidate"],
        true
    );
    assert_eq!(schema["properties"]["type"]["enum"], json!([0, 2]));
    assert_eq!(
        schema["properties"]["metadata"]["additionalProperties"]["type"],
        "string"
    );
    assert_eq!(
        schema["properties"]["lines"]["items"]["required"],
        json!(["sku"])
    );
    assert_eq!(schema["x-kepler"]["types"], json!({ "object": 20 }));
    assert_eq!(written["status_class"], "2xx");
    assert_eq!(written["endpoint"], "GET /payments/{id}");
}

#[test]
fn a_cause_is_named_by_its_one_key_and_a_signal_by_its_kind() {
    let written: Vec<Value> = findings()
        .iter()
        .map(|finding| serde_json::to_value(&finding.cause).unwrap())
        .collect();
    assert_eq!(written[0]["drift"]["kind"], "type_changed");
    assert_eq!(written[3]["signal"]["kind"], "sunset");
    assert_eq!(written[3]["signal"]["date"], "2027-03-01T00:00:00Z");
    assert_eq!(
        written[8],
        json!({ "probe_auth": {
            "surface": "sandbox",
            "endpoint": "GET /payments",
            "status": 401,
        }})
    );
}

#[test]
fn every_kind_a_finding_id_takes_is_the_name_serde_writes() {
    for kind in DriftKind::ALL {
        let cause = Cause::Drift(Drift { kind, ..drift() });
        let written = serde_json::to_value(kind).unwrap();
        assert_eq!(cause.kind(), format!("drift.{}", written.as_str().unwrap()));
        assert_eq!(written, kind.as_str());
    }
    for cause in causes() {
        let written = serde_json::to_value(&cause).unwrap();
        match &cause {
            Cause::Signal(signal) => {
                let kind = &written["signal"]["kind"];
                assert_eq!(cause.kind(), format!("signal.{}", kind.as_str().unwrap()));
                assert_eq!(kind, signal.kind());
            }
            Cause::ProbeAuth(_) => assert_eq!(cause.kind(), "probe.auth"),
            Cause::Drift(_) => {}
        }
    }
}

#[test]
fn the_state_of_a_finding_is_open_or_closed_with_a_reason() {
    let written: Vec<Value> = findings()
        .iter()
        .map(|finding| serde_json::to_value(finding).unwrap()["state"].clone())
        .collect();
    assert_eq!(written[0], "open");
    assert_eq!(written[1], json!({ "closed": "accepted" }));
    assert_eq!(
        serde_json::to_value(FindingState::Closed(CloseReason::Disappeared)).unwrap(),
        json!({ "closed": "disappeared" })
    );
}

/// The finding-id vector: the exact input bytes and the id, for the drift
/// specimen. Another implementation of SPEC 3.7 checks itself against
/// these, and a change to either is a change of every id in every store.
#[test]
fn the_finding_id_vector_holds() {
    let vendor = vendor_id("mollie");
    let cause = Cause::Drift(drift());
    assert_eq!(cause.kind(), "drift.type_changed");
    assert_eq!(cause.pointer(), "GET /payments/{id} 2xx#/amount/value");
    assert_eq!(cause.after(), "number");

    let preimage = FindingId::preimage(&vendor, cause.kind(), &cause.pointer(), &cause.after());
    let mut expected = b"kepler.finding.v1".to_vec();
    expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 6]);
    expected.extend_from_slice(b"mollie");
    expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 18]);
    expected.extend_from_slice(b"drift.type_changed");
    expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 36]);
    expected.extend_from_slice(b"GET /payments/{id} 2xx#/amount/value");
    expected.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 6]);
    expected.extend_from_slice(b"number");
    assert_eq!(preimage, expected);

    let id = FindingId::for_cause(&vendor, &cause);
    assert_eq!(id.as_str(), "2b6834aee447ee28");
    assert_eq!(
        FindingId::of(
            &vendor,
            "drift.type_changed",
            "GET /payments/{id} 2xx#/amount/value",
            "number"
        ),
        id
    );
}

#[test]
fn the_id_depends_on_the_four_inputs_and_nothing_else() {
    let vendor = vendor_id("mollie");
    let base = FindingId::for_cause(&vendor, &Cause::Drift(drift()));
    let unchanged = Drift {
        before: "integer".to_owned(),
        exchange: None,
        ..drift()
    };
    assert_eq!(
        FindingId::for_cause(&vendor, &Cause::Drift(unchanged)),
        base
    );
    for changed in [
        Drift {
            after: "boolean".to_owned(),
            ..drift()
        },
        Drift {
            kind: DriftKind::FormatChanged,
            ..drift()
        },
        Drift {
            pointer: pointer("/amount"),
            ..drift()
        },
        Drift {
            endpoint: endpoint("GET /refunds/{id}"),
            ..drift()
        },
        Drift {
            status_class: StatusClass::ClientError,
            ..drift()
        },
    ] {
        assert_ne!(FindingId::for_cause(&vendor, &Cause::Drift(changed)), base);
    }
    assert_ne!(
        FindingId::for_cause(&vendor_id("discord"), &Cause::Drift(drift())),
        base
    );
    // A cut moved between two parts is another input.
    assert_ne!(
        FindingId::of(&vendor, "ab", "c", ""),
        FindingId::of(&vendor, "a", "bc", "")
    );
    let ids: BTreeSet<FindingId> = findings().into_iter().map(|finding| finding.id).collect();
    assert_eq!(ids.len(), causes().len());
}

#[test]
fn a_finding_knows_whether_its_id_holds() {
    for finding in findings() {
        assert!(finding.id_holds());
        let mut edited = finding.clone();
        edited.vendor = vendor_id("discord");
        assert!(!edited.id_holds());
        let mut reseverity = finding;
        reseverity.severity = Severity::Info;
        reseverity.consumers.clear();
        assert!(reseverity.id_holds());
    }
}

#[test]
fn a_surface_names_its_secret_and_never_holds_it() {
    let written = serde_json::to_value(vendor()).unwrap();
    assert_eq!(
        written["surface"][0]["auth"],
        json!({ "scheme": "bearer", "secret": "MOLLIE_TEST_KEY" })
    );
    let header: Auth = serde_json::from_value(json!({
        "scheme": "header",
        "header": "X-Api-Key",
        "secret": "SONARR_API_KEY",
    }))
    .unwrap();
    assert_eq!(header.secret_name().as_str(), "SONARR_API_KEY");
    assert!(
        serde_json::from_value::<Auth>(json!({ "scheme": "bearer", "secret": "not a name" }))
            .is_err()
    );
}

#[test]
fn a_vendor_reads_the_keys_kepler_toml_writes() {
    let read: Vendor = serde_json::from_value(json!({
        "id": "mollie",
        "docs": "https://docs.mollie.com",
        "surface": [{
            "id": "sandbox",
            "base": "https://api.mollie.com/v2",
            "environment": "sandbox",
            "auth": { "scheme": "bearer", "secret": "MOLLIE_TEST_KEY" },
        }],
        "endpoint": [{
            "path": "/payments/{id}",
            "method": "GET",
            "enum_like": ["status", "method"],
        }],
        "signal": [
            { "kind": "changelog", "url": "https://docs.mollie.com/changelog", "select": "main article" },
            { "kind": "sdk", "registry": "packagist", "package": "mollie/mollie-api-php" },
            { "kind": "status", "url": "https://status.mollie.com" },
        ],
    }))
    .unwrap();
    assert_eq!(read, vendor());
    assert_eq!(read.endpoints[0].endpoint(), endpoint("GET /payments/{id}"));
}

#[test]
fn a_key_no_type_knows_is_refused() {
    let mut finding = serde_json::to_value(&findings()[0]).unwrap();
    finding["opened"] = json!("yesterday");
    assert!(serde_json::from_value::<Finding>(finding).is_err());

    let mut cause = serde_json::to_value(&findings()[3]).unwrap();
    cause["cause"]["signal"]["extra"] = json!(1);
    assert!(serde_json::from_value::<Finding>(cause).is_err());

    let mut stats = serde_json::to_value(shape()).unwrap();
    stats["schema"]["x-kepler"]["mean"] = json!(1);
    assert!(serde_json::from_value::<Shape>(stats).is_err());

    let mut source = serde_json::to_value(vendor()).unwrap();
    source["signal"][0]["every"] = json!("1d");
    assert!(serde_json::from_value::<Vendor>(source).is_err());
}

#[test]
fn a_float_where_a_count_is_is_refused() {
    let mut written = serde_json::to_value(shape()).unwrap();
    written["schema"]["x-kepler"]["seen"] = json!(20.5);
    assert!(serde_json::from_value::<Shape>(written).is_err());
}
