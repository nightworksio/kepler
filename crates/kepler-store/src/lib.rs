//! The `.kepler/` directory (SPEC 3.8): its layout, atomic writes,
//! deterministic files, cursors and finding ids.
//!
//! Empty until TODO S1.3. Every byte it writes has been scrubbed first
//! (AGENTS.md rule 1), and the same input writes the same bytes (rule 3).

#![forbid(unsafe_code)]
