//! Shape inference, merge and path templating (SPEC 3.5), and the diff
//! with its classification (SPEC 2.1, 3.6).
//!
//! Empty until TODO S3. This crate is part of the core: it reaches no
//! runtime, no network and no filesystem, and it builds for
//! `wasm32-unknown-unknown` and `wasm32-wasip2` (AGENTS.md rule 4).

#![forbid(unsafe_code)]
