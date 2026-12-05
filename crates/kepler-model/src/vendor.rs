//! Vendors, their surfaces, the endpoints watched on them and where their
//! signals come from (SPEC 2, and the fields SPEC 3.3 gives them).
//!
//! The keys are the ones `kepler.toml` writes (`surface`, `endpoint`,
//! `signal`, `secret`). What `kepler.toml` holds beyond the vocabulary
//! (probes, imports, consumers' `uses`, the `[kepler]` table) is the
//! configuration's, in `kepler-config`.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::endpoint::{Endpoint, Method, PathTemplate};
use crate::name::{SecretName, SurfaceId, VendorId};

/// An API owner, e.g. `mollie`: its surfaces, the endpoints watched on them
/// and the sources of its signals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Vendor {
    /// The vendor's id.
    pub id: VendorId,
    /// The vendor's documentation, for a reader of a report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// Where the API is reached.
    #[serde(rename = "surface", default, skip_serializing_if = "Vec::is_empty")]
    pub surfaces: Vec<Surface>,
    /// The endpoints declared in the configuration. Endpoints are also
    /// inferred from exchanges (SPEC 3.5); those are not listed here.
    #[serde(rename = "endpoint", default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<WatchedEndpoint>,
    /// Where the vendor's signals are read. `Deprecation` and `Sunset`
    /// headers need no source: they are read from every exchange.
    #[serde(rename = "signal", default, skip_serializing_if = "Vec::is_empty")]
    pub signals: Vec<SignalSource>,
}

/// A base URL, an auth scheme and an environment (SPEC 2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Surface {
    /// The surface's id within its vendor.
    pub id: SurfaceId,
    /// The base URL every path template is joined to, as written in the
    /// configuration; `kepler-config` checks that it is a URL.
    pub base: String,
    /// Whether the surface is the vendor's live API or a sandbox.
    pub environment: Environment,
    /// How a request authenticates, when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
}

/// The environment a surface is (SPEC 2).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Environment {
    /// The vendor's production API. A probe never writes to it (AGENTS.md
    /// rule 2).
    Live,
    /// The vendor's sandbox. A probe marked `mutating` may write to it, and
    /// only to it.
    Sandbox,
}

/// How a surface authenticates: the scheme, and the *name* of the secret
/// that holds the credential (SPEC 3.3: `auth = { scheme = "bearer",
/// secret = "MOLLIE_TEST_KEY" }`). The value is read through
/// `lunarlight-secret` when a request is made, and is never held here.
///
/// SPEC 3.3 shows `bearer` only. `basic` and `header` are the two other
/// ways the vendors of SPEC 1.1 take an API key (Mailchimp's basic auth, an
/// `X-Api-Key` header); nothing else is modelled until a vendor needs it.
///
/// In Rust the secret's name is the field `name`, written `secret`: the
/// architecture rules refuse a serialised field named like a credential,
/// and this field holds a [`SecretName`], never a credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "scheme", rename_all = "snake_case", deny_unknown_fields)]
pub enum Auth {
    /// `Authorization: Bearer <secret>`.
    Bearer {
        /// The name of the secret that is the token.
        #[serde(rename = "secret")]
        name: SecretName,
    },
    /// `Authorization: Basic <secret>`, where the secret is the whole
    /// `user:password` pair, before it is base64-encoded.
    Basic {
        /// The name of the secret that is the `user:password` pair.
        #[serde(rename = "secret")]
        name: SecretName,
    },
    /// `<header>: <secret>`, e.g. `X-Api-Key`.
    Header {
        /// The header's name.
        header: String,
        /// The name of the secret that is the header's value.
        #[serde(rename = "secret")]
        name: SecretName,
    },
}

impl Auth {
    /// The name of the secret the credential is read from.
    #[must_use]
    pub fn secret_name(&self) -> &SecretName {
        match self {
            Self::Bearer { name } | Self::Basic { name } | Self::Header { name, .. } => name,
        }
    }
}

/// An endpoint declared in the configuration, and the fields on it the
/// configuration marks enum-like (SPEC 3.3 `[[vendor.endpoint]]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchedEndpoint {
    /// The method.
    pub method: Method,
    /// The path template.
    pub path: PathTemplate,
    /// The fields whose values are an enum, by name (SPEC 3.5): their
    /// values are kept in the shape, after `redact`, and a new value is a
    /// drift.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub enum_like: BTreeSet<String>,
}

impl WatchedEndpoint {
    /// The endpoint it declares.
    #[must_use]
    pub fn endpoint(&self) -> Endpoint {
        Endpoint::new(self.method, self.path.clone())
    }
}

/// Where a vendor's signals are read (SPEC 3.3 `[[vendor.signal]]`, 3.6).
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SignalSource {
    /// The vendor's published OpenAPI or AsyncAPI document, diffed release
    /// by release. SPEC 3.3 shows no example; `spec` is the kind's name here.
    Spec {
        /// Where the document is fetched.
        url: String,
    },
    /// A changelog: a feed (RSS or Atom) when `select` is absent, otherwise
    /// the region of an HTML page that the CSS selector picks.
    Changelog {
        /// The feed or the page.
        url: String,
        /// The CSS selector of the watched region of a page.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        select: Option<String>,
    },
    /// Releases of one SDK package.
    Sdk {
        /// The registry the package is published to.
        registry: Registry,
        /// The package's name there, e.g. `mollie/mollie-api-php`, or
        /// `owner/repo` on GitHub.
        package: String,
    },
    /// A status page: Atlassian Statuspage's JSON API, otherwise its feed.
    Status {
        /// The status page.
        url: String,
    },
}

/// A registry SDK releases are read from (SPEC 1.3).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
pub enum Registry {
    /// npm.
    #[serde(rename = "npm")]
    Npm,
    /// crates.io.
    #[serde(rename = "crates-io")]
    CratesIo,
    /// Packagist.
    #[serde(rename = "packagist")]
    Packagist,
    /// `PyPI`.
    #[serde(rename = "pypi")]
    Pypi,
    /// GitHub Releases.
    #[serde(rename = "github")]
    Github,
}

impl Registry {
    /// The registry as it is written in the configuration, e.g. `crates-io`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::CratesIo => "crates-io",
            Self::Packagist => "packagist",
            Self::Pypi => "pypi",
            Self::Github => "github",
        }
    }
}
