//! The rules over the manifests, and over the configuration beside them.
//!
//! Two rules are held here, and [`findings`] names every place the workspace
//! breaks either:
//!
//! - every dependency is declared once, in `[workspace.dependencies]` of the
//!   root manifest, and a crate names what it uses with `workspace = true`.
//!   One table then says which version of a crate the workspace is on;
//! - only a crate the table allows carries a `clippy.toml` of its own, and
//!   it is the workspace's file less exactly the bans the table lifts for
//!   it. Clippy reads the nearest `clippy.toml` and no other, so a stray one
//!   silently lifts every ban on ambient I/O, and a copy made by hand misses
//!   the next ban the workspace's file gains.
//!
//! A manifest is read line by line rather than as TOML, because no TOML
//! reader is in the dependency tree and these rules do not earn one. What
//! that reading cannot see is written on [`outside_the_table`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::table::{self, Bans};
use crate::workspace::{Package, ReadError, Workspace, read};

/// The tables of a manifest that declare dependencies. Each may also be
/// written under `[target.<cfg>.…]`.
const TABLES: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

/// What the header of a table for one target starts with.
const TARGET: &str = "target.";

/// One dependency a manifest declares on its own, rather than taking it
/// from `[workspace.dependencies]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outside {
    /// The line of the manifest it is first named on, counted from one.
    pub line: usize,
    /// The dependency's name.
    pub name: String,
}

/// One place a manifest, or the configuration beside it, breaks a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// The file, as written from the workspace's root.
    pub file: String,
    /// The line, counted from one.
    pub line: usize,
    /// What is there, and what to do instead.
    pub what: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.what)
    }
}

/// Where a line of a manifest is.
enum Place<'a> {
    /// In a table of dependencies, where each key is a dependency.
    Table,
    /// In the table of one dependency, written `[dependencies.<name>]`.
    One(&'a str),
    /// Anywhere else.
    Elsewhere,
}

/// Every dependency `manifest` declares without `workspace = true`.
///
/// A dependency inherits when it is written `name.workspace = true`, or
/// `name = { workspace = true, … }`, or as a table `[dependencies.name]`
/// holding `workspace = true`. Anything else declares a version, a path or
/// a git source of its own. Three things are not seen:
///
/// - an inline table that opens on one line and says `workspace = true` on
///   a later one is refused, although it inherits: write the key on the
///   line that opens the table;
/// - a dependency whose name is written in quotes is not read;
/// - a `#` inside a string ends the line as a comment would, which no
///   dependency's declaration is changed by.
#[must_use]
pub fn outside_the_table(manifest: &str) -> Vec<Outside> {
    // Each dependency of the table being read, with the line it is first
    // named on and whether any of its lines inherits. A table is closed by
    // the next header, or by the end of the manifest.
    let mut open: BTreeMap<String, (usize, bool)> = BTreeMap::new();
    let mut place = Place::Elsewhere;
    let mut found = Vec::new();
    for (index, line) in manifest.lines().enumerate() {
        let line = line.split('#').next().unwrap_or(line).trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            close(&mut open, &mut found);
            place = placed(header.trim());
            if let Place::One(name) = place {
                open.insert(name.to_owned(), (index + 1, false));
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.replace(' ', ""));
        match place {
            Place::Elsewhere => {}
            Place::One(name) => {
                if key == "workspace"
                    && value == "true"
                    && let Some(entry) = open.get_mut(name)
                {
                    entry.1 = true;
                }
            }
            Place::Table => {
                if !bare(key) {
                    continue;
                }
                let (name, rest) = key.split_once('.').unwrap_or((key, ""));
                let inherits = (rest == "workspace" && value == "true")
                    || (rest.is_empty()
                        && value.starts_with('{')
                        && value.contains("workspace=true"));
                let entry = open.entry(name.to_owned()).or_insert((index + 1, false));
                entry.1 |= inherits;
            }
        }
    }
    close(&mut open, &mut found);
    found.sort_by_key(|outside| outside.line);
    found
}

/// Ends the table being read: each of its dependencies that never inherited
/// is found.
fn close(open: &mut BTreeMap<String, (usize, bool)>, found: &mut Vec<Outside>) {
    found.extend(
        std::mem::take(open)
            .into_iter()
            .filter(|(_, (_, inherits))| !inherits)
            .map(|(name, (line, _))| Outside { line, name }),
    );
}

/// Where the lines under the table header `header` are.
fn placed(header: &str) -> Place<'_> {
    if dependency_table(header) {
        return Place::Table;
    }
    match header.rsplit_once('.') {
        Some((before, name)) if bare(name) && dependency_table(before) => Place::One(name),
        _ => Place::Elsewhere,
    }
}

/// Whether `header` names a table of dependencies: one of [`TABLES`], or
/// one of them under `target.<cfg>`. `[workspace.dependencies]` is not one:
/// it is where a dependency is declared.
fn dependency_table(header: &str) -> bool {
    TABLES.iter().any(|table| {
        header.strip_suffix(table).is_some_and(|before| {
            before.is_empty()
                || (before.len() > TARGET.len()
                    && before.starts_with(TARGET)
                    && before.ends_with('.'))
        })
    })
}

/// Whether `key` is written without quotes, as every crate's name can be.
fn bare(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.')
        })
}

/// The paths a `clippy.toml` bans, in `disallowed-methods` and
/// `disallowed-types` alike: every `path = "…"` it holds outside a comment.
#[must_use]
pub fn banned(config: &str) -> BTreeSet<&str> {
    config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| {
            let (_, after) = line.split_once("path")?;
            let (_, quoted) = after.trim_start().strip_prefix('=')?.split_once('"')?;
            Some(quoted.split_once('"')?.0)
        })
        .collect()
}

/// The settings of a `clippy.toml` that are not bans, each as its line is
/// written: what tests may do, and the names prose may hold.
#[must_use]
pub fn settings(config: &str) -> BTreeSet<&str> {
    config
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter(|line| !line.starts_with("disallowed-") && !line.starts_with(['{', ']']))
        .collect()
}

/// How a crate's own `clippy.toml` differs from the workspace's file less
/// the bans in `lifted`, one sentence for each difference.
///
/// A ban is known by its path, so a crate may give its own reason for one.
/// It may also ban more than the workspace does.
#[must_use]
pub fn drift(workspace: &str, own: &str, lifted: &[&str]) -> Vec<String> {
    let (kept, held) = (banned(workspace), banned(own));
    let mut found = Vec::new();
    for path in &kept {
        match (held.contains(path), lifted.contains(path)) {
            (true, false) | (false, true) => {}
            (false, false) => found.push(format!(
                "does not ban {path}, which the workspace's clippy.toml bans; repeat the ban, or lift it for this crate in crates/kepler-arch/src/table.rs with the reason"
            )),
            (true, true) => found.push(format!(
                "still bans {path}, which the table lifts for this crate; drop it from the row in crates/kepler-arch/src/table.rs"
            )),
        }
    }
    for path in lifted {
        if !kept.contains(path) {
            found.push(format!(
                "is allowed {path} by the table, which the workspace's clippy.toml does not ban; drop it from the row in crates/kepler-arch/src/table.rs"
            ));
        }
    }
    let written = settings(own);
    for setting in settings(workspace) {
        if !written.contains(setting) {
            found.push(format!(
                "does not repeat `{setting}` from the workspace's clippy.toml"
            ));
        }
    }
    found
}

/// What is wrong with the `clippy.toml` of `package`'s own, or with its
/// having none, given the workspace's file.
fn config(
    workspace: &Workspace,
    package: &Package,
    shared: &str,
) -> Result<Vec<Finding>, ReadError> {
    let file = package.directory.join("clippy.toml");
    let finding = |what: String| Finding {
        file: workspace.label(&file),
        line: 1,
        what,
    };
    // A crate the table does not place is under every ban.
    let bans = table::component(&package.name).map_or(Bans::Workspace, |component| component.bans);
    Ok(match (bans, package.own_clippy_config) {
        (Bans::Workspace, false) | (Bans::Own, _) => Vec::new(),
        (Bans::Workspace, true) => vec![finding(format!(
            "is a clippy.toml of {}'s own, which lifts the workspace's bans on ambient I/O; delete it, or say in crates/kepler-arch/src/table.rs which bans it lifts and why",
            package.name
        ))],
        (Bans::Lifts(_), false) => vec![finding(format!(
            "is missing: the table lifts bans for {}, which carries no clippy.toml of its own; drop the lift from its row",
            package.name
        ))],
        (Bans::Lifts(lifted), true) => drift(shared, &read(&file)?, lifted)
            .into_iter()
            .map(finding)
            .collect(),
    })
}

/// Every place a manifest of `workspace`, or the configuration beside one,
/// breaks a rule.
///
/// # Errors
///
/// When a manifest or a `clippy.toml` cannot be read.
pub fn findings(workspace: &Workspace) -> Result<Vec<Finding>, ReadError> {
    let shared = read(&workspace.root.join("clippy.toml"))?;
    let mut found = Vec::new();
    for package in &workspace.packages {
        let manifest = package.directory.join("Cargo.toml");
        let text = read(&manifest)?;
        found.extend(
            outside_the_table(&text)
                .into_iter()
                .map(|outside| Finding {
                    file: workspace.label(&manifest),
                    line: outside.line,
                    what: format!(
                        "declares {} on its own; declare it in [workspace.dependencies] of the root Cargo.toml and name it here with `workspace = true`",
                        outside.name
                    ),
                }),
        );
        found.extend(config(workspace, package, &shared)?);
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(manifest: &str) -> Vec<(usize, String)> {
        outside_the_table(manifest)
            .into_iter()
            .map(|outside| (outside.line, outside.name))
            .collect()
    }

    #[test]
    fn each_way_of_inheriting_is_read_as_inheriting() {
        let manifest = "[package]\nname = \"a\"\nversion = \"1\"\n\n[dependencies]\none.workspace = true\ntwo = { workspace = true, features = [\"x\"] }\n\n[dependencies.three]\nworkspace = true\n\n[target.'cfg(unix)'.dev-dependencies]\nfour = { workspace = true }\n";
        assert_eq!(names(manifest), Vec::new());
    }

    #[test]
    fn a_version_a_path_or_a_table_of_its_own_is_found_with_its_line() {
        let manifest = "[dependencies]\nserde = \"1\"\nlocal = { path = \"../local\" }\n\n[build-dependencies.cc]\nversion = \"1\"\n\n[workspace.dependencies]\nfine = \"1\"\n";
        assert_eq!(
            names(manifest),
            [
                (2, "serde".to_owned()),
                (3, "local".to_owned()),
                (5, "cc".to_owned())
            ]
        );
    }

    const SHARED: &str = "allow-unwrap-in-tests = true\n\ndisallowed-methods = [\n  { path = \"std::env::args_os\", reason = \"a\" },\n  { path = \"std::fs::read\", reason = \"b\" },\n]\n";

    #[test]
    fn a_copy_less_exactly_the_lifted_bans_does_not_drift() {
        let own = "allow-unwrap-in-tests = true\ndisallowed-methods = [\n  { path = \"std::fs::read\", reason = \"mine\" },\n]\n";
        assert_eq!(
            drift(SHARED, own, &["std::env::args_os"]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_ban_dropped_without_a_lift_or_kept_despite_one_drifts() {
        let own = "allow-unwrap-in-tests = true\ndisallowed-methods = [\n  { path = \"std::env::args_os\", reason = \"a\" },\n]\n";
        let found = drift(SHARED, own, &["std::env::args_os"]);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("still bans std::env::args_os"));
        assert!(found[1].starts_with("does not ban std::fs::read"));
    }

    #[test]
    fn a_setting_that_is_not_repeated_drifts() {
        let own = "disallowed-methods = [\n  { path = \"std::fs::read\", reason = \"b\" },\n]\n";
        assert_eq!(
            drift(SHARED, own, &["std::env::args_os"]),
            ["does not repeat `allow-unwrap-in-tests = true` from the workspace's clippy.toml"]
        );
    }

    #[test]
    fn a_lift_of_a_path_the_workspace_never_banned_is_found() {
        let found = drift(SHARED, SHARED, &["std::process::exit"]);
        assert!(
            found
                .iter()
                .any(|line| line.starts_with("is allowed std::process::exit"))
        );
    }
}
