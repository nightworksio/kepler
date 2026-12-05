//! `kepler.toml` (SPEC 3.3): parsing, validation that names the line and
//! the fix, and the `kepler doctor` checks.
//!
//! - [`parse`] reads the text of the file into a [`Config`], or into
//!   [`Invalid`]: every error in it, each a `lunarlight_problem::Problem`
//!   under one of this crate's [`codes`], with its line and column and what
//!   to do. Only the keys of SPEC 3.3 are read, and nothing is ignored.
//! - [`Config`] is the file in the vocabulary of `kepler-model`, with what
//!   only the configuration says: probes, which surfaces are internal,
//!   consumers' `uses`, imports and the `[kepler]` settings. A probe in a
//!   `Config` is read-only, or mutating on a sandbox (AGENTS.md rule 2).
//! - [`doctor`](doctor::doctor) runs the checks of `kepler doctor` and
//!   answers a `lunarlight_doctor::Report`.
//!
//! # What this crate reaches
//!
//! Parsing reaches nothing: the caller hands in the text. The doctor
//! reaches what it is handed (a `Secrets` port, a [`doctor::Connect`], the
//! [`doctor::Directories`] globs are matched in), and through them three
//! things: the secrets, one `GET` to each surface's base through the egress
//! policy of `lunarlight-egress-reqwest` (which brings reqwest and tokio),
//! and directories, read through the `glob` crate. Its row in
//! `kepler-arch`'s table says so. It writes nothing.

#![forbid(unsafe_code)]

pub mod codes;
mod config;
mod cron;
pub mod doctor;
mod place;
mod raw;
mod validate;

pub use config::{
    Config, ConsumerConfig, Every, Import, Probe, Schedule, Settings, SurfaceConfig, Use,
    VendorConfig,
};
pub use place::{ConfigError, Invalid, Place};
pub use validate::parse;
