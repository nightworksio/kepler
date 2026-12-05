//! Findings: a drift or a signal with a severity and the consumers it
//! affects, under a stable id so it is reported once (SPEC 2, 3.7).

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::consumer::Consumer;
use crate::drift::{Drift, DriftKind};
use crate::endpoint::Endpoint;
use crate::name::{SurfaceId, VendorId, checked_name};
use crate::severity::Severity;
use crate::signal::Signal;

checked_name! {
    /// A finding's stable id: 16 lowercase hexadecimal digits, the first 8
    /// bytes of a SHA-256 over the vendor, the kind, the pointer and the
    /// after-summary (SPEC 3.7). The same finding seen again has the same
    /// id, so it is never reported twice.
    ///
    /// The digest is taken over these bytes, which [`FindingId::preimage`]
    /// returns:
    ///
    /// 1. the 17 bytes `kepler.finding.v1`;
    /// 2. then each of the vendor id, the kind, the pointer and the
    ///    after-summary, in that order, as its length in bytes (a `u64`,
    ///    big-endian) followed by its UTF-8 bytes.
    ///
    /// Each part carries its length, so no two inputs give the same bytes
    /// however their texts are cut. Sixty-four bits keep the id short
    /// enough for an issue title; a store with a million findings has
    /// about one chance in 3.7 × 10⁷ of two sharing one.
    ///
    /// [`Cause::kind`], [`Cause::pointer`] and [`Cause::after`] say what
    /// the kind, the pointer and the after-summary are for each cause.
    FindingId {
        what: "finding id",
        pattern: "^[0-9a-f]{16}$",
        check: hex_id,
    }
}

/// What starts the input a finding id is taken over, naming its version.
const DOMAIN: &[u8] = b"kepler.finding.v1";

/// How many bytes of the digest an id keeps.
const KEPT: usize = 8;

/// The rule of [`FindingId`].
fn hex_id(text: &str) -> Result<(), &'static str> {
    if text.len() != 2 * KEPT {
        return Err("it is 16 hexadecimal digits");
    }
    if text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        Ok(())
    } else {
        Err("it holds only the digits 0-9 and the lowercase letters a-f")
    }
}

impl FindingId {
    /// The id of the finding of `vendor` with this kind, pointer and
    /// after-summary.
    #[must_use]
    pub fn of(vendor: &VendorId, kind: &str, pointer: &str, after: &str) -> Self {
        let digest = Sha256::digest(Self::preimage(vendor, kind, pointer, after));
        let digits = digest
            .iter()
            .take(KEPT)
            .flat_map(|byte| [byte >> 4, byte & 0x0f])
            .filter_map(|nibble| char::from_digit(u32::from(nibble), 16));
        Self(digits.collect())
    }

    /// The id of the finding `cause` is, for `vendor`.
    #[must_use]
    pub fn for_cause(vendor: &VendorId, cause: &Cause) -> Self {
        Self::of(vendor, cause.kind(), &cause.pointer(), &cause.after())
    }

    /// The exact bytes the digest is taken over, as the type's
    /// documentation lays them out: for another implementation to check
    /// itself against.
    #[must_use]
    pub fn preimage(vendor: &VendorId, kind: &str, pointer: &str, after: &str) -> Vec<u8> {
        let parts = [vendor.as_str(), kind, pointer, after];
        let size = DOMAIN.len() + parts.iter().map(|part| 8 + part.len()).sum::<usize>();
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(DOMAIN);
        for part in parts {
            // A `usize` always fits in a `u64` on the targets Kepler builds for.
            let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
            bytes.extend_from_slice(&length.to_be_bytes());
            bytes.extend_from_slice(part.as_bytes());
        }
        bytes
    }
}

/// An auth failure of a probe: a finding, not a crash (SPEC 3.4,
/// `probe.auth`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeAuth {
    /// The surface the probe was aimed at.
    pub surface: SurfaceId,
    /// The endpoint it asked.
    pub endpoint: Endpoint,
    /// The status it was answered with, e.g. 401.
    pub status: u16,
}

/// What a finding is about: a drift, a signal or a probe's auth failure.
///
/// Written as an object of one key that names which, e.g. `{"signal":
/// {"kind": "sunset", …}}`. Not tagged inside the object as a signal is:
/// a tag beside a tagged signal's fields cannot be described by a schema
/// that also refuses unknown keys, and a field of a drift or a signal
/// could not then be named like the tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    /// A difference from the baseline shape.
    Drift(Drift),
    /// Something the vendor said.
    Signal(Signal),
    /// A probe the vendor refused to authenticate.
    ProbeAuth(ProbeAuth),
}

impl Cause {
    /// The kind, as a finding id takes it: `drift.<kind>` (e.g.
    /// `drift.type_changed`), `signal.<kind>` (e.g. `signal.sunset`), or
    /// `probe.auth`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Drift(drift) => match drift.kind {
                DriftKind::FieldRemoved => "drift.field_removed",
                DriftKind::TypeChanged => "drift.type_changed",
                DriftKind::BecameNullable => "drift.became_nullable",
                DriftKind::BecameOptional => "drift.became_optional",
                DriftKind::NewEnumValue => "drift.new_enum_value",
                DriftKind::StatusClassChanged => "drift.status_class_changed",
                DriftKind::ContentTypeChanged => "drift.content_type_changed",
                DriftKind::NewField => "drift.new_field",
                DriftKind::FormatChanged => "drift.format_changed",
                DriftKind::RateLimitHeadersChanged => "drift.rate_limit_headers_changed",
            },
            Self::Signal(signal) => match signal {
                Signal::Deprecation { .. } => "signal.deprecation",
                Signal::Sunset { .. } => "signal.sunset",
                Signal::Spec { .. } => "signal.spec",
                Signal::Changelog { .. } => "signal.changelog",
                Signal::Sdk { .. } => "signal.sdk",
                Signal::Status { .. } => "signal.status",
            },
            Self::ProbeAuth(_) => "probe.auth",
        }
    }

    /// Where the finding is, as a finding id takes it.
    ///
    /// SPEC 3.7 names "the pointer". A JSON Pointer alone would give the
    /// same id to the same field of two endpoints, so for a drift it is
    /// qualified, and a signal, which has no pointer into a shape, names
    /// what it is about:
    ///
    /// | Cause | Pointer |
    /// |---|---|
    /// | drift | `<endpoint> <status class>#<pointer>`, e.g. `GET /payments/{id} 2xx#/status` |
    /// | deprecation, sunset | the endpoint, e.g. `GET /payments` |
    /// | spec | `<document>#<pointer>` |
    /// | changelog | the feed or page |
    /// | sdk | `<registry>:<package>`, e.g. `packagist:mollie/mollie-api-php` |
    /// | status | the status page |
    /// | probe auth | `<surface> <endpoint>`, e.g. `sandbox GET /payments` |
    #[must_use]
    pub fn pointer(&self) -> String {
        match self {
            Self::Drift(drift) => {
                format!(
                    "{} {}#{}",
                    drift.endpoint, drift.status_class, drift.pointer
                )
            }
            Self::Signal(
                Signal::Deprecation { endpoint, .. } | Signal::Sunset { endpoint, .. },
            ) => endpoint.to_string(),
            Self::Signal(Signal::Spec {
                document, pointer, ..
            }) => format!("{document}#{pointer}"),
            Self::Signal(Signal::Changelog { url, .. }) => url.clone(),
            Self::Signal(Signal::Sdk {
                registry, package, ..
            }) => format!("{}:{package}", registry.as_str()),
            Self::Signal(Signal::Status { page, .. }) => page.clone(),
            Self::ProbeAuth(probe) => format!("{} {}", probe.surface, probe.endpoint),
        }
    }

    /// What the finding says now, as a finding id takes it: what tells a
    /// new finding at the same place from one already reported.
    ///
    /// | Cause | After-summary |
    /// |---|---|
    /// | drift | its `after` |
    /// | deprecation | its date in RFC 3339, or empty when it has none |
    /// | sunset | its date in RFC 3339 |
    /// | spec | its `after` |
    /// | changelog | the entry's id |
    /// | sdk | the version released |
    /// | status | `<item>:<id>`, e.g. `incident:p31zjtct2jer` |
    /// | probe auth | the status, e.g. `401` |
    #[must_use]
    pub fn after(&self) -> String {
        match self {
            Self::Drift(drift) => drift.after.clone(),
            Self::Signal(Signal::Deprecation { date, .. }) => {
                date.map(|date| date.to_string()).unwrap_or_default()
            }
            Self::Signal(Signal::Sunset { date, .. }) => date.to_string(),
            Self::Signal(Signal::Spec { after, .. }) => after.clone(),
            Self::Signal(Signal::Changelog { entry, .. }) => entry.clone(),
            Self::Signal(Signal::Sdk { version, .. }) => version.clone(),
            Self::Signal(Signal::Status { item, id, .. }) => format!("{}:{id}", item.as_str()),
            Self::ProbeAuth(probe) => probe.status.to_string(),
        }
    }
}

/// Whether a finding is open, and why it closed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FindingState {
    /// Open: reported, and still seen. Written `"open"`.
    Open,
    /// Closed, for the reason given. Written `{"closed": "<reason>"}`.
    Closed(CloseReason),
}

/// Why a finding closed (SPEC 3.7).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CloseReason {
    /// The drift or the signal is no longer seen.
    Disappeared,
    /// A pull request accepting the new shape merged.
    Accepted,
}

/// A drift or a signal, with its severity and the consumers it affects
/// (SPEC 2). `.kepler/findings.json` holds the open ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// Its stable id, taken from its vendor and cause (SPEC 3.7).
    pub id: FindingId,
    /// The vendor it is about.
    pub vendor: VendorId,
    /// How much it matters.
    pub severity: Severity,
    /// What it is about.
    pub cause: Cause,
    /// The consumers it affects, in order.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub consumers: BTreeSet<Consumer>,
    /// Whether it is open.
    pub state: FindingState,
}

impl Finding {
    /// A new, open finding, with its id taken from `vendor` and `cause`.
    #[must_use]
    pub fn open(
        vendor: VendorId,
        severity: Severity,
        cause: Cause,
        consumers: BTreeSet<Consumer>,
    ) -> Self {
        Self {
            id: FindingId::for_cause(&vendor, &cause),
            vendor,
            severity,
            cause,
            consumers,
            state: FindingState::Open,
        }
    }

    /// Whether its id is the one its vendor and cause give: false for a
    /// finding read from a file someone edited by hand.
    #[must_use]
    pub fn id_holds(&self) -> bool {
        self.id == FindingId::for_cause(&self.vendor, &self.cause)
    }
}
