//! Signals: what a vendor told the world (SPEC 2, 1.3, 3.6).

use std::collections::BTreeSet;

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::endpoint::Endpoint;
use crate::exchange::ExchangeRef;
use crate::pointer::JsonPointer;
use crate::vendor::Registry;

/// Something a vendor told the world: one of the five kinds of SPEC 1.3,
/// with the header kind split into its two headers, since they differ in
/// severity (SPEC 2.1).
///
/// A signal says what was seen and no more: how severe it is, and whether
/// it touches a watched endpoint, is decided by `kepler-signals`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Signal {
    /// A `Deprecation` header (RFC 9745) on a response of an endpoint.
    Deprecation {
        /// The endpoint whose response carried it.
        endpoint: Endpoint,
        /// When the endpoint is or was deprecated. RFC 9745 always gives
        /// a date; absent for a vendor still sending the draft's `true`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<Timestamp>,
        /// The `Link: rel="deprecation"` target, when there was one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        /// The exchange it was seen in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exchange: Option<ExchangeRef>,
    },
    /// A `Sunset` header (RFC 8594) on a response of an endpoint.
    Sunset {
        /// The endpoint whose response carried it.
        endpoint: Endpoint,
        /// When the endpoint stops answering.
        date: Timestamp,
        /// The `Link: rel="sunset"` target, when there was one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        /// The exchange it was seen in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        exchange: Option<ExchangeRef>,
    },
    /// A change between two releases of the vendor's published OpenAPI or
    /// AsyncAPI document.
    Spec {
        /// Where the document is fetched.
        document: String,
        /// Where in the document the change is.
        pointer: JsonPointer,
        /// What kind of change it is.
        change: SpecChange,
        /// What the earlier release said, in a few words.
        before: String,
        /// What the later release says, in the same words.
        after: String,
    },
    /// A changelog entry, from a feed or a watched region of a page.
    Changelog {
        /// The feed or the page it was read from.
        url: String,
        /// The entry's id: a feed's `id` or `guid`, or the content hash of
        /// a page region.
        entry: String,
        /// The entry's title, or the first line of the region's text diff.
        title: String,
        /// Where the entry is read in full, when the feed says.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        link: Option<String>,
        /// The watched endpoints and fields it mentions, by token match.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        mentions: BTreeSet<String>,
    },
    /// A release of an SDK package.
    Sdk {
        /// The registry it was published to.
        registry: Registry,
        /// The package.
        package: String,
        /// The version released.
        version: String,
        /// The latest version seen before it, when one was.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        previous: Option<String>,
    },
    /// An incident or a scheduled maintenance on a status page.
    Status {
        /// The status page.
        page: String,
        /// Whether it is an incident or a maintenance.
        item: StatusItem,
        /// The page's id for it.
        id: String,
        /// Its title.
        title: String,
    },
}

impl Signal {
    /// The kind as it is written in the signal's `kind`, e.g. `sunset`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Deprecation { .. } => "deprecation",
            Self::Sunset { .. } => "sunset",
            Self::Spec { .. } => "spec",
            Self::Changelog { .. } => "changelog",
            Self::Sdk { .. } => "sdk",
            Self::Status { .. } => "status",
        }
    }
}

/// How a published document changed (SPEC 3.6): the classes of change the
/// OpenAPI diff tells apart.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SpecChange {
    /// A path or an operation was removed.
    RemovedOperation,
    /// A property was removed from a response.
    RemovedResponseProperty,
    /// A request property became required, or a required one was added.
    NewRequiredRequestProperty,
    /// A type changed.
    TypeChanged,
    /// An enum lost values.
    EnumNarrowed,
    /// An operation gained a security requirement.
    NewSecurityRequirement,
}

/// What a status page item is (SPEC 3.6).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum StatusItem {
    /// An incident.
    Incident,
    /// A scheduled maintenance.
    Maintenance,
}

impl StatusItem {
    /// The item as it is written, e.g. `incident`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Incident => "incident",
            Self::Maintenance => "maintenance",
        }
    }
}
