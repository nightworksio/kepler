//! Tooling, outside the layers: the rules of Kepler's workspace, held over
//! its dependency graph, its manifests, its sources and its files.
//!
//! A rule that is only written down is kept until the first deadline. Each
//! rule in AGENTS.md is therefore a function here, or a CI step, that names
//! every place the workspace breaks it, and a test that fails while any
//! place is named:
//!
//! - [`graph`] reads what `cargo metadata` describes: the layering of
//!   SPEC 3.2, what the core may not reach (rules 3 and 4), and that nothing
//!   can be published;
//! - [`manifests`] reads every crate's `Cargo.toml`, and what lies beside
//!   it: a dependency declared outside `[workspace.dependencies]`, and a
//!   `clippy.toml` of a crate's own that the table does not allow;
//! - [`source`] reads every `src/` as tokens: lint suppressions, the ways
//!   library code may not stop the process, `unsafe` (rule 5), and a derive
//!   that would write a credential out (rule 1);
//! - [`tree`] reads the repository's files: nothing that makes a docs site
//!   (rule 6);
//! - [`ledger`] reads AGENTS.md and CONTRIBUTING.md: every rule names what
//!   holds it.
//!
//! [`table`] is the one place the facts about crates live. This crate is no
//! component: nothing depends on it, and it is built for no wasm target.
//! It is modelled on `lunarlight-arch` and holds the same code rules; it
//! does not depend on it.

#![forbid(unsafe_code)]

pub mod graph;
pub mod ledger;
pub mod manifests;
pub mod source;
pub mod table;
pub mod tree;
pub mod workspace;

pub use workspace::{ReadError, Workspace};
