use std::path::{Path, PathBuf};

use kepler_arch::{Workspace, graph, ledger, manifests, source, tree};

fn root() -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.canonicalize().expect("the workspace's root exists")
}

fn workspace() -> Workspace {
    Workspace::read(&root()).expect("cargo metadata describes the workspace")
}

/// Fails with every sentence on a line of its own, so one run names every
/// place a rule is broken.
fn held(rule: &str, broken: &[String]) {
    assert!(broken.is_empty(), "{rule}:\n  {}\n", broken.join("\n  "));
}

/// SPEC 3.2 and AGENTS.md rules 3 and 4: the layering read from `cargo
/// metadata`, no runtime, I/O or randomness in the core, every crate placed,
/// and nothing publishable.
#[test]
fn the_dependency_graph_keeps_its_rules() {
    let broken: Vec<String> = graph::violations(&workspace())
        .iter()
        .map(ToString::to_string)
        .collect();
    held("the dependency graph breaks a rule", &broken);
}

/// AGENTS.md rules 1 and 5: no suppressed lint, no way to stop the process
/// outside tests, no `unsafe`, and no derive that writes a credential out.
#[test]
fn every_source_keeps_its_rules() {
    let broken: Vec<String> = source::findings(&workspace())
        .expect("every source can be read")
        .iter()
        .map(ToString::to_string)
        .collect();
    held("a source breaks a rule", &broken);
}

/// Every dependency is declared in `[workspace.dependencies]` and nowhere
/// else, and only a crate the table allows carries a `clippy.toml` of its
/// own, which would lift the bans on ambient I/O (rules 1, 3 and 4).
#[test]
fn every_manifest_keeps_its_rules() {
    let broken: Vec<String> = manifests::findings(&workspace())
        .expect("every manifest can be read")
        .iter()
        .map(ToString::to_string)
        .collect();
    held("a manifest breaks a rule", &broken);
}

/// AGENTS.md rule 6: never a docs site.
#[test]
fn no_file_is_part_of_a_docs_site() {
    let broken: Vec<String> = tree::findings(&workspace())
        .expect("the repository can be read")
        .iter()
        .map(ToString::to_string)
        .collect();
    held("a file makes a docs site", &broken);
}

/// AGENTS.md, all of it: every rule names the test or CI step that holds
/// it, in CONTRIBUTING.md.
#[test]
fn every_rule_of_agents_md_is_held() {
    let read = |name: &str| {
        std::fs::read_to_string(root().join(name)).expect("the file is in the repository")
    };
    let broken = ledger::check(&read("AGENTS.md"), &read("CONTRIBUTING.md"));
    held("a rule of AGENTS.md is not held", &broken);
}

#[test]
fn the_workspace_is_read_with_its_sources() {
    let workspace = workspace();
    let arch = workspace
        .packages
        .iter()
        .find(|package| package.name == "kepler-arch")
        .expect("this crate is a member");
    assert_eq!(arch.roots.len(), 2, "a library and a binary");
    assert!(arch.reaches.contains_key("cargo_metadata"));
    assert_eq!(workspace.label(&arch.directory), "crates/kepler-arch");
    assert!(arch.own_clippy_config, "it reads the workspace from disk");
    assert!(!arch.publishable);
    let model = workspace
        .packages
        .iter()
        .find(|package| package.name == "kepler-model")
        .expect("the crate is a member");
    assert!(!model.own_clippy_config);
}
