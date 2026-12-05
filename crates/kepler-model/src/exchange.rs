//! A reference to one recorded exchange (SPEC 2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where one exchange is kept: a request and its response, scrubbed, in a
/// `lunarlight-cassette` file in the store.
///
/// The model holds only the reference, never the exchange: reading the
/// cassette is the store's, and this crate has no Lunarlight dependency. A
/// cassette rotates out of the store after three months (SPEC 3.8), so a
/// reference may outlive what it names; it is evidence, never needed to
/// read the finding that carries it.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ExchangeRef {
    /// The cassette's path from the store's root, written with `/`, e.g.
    /// `cassettes/mollie/2026-12/20261205T050000Z.json`.
    pub cassette: String,
    /// The exchange's index in the cassette's `exchanges`, from zero.
    pub index: u32,
}
