//! What is kept of one node while its observations are merged, and the
//! [`Node`] it is finished into.
//!
//! Every part of a [`NodeSketch`] merges as a commutative monoid: counts
//! add, sets unite, and the rest are lattices with an absorbing top
//! ([`Distinct::Many`], [`Vote::Mixed`], [`Literals::Overflow`]). A sketch
//! is therefore the same whatever order and grouping its observations were
//! merged in, and so is the node finished from it.
//!
//! What a node needs that depends on more than one observation (whether a
//! property is required, the format, whether it is an enum candidate) is
//! decided only when it is finished, from the merged counts.
//!
//! One decision is made while merging: an object with more than
//! `PROPERTIES_CAP` names is folded, its properties merged into
//! `additionalProperties` for good. Whether a node is folded is a function
//! of the set of names its observations had (folded exactly when that set
//! is larger than the cap), and folding is a merge, so this too is the same
//! in any order and grouping.

use std::collections::{BTreeMap, BTreeSet};

use kepler_model::{
    CARDINALITY_CAP, ENUM_MAX_CARDINALITY, ENUM_MIN_SAMPLES, ENUM_VALUES_CAP, Format, JsonType,
    Literal, Node, PROPERTIES_CAP, Stats, TypeCounts, TypeSet,
};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};

use crate::options::Options;
use crate::{MAP_MIN_NAMES, format};

/// What is kept of one node of the schema across its observations.
///
/// `seen` is not kept: it is the count of the node's parent (its objects,
/// for a property), handed in when the node is finished, so a property that
/// one side of a merge never saw needs no correction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NodeSketch {
    present: u64,
    null: u64,
    types: TypeCounts,
    distinct: Distinct,
    format: Vote,
    enum_like: bool,
    literals: Literals,
    properties: BTreeMap<String, NodeSketch>,
    /// Whether the object had more than `PROPERTIES_CAP` names, so that
    /// `properties` is empty and every value is under `additional`.
    folded: bool,
    additional: Option<Box<NodeSketch>>,
    items: Option<Box<NodeSketch>>,
}

impl NodeSketch {
    /// Counts `value` into this node. `key` is the property's name when the
    /// configuration marks it enum-like.
    pub(crate) fn observe(&mut self, value: &Value, key: Option<&str>, options: &Options) {
        self.present = self.present.saturating_add(1);
        if key.is_some() && !value.is_array() {
            self.enum_like = true;
        }
        let types = &mut self.types;
        match value {
            Value::Null => self.null = self.null.saturating_add(1),
            Value::Bool(_) => types.boolean = types.boolean.saturating_add(1),
            Value::Number(number) if is_integer(number) => {
                types.integer = types.integer.saturating_add(1);
            }
            Value::Number(_) => types.number = types.number.saturating_add(1),
            Value::String(text) => {
                types.string = types.string.saturating_add(1);
                // An empty string often stands for "none", and has no
                // format to vote for.
                if !text.is_empty() {
                    self.format.merge(Vote::of(text));
                }
            }
            Value::Array(items) => {
                types.array = types.array.saturating_add(1);
                for item in items {
                    self.items
                        .get_or_insert_default()
                        .observe(item, key, options);
                }
            }
            Value::Object(fields) => {
                types.object = types.object.saturating_add(1);
                for (name, field) in fields {
                    if self.folded || !options.field_name(name) {
                        self.additional
                            .get_or_insert_default()
                            .observe(field, None, options);
                    } else {
                        self.properties.entry(name.clone()).or_default().observe(
                            field,
                            options.enum_key(name),
                            options,
                        );
                    }
                }
                self.fold_over_the_cap();
            }
        }
        if let Some(fingerprint) = fingerprint(value) {
            self.distinct.insert(fingerprint);
        }
        if let Some(key) = key
            && let Some(literal) = literal(key, value, options)
        {
            self.literals.merge(&Literals::one(literal));
        }
    }

    /// Merges `other` into this node.
    pub(crate) fn merge(&mut self, other: &Self) {
        self.present = self.present.saturating_add(other.present);
        self.null = self.null.saturating_add(other.null);
        add_types(&mut self.types, &other.types);
        self.distinct.merge(&other.distinct);
        self.format.merge(other.format);
        self.enum_like |= other.enum_like;
        self.literals.merge(&other.literals);
        for (name, node) in &other.properties {
            match self.properties.get_mut(name) {
                Some(mine) => mine.merge(node),
                None => {
                    self.properties.insert(name.clone(), node.clone());
                }
            }
        }
        self.folded |= other.folded;
        merge_child(&mut self.additional, other.additional.as_deref());
        merge_child(&mut self.items, other.items.as_deref());
        self.fold_over_the_cap();
    }

    /// Folds the node when it is folded or has more than `PROPERTIES_CAP`
    /// names: every property's sketch is merged into `additional`, as if
    /// its values had been observed there.
    ///
    /// A value observed under `additional` has no name, so it is never
    /// enum-like; a property's sketch forgets that it was before it is
    /// merged in, and the result is the sketch those values would have made
    /// had they been observed there from the start.
    fn fold_over_the_cap(&mut self) {
        if !self.folded && self.properties.len() <= PROPERTIES_CAP {
            return;
        }
        self.folded = true;
        for (_, mut property) in std::mem::take(&mut self.properties) {
            property.forget_enum_like();
            merge_child(&mut self.additional, Some(&property));
        }
    }

    /// Clears what observing under an enum-like name adds: the flag and the
    /// values, on the node and down the items of its arrays, which inherit
    /// the name. The node's own properties have names of their own, and
    /// keep what they had.
    fn forget_enum_like(&mut self) {
        self.enum_like = false;
        self.literals = Literals::default();
        if let Some(items) = &mut self.items {
            items.forget_enum_like();
        }
    }

    /// How many times the node was there.
    #[cfg(test)]
    pub(crate) const fn present(&self) -> u64 {
        self.present
    }

    /// The node this sketch finishes into, `seen` being how many times it
    /// could have been there.
    pub(crate) fn node(&self, seen: u64) -> Node {
        if self.reads_as_a_map() {
            let mut map = self.clone();
            map.folded = true;
            map.fold_over_the_cap();
            return map.node(seen);
        }
        let objects = self.types.object;
        let required = self
            .properties
            .iter()
            .filter(|(_, property)| property.present == objects)
            .map(|(name, _)| name.clone())
            .collect();
        let values = match (&self.literals, self.enum_like) {
            (Literals::Kept(values), true) => values.clone(),
            _ => BTreeSet::new(),
        };
        Node {
            types: self.type_set(),
            properties: self
                .properties
                .iter()
                .map(|(name, property)| (name.clone(), property.node(objects)))
                .collect(),
            required,
            additional_properties: self
                .additional
                .as_ref()
                .map(|additional| Box::new(additional.node(additional.present))),
            items: self
                .items
                .as_ref()
                .map(|items| Box::new(items.node(items.present))),
            values,
            format: self.format.agreed(),
            stats: Stats {
                seen,
                present: self.present,
                null: self.null,
                types: self.types,
                cardinality: self.distinct.count(),
                enum_candidate: self.enum_like || self.looks_like_an_enum(),
            },
        }
    }

    /// Whether the object's names behave as a map's keys do (SPEC 3.5):
    /// at least [`MAP_MIN_NAMES`] of them, and more than half rare, present
    /// in at most half of the objects. A record's names come back in most
    /// of its objects; the keys of a map by username, by token or by
    /// anything else spelled as a name come and go.
    ///
    /// It is decided when the node is finished, from the merged counts, so
    /// it cannot depend on order or grouping. It reads ratios only, so a
    /// sketch merged with itself reads the same. A map whose keys come back
    /// every time, or that was seen once, cannot be told from a record this
    /// way.
    fn reads_as_a_map(&self) -> bool {
        let objects = self.types.object;
        let names = self.properties.len();
        let rare = self
            .properties
            .values()
            .filter(|property| property.present.saturating_mul(2) <= objects)
            .count();
        !self.folded && names >= MAP_MIN_NAMES && rare * 2 > names
    }

    /// The types seen, `null` among them.
    fn type_set(&self) -> TypeSet {
        let TypeCounts {
            boolean,
            integer,
            number,
            string,
            array,
            object,
        } = self.types;
        [
            (self.null, JsonType::Null),
            (boolean, JsonType::Boolean),
            (integer, JsonType::Integer),
            (number, JsonType::Number),
            (string, JsonType::String),
            (array, JsonType::Array),
            (object, JsonType::Object),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(_, kind)| kind)
        .collect()
    }

    /// SPEC 3.5's enum candidate without the configuration: every non-null
    /// value a string or an integer, at least `ENUM_MIN_SAMPLES` of them,
    /// and at most `ENUM_MAX_CARDINALITY` distinct. A boolean is left out:
    /// it has two values whatever it means.
    fn looks_like_an_enum(&self) -> bool {
        let TypeCounts {
            boolean,
            integer,
            number,
            string,
            array,
            object,
        } = self.types;
        let others = [boolean, number, array, object];
        others.iter().all(|count| *count == 0)
            && integer.saturating_add(string) >= ENUM_MIN_SAMPLES
            && self.distinct.count() <= ENUM_MAX_CARDINALITY
    }

    /// The same sketch with every count doubled and every set as it is:
    /// what `merge(a, a)` must equal.
    #[cfg(test)]
    pub(crate) fn doubled(&self) -> Self {
        let twice = |count: u64| count.saturating_mul(2);
        let TypeCounts {
            boolean,
            integer,
            number,
            string,
            array,
            object,
        } = self.types;
        Self {
            present: twice(self.present),
            null: twice(self.null),
            types: TypeCounts {
                boolean: twice(boolean),
                integer: twice(integer),
                number: twice(number),
                string: twice(string),
                array: twice(array),
                object: twice(object),
            },
            properties: self
                .properties
                .iter()
                .map(|(name, node)| (name.clone(), node.doubled()))
                .collect(),
            additional: self
                .additional
                .as_ref()
                .map(|node| Box::new(node.doubled())),
            items: self.items.as_ref().map(|node| Box::new(node.doubled())),
            ..self.clone()
        }
    }
}

fn add_types(mine: &mut TypeCounts, other: &TypeCounts) {
    mine.boolean = mine.boolean.saturating_add(other.boolean);
    mine.integer = mine.integer.saturating_add(other.integer);
    mine.number = mine.number.saturating_add(other.number);
    mine.string = mine.string.saturating_add(other.string);
    mine.array = mine.array.saturating_add(other.array);
    mine.object = mine.object.saturating_add(other.object);
}

fn merge_child(mine: &mut Option<Box<NodeSketch>>, other: Option<&NodeSketch>) {
    if let Some(other) = other {
        match mine {
            Some(node) => node.merge(other),
            None => *mine = Some(Box::new(other.clone())),
        }
    }
}

/// Whether `number` is written without a fraction or an exponent, which is
/// how `serde_json` reads it into an integer.
fn is_integer(number: &Number) -> bool {
    number.is_i64() || number.is_u64()
}

/// The distinct values of a node, kept as fingerprints and never as values,
/// up to `CARDINALITY_CAP`.
///
/// A count alone cannot be merged: two fields of 3 distinct values each may
/// have 3 together, or 6. A set of fingerprints can, by union, and a union
/// does not care about order or grouping. Once it holds `CARDINALITY_CAP`
/// fingerprints every union with it does too, so it is dropped for
/// [`Distinct::Many`], which absorbs. So a node keeps at most 12 fingerprints
/// of 8 bytes, and only while it is being merged: the stored [`Node`] keeps
/// the count.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Distinct {
    /// Fewer than `CARDINALITY_CAP` distinct values, these.
    Few(BTreeSet<u64>),
    /// At least `CARDINALITY_CAP`.
    Many,
}

impl Default for Distinct {
    fn default() -> Self {
        Self::Few(BTreeSet::new())
    }
}

impl Distinct {
    /// Merges the set of one fingerprint, without building it.
    fn insert(&mut self, fingerprint: u64) {
        if let Self::Few(mine) = self {
            mine.insert(fingerprint);
            self.saturate();
        }
    }

    fn merge(&mut self, other: &Self) {
        let Self::Few(mine) = self else {
            return;
        };
        let Self::Few(theirs) = other else {
            *self = Self::Many;
            return;
        };
        mine.extend(theirs);
        self.saturate();
    }

    /// Becomes [`Distinct::Many`] once the set reaches the cap.
    fn saturate(&mut self) {
        if self.count() >= CARDINALITY_CAP {
            *self = Self::Many;
        }
    }

    fn count(&self) -> u64 {
        match self {
            Self::Few(fingerprints) => u64::try_from(fingerprints.len()).unwrap_or(u64::MAX),
            Self::Many => CARDINALITY_CAP,
        }
    }
}

/// The fingerprint of a scalar: the first 8 bytes, big-endian, of the
/// SHA-256 of a tag and the value's bytes. `b` and `0` or `1` for a
/// boolean, `i` and the decimal digits for an integer, `f` and the eight
/// bytes of the IEEE 754 double, big-endian, for another number, `s` and
/// the UTF-8 for a string. The tag keeps `1`, `"1"` and `1.0` apart. A null,
/// an array or an object has none: `null` is counted on its own, and
/// cardinality is about values.
///
/// Written out so a port (SPEC 7.5) computes the same fingerprints. With at
/// most 13 fingerprints in a set, 64 bits make a collision negligible.
fn fingerprint(value: &Value) -> Option<u64> {
    let mut hash = Sha256::new();
    match value {
        Value::Bool(flag) => {
            hash.update(b"b");
            hash.update([u8::from(*flag)]);
        }
        Value::Number(number) if is_integer(number) => {
            hash.update(b"i");
            hash.update(number.to_string().as_bytes());
        }
        Value::Number(number) => {
            hash.update(b"f");
            hash.update(number.as_f64().unwrap_or_default().to_bits().to_be_bytes());
        }
        Value::String(text) => {
            hash.update(b"s");
            hash.update(text.as_bytes());
        }
        Value::Null | Value::Array(_) | Value::Object(_) => return None,
    }
    let digest = hash.finalize();
    let mut first = [0_u8; 8];
    for (byte, digested) in first.iter_mut().zip(digest.iter()) {
        *byte = *digested;
    }
    Some(u64::from_be_bytes(first))
}

/// The value of an enum-like field, as it is kept: a string, or an integer
/// that fits an `i64`, after `redact`.
///
/// The value is redacted under its own key, so a rule by key applies as
/// well as the rules over text. What the redactor leaves is kept; what it
/// replaces is kept as its marker, so a value that was a credential shows as
/// redacted rather than vanishing.
fn literal(key: &str, value: &Value, options: &Options) -> Option<Literal> {
    let keepable = match value {
        Value::String(_) => true,
        Value::Number(number) => number.is_i64(),
        _ => false,
    };
    if !keepable {
        return None;
    }
    let mut wrapped = Value::Object(Map::from_iter([(key.to_owned(), value.clone())]));
    options.redactor().value(&mut wrapped);
    match wrapped.get(key)? {
        Value::String(text) => Some(Literal::String(text.clone())),
        Value::Number(number) => number.as_i64().map(Literal::Integer),
        _ => None,
    }
}

/// The format a node's strings agree on: none yet, one, or several.
///
/// Every non-empty string votes for the format it has, or for none. The
/// node's format is the one every vote named; a string of another format, or
/// of none, makes it [`Vote::Mixed`], which absorbs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Vote {
    /// No string has voted.
    #[default]
    Unvoted,
    /// Every string had this format.
    One(Format),
    /// Two strings differed, or one had no format.
    Mixed,
}

impl Vote {
    fn of(text: &str) -> Self {
        format::guess(text).map_or(Self::Mixed, Self::One)
    }

    fn merge(&mut self, other: Self) {
        *self = match (*self, other) {
            (Self::Unvoted, vote) | (vote, Self::Unvoted) => vote,
            (Self::One(mine), Self::One(theirs)) if mine == theirs => Self::One(mine),
            _ => Self::Mixed,
        };
    }

    const fn agreed(self) -> Option<Format> {
        match self {
            Self::One(format) => Some(format),
            Self::Unvoted | Self::Mixed => None,
        }
    }
}

/// The values of an enum-like field, after `redact`, up to
/// [`ENUM_VALUES_CAP`].
///
/// A field the configuration marks enum-like with more distinct values than
/// that is not an enum, and its values would be a list of ids in the store,
/// so none is kept: [`Literals::Overflow`] absorbs. Since a part that
/// overflowed held more values than the cap alone, the whole overflows
/// exactly when the union of every part's values does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Literals {
    /// At most `ENUM_VALUES_CAP` values, these.
    Kept(BTreeSet<Literal>),
    /// More than `ENUM_VALUES_CAP`.
    Overflow,
}

impl Default for Literals {
    fn default() -> Self {
        Self::Kept(BTreeSet::new())
    }
}

impl Literals {
    fn one(literal: Literal) -> Self {
        Self::Kept(BTreeSet::from([literal]))
    }

    fn merge(&mut self, other: &Self) {
        let Self::Kept(mine) = self else {
            return;
        };
        let Self::Kept(theirs) = other else {
            *self = Self::Overflow;
            return;
        };
        mine.extend(theirs.iter().cloned());
        if mine.len() > ENUM_VALUES_CAP {
            *self = Self::Overflow;
        }
    }
}
