use std::collections::BTreeMap;

use super::{Violation, violations};
use crate::table::COMPONENTS;
use crate::workspace::{Dependency, Kind, Package, Workspace};

fn package(name: &str, dependencies: &[&str]) -> Package {
    Package {
        name: name.to_owned(),
        dependencies: dependencies
            .iter()
            .map(|name| Dependency {
                name: (*name).to_owned(),
                kind: Kind::Normal,
            })
            .collect(),
        ..Package::default()
    }
}

/// Every crate of the table, with no dependency, and `changed` in place of
/// the row of the same name.
fn workspace(changed: &Package) -> Workspace {
    let packages = COMPONENTS
        .iter()
        .map(|row| {
            if row.name == changed.name {
                changed.clone()
            } else {
                package(row.name, &[])
            }
        })
        .collect();
    Workspace {
        root: "/workspace".into(),
        packages,
    }
}

#[test]
fn the_table_as_a_workspace_keeps_every_rule() {
    assert_eq!(
        violations(&workspace(&package("kepler-model", &[]))),
        Vec::new()
    );
}

#[test]
fn a_downward_edge_is_allowed_at_every_layer() {
    for (from, to) in [
        ("kepler-shapes", "kepler-model"),
        ("kepler-capture", "kepler-store"),
        ("kepler-act", "kepler-signals"),
        ("kepler-cli", "kepler-export"),
        ("kepler-cli", "kepler-model"),
    ] {
        assert_eq!(
            violations(&workspace(&package(from, &[to]))),
            Vec::new(),
            "{from} -> {to}"
        );
    }
}

#[test]
fn an_upward_edge_is_refused() {
    assert_eq!(
        violations(&workspace(&package("kepler-model", &["kepler-act"]))),
        [Violation::Upward {
            from: "kepler-model".to_owned(),
            to: "kepler-act".to_owned(),
        }]
    );
}

#[test]
fn a_sideways_edge_is_refused() {
    let found = violations(&workspace(&package("kepler-store", &["kepler-shapes"])));
    assert_eq!(
        found,
        [Violation::Sideways {
            from: "kepler-store".to_owned(),
            to: "kepler-shapes".to_owned(),
        }]
    );
    assert_eq!(
        found[0].to_string(),
        "kepler-store depends on kepler-shapes, which is in its own layer; move what they share into a lower layer"
    );
}

#[test]
fn the_tooling_names_no_crate_and_is_named_by_none() {
    assert_eq!(
        violations(&workspace(&package("kepler-cli", &["kepler-arch"]))),
        [Violation::Tooling {
            from: "kepler-cli".to_owned(),
            to: "kepler-arch".to_owned(),
        }]
    );
    assert_eq!(
        violations(&workspace(&package("kepler-arch", &["kepler-model"]))).len(),
        1
    );
}

#[test]
fn a_core_crate_that_reaches_a_runtime_is_named_with_the_chain() {
    let mut model = package("kepler-model", &[]);
    model.reaches = BTreeMap::from([(
        "tokio".to_owned(),
        vec!["helper".to_owned(), "tokio".to_owned()],
    )]);
    let found = violations(&workspace(&model));
    assert_eq!(
        found,
        [Violation::Runtime {
            from: "kepler-model".to_owned(),
            what: "an async runtime",
            chain: vec!["helper".to_owned(), "tokio".to_owned()],
        }]
    );
    assert!(found[0].to_string().contains("through helper -> tokio"));
}

#[test]
fn a_host_crate_may_reach_a_runtime() {
    let mut capture = package("kepler-capture", &[]);
    capture.reaches = BTreeMap::from([("tokio".to_owned(), vec!["tokio".to_owned()])]);
    assert_eq!(violations(&workspace(&capture)), Vec::new());
}

#[test]
fn only_the_binary_may_name_a_runtime() {
    assert_eq!(
        violations(&workspace(&package("kepler-cli", &["tokio"]))),
        Vec::new()
    );
    let found = violations(&workspace(&package("kepler-config", &["tokio"])));
    assert_eq!(
        found,
        [Violation::StartsRuntime {
            from: "kepler-config".to_owned(),
            runtime: "tokio".to_owned(),
        }]
    );
    assert!(found[0].to_string().contains("only the binary starts one"));
}

#[test]
fn a_library_s_tests_may_name_a_runtime() {
    let mut config = package("kepler-config", &[]);
    config.dependencies.push(Dependency {
        name: "tokio".to_owned(),
        kind: Kind::Dev,
    });
    assert_eq!(violations(&workspace(&config)), Vec::new());
}

#[test]
fn a_crate_without_a_row_is_named() {
    let mut workspace = workspace(&package("kepler-model", &[]));
    workspace.packages.push(package("kepler-extra", &[]));
    assert_eq!(
        violations(&workspace),
        [Violation::Unplaced {
            name: "kepler-extra".to_owned()
        }]
    );
}

#[test]
fn a_row_without_a_crate_is_named() {
    let mut workspace = workspace(&package("kepler-model", &[]));
    workspace
        .packages
        .retain(|package| package.name != "kepler-export");
    assert_eq!(
        violations(&workspace),
        [Violation::Stale {
            name: "kepler-export".to_owned()
        }]
    );
}

#[test]
fn a_publishable_crate_is_named() {
    let mut model = package("kepler-model", &[]);
    model.publishable = true;
    assert_eq!(
        violations(&workspace(&model)),
        [Violation::Publishable {
            name: "kepler-model".to_owned()
        }]
    );
}
