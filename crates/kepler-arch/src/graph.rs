//! The rules over the dependency graph.
//!
//! [`violations`] names every crate the table does not place, every edge the
//! layers refuse (SPEC 3.2), every runtime, I/O crate or source of randomness
//! a core crate reaches (AGENTS.md rules 3 and 4), every async runtime a
//! crate other than the binary starts, and every crate cargo would publish
//! (SPEC 1.5). It reads only a [`Workspace`], so each rule is
//! tested against a graph built by hand as well as against the real one.

use std::fmt;

use crate::table::{self, Component, FORBIDDEN_IN_CORE, Layer, RUNTIMES, Role};
use crate::workspace::{Kind, Workspace};

/// One way the workspace breaks a rule of its dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// A workspace crate the table does not place.
    Unplaced {
        /// The crate.
        name: String,
    },
    /// A row of the table whose crate is not in the workspace.
    Stale {
        /// The crate the row names.
        name: String,
    },
    /// A crate naming a crate of a higher layer.
    Upward {
        /// The naming crate.
        from: String,
        /// The crate of the higher layer.
        to: String,
    },
    /// A crate naming a crate of its own layer that the table does not list
    /// for it.
    Sideways {
        /// The naming crate.
        from: String,
        /// The crate of the same layer.
        to: String,
    },
    /// An edge to or from the tooling, which stands outside the layers.
    Tooling {
        /// The naming crate.
        from: String,
        /// The named crate.
        to: String,
    },
    /// A core crate reaching a runtime, I/O or randomness through its normal
    /// dependencies.
    Runtime {
        /// The core crate.
        from: String,
        /// What the forbidden crate is.
        what: &'static str,
        /// The dependencies that lead to it, ending with it.
        chain: Vec<String>,
    },
    /// A crate whose row does not say it starts a runtime, naming one as a
    /// dependency of its own code.
    StartsRuntime {
        /// The crate.
        from: String,
        /// The runtime it names.
        runtime: String,
    },
    /// A crate cargo would publish.
    Publishable {
        /// The crate.
        name: String,
    },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unplaced { name } => write!(
                f,
                "{name} is in no layer; give it a row in crates/kepler-arch/src/table.rs"
            ),
            Self::Stale { name } => write!(
                f,
                "the table places {name}, which is not in the workspace; remove its row"
            ),
            Self::Upward { from, to } => write!(
                f,
                "{from} depends on {to}, which is in a higher layer; move what it needs into a lower layer"
            ),
            Self::Sideways { from, to } => write!(
                f,
                "{from} depends on {to}, which is in its own layer; move what they share into a lower layer"
            ),
            Self::Tooling { from, to } => write!(
                f,
                "{from} depends on {to}, and the tooling neither names nor is named by a crate of Kepler's"
            ),
            Self::Runtime { from, what, chain } => write!(
                f,
                "{from} is a core crate and reaches {what} through {}; the core has no runtime, no I/O and no randomness, and builds for wasm32 (AGENTS.md rules 3 and 4)",
                chain.join(" -> ")
            ),
            Self::StartsRuntime { from, runtime } => write!(
                f,
                "{from} depends on {runtime}, an async runtime; only the binary starts one, and a library is awaited on it (name it under [dev-dependencies] if only the tests need it)"
            ),
            Self::Publishable { name } => write!(
                f,
                "{name} could be published; set `publish.workspace = true` (all rights reserved, SPEC 1.5)"
            ),
        }
    }
}

/// Every way `workspace` breaks a rule of its dependency graph, in the order
/// its packages are listed.
#[must_use]
pub fn violations(workspace: &Workspace) -> Vec<Violation> {
    let mut found = Vec::new();
    for package in &workspace.packages {
        if package.publishable {
            found.push(Violation::Publishable {
                name: package.name.clone(),
            });
        }
        let Some(from) = table::component(&package.name) else {
            found.push(Violation::Unplaced {
                name: package.name.clone(),
            });
            continue;
        };
        found.extend(
            package
                .dependencies
                .iter()
                .filter_map(|dependency| table::component(&dependency.name))
                .filter_map(|to| edge(from, to)),
        );
        if !from.runtime {
            found.extend(
                package
                    .dependencies
                    .iter()
                    .filter(|dependency| {
                        dependency.kind == Kind::Normal
                            && RUNTIMES.contains(&dependency.name.as_str())
                    })
                    .map(|dependency| Violation::StartsRuntime {
                        from: package.name.clone(),
                        runtime: dependency.name.clone(),
                    }),
            );
        }
        if from.role == Role::Core {
            found.extend(FORBIDDEN_IN_CORE.iter().filter_map(|(name, what)| {
                package.reaches.get(*name).map(|chain| Violation::Runtime {
                    from: package.name.clone(),
                    what,
                    chain: chain.clone(),
                })
            }));
        }
    }
    found.extend(
        table::COMPONENTS
            .iter()
            .filter(|row| {
                !workspace
                    .packages
                    .iter()
                    .any(|package| package.name == row.name)
            })
            .map(|row| Violation::Stale {
                name: row.name.to_owned(),
            }),
    );
    found
}

/// The layer rule for one edge between two placed crates.
fn edge(from: &Component, to: &Component) -> Option<Violation> {
    if from.name == to.name {
        return None;
    }
    let (from_name, to_name) = (from.name.to_owned(), to.name.to_owned());
    if from.layer == Layer::Tooling || to.layer == Layer::Tooling {
        return Some(Violation::Tooling {
            from: from_name,
            to: to_name,
        });
    }
    if to.layer < from.layer || (to.layer == from.layer && from.siblings.contains(&to.name)) {
        return None;
    }
    Some(if to.layer == from.layer {
        Violation::Sideways {
            from: from_name,
            to: to_name,
        }
    } else {
        Violation::Upward {
            from: from_name,
            to: to_name,
        }
    })
}

#[cfg(test)]
mod tests;
