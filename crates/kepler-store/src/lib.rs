//! The `.kepler/` directory (SPEC 3.8): its layout, atomic writes,
//! deterministic files, findings, cursors, templates, run records and
//! cassette rotation.
//!
//! [`Store`] reads and writes each file of [`layout`], and three things
//! hold of every file it writes:
//!
//! - **It is whole or not there** (ADR-0001). The bytes go to a temp file
//!   beside the target, which is flushed and renamed over it.
//! - **The same value is the same bytes** (AGENTS.md rule 3). JSON is
//!   written in one canonical form, with every key sorted ([`to_json`]); a
//!   cassette in `lunarlight-cassette`'s, which is as fixed, and kept as it
//!   was where a new recording differs only in its timing.
//! - **No secret is in it** (rule 1). A cassette is written only as a
//!   [`Scrubbed`], which only `lunarlight-cassette`'s scrub and leak gate
//!   make, and every file, a cassette included, is refused whole where a
//!   secret the store was told of is in it, in its text or in its strings
//!   as a reader takes them.
//! - **It is inside the store.** Nothing is written or removed where the
//!   root, or anything on the way under it, is a symbolic link.
//!
//! This crate reaches the disk, which no other crate of the workspace does:
//! its row in `crates/kepler-arch/src/table.rs` lifts the bans on opening a
//! file, making and listing a directory, renaming, and removing a file and
//! an empty directory, and its `clippy.toml` keeps every other ban. Only
//! `src/disk.rs` uses them. It reads no clock of its own: the time is a
//! [`Clock`](lunarlight_clock::Clock) it is handed.

#![forbid(unsafe_code)]

mod cursors;
mod disk;
mod error;
mod findings;
mod guard;
pub mod layout;
mod render;
mod scrubbed;
mod store;
mod templates;

pub use cursors::Cursors;
pub use error::StoreError;
pub use findings::{Closing, Findings, Recorded, WrongId};
pub use layout::{Month, SpecVersion, StorePath};
pub use render::to_json;
pub use scrubbed::Scrubbed;
pub use store::Store;
pub use templates::Templates;
