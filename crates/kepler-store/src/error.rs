//! Why the store did not read or write a file.

use std::fmt;
use std::io;

use kepler_model::Endpoint;
use lunarlight_redact::RuleError;

use crate::layout::{StorePath, TooLong};

/// Why the store did not read or write a file. Each names the file, from
/// the store's root, and never a secret.
#[derive(Debug)]
pub enum StoreError {
    /// The operating system refused.
    Io {
        /// The file or directory.
        path: StorePath,
        /// What the operating system said.
        source: io::Error,
    },
    /// A file is not what its place in the store holds: not JSON or TOML of
    /// its kind, or holding what contradicts its path. A file edited by
    /// hand may be.
    Invalid {
        /// The file.
        path: StorePath,
        /// What is wrong with it.
        why: String,
    },
    /// The file would hold a secret the run knows, so nothing was written
    /// (AGENTS.md rule 1).
    Leak {
        /// The file that was not written.
        path: StorePath,
    },
    /// A symbolic link is on the way to a file the store would write or
    /// remove: the store's root itself, or a file or directory under it. A
    /// link committed to a repository would send a write, or rotation's
    /// removals, outside the store, so nothing is written or removed
    /// through one.
    Link {
        /// The link, from the store's root; no segment at all for the root.
        path: StorePath,
    },
    /// Two endpoints whose templates differ only in the case of a letter
    /// have one directory on a file system that ignores case, and the shape
    /// there is the other's.
    Collision {
        /// The shape's file.
        path: StorePath,
        /// The endpoint whose shape is there.
        held: Endpoint,
        /// The endpoint whose shape was to be written.
        wanted: Endpoint,
    },
    /// An endpoint's directory would be longer than a file system allows.
    TooLong(TooLong),
    /// The rules that check and scrub what is written could not be built
    /// from the secrets the store was given.
    Rules(RuleError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{path}: {source}"),
            Self::Invalid { path, why } => write!(
                f,
                "{path}: {why}; correct the file, or remove it and let the next run write it again"
            ),
            Self::Leak { path } => write!(
                f,
                "{path} was not written: it would hold a secret this run knows; the secret reached it without being scrubbed, which is a fault to report"
            ),
            Self::Link { path } if path.segments().next().is_none() => f.write_str(
                "the store's root is a symbolic link, and the store writes and removes nothing through one; name the directory it points to as the store",
            ),
            Self::Link { path } => write!(
                f,
                "{path} is a symbolic link, and the store writes and removes nothing through one; replace it with the directory or file itself"
            ),
            Self::Collision { path, held, wanted } => write!(
                f,
                "{path} holds the shape of `{held}`, and `{wanted}` would take its place on a file system that ignores case; give one of them another template in kepler.toml"
            ),
            Self::TooLong(too_long) => too_long.fmt(f),
            Self::Rules(error) => write!(f, "the store's scrubbing rules: {error}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::TooLong(too_long) => Some(too_long),
            Self::Rules(error) => Some(error),
            Self::Invalid { .. }
            | Self::Leak { .. }
            | Self::Link { .. }
            | Self::Collision { .. } => None,
        }
    }
}

impl From<TooLong> for StoreError {
    fn from(too_long: TooLong) -> Self {
        Self::TooLong(too_long)
    }
}

impl From<RuleError> for StoreError {
    fn from(error: RuleError) -> Self {
        Self::Rules(error)
    }
}
