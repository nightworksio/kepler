//! Shape inference, merge and path templating (SPEC 3.5), and the diff
//! with its classification (SPEC 2.1, 3.6).
//!
//! Inference (TODO S3.1) turns the responses of one endpoint and status
//! class into a [`kepler_model::Shape`]. Each response becomes a [`Sketch`],
//! sketches merge, and a sketch is finished into a shape:
//!
//! ```
//! use kepler_shapes::{Options, Response, infer};
//! use lunarlight_redact::Redactor;
//! use serde_json::json;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let options = Options::new(Redactor::builder().build()?).enum_like(["status"]);
//! let paid = json!({"id": "tr_WDqYK6vllg", "status": "paid", "paidAt": "2026-12-05T05:00:00Z"});
//! let open = json!({"id": "tr_7UhSN1zuXS", "status": "open", "paidAt": null});
//! let sketch = infer([Response::with_body(&paid), Response::with_body(&open)], &options);
//!
//! let schema = sketch.schema();
//! let paid_at = &schema.properties["paidAt"];
//! assert_eq!((paid_at.stats.present, paid_at.stats.null), (2, 1));
//! assert_eq!(paid_at.format, Some(kepler_model::Format::DateTime));
//! assert_eq!(schema.properties["status"].values.len(), 2);
//! # Ok(())
//! # }
//! ```
//!
//! What a shape keeps follows SPEC 3.5, and where SPEC leaves a choice the
//! code makes it here:
//!
//! - **Merge.** [`Sketch::merge`] is commutative and associative with an
//!   identity, so observations give the same shape in any order. Merging a
//!   sketch with itself doubles its counts and changes nothing else. The
//!   laws are on [`Sketch`].
//! - **Absent and null.** `present` counts a node's values, null or not, and
//!   `null` its nulls. `seen` is how often it could have been there: the
//!   objects it is a property of, the items of its array, the entries of
//!   its map, or the responses, for the root.
//! - **Cardinality** is merged from sets of value fingerprints, capped, and
//!   only the count is written: see the `Distinct` sketch in `node.rs`.
//! - **Formats** are [`guess_format`]'s, and a node has one only when every
//!   non-empty string it held had it.
//! - **Enum candidates.** A node is one when the configuration marks it
//!   enum-like ([`Options::enum_like`]), or when every non-null value is a
//!   string or an integer, there are at least 20 of them and at most 12 are
//!   distinct. Values are kept only for the first kind, after `redact`, and
//!   at most [`kepler_model::ENUM_VALUES_CAP`] of them.
//! - **Keys.** Only a key that [`is_field_name`] accepts is written into a
//!   shape, as a property's name: spelled as a name, not [`id_like`], with
//!   no format, not a hostname, not token-shaped, and left alone by
//!   `redact`. The values under every other key are modelled together under
//!   `additionalProperties`, and the key is not kept, so a map keyed by
//!   addresses, URLs, hosts, dates or tokens never puts them on disk. Keys
//!   spelled as names (usernames) are caught by behaviour: an object with
//!   more than [`PROPERTIES_CAP`](kepler_model::PROPERTIES_CAP) names over
//!   all its observations is folded into `additionalProperties` whole, and
//!   so is one whose names are at least [`MAP_MIN_NAMES`] and mostly rare.
//!
//! This crate is part of the core: it reaches no runtime, no network and no
//! filesystem, reads no clock and draws no random number, and it builds for
//! `wasm32-unknown-unknown` and `wasm32-wasip2` (AGENTS.md rule 4).

#![forbid(unsafe_code)]

mod format;
mod keys;
mod node;
mod options;
mod sketch;

pub use format::guess as guess_format;
pub use keys::{MAX_FIELD_NAME, TLDS, id_like, is_field_name};
pub use options::Options;
pub use sketch::{Response, Sketch, infer, is_rate_limit_header};

/// The fewest names an object needs before its names' behaviour can make it
/// a map: fewer, and a record with a few optional fields would read as one.
pub const MAP_MIN_NAMES: usize = 8;
