//! Inference and merge over whatever JSON the fuzzer writes.
//!
//! The input is read as lines, each a body (a line that is not JSON is a
//! response without one). Inference must not panic, and the laws of
//! `kepler_shapes::Sketch` must hold: the bodies folded forwards, backwards
//! and as two halves merged either way give the same sketch and the same
//! bytes, no key that is data is kept as a name, no node keeps more names
//! than the cap, and merging the sketch with itself changes no node's
//! types, properties, format, cardinality or values.

#![no_main]

use std::sync::LazyLock;

use kepler_model::{Endpoint, Node, StatusClass, VendorId};
use kepler_shapes::{Options, Response, Sketch};
use libfuzzer_sys::fuzz_target;
use lunarlight_redact::Redactor;
use serde_json::Value;

static OPTIONS: LazyLock<Options> =
    LazyLock::new(|| Options::new(REDACTOR.clone()).enum_like(["status", "type", "kind"]));

fn sketch<'a>(bodies: impl Iterator<Item = &'a Option<Value>>) -> Sketch {
    bodies
        .map(|body| {
            Sketch::observe(
                &Response {
                    body: body.as_ref(),
                    content_type: Some("application/json"),
                    header_names: &["X-RateLimit-Remaining"],
                },
                &OPTIONS,
            )
        })
        .collect()
}

fn written(sketch: &Sketch) -> Vec<u8> {
    let shape = sketch.shape(
        VendorId::new("fuzz").expect("a valid vendor id"),
        "GET /fuzz".parse::<Endpoint>().expect("a valid endpoint"),
        StatusClass::Success,
    );
    serde_json::to_vec(&shape).expect("a shape serialises")
}

/// A node without its counts and without `enum_candidate`, which doubling
/// may turn on.
fn structure(node: &Node) -> Node {
    let mut node = node.clone();
    node.stats = kepler_model::Stats {
        cardinality: node.stats.cardinality,
        ..kepler_model::Stats::default()
    };
    for property in node.properties.values_mut() {
        *property = structure(property);
    }
    for child in [&mut node.items, &mut node.additional_properties]
        .into_iter()
        .flatten()
    {
        **child = structure(child);
    }
    node
}

/// Every name a node keeps is a field's name, and no node keeps more than
/// the cap: no key that is data reaches a shape.
fn names_are_names(node: &Node, redactor: &Redactor) {
    assert!(
        node.properties.len() <= kepler_model::PROPERTIES_CAP,
        "a node kept more names than the cap"
    );
    for (name, property) in &node.properties {
        assert!(
            kepler_shapes::is_field_name(name, redactor),
            "{name:?} was kept as a name"
        );
        names_are_names(property, redactor);
    }
    for child in [&node.items, &node.additional_properties].into_iter().flatten() {
        names_are_names(child, redactor);
    }
}

static REDACTOR: LazyLock<Redactor> =
    LazyLock::new(|| Redactor::builder().build().expect("the shipped rules build"));

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let bodies: Vec<Option<Value>> = text
        .lines()
        .take(64)
        .map(|line| serde_json::from_str(line).ok())
        .collect();

    let forward = sketch(bodies.iter());
    let backward = sketch(bodies.iter().rev());
    assert_eq!(forward, backward, "the order of bodies changed the sketch");

    let (left, right) = bodies.split_at(bodies.len() / 2);
    let (left, right) = (sketch(left.iter()), sketch(right.iter()));
    let mut one = left.clone();
    one.merge(&right);
    let mut other = right.clone();
    other.merge(&left);
    assert_eq!(one, other, "merge is not commutative");
    assert_eq!(one, forward, "a merge of halves is not the fold");

    names_are_names(&forward.schema(), &REDACTOR);

    let bytes = written(&forward);
    assert_eq!(bytes, written(&backward), "the same sketch wrote other bytes");
    let back: kepler_model::Shape = serde_json::from_slice(&bytes).expect("a shape reads back");
    assert_eq!(back.schema, forward.schema(), "a shape does not read back as itself");

    let mut twice = forward.clone();
    twice.merge(&forward);
    assert_eq!(
        structure(&twice.schema()),
        structure(&forward.schema()),
        "merging a sketch with itself changed more than its counts"
    );
});
