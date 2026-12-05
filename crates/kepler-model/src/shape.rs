//! Shapes: the learned schema of one endpoint and status class, with what
//! was observed of each node (SPEC 3.5).
//!
//! A [`Shape`] is the file `.kepler/shapes/<vendor>/<METHOD> <template>/
//! <status-class>.json`. Its `schema` is a JSON Schema 2020-12 subset
//! (`type`, `properties`, `required`, `additionalProperties`, `items`,
//! `enum`, `format`), and each node carries its statistics under
//! `x-kepler`. Every count is an integer and every map is ordered by its
//! keys, so the same observations always give the same bytes (AGENTS.md
//! rule 3). Inferring and merging shapes is `kepler-shapes`'s; this is what
//! they are.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::endpoint::{Endpoint, StatusClass};
use crate::name::VendorId;

/// The most distinct values an enum candidate may have (SPEC 3.5).
pub const ENUM_MAX_CARDINALITY: u64 = 12;

/// The fewest samples a field needs before its cardinality makes it an enum
/// candidate (SPEC 3.5).
pub const ENUM_MIN_SAMPLES: u64 = 20;

/// Where the count of distinct values stops (SPEC 3.5: "value cardinality
/// (capped)"). One more than [`ENUM_MAX_CARDINALITY`], the least that still
/// tells "at most 12" from "more than 12"; a count at the cap means "at
/// least this many".
pub const CARDINALITY_CAP: u64 = ENUM_MAX_CARDINALITY + 1;

/// The most values a shape keeps for a field the configuration marks
/// enum-like. A field with more is not an enum, and its values would be a
/// list of ids in the store, so then it keeps none: its `enum` is left out,
/// and its cardinality stands at [`CARDINALITY_CAP`].
pub const ENUM_VALUES_CAP: usize = 64;

/// The most named properties a node keeps. An object seen with more names
/// than this, across all its observations, is a map whatever its keys look
/// like: every one of its values is then under `additionalProperties`, and
/// no name is kept. That bounds a shape, and keeps out the keys of a map no
/// rule recognised.
pub const PROPERTIES_CAP: usize = 256;

/// The learned shape of one endpoint and status class.
///
/// Besides the schema of the body, it keeps the two facts of a response
/// that SPEC 2.1 calls drift when they change and that are not in a body:
/// its media types and its rate-limit headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Shape {
    /// The vendor, as in the file's path.
    pub vendor: VendorId,
    /// The endpoint, as in the file's path.
    pub endpoint: Endpoint,
    /// The status class, as in the file's name.
    pub status_class: StatusClass,
    /// How many responses carried each media type of `Content-Type`,
    /// without its parameters and in lowercase, e.g. `application/json`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub media_types: BTreeMap<String, u64>,
    /// The names of the rate-limit headers seen, in lowercase, e.g.
    /// `x-ratelimit-remaining`. Names only, never their values.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub rate_limit_headers: BTreeSet<String>,
    /// The schema of the body.
    pub schema: Node,
}

/// One node of a shape's schema: a JSON Schema 2020-12 subset with its
/// statistics under `x-kepler`.
///
/// No value is kept, except under `enum` on a field the configuration marks
/// enum-like, and those have been through `redact` first (SPEC 3.5).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Node {
    /// The types seen, `null` among them when the node was null: a field is
    /// nullable through a type array, not a keyword of its own. Absent when
    /// no value was seen.
    #[serde(rename = "type", default, skip_serializing_if = "TypeSet::is_empty")]
    pub types: TypeSet,
    /// The properties of an object, by name: only keys that look like a
    /// field's name, and at most 256 of them (`PROPERTIES_CAP`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub properties: BTreeMap<String, Node>,
    /// The properties present every time the object was.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub required: BTreeSet<String>,
    /// The values under the keys that are data rather than a field's name
    /// (ids, addresses, dates, credentials), or under every key of an
    /// object with more than `PROPERTIES_CAP` names (SPEC 3.5). Those keys
    /// are never kept.
    #[serde(
        rename = "additionalProperties",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_properties: Option<Box<Node>>,
    /// Every item of an array, merged into one node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<Node>>,
    /// The values of an enum-like field, after `redact`: none when it had
    /// more than 64 (`ENUM_VALUES_CAP`).
    #[serde(rename = "enum", default, skip_serializing_if = "BTreeSet::is_empty")]
    pub values: BTreeSet<Literal>,
    /// The format the string values were guessed to have. Written as the
    /// schema's own `format` keyword and not repeated under `x-kepler`:
    /// 2020-12 reads a format it does not know as an annotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Format>,
    /// What was observed of the node.
    #[serde(rename = "x-kepler")]
    pub stats: Stats,
}

/// What was observed of one node (SPEC 3.5 `x-kepler`). Every number is a
/// count.
///
/// `present` is `null` plus the sum of `types`: absent and null are kept
/// apart, and a value is counted once, by its type.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stats {
    /// How many times the node could have been there: the times its object
    /// was seen, for a property; the items seen, for `items`; the entries
    /// seen, for `additionalProperties`; the responses, for the root.
    pub seen: u64,
    /// How many of those times it was there, null or not.
    pub present: u64,
    /// How many of those times it was `null`.
    pub null: u64,
    /// How many non-null values of each type it had.
    #[serde(default, skip_serializing_if = "TypeCounts::is_empty")]
    pub types: TypeCounts,
    /// How many distinct values it had, counted up to 13 (`CARDINALITY_CAP`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub cardinality: u64,
    /// Whether it looks like an enum: at most 12 distinct values over at
    /// least 20 samples (`ENUM_MAX_CARDINALITY`, `ENUM_MIN_SAMPLES`), or
    /// marked enum-like by the configuration.
    #[serde(default, skip_serializing_if = "is_default")]
    pub enum_candidate: bool,
}

/// How many values of each non-null JSON type a node had. A type that was
/// never seen is left out of the file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TypeCounts {
    /// `true` and `false`.
    #[serde(default, skip_serializing_if = "is_default")]
    pub boolean: u64,
    /// Numbers without a fraction or an exponent.
    #[serde(default, skip_serializing_if = "is_default")]
    pub integer: u64,
    /// Every other number.
    #[serde(default, skip_serializing_if = "is_default")]
    pub number: u64,
    /// Strings.
    #[serde(default, skip_serializing_if = "is_default")]
    pub string: u64,
    /// Arrays.
    #[serde(default, skip_serializing_if = "is_default")]
    pub array: u64,
    /// Objects.
    #[serde(default, skip_serializing_if = "is_default")]
    pub object: u64,
}

impl TypeCounts {
    /// Whether no value was counted.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Whether a count is zero or a flag is unset: what is left out of a file.
/// serde hands `skip_serializing_if` a reference.
fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// A JSON type, as JSON Schema names it.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum JsonType {
    /// `null`.
    Null,
    /// `true` or `false`.
    Boolean,
    /// A number without a fraction or an exponent.
    Integer,
    /// Any other number.
    Number,
    /// A string.
    String,
    /// An array.
    Array,
    /// An object.
    Object,
}

/// The types of a node: written as one type when there is one, and as a
/// type array otherwise, in a fixed order (`null` first).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeSet(BTreeSet<JsonType>);

impl TypeSet {
    /// No type.
    #[must_use]
    pub const fn new() -> Self {
        Self(BTreeSet::new())
    }

    /// Adds `kind`, and says whether it was new.
    pub fn insert(&mut self, kind: JsonType) -> bool {
        self.0.insert(kind)
    }

    /// Whether `kind` is one of the types.
    #[must_use]
    pub fn contains(&self, kind: JsonType) -> bool {
        self.0.contains(&kind)
    }

    /// Whether there is no type.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The types, in their order.
    pub fn iter(&self) -> impl Iterator<Item = JsonType> + '_ {
        self.0.iter().copied()
    }
}

impl FromIterator<JsonType> for TypeSet {
    fn from_iter<I: IntoIterator<Item = JsonType>>(kinds: I) -> Self {
        Self(kinds.into_iter().collect())
    }
}

/// How a `TypeSet` is written: JSON Schema's `type`, one name or an array
/// of names.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
enum TypeSetRepr {
    /// One type.
    One(JsonType),
    /// Several types, or none.
    Several(BTreeSet<JsonType>),
}

impl Serialize for TypeSet {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut kinds = self.0.iter();
        match (kinds.next(), kinds.next()) {
            (Some(one), None) => one.serialize(serializer),
            _ => self.0.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for TypeSet {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match TypeSetRepr::deserialize(deserializer)? {
            TypeSetRepr::One(kind) => Self(BTreeSet::from([kind])),
            TypeSetRepr::Several(kinds) => Self(kinds),
        })
    }
}

impl JsonSchema for TypeSet {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("TypeSet")
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        TypeSetRepr::json_schema(generator)
    }
}

/// A value of an enum-like field: an integer or a string. JSON Schema's
/// `enum` may hold any value, but an enum-like field is one of these two in
/// every API SPEC 1.1 names, and keeping to them keeps floats out of a
/// stored file.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(untagged)]
pub enum Literal {
    /// An integer, e.g. Discord's channel `type`.
    Integer(i64),
    /// A string, e.g. Mollie's payment `status`.
    String(String),
}

/// The format a node's string values were guessed to have (SPEC 3.5).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Format {
    /// RFC 3339 date and time.
    DateTime,
    /// RFC 3339 full date.
    Date,
    /// A UUID.
    Uuid,
    /// A URI.
    Uri,
    /// An email address.
    Email,
    /// A snowflake id: a 64-bit integer written as a string (Discord,
    /// Twitter).
    Snowflake,
    /// An ISO 4217 currency code.
    IsoCurrency,
    /// Something shaped like an IBAN.
    IbanShaped,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_type_is_written_alone_and_several_as_an_array() {
        let one: TypeSet = [JsonType::String].into_iter().collect();
        assert_eq!(serde_json::to_string(&one).unwrap(), "\"string\"");
        let two: TypeSet = [JsonType::String, JsonType::Null].into_iter().collect();
        assert_eq!(
            serde_json::to_string(&two).unwrap(),
            "[\"null\",\"string\"]"
        );
        assert_eq!(serde_json::from_str::<TypeSet>("\"string\"").unwrap(), one);
        assert_eq!(
            serde_json::from_str::<TypeSet>("[\"string\",\"null\",\"string\"]").unwrap(),
            two
        );
        assert_eq!(
            serde_json::from_str::<TypeSet>("[\"string\"]").unwrap(),
            one
        );
        assert!(serde_json::from_str::<TypeSet>("\"float\"").is_err());
    }

    #[test]
    fn an_empty_node_writes_only_its_statistics() {
        let node = Node::default();
        assert_eq!(
            serde_json::to_string(&node).unwrap(),
            r#"{"x-kepler":{"seen":0,"present":0,"null":0}}"#
        );
        assert_eq!(
            serde_json::from_str::<Node>(&serde_json::to_string(&node).unwrap()).unwrap(),
            node
        );
    }

    #[test]
    fn a_literal_is_an_integer_or_a_string_and_never_a_float() {
        let values: BTreeSet<Literal> = serde_json::from_str(r#"["paid", 3, "open", -1]"#).unwrap();
        assert_eq!(
            serde_json::to_string(&values).unwrap(),
            r#"[-1,3,"open","paid"]"#
        );
        assert!(serde_json::from_str::<Literal>("1.5").is_err());
        assert!(serde_json::from_str::<Literal>("true").is_err());
    }

    #[test]
    fn a_format_is_written_as_spec_3_5_names_it() {
        let names: Vec<String> = [
            Format::DateTime,
            Format::Date,
            Format::Uuid,
            Format::Uri,
            Format::Email,
            Format::Snowflake,
            Format::IsoCurrency,
            Format::IbanShaped,
        ]
        .iter()
        .map(|format| {
            serde_json::to_value(format)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect();
        assert_eq!(
            names,
            [
                "date-time",
                "date",
                "uuid",
                "uri",
                "email",
                "snowflake",
                "iso-currency",
                "iban-shaped"
            ]
        );
    }
}
