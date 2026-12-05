//! `kepler.toml` as it is written, before it is checked.
//!
//! Every key of SPEC 3.3 and no other (`deny_unknown_fields`), with the span
//! of each value that validation may refuse. Values with a rule of their own
//! (ids, URLs, endpoints, enums) are read as text here and checked in
//! `validate`, so one file reports all of its mistakes at once rather than
//! the first. Only `Deserialize` is derived: nothing here is printed or
//! written.

use std::collections::BTreeMap;

use serde::Deserialize;
use toml::Spanned;

/// The whole file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct File {
    pub(crate) kepler: Option<Settings>,
    #[serde(default)]
    pub(crate) vendor: Vec<Vendor>,
    #[serde(default)]
    pub(crate) consumer: Vec<Consumer>,
    #[serde(default)]
    pub(crate) import: Vec<Import>,
}

/// `[kepler]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    pub(crate) store: Option<Spanned<String>>,
    pub(crate) schedule: Option<Spanned<String>>,
}

/// `[[vendor]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Vendor {
    pub(crate) id: Spanned<String>,
    pub(crate) docs: Option<Spanned<String>>,
    #[serde(default)]
    pub(crate) surface: Vec<Surface>,
    #[serde(default)]
    pub(crate) endpoint: Vec<Endpoint>,
    #[serde(default)]
    pub(crate) probe: Vec<Probe>,
    #[serde(default)]
    pub(crate) signal: Vec<Signal>,
}

/// `[[vendor.surface]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Surface {
    pub(crate) id: Spanned<String>,
    pub(crate) base: Spanned<String>,
    pub(crate) environment: Spanned<String>,
    pub(crate) auth: Option<Auth>,
    #[serde(default)]
    pub(crate) internal: bool,
}

/// A surface's `auth`. The field `secret` is the *name* of a secret.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Auth {
    pub(crate) scheme: Spanned<String>,
    pub(crate) secret: Spanned<String>,
    pub(crate) header: Option<Spanned<String>>,
}

/// `[[vendor.endpoint]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Endpoint {
    pub(crate) path: Spanned<String>,
    pub(crate) method: Spanned<String>,
    #[serde(default)]
    pub(crate) enum_like: Vec<Spanned<String>>,
}

/// `[[vendor.probe]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Probe {
    pub(crate) surface: Spanned<String>,
    pub(crate) endpoint: Spanned<String>,
    pub(crate) params: Option<Spanned<BTreeMap<String, String>>>,
    #[serde(default)]
    pub(crate) query: BTreeMap<String, String>,
    pub(crate) every: Option<Spanned<String>>,
    pub(crate) mutating: Option<Spanned<bool>>,
}

/// `[[vendor.signal]]`: which keys belong to which kind is checked in
/// `validate`, so the error names the kind.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Signal {
    pub(crate) kind: Spanned<String>,
    pub(crate) url: Option<Spanned<String>>,
    pub(crate) select: Option<Spanned<String>>,
    pub(crate) registry: Option<Spanned<String>>,
    pub(crate) package: Option<Spanned<String>>,
}

/// `[[consumer]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Consumer {
    pub(crate) repo: Spanned<String>,
    pub(crate) path: Spanned<String>,
    pub(crate) symbol: Option<Spanned<String>>,
    pub(crate) uses: Spanned<Vec<Spanned<String>>>,
}

/// `[[import]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Import {
    pub(crate) glob: Spanned<String>,
    #[serde(default)]
    pub(crate) vendor_by_host: BTreeMap<String, Spanned<String>>,
}
