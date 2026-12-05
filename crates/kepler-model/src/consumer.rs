//! Consumers: the code that depends on an endpoint (SPEC 2).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Code that depends on an endpoint: a repository and a path in it, and a
/// symbol when one is known.
///
/// Which endpoints a consumer uses is the configuration's (`uses` in
/// `[[consumer]]`) or the cassettes'; a finding lists the consumers it
/// affects, and this is how it names them.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Consumer {
    /// The repository, `owner/name`, e.g. `conversiemeester/euclid`.
    pub repo: String,
    /// A path in the repository, or a glob over paths, e.g.
    /// `packages/integrations/checkout-*/src`.
    pub path: String,
    /// The function, type or module in it, when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    /// How Kepler knows of it.
    pub origin: Origin,
}

/// How Kepler knows of a consumer (SPEC 2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Declared in the configuration.
    Declared,
    /// Found from the test cassettes that hold the endpoint.
    Discovered,
}
