//! A mergeable summary of the responses of one endpoint and status class,
//! and the [`Shape`] it is finished into.

use std::collections::{BTreeMap, BTreeSet};

use kepler_model::{Endpoint, Node, Shape, StatusClass, VendorId};
use serde_json::Value;

use crate::node::NodeSketch;
use crate::options::Options;

/// One response, as inference reads it: its body, when it had a JSON one,
/// its `Content-Type`, and the names of its headers.
///
/// Header values are never read. A body should already have been through
/// `redact`, as everything captured is (SPEC 3.9); only the values of an
/// enum-like field are kept, and those are redacted again here.
#[derive(Debug, Clone, Copy, Default)]
pub struct Response<'a> {
    /// The body, parsed; `None` when there was none, or it was not JSON.
    pub body: Option<&'a Value>,
    /// The `Content-Type` header's value, parameters and all.
    pub content_type: Option<&'a str>,
    /// The names of the response's headers, in any case.
    pub header_names: &'a [&'a str],
}

impl<'a> Response<'a> {
    /// A response of which only the body is known.
    #[must_use]
    pub const fn with_body(body: &'a Value) -> Self {
        Self {
            body: Some(body),
            content_type: None,
            header_names: &[],
        }
    }
}

/// What has been learned from a set of responses of one endpoint and status
/// class: the shape before it is written, in a form that merges.
///
/// [`Sketch::observe`] makes the sketch of one response, and
/// [`Sketch::merge`] the sketch of two sets from theirs. [`Sketch::add`] and
/// [`infer`] fold responses in, with the same result as merging their
/// sketches. [`Sketch::shape`] finishes it.
///
/// # The laws
///
/// Sketches under [`Sketch::merge`] form a commutative monoid, with
/// [`Sketch::new`] as its identity: for every `a`, `b` and `c`,
///
/// - `merge(a, b) == merge(b, a)`,
/// - `merge(merge(a, b), c) == merge(a, merge(b, c))`,
/// - `merge(Sketch::new(), a) == a`,
///
/// with `==` the equality of whole sketches, every count and every set of
/// fingerprints included. So the responses of a set may be folded in any
/// order and grouping and give the same sketch, and the same [`Shape`]:
/// byte for byte, once written (AGENTS.md rule 3).
///
/// A sketch counts, so merging a sketch with itself is not the sketch: it
/// sees everything twice. What holds instead is that
///
/// - `merge(a, a)` is `a` with every count doubled and nothing else changed:
///   the same types, properties, items and `additionalProperties`, the same
///   fingerprints, format votes, enum values, media types and header names.
///
/// Finished, `merge(a, a)` therefore has `a`'s types, properties,
/// `required`, format, cardinality and `enum` values, with every count
/// doubled. Only `enum_candidate` may differ, and only from `false` to
/// `true`: a node with 10 samples has 20 once they are counted twice, and
/// SPEC 3.5 asks for 20.
///
/// The tests of this module hold each law under proptest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sketch {
    responses: u64,
    media_types: BTreeMap<String, u64>,
    rate_limit_headers: BTreeSet<String>,
    body: NodeSketch,
}

impl Sketch {
    /// The sketch of no response: the identity of [`Sketch::merge`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The sketch of one response.
    #[must_use]
    pub fn observe(response: &Response<'_>, options: &Options) -> Self {
        let mut sketch = Self::new();
        sketch.add(response, options);
        sketch
    }

    /// Counts one more response in: the same as merging its
    /// [`Sketch::observe`], without building it first.
    pub fn add(&mut self, response: &Response<'_>, options: &Options) {
        self.responses = self.responses.saturating_add(1);
        if let Some(media_type) = response.content_type.and_then(media_type) {
            let count = self.media_types.entry(media_type).or_default();
            *count = count.saturating_add(1);
        }
        self.rate_limit_headers.extend(
            response
                .header_names
                .iter()
                .filter(|name| is_rate_limit_header(name))
                .map(|name| name.to_ascii_lowercase()),
        );
        if let Some(body) = response.body {
            self.body.observe(body, None, options);
        }
    }

    /// Merges `other` into this sketch: afterwards it is the sketch of both
    /// sets of responses.
    pub fn merge(&mut self, other: &Self) {
        self.responses = self.responses.saturating_add(other.responses);
        for (media_type, count) in &other.media_types {
            let mine = self.media_types.entry(media_type.clone()).or_default();
            *mine = mine.saturating_add(*count);
        }
        self.rate_limit_headers
            .extend(other.rate_limit_headers.iter().cloned());
        self.body.merge(&other.body);
    }

    /// How many responses the sketch is of.
    #[must_use]
    pub const fn responses(&self) -> u64 {
        self.responses
    }

    /// The schema of the bodies: the root node, `seen` once for every
    /// response and `present` once for every body.
    #[must_use]
    pub fn schema(&self) -> Node {
        self.body.node(self.responses)
    }

    /// The shape of `vendor`'s `endpoint` and `status_class` that these
    /// responses make.
    #[must_use]
    pub fn shape(&self, vendor: VendorId, endpoint: Endpoint, status_class: StatusClass) -> Shape {
        Shape {
            vendor,
            endpoint,
            status_class,
            media_types: self.media_types.clone(),
            rate_limit_headers: self.rate_limit_headers.clone(),
            schema: self.schema(),
        }
    }

    /// The same sketch with every count doubled: what `merge(a, a)` equals.
    #[cfg(test)]
    pub(crate) fn doubled(&self) -> Self {
        Self {
            responses: self.responses.saturating_mul(2),
            media_types: self
                .media_types
                .iter()
                .map(|(media_type, count)| (media_type.clone(), count.saturating_mul(2)))
                .collect(),
            rate_limit_headers: self.rate_limit_headers.clone(),
            body: self.body.doubled(),
        }
    }

    /// How many times the body was there.
    #[cfg(test)]
    pub(crate) const fn bodies(&self) -> u64 {
        self.body.present()
    }
}

impl Extend<Self> for Sketch {
    fn extend<I: IntoIterator<Item = Self>>(&mut self, sketches: I) {
        for sketch in sketches {
            self.merge(&sketch);
        }
    }
}

impl FromIterator<Self> for Sketch {
    fn from_iter<I: IntoIterator<Item = Self>>(sketches: I) -> Self {
        let mut sketch = Self::new();
        sketch.extend(sketches);
        sketch
    }
}

/// The sketch of `responses`: each counted in with [`Sketch::add`].
#[must_use]
pub fn infer<'a, I>(responses: I, options: &Options) -> Sketch
where
    I: IntoIterator<Item = Response<'a>>,
{
    let mut sketch = Sketch::new();
    for response in responses {
        sketch.add(&response, options);
    }
    sketch
}

/// The media type of a `Content-Type`: without its parameters, trimmed and
/// in lowercase, or `None` when nothing is left.
fn media_type(content_type: &str) -> Option<String> {
    let media_type = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    (!media_type.is_empty()).then_some(media_type)
}

/// Whether a header's name is one of a rate limit's: it has `ratelimit` or
/// `rate-limit` in it, in any case (`X-RateLimit-Remaining`,
/// `RateLimit-Policy`, `X-Rate-Limit-Reset`), or it is `Retry-After`.
#[must_use]
pub fn is_rate_limit_header(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.contains("ratelimit") || name.contains("rate-limit") || name == "retry-after"
}

#[cfg(test)]
mod tests;
