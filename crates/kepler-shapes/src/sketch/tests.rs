use std::collections::BTreeMap;
use std::sync::LazyLock;

use kepler_model::{
    CARDINALITY_CAP, ENUM_VALUES_CAP, Endpoint, Format, JsonType, Literal, Node, PROPERTIES_CAP,
    Shape, StatusClass, TypeCounts, VendorId,
};
use lunarlight_redact::Redactor;
use proptest::collection::{btree_map, btree_set, vec};
use proptest::prelude::*;
use proptest::sample::select;
use serde_json::{Map, Value, json};

use super::{Response, Sketch, infer};
use crate::Options;

/// The fields the generated responses mark enum-like.
const ENUM_LIKE: [&str; 3] = ["status", "type", "password"];

static OPTIONS: LazyLock<Options> =
    LazyLock::new(|| Options::new(Redactor::builder().build().unwrap()).enum_like(ENUM_LIKE));

/// A response as the tests hold it, owning what a `Response` borrows.
#[derive(Debug, Clone)]
struct Owned {
    body: Option<Value>,
    content_type: Option<String>,
    header_names: Vec<String>,
}

impl Owned {
    fn body(body: Value) -> Self {
        Self {
            body: Some(body),
            content_type: None,
            header_names: Vec::new(),
        }
    }

    fn sketch(&self) -> Sketch {
        let names: Vec<&str> = self.header_names.iter().map(String::as_str).collect();
        Sketch::observe(
            &Response {
                body: self.body.as_ref(),
                content_type: self.content_type.as_deref(),
                header_names: &names,
            },
            &OPTIONS,
        )
    }
}

/// The sketch of `responses`, folded one after another.
fn fold(responses: &[Owned]) -> Sketch {
    responses.iter().map(Owned::sketch).collect()
}

fn merged(a: &Sketch, b: &Sketch) -> Sketch {
    let mut sketch = a.clone();
    sketch.merge(b);
    sketch
}

fn shape(sketch: &Sketch) -> Shape {
    sketch.shape(
        VendorId::new("mollie").unwrap(),
        "GET /payments/{id}".parse::<Endpoint>().unwrap(),
        StatusClass::Success,
    )
}

fn bytes(sketch: &Sketch) -> Vec<u8> {
    serde_json::to_vec(&shape(sketch)).unwrap()
}

fn schema(bodies: &[Value]) -> Node {
    infer(bodies.iter().map(Response::with_body), &OPTIONS).schema()
}

// Generators. The pools are small on purpose: values repeat, so cardinality,
// enum candidates and format votes are met both ways, and keys repeat, so
// objects of different responses share properties.

const STRINGS: &[&str] = &[
    "",
    "paid",
    "open",
    "expired",
    "2026-12-05T05:00:00Z",
    "2026-12-05",
    "123e4567-e89b-12d3-a456-426614174000",
    "https://api.mollie.com/v2/payments",
    "someone@example.com",
    "175928847299117063",
    "EUR",
    "NL91ABNA0417164300",
    "ghp_0123456789abcdefghijABCDEFGHIJ012345",
];

/// Keys that are data, not names: each must stay out of every shape.
const DATA_KEYS: &[&str] = &[
    "alice@example.org",
    "https://example.org/hook",
    "ghp_0123456789abcdefghijABCDEFGHIJ012345",
    "DE89370400440532013000",
    "2025-01-31",
    "has space",
];

const KEYS: &[&str] = &[
    "id",
    "status",
    "type",
    "password",
    "name",
    "data",
    "createdAt",
    "x-foo",
    "@type",
    "$ref",
    "42",
    "175928847299117063",
    "tr_WDqYK6vllg",
    "alice@example.org",
    "https://example.org/hook",
    "ghp_0123456789abcdefghijABCDEFGHIJ012345",
    "DE89370400440532013000",
    "2025-01-31",
    "has space",
];

const MEDIA_TYPES: &[&str] = &[
    "application/json",
    "application/json; charset=utf-8",
    "Application/Problem+JSON",
    "text/html",
    " ",
];

const HEADERS: &[&str] = &[
    "X-RateLimit-Remaining",
    "ratelimit-policy",
    "Retry-After",
    "Content-Type",
    "ETag",
];

fn scalar() -> impl Strategy<Value = Value> {
    prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        (-2_i64..3).prop_map(Value::from),
        any::<i64>().prop_map(Value::from),
        any::<u64>().prop_map(Value::from),
        (-1.0e9_f64..1.0e9).prop_map(Value::from),
        select(STRINGS).prop_map(Value::from),
        vec(any::<char>(), 0..8).prop_map(|chars| Value::String(chars.into_iter().collect())),
    ]
}

fn value() -> impl Strategy<Value = Value> {
    scalar().prop_recursive(4, 64, 8, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..8).prop_map(Value::Array),
            btree_map(select(KEYS), inner, 0..6).prop_map(|fields| {
                Value::Object(
                    fields
                        .into_iter()
                        .map(|(key, value)| (key.to_owned(), value))
                        .collect(),
                )
            }),
        ]
    })
}

fn response() -> impl Strategy<Value = Owned> {
    (
        prop::option::weighted(0.9, value()),
        prop::option::of(select(MEDIA_TYPES)),
        vec(select(HEADERS), 0..3),
    )
        .prop_map(|(body, content_type, header_names)| Owned {
            body,
            content_type: content_type.map(str::to_owned),
            header_names: header_names.into_iter().map(str::to_owned).collect(),
        })
}

fn responses() -> impl Strategy<Value = Vec<Owned>> {
    vec(response(), 0..12)
}

/// A body whose `wide` object has 180 to 279 of 300 names, beside an
/// enum-like field, an enum-like array and a named object: one body may be
/// over `PROPERTIES_CAP` or under it, and two together are mostly over, so
/// merges cross the cap in every order.
fn wide_body() -> impl Strategy<Value = Value> {
    (
        btree_set(0_usize..300, 180..280),
        select(STRINGS),
        select(STRINGS),
        select(KEYS),
    )
        .prop_map(|(names, status, kind, extra)| {
            let mut wide = Map::new();
            for name in names {
                wide.insert(format!("f{name:03}"), json!(name % 7));
            }
            wide.insert("status".to_owned(), json!(status));
            wide.insert("type".to_owned(), json!([kind]));
            wide.insert(extra.to_owned(), json!({"status": status, "n": 1}));
            json!({"wide": wide, "status": status})
        })
}

fn wide_responses() -> impl Strategy<Value = Vec<Owned>> {
    vec(wide_body().prop_map(Owned::body), 0..4)
}

/// Keys spelled as names that are data: usernames, which no spelling rule
/// can tell from a field's name.
const USERNAMES: &[&str] = &[
    "octocat",
    "torvalds",
    "gaearon",
    "sindresorhus",
    "defunkt",
    "mojombo",
    "wycats",
    "jeresig",
    "addyosmani",
    "fabpot",
    "taylorotwell",
    "antirez",
    "rauchg",
    "kentcdodds",
    "getify",
    "jashkenas",
    "substack",
    "isaacs",
    "mitsuhiko",
    "kennethreitz",
    "bkeepers",
    "pjhyett",
    "holman",
    "mislav",
    "technoweenie",
    "schacon",
    "tpope",
    "dhh",
];

/// A body with a map by username of 0 to 9 entries, each a record, beside a
/// field of its own: whether the map reads as one depends on how its keys
/// recur across bodies, which is met both ways.
fn usernames_body() -> impl Strategy<Value = Value> {
    btree_set(select(USERNAMES), 0..10).prop_map(|users| {
        let followers: Map<String, Value> = users
            .into_iter()
            .map(|user| (user.to_owned(), json!({"login": user, "since": 2026})))
            .collect();
        json!({"followers": followers, "total": 3})
    })
}

fn usernames_responses() -> impl Strategy<Value = Vec<Owned>> {
    vec(usernames_body().prop_map(Owned::body), 0..10)
}

/// The laws of `Sketch`, each over responses of a generator; the proptests
/// below run them over ordinary bodies and over bodies near and over the
/// property cap.
fn commutative(a: &[Owned], b: &[Owned]) -> Result<(), TestCaseError> {
    let (a, b) = (fold(a), fold(b));
    prop_assert_eq!(merged(&a, &b), merged(&b, &a));
    Ok(())
}

fn associative(a: &[Owned], b: &[Owned], c: &[Owned]) -> Result<(), TestCaseError> {
    let (a, b, c) = (fold(a), fold(b), fold(c));
    prop_assert_eq!(merged(&merged(&a, &b), &c), merged(&a, &merged(&b, &c)));
    Ok(())
}

fn identity(a: &[Owned]) -> Result<(), TestCaseError> {
    let a = fold(a);
    prop_assert_eq!(merged(&Sketch::new(), &a), a.clone());
    prop_assert_eq!(merged(&a, &Sketch::new()), a);
    Ok(())
}

fn adding_is_merging(a: &[Owned]) -> Result<(), TestCaseError> {
    let names: Vec<Vec<&str>> = a
        .iter()
        .map(|owned| owned.header_names.iter().map(String::as_str).collect())
        .collect();
    let folded = infer(
        a.iter().zip(&names).map(|(owned, names)| Response {
            body: owned.body.as_ref(),
            content_type: owned.content_type.as_deref(),
            header_names: names,
        }),
        &OPTIONS,
    );
    prop_assert_eq!(folded, fold(a));
    Ok(())
}

fn order_free(a: &[Owned], shuffled: &[Owned]) -> Result<(), TestCaseError> {
    let (forward, other) = (fold(a), fold(shuffled));
    prop_assert_eq!(&forward, &other);
    prop_assert_eq!(bytes(&forward), bytes(&other));
    Ok(())
}

/// Cuts the responses into runs, sketches each run, and merges the runs
/// from the last to the first, as a tree would.
fn grouping_free(a: &[Owned], cuts: &[prop::sample::Index]) -> Result<(), TestCaseError> {
    let mut at: Vec<usize> = cuts.iter().map(|cut| cut.index(a.len() + 1)).collect();
    at.extend([0, a.len()]);
    at.sort_unstable();
    let runs: Vec<Sketch> = at.windows(2).map(|w| fold(&a[w[0]..w[1]])).collect();
    let grouped: Sketch = runs.into_iter().rev().collect();
    prop_assert_eq!(bytes(&grouped), bytes(&fold(a)));
    Ok(())
}

fn doubling(a: &[Owned]) -> Result<(), TestCaseError> {
    let a = fold(a);
    let twice = merged(&a, &a);
    prop_assert_eq!(&twice, &a.doubled());

    let (once, twice) = (shape(&a), shape(&twice));
    prop_assert_eq!(structure(&once.schema), structure(&twice.schema));
    prop_assert_eq!(once.rate_limit_headers, twice.rate_limit_headers);
    prop_assert_eq!(
        once.media_types.keys().collect::<Vec<_>>(),
        twice.media_types.keys().collect::<Vec<_>>()
    );
    counts_doubled(&once.schema, &twice.schema)
}

fn rules(a: &[Owned]) -> Result<(), TestCaseError> {
    let sketch = fold(a);
    let schema = sketch.schema();
    prop_assert_eq!(schema.stats.seen, sketch.responses());
    prop_assert_eq!(schema.stats.present, sketch.bodies());
    holds(&schema, false)?;
    let written = String::from_utf8(bytes(&sketch)).unwrap();
    for key in DATA_KEYS {
        prop_assert!(!written.contains(key), "{} reached a shape", key);
    }
    Ok(())
}

fn shuffled<S: Strategy<Value = Vec<Owned>>>(
    responses: S,
) -> impl Strategy<Value = (Vec<Owned>, Vec<Owned>)> {
    responses.prop_flat_map(|a| (Just(a.clone()), Just(a).prop_shuffle()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn merge_is_commutative(a in responses(), b in responses()) {
        commutative(&a, &b)?;
    }

    #[test]
    fn merge_is_associative(a in responses(), b in responses(), c in responses()) {
        associative(&a, &b, &c)?;
    }

    #[test]
    fn the_empty_sketch_is_the_identity(a in responses()) {
        identity(&a)?;
    }

    #[test]
    fn adding_a_response_is_merging_its_sketch(a in responses()) {
        adding_is_merging(&a)?;
    }

    #[test]
    fn any_order_gives_the_same_bytes((a, b) in shuffled(responses())) {
        order_free(&a, &b)?;
    }

    #[test]
    fn any_grouping_gives_the_same_bytes(a in responses(), cuts in vec(any::<prop::sample::Index>(), 0..4)) {
        grouping_free(&a, &cuts)?;
    }

    #[test]
    fn merging_a_sketch_with_itself_doubles_its_counts_and_nothing_else(a in responses()) {
        doubling(&a)?;
    }

    #[test]
    fn every_shape_keeps_the_rules_of_spec_3_5(a in responses()) {
        rules(&a)?;
    }
}

// The same laws over maps keyed by usernames, whose keys only behaviour
// across bodies tells from names: the map rule is met both ways.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn by_username_merge_is_commutative(a in usernames_responses(), b in usernames_responses()) {
        commutative(&a, &b)?;
    }

    #[test]
    fn by_username_merge_is_associative(a in usernames_responses(), b in usernames_responses(), c in usernames_responses()) {
        associative(&a, &b, &c)?;
    }

    #[test]
    fn by_username_any_order_gives_the_same_bytes((a, b) in shuffled(usernames_responses())) {
        order_free(&a, &b)?;
    }

    #[test]
    fn by_username_any_grouping_gives_the_same_bytes(a in usernames_responses(), cuts in vec(any::<prop::sample::Index>(), 0..4)) {
        grouping_free(&a, &cuts)?;
    }

    #[test]
    fn by_username_merging_a_sketch_with_itself_doubles_its_counts(a in usernames_responses()) {
        doubling(&a)?;
    }

    #[test]
    fn by_username_every_shape_keeps_the_rules_of_spec_3_5(a in usernames_responses()) {
        rules(&a)?;
    }
}

// The same laws where objects are near and over `PROPERTIES_CAP`, so that
// folding is met in every order and grouping. Fewer cases: each body has
// some 250 keys.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn over_the_cap_merge_is_commutative(a in wide_responses(), b in wide_responses()) {
        commutative(&a, &b)?;
    }

    #[test]
    fn over_the_cap_merge_is_associative(a in wide_responses(), b in wide_responses(), c in wide_responses()) {
        associative(&a, &b, &c)?;
    }

    #[test]
    fn over_the_cap_the_empty_sketch_is_the_identity(a in wide_responses()) {
        identity(&a)?;
    }

    #[test]
    fn over_the_cap_adding_a_response_is_merging_its_sketch(a in wide_responses()) {
        adding_is_merging(&a)?;
    }

    #[test]
    fn over_the_cap_any_order_gives_the_same_bytes((a, b) in shuffled(wide_responses())) {
        order_free(&a, &b)?;
    }

    #[test]
    fn over_the_cap_any_grouping_gives_the_same_bytes(a in wide_responses(), cuts in vec(any::<prop::sample::Index>(), 0..4)) {
        grouping_free(&a, &cuts)?;
    }

    #[test]
    fn over_the_cap_merging_a_sketch_with_itself_doubles_its_counts(a in wide_responses()) {
        doubling(&a)?;
    }

    #[test]
    fn over_the_cap_every_shape_keeps_the_rules_of_spec_3_5(a in wide_responses()) {
        rules(&a)?;
    }
}

/// A node with its counts cleared and `enum_candidate` unset: what merging a
/// sketch with itself must leave as it was.
fn structure(node: &Node) -> Node {
    let mut node = node.clone();
    node.stats.seen = 0;
    node.stats.present = 0;
    node.stats.null = 0;
    node.stats.types = TypeCounts::default();
    node.stats.enum_candidate = false;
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

/// Every count of `twice` is twice that of `once`, and an enum candidate
/// stays one.
fn counts_doubled(once: &Node, twice: &Node) -> Result<(), TestCaseError> {
    let (a, b) = (&once.stats, &twice.stats);
    prop_assert_eq!(b.seen, a.seen * 2);
    prop_assert_eq!(b.present, a.present * 2);
    prop_assert_eq!(b.null, a.null * 2);
    prop_assert_eq!(b.types.string, a.types.string * 2);
    prop_assert_eq!(b.types.object, a.types.object * 2);
    prop_assert_eq!(b.types.array, a.types.array * 2);
    prop_assert!(!a.enum_candidate || b.enum_candidate);
    for (name, property) in &once.properties {
        counts_doubled(property, &twice.properties[name])?;
    }
    if let (Some(a), Some(b)) = (&once.items, &twice.items) {
        counts_doubled(a, b)?;
    }
    if let (Some(a), Some(b)) = (&once.additional_properties, &twice.additional_properties) {
        counts_doubled(a, b)?;
    }
    Ok(())
}

/// What SPEC 3.5 and the model's documentation say of every node, checked
/// over a whole schema. `enum_like` is whether the node is reached under a
/// name the options mark enum-like.
fn holds(node: &Node, enum_like: bool) -> Result<(), TestCaseError> {
    let stats = &node.stats;
    let types = stats.types;
    let values = [
        types.boolean,
        types.integer,
        types.number,
        types.string,
        types.array,
        types.object,
    ];
    prop_assert_eq!(stats.present, stats.null + values.iter().sum::<u64>());
    prop_assert!(stats.present <= stats.seen);
    prop_assert!(stats.cardinality <= CARDINALITY_CAP);
    prop_assert_eq!(node.types.contains(JsonType::Null), stats.null > 0);
    prop_assert_eq!(node.types.contains(JsonType::Object), types.object > 0);
    prop_assert!(node.format.is_none() || types.string > 0);
    prop_assert!(node.values.is_empty() || enum_like);
    prop_assert!(node.values.len() <= ENUM_VALUES_CAP);
    for value in &node.values {
        if let Literal::String(text) = value {
            prop_assert!(!text.starts_with("ghp_"), "a token was kept: {}", text);
        }
    }
    prop_assert!(
        node.required
            .iter()
            .all(|name| node.properties.contains_key(name))
    );
    prop_assert!(node.properties.len() <= PROPERTIES_CAP);
    for (name, property) in &node.properties {
        prop_assert!(OPTIONS.field_name(name), "{} was kept as a name", name);
        prop_assert_eq!(property.stats.seen, types.object);
        prop_assert_eq!(
            node.required.contains(name),
            property.stats.present == types.object
        );
        holds(property, ENUM_LIKE.contains(&name.as_str()))?;
    }
    if let Some(items) = &node.items {
        prop_assert!(types.array > 0);
        prop_assert_eq!(items.stats.seen, items.stats.present);
        holds(items, enum_like)?;
    }
    if let Some(additional) = &node.additional_properties {
        prop_assert!(types.object > 0);
        prop_assert_eq!(additional.stats.seen, additional.stats.present);
        holds(additional, false)?;
    }
    Ok(())
}

// The rules of SPEC 3.5, one example each.

#[test]
fn absent_and_null_are_kept_apart() {
    let schema = schema(&[
        json!({"paidAt": "2026-12-05T05:00:00Z"}),
        json!({"paidAt": null}),
        json!({}),
    ]);
    let paid_at = &schema.properties["paidAt"];
    assert_eq!(
        (
            paid_at.stats.seen,
            paid_at.stats.present,
            paid_at.stats.null
        ),
        (3, 2, 1)
    );
    assert_eq!(
        paid_at.types.iter().collect::<Vec<_>>(),
        [JsonType::Null, JsonType::String]
    );
    assert!(schema.required.is_empty());

    let always = schema_of_one_field(&[json!(null), json!("a")]);
    assert_eq!((always.stats.present, always.stats.null), (2, 1));
}

fn schema_of_one_field(values: &[Value]) -> Node {
    let bodies: Vec<Value> = values.iter().map(|value| json!({"f": value})).collect();
    let schema = schema(&bodies);
    assert!(schema.required.contains("f"));
    schema.properties["f"].clone()
}

#[test]
fn arrays_are_merged_over_all_their_items() {
    let schema = schema(&[
        json!([{"id": 1}, {"id": 2, "note": "x"}]),
        json!([]),
        json!([{"id": 3}]),
    ]);
    assert_eq!(schema.stats.types.array, 3);
    let items = schema.items.as_deref().unwrap();
    assert_eq!((items.stats.seen, items.stats.present), (3, 3));
    assert_eq!(items.required.iter().collect::<Vec<_>>(), ["id"]);
    assert_eq!(items.properties["note"].stats.present, 1);
    assert_eq!(items.properties["id"].stats.cardinality, 3);

    let empty = schema_of_one_field(&[json!([])]);
    assert!(
        empty.items.is_none(),
        "an empty array says nothing of items"
    );
}

#[test]
fn a_map_keyed_by_ids_is_modelled_by_additional_properties() {
    let schema = schema(&[
        json!({"members": {"175928847299117063": {"nick": "a"}, "41771983423143937": {"nick": null}}}),
        json!({"members": {}}),
        json!({"members": {"175928847299117064": {"nick": "b"}}, "total": 3}),
    ]);
    let members = &schema.properties["members"];
    assert!(members.properties.is_empty());
    let entry = members.additional_properties.as_deref().unwrap();
    assert_eq!((entry.stats.seen, entry.stats.present), (3, 3));
    assert_eq!(entry.properties["nick"].stats.null, 1);
    assert!(schema.properties.contains_key("total"));

    // Named keys beside id-like ones stay properties.
    let mixed = schema_of_one_field(&[json!({"count": 2, "2026-12-04": 5, "2026-12-05": 7})]);
    assert_eq!(mixed.properties.keys().collect::<Vec<_>>(), ["count"]);
    assert_eq!(
        mixed
            .additional_properties
            .as_deref()
            .unwrap()
            .stats
            .types
            .integer,
        2
    );
}

#[test]
fn cardinality_merges_as_a_union_and_stops_at_the_cap() {
    let sketch = |values: &[&str]| {
        fold(
            &values
                .iter()
                .map(|value| Owned::body(json!({"f": value})))
                .collect::<Vec<_>>(),
        )
    };
    let merged = merged(&sketch(&["a", "b", "c"]), &sketch(&["b", "c", "d"]));
    assert_eq!(merged.schema().properties["f"].stats.cardinality, 4);

    let many: Vec<String> = (0..40).map(|n| format!("v{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(
        sketch(&many).schema().properties["f"].stats.cardinality,
        CARDINALITY_CAP
    );

    // `1`, `"1"`, `1.0` and `true` are four values; nulls are none.
    let kinds = schema_of_one_field(&[json!(1), json!("1"), json!(1.0), json!(true), json!(null)]);
    assert_eq!(kinds.stats.cardinality, 4);
    assert_eq!(
        (kinds.stats.types.integer, kinds.stats.types.number),
        (1, 1)
    );
}

#[test]
fn an_enum_candidate_needs_twenty_samples_of_at_most_twelve_values() {
    let field = |count: usize, distinct: usize| {
        let values: Vec<Value> = (0..count)
            .map(|n| json!(format!("state-{}", n % distinct)))
            .collect();
        schema_of_one_field(&values)
    };
    let candidate = field(20, 12);
    assert!(candidate.stats.enum_candidate);
    assert!(candidate.values.is_empty(), "no values unless configured");
    assert!(!field(19, 3).stats.enum_candidate);
    assert!(!field(40, 13).stats.enum_candidate);

    let flags: Vec<Value> = (0..30).map(|n| json!(n % 2 == 0)).collect();
    assert!(!schema_of_one_field(&flags).stats.enum_candidate);
    let codes: Vec<Value> = (0..30).map(|n| json!(n % 3)).collect();
    assert!(schema_of_one_field(&codes).stats.enum_candidate);
}

#[test]
fn an_enum_like_field_keeps_its_values_after_redact() {
    let schema = schema(&[
        json!({"status": "paid", "type": 2, "lines": [{"status": "open"}], "methods": ["ideal"]}),
        json!({"status": "ghp_0123456789abcdefghijABCDEFGHIJ012345", "type": 0}),
        json!({"password": "hunter2", "name": "paid"}),
    ]);
    let status = &schema.properties["status"];
    assert!(status.stats.enum_candidate);
    assert!(status.values.contains(&Literal::String("paid".to_owned())));
    assert!(
        status
            .values
            .iter()
            .all(|value| !matches!(value, Literal::String(text) if text.contains("ghp_")))
    );
    assert_eq!(status.values.len(), 2, "the token is kept as the marker");
    assert_eq!(
        schema.properties["type"].values,
        [Literal::Integer(0), Literal::Integer(2)].into()
    );
    let nested = &schema.properties["lines"]
        .items
        .as_deref()
        .unwrap()
        .properties["status"];
    assert_eq!(nested.values, [Literal::String("open".to_owned())].into());
    assert_ne!(
        schema.properties["password"].values,
        [Literal::String("hunter2".to_owned())].into()
    );
    assert!(schema.properties["name"].values.is_empty());
    assert!(schema.properties["methods"].values.is_empty());
}

#[test]
fn an_enum_like_array_keeps_the_values_of_its_items() {
    let options = Options::new(Redactor::builder().build().unwrap()).enum_like(["methods"]);
    let body = json!({"methods": ["ideal", "creditcard", "ideal"]});
    let schema = infer([Response::with_body(&body)], &options).schema();
    let methods = &schema.properties["methods"];
    assert!(methods.values.is_empty() && !methods.stats.enum_candidate);
    let items = methods.items.as_deref().unwrap();
    assert!(items.stats.enum_candidate);
    assert_eq!(items.values.len(), 2);
}

#[test]
fn an_enum_like_field_with_too_many_values_keeps_none() {
    let values: Vec<Value> = (0..=ENUM_VALUES_CAP)
        .map(|n| json!({"status": format!("s{n}")}))
        .collect();
    let status = &schema(&values).properties["status"];
    assert!(status.values.is_empty());
    assert!(status.stats.enum_candidate);
    assert_eq!(status.stats.cardinality, CARDINALITY_CAP);

    let values: Vec<Value> = (0..ENUM_VALUES_CAP)
        .map(|n| json!({"status": format!("s{n}")}))
        .collect();
    assert_eq!(
        schema(&values).properties["status"].values.len(),
        ENUM_VALUES_CAP
    );
}

#[test]
fn a_format_is_what_every_non_empty_string_has() {
    let both = schema_of_one_field(&[json!("2026-12-05T05:00:00Z"), json!(""), json!(null)]);
    assert_eq!(both.format, Some(Format::DateTime));
    let mixed = schema_of_one_field(&[json!("2026-12-05T05:00:00Z"), json!("2026-12-05")]);
    assert_eq!(mixed.format, None);
    let word = schema_of_one_field(&[json!("EUR"), json!("euro")]);
    assert_eq!(word.format, None);
    let only_empty = schema_of_one_field(&[json!("")]);
    assert_eq!(only_empty.format, None);
}

#[test]
fn media_types_and_rate_limit_headers_are_counted_without_values() {
    let body = json!({});
    let sketch = infer(
        [
            Response {
                body: Some(&body),
                content_type: Some("application/json; charset=utf-8"),
                header_names: &["X-RateLimit-Remaining", "ETag"],
            },
            Response {
                body: None,
                content_type: Some("Application/JSON"),
                header_names: &["Retry-After"],
            },
        ],
        &OPTIONS,
    );
    let shape = shape(&sketch);
    assert_eq!(
        shape.media_types,
        BTreeMap::from([("application/json".to_owned(), 2)])
    );
    assert_eq!(
        shape.rate_limit_headers.iter().collect::<Vec<_>>(),
        ["retry-after", "x-ratelimit-remaining"]
    );
    assert_eq!(
        (shape.schema.stats.seen, shape.schema.stats.present),
        (2, 1)
    );
}

#[test]
fn a_shape_is_written_as_this_exactly() {
    let paid = json!({"id": "tr_WDqYK6vllg", "status": "paid", "amount": {"value": "10.00", "currency": "EUR"}, "paidAt": "2026-12-05T05:00:00Z"});
    let open = json!({"id": "tr_7UhSN1zuXS", "status": "open", "amount": {"value": "5.00", "currency": "EUR"}, "paidAt": null, "metadata": {"175928847299117063": 1}});
    let sketch = infer(
        [Response::with_body(&paid), Response::with_body(&open)],
        &OPTIONS,
    );
    let written = serde_json::to_string_pretty(&shape(&sketch)).unwrap();
    assert_eq!(written, WRITTEN);
}

/// What `a_shape_is_written_as_this_exactly` writes: a vector a port of
/// the merge (SPEC 7.5) must write too, byte for byte.
const WRITTEN: &str = r#"{
  "vendor": "mollie",
  "endpoint": "GET /payments/{id}",
  "status_class": "2xx",
  "schema": {
    "type": "object",
    "properties": {
      "amount": {
        "type": "object",
        "properties": {
          "currency": {
            "type": "string",
            "format": "iso-currency",
            "x-kepler": {
              "seen": 2,
              "present": 2,
              "null": 0,
              "types": {
                "string": 2
              },
              "cardinality": 1
            }
          },
          "value": {
            "type": "string",
            "x-kepler": {
              "seen": 2,
              "present": 2,
              "null": 0,
              "types": {
                "string": 2
              },
              "cardinality": 2
            }
          }
        },
        "required": [
          "currency",
          "value"
        ],
        "x-kepler": {
          "seen": 2,
          "present": 2,
          "null": 0,
          "types": {
            "object": 2
          }
        }
      },
      "id": {
        "type": "string",
        "x-kepler": {
          "seen": 2,
          "present": 2,
          "null": 0,
          "types": {
            "string": 2
          },
          "cardinality": 2
        }
      },
      "metadata": {
        "type": "object",
        "additionalProperties": {
          "type": "integer",
          "x-kepler": {
            "seen": 1,
            "present": 1,
            "null": 0,
            "types": {
              "integer": 1
            },
            "cardinality": 1
          }
        },
        "x-kepler": {
          "seen": 2,
          "present": 1,
          "null": 0,
          "types": {
            "object": 1
          }
        }
      },
      "paidAt": {
        "type": [
          "null",
          "string"
        ],
        "format": "date-time",
        "x-kepler": {
          "seen": 2,
          "present": 2,
          "null": 1,
          "types": {
            "string": 1
          },
          "cardinality": 1
        }
      },
      "status": {
        "type": "string",
        "enum": [
          "open",
          "paid"
        ],
        "x-kepler": {
          "seen": 2,
          "present": 2,
          "null": 0,
          "types": {
            "string": 2
          },
          "cardinality": 2,
          "enum_candidate": true
        }
      }
    },
    "required": [
      "amount",
      "id",
      "paidAt",
      "status"
    ],
    "x-kepler": {
      "seen": 2,
      "present": 2,
      "null": 0,
      "types": {
        "object": 2
      }
    }
  }
}"#;

#[test]
fn keys_that_are_data_never_reach_a_shape() {
    let body = json!({
        "subscribers": {
            "alice@example.org": {"since": "2026-12-05"},
            "bob@example.org": {"since": "2026-11-05"}
        },
        "webhooks": {"https://example.org/hook": true, "urn:isbn:0451450523": false},
        "tokens": {"ghp_0123456789abcdefghijABCDEFGHIJ012345": "repo"},
        "accounts": {"NL91ABNA0417164300": 1, "DE89370400440532013000": 2},
        "daily": {"2026-12-05": 7, "2026-12-05T05:00:00Z": 8},
        "rates": {"EUR": 1, "USD": 1},
        "labels": {"needs review": 1, "2fa": 2, "a/b": 3}
    });
    let sketch = infer([Response::with_body(&body)], &OPTIONS);
    let written = String::from_utf8(bytes(&sketch)).unwrap();
    for key in [
        "alice@example.org",
        "bob@example.org",
        "example.org",
        "urn:isbn",
        "ghp_",
        "NL91ABNA",
        "DE8937",
        "2026-12-05",
        "EUR",
        "USD",
        "needs review",
        "2fa",
        "a/b",
    ] {
        assert!(!written.contains(key), "{key:?} reached the shape");
    }
    let schema = sketch.schema();
    let subscribers = &schema.properties["subscribers"];
    assert!(subscribers.properties.is_empty());
    let entry = subscribers.additional_properties.as_deref().unwrap();
    assert_eq!(entry.stats.present, 2);
    assert!(entry.properties.contains_key("since"));
}

#[test]
fn the_names_vendors_write_still_reach_a_shape() {
    let body = json!({
        "snake_case": 1, "camelCase": 2, "kebab-case": 3, "x-foo": 4, "_links": 5,
        "@type": 6, "$ref": 7, "@odata.nextLink": 8, "access_token": 9, "id": 10
    });
    let schema = schema(&[body]);
    assert_eq!(
        schema.properties.keys().collect::<Vec<_>>(),
        [
            "$ref",
            "@odata.nextLink",
            "@type",
            "_links",
            "access_token",
            "camelCase",
            "id",
            "kebab-case",
            "snake_case",
            "x-foo"
        ]
    );
    assert!(schema.additional_properties.is_none());
}

/// A body whose `wide` object has `names` named fields `f000`, `f001`, …
/// from `from`, and an enum-like `status`: `names + 1` names in all.
fn wide(from: usize, names: usize) -> Owned {
    let mut fields = Map::new();
    for name in from..from + names {
        fields.insert(format!("f{name:03}"), json!(name));
    }
    fields.insert("status".to_owned(), json!("open"));
    Owned::body(json!({"wide": fields}))
}

#[test]
fn an_object_over_the_cap_folds_the_same_way_in_any_order() {
    // Each body is under the cap; together they have 301 names, and are
    // over it.
    let (a, b) = (wide(0, 200), wide(100, 200));
    let alone = fold(std::slice::from_ref(&a)).schema();
    assert_eq!(alone.properties["wide"].properties.len(), 201);

    let ab = merged(&a.sketch(), &b.sketch());
    let reversed = merged(&b.sketch(), &a.sketch());
    let together = fold(&[b, a]);
    assert_eq!(ab, reversed);
    assert_eq!(ab, together);
    assert_eq!(bytes(&ab), bytes(&together));

    let folded = &ab.schema().properties["wide"];
    assert!(folded.properties.is_empty() && folded.required.is_empty());
    let values = folded.additional_properties.as_deref().unwrap();
    assert_eq!(values.stats.present, 402);
    assert_eq!(values.stats.types.integer, 400);
    assert!(
        values.values.is_empty() && !values.stats.enum_candidate,
        "a folded value has no name, so it is not enum-like"
    );

    // Once folded, a node stays folded: a later name is folded in too.
    let more = merged(&ab, &Owned::body(json!({"wide": {"late": 1}})).sketch());
    let later = &more.schema().properties["wide"];
    assert!(later.properties.is_empty());
    assert_eq!(
        later
            .additional_properties
            .as_deref()
            .unwrap()
            .stats
            .present,
        403
    );

    // At the cap exactly, nothing folds.
    let at = fold(&[wide(0, PROPERTIES_CAP - 1)]).schema();
    assert_eq!(at.properties["wide"].properties.len(), PROPERTIES_CAP);
    assert!(at.properties["wide"].additional_properties.is_none());
}

#[test]
fn a_map_by_hostname_or_by_token_keeps_none_of_its_keys() {
    let hosts = json!({"webhooks": {
        "api.mollie.com": {"ok": true},
        "status.example.io": {"ok": false},
        "hooks.slack.com": {"ok": true}
    }});
    let tokens = json!({"sessions": {
        "Xk9mQ2pL7vR4tZ8wN3bY": {"user": 1},
        "a8fk3qz9lm2x7yp4nr": {"user": 2},
        "q7GdW2kTn5ZbR8yHs4Lc": {"user": 3}
    }});
    let sketch = infer(
        [Response::with_body(&hosts), Response::with_body(&tokens)],
        &OPTIONS,
    );
    let written = String::from_utf8(bytes(&sketch)).unwrap();
    for key in [
        "api.mollie.com",
        "example.io",
        "slack",
        "Xk9mQ2pL7vR4tZ8wN3bY",
        "a8fk3qz9lm2x7yp4nr",
        "q7GdW2kTn5ZbR8yHs4Lc",
    ] {
        assert!(!written.contains(key), "{key:?} reached the shape");
    }
    let schema = sketch.schema();
    for (map, field) in [("webhooks", "ok"), ("sessions", "user")] {
        let map = &schema.properties[map];
        assert!(map.properties.is_empty());
        let entry = map.additional_properties.as_deref().unwrap();
        assert_eq!(entry.properties[field].stats.present, 3);
    }
}

/// Bodies with a map by username: four bodies of five users each, no user
/// twice, beside a record whose names come back every time.
fn by_username() -> Vec<Owned> {
    USERNAMES
        .chunks(5)
        .take(4)
        .map(|users| {
            let followers: Map<String, Value> = users
                .iter()
                .map(|user| ((*user).to_owned(), json!({"login": user, "since": 2026})))
                .collect();
            Owned::body(json!({
                "followers": followers,
                "account": {"login": "me", "plan": "free", "seats": 3, "two_factor": true,
                            "created_at": "2026-12-05", "email": null, "company": "x", "bio": ""}
            }))
        })
        .collect()
}

#[test]
fn a_map_by_username_folds_once_its_keys_come_and_go() {
    let bodies = by_username();
    let sketch = fold(&bodies);
    let written = String::from_utf8(bytes(&sketch)).unwrap();
    for user in USERNAMES.iter().take(20) {
        assert!(
            !written.contains(&format!("\"{user}\"")),
            "{user:?} reached the shape"
        );
    }
    let schema = sketch.schema();
    let followers = &schema.properties["followers"];
    assert!(followers.properties.is_empty());
    let entry = followers.additional_properties.as_deref().unwrap();
    assert_eq!((entry.stats.seen, entry.stats.present), (20, 20));
    assert_eq!(
        entry.required.iter().collect::<Vec<_>>(),
        ["login", "since"]
    );

    // A record with eight names that come back every time is no map.
    let account = &schema.properties["account"];
    assert_eq!(account.properties.len(), 8);
    assert!(account.additional_properties.is_none());

    // Every order and every grouping folds it the same way.
    let reversed: Vec<Owned> = bodies.iter().rev().cloned().collect();
    assert_eq!(bytes(&fold(&reversed)), bytes(&sketch));
    let halves = merged(&fold(&bodies[2..]), &fold(&bodies[..2]));
    assert_eq!(halves, sketch);

    // Seen once, a map by username cannot be told from a record by its
    // keys or by their behaviour: SPEC 3.5 says so.
    let once = fold(&bodies[..1]).schema();
    assert_eq!(once.properties["followers"].properties.len(), 5);
}
