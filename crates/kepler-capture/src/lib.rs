//! Where exchanges come from (SPEC 3.4): cassette import, the probe runner
//! and the recording proxy.
//!
//! Empty until TODO S2. Every exchange is scrubbed before any write
//! (AGENTS.md rule 1), and a probe is read-only unless it is marked
//! `mutating = true` and aimed at a `sandbox` surface (rule 2).

#![forbid(unsafe_code)]
