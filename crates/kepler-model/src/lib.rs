//! Kepler's vocabulary: `Vendor`, `Surface`, `Endpoint`, `Shape`, `Drift`,
//! `Signal`, `Finding` and `Consumer` (SPEC 2), the run record (SPEC 3.8),
//! and their JSON Schemas.
//!
//! Every other crate speaks in these types, and the store writes them. So
//! three things hold of every type here:
//!
//! - **It writes the same bytes every time** (AGENTS.md rule 3). Every map
//!   and set is ordered by its keys, every statistic is an integer and no
//!   stored type holds a float, and nothing reads the clock or a source of
//!   randomness: an instant is always handed in.
//! - **It is checked when it is read.** A name, an endpoint, a pointer or a
//!   finding id that breaks its rule is refused by serde, with the rule, and
//!   no struct accepts a key it does not know.
//! - **It holds no secret.** A surface names the secret its credential is
//!   read from, through `lunarlight-secret`; it never holds the value.
//!
//! This crate is part of the core: it reaches no runtime, no network and no
//! filesystem, and it builds for `wasm32-unknown-unknown` and
//! `wasm32-wasip2` (AGENTS.md rule 4). It takes no Lunarlight crate.
//!
//! [`schema::Document`] renders the schemas published under `schemas/`.

#![forbid(unsafe_code)]

mod consumer;
mod drift;
mod endpoint;
mod exchange;
mod finding;
mod name;
mod pointer;
mod run;
pub mod schema;
mod severity;
mod shape;
mod signal;
mod vendor;

pub use consumer::{Consumer, Origin};
pub use drift::{Drift, DriftKind};
pub use endpoint::{Endpoint, InvalidEndpoint, Method, PathTemplate, StatusClass};
pub use exchange::ExchangeRef;
pub use finding::{Cause, CloseReason, Finding, FindingId, FindingState, ProbeAuth};
pub use name::{InvalidName, RunId, SecretName, SurfaceId, VendorId};
pub use pointer::{InvalidPointer, JsonPointer};
pub use run::{Budget, ProbeOutcome, Run, RunError, SourceOutcome};
pub use severity::Severity;
pub use shape::{
    CARDINALITY_CAP, ENUM_MAX_CARDINALITY, ENUM_MIN_SAMPLES, ENUM_VALUES_CAP, Format, JsonType,
    Literal, Node, PROPERTIES_CAP, Shape, Stats, TypeCounts, TypeSet,
};
pub use signal::{Signal, SpecChange, StatusItem};
pub use vendor::{Auth, Environment, Registry, SignalSource, Surface, Vendor, WatchedEndpoint};

#[cfg(test)]
mod tests;
