//! The run record: `.kepler/runs/<run-id>.json`, what ran, the budget it
//! used and the errors it met (SPEC 3.8).

use std::collections::BTreeMap;

use jiff::Timestamp;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::endpoint::Endpoint;
use crate::name::{RunId, SurfaceId, VendorId};
use crate::vendor::SignalSource;

/// One run of `kepler watch`: the probes it made, the signal sources it
/// read, the budget each vendor's probes used and the errors it met.
///
/// SPEC 3.8 says only "what ran, budget used, errors"; this is the least
/// that says each. The findings a run opens and closes are in
/// `findings.json` and in the run's pull request, and are not repeated
/// here. The instants are handed in by whoever ran it, through a clock:
/// nothing here reads the time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// The run's id, which is also its file name.
    pub id: RunId,
    /// When it started.
    pub started: Timestamp,
    /// When it finished.
    pub finished: Timestamp,
    /// The probes it made, in the order it made them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<ProbeOutcome>,
    /// The signal sources it read, in the order it read them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceOutcome>,
    /// The requests each vendor's probes used, of the run's budget.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub budget: BTreeMap<VendorId, Budget>,
    /// What went wrong, in the order it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<RunError>,
}

/// One probe a run made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProbeOutcome {
    /// The vendor.
    pub vendor: VendorId,
    /// The surface it was aimed at.
    pub surface: SurfaceId,
    /// The endpoint it asked.
    pub endpoint: Endpoint,
    /// The status it was answered with; absent when no answer came.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

/// One signal source a run read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceOutcome {
    /// The vendor.
    pub vendor: VendorId,
    /// The source, as the configuration declares it.
    pub source: SignalSource,
    /// How many signals it gave.
    pub signals: u64,
}

/// The requests one vendor's probes used in a run, and how many they were
/// allowed (SPEC 3.4: a per-run budget).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct Budget {
    /// The requests made.
    pub used: u64,
    /// The requests allowed.
    pub limit: u64,
}

/// Something that went wrong in a run without stopping it.
///
/// The message is written to disk with the run, so it passes through
/// `redact` before the store writes it, as every byte does (AGENTS.md
/// rule 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunError {
    /// The vendor it concerns, when it concerns one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vendor: Option<VendorId>,
    /// What went wrong.
    pub message: String,
}
