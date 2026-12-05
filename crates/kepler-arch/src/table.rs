//! The one table that places every crate of the workspace.
//!
//! Every rule in this crate reads its facts from here: which layer a crate
//! is in, whether it is part of the core, which crates of its own layer it
//! may name, and which of the workspace's bans on ambient I/O it lifts. A
//! package that adds or moves a crate changes a row of [`COMPONENTS`] and
//! nothing else. SPEC 3.2 is the prose form of this table, and the two change
//! together.

/// The layers of SPEC 3.2, lowest first:
/// model ← shapes/config/store ← capture/signals ← act/export ← cli.
///
/// The order of the variants is the order of the layers: a crate may name a
/// crate whose layer compares as less than its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    /// L0: `model`, the vocabulary every other crate speaks.
    Model,
    /// L1: `shapes`, `config`, `store`.
    Foundation,
    /// L2: `capture`, `signals`: where exchanges and signals come from.
    Gather,
    /// L3: `act`, `export`: what is done with findings and recordings.
    Deliver,
    /// L4: `cli`, the binary.
    Binary,
    /// Outside the order: the tooling that checks the workspace. It names no
    /// crate of Kepler's, and none names it.
    Tooling,
}

/// What a crate is allowed to be built on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Part of the core (AGENTS.md rule 4): it reaches no runtime, no network
    /// stack, no filesystem walker and no source of randomness through its
    /// normal dependencies, and it builds for `wasm32-unknown-unknown` and
    /// `wasm32-wasip2`.
    Core,
    /// Runs on a host, and may reach a runtime when its package needs one.
    Host,
    /// Tooling that runs on a developer's machine and in CI only.
    Tooling,
}

/// One row of the table: a crate and its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    /// The crate's package name.
    pub name: &'static str,
    /// The layer it is in.
    pub layer: Layer,
    /// Whether it is core, a host crate or tooling.
    pub role: Role,
    /// The crates of its own layer it may name, each with its reason in a
    /// comment on the row.
    pub siblings: &'static [&'static str],
    /// Which of the workspace's bans on ambient I/O it is under, and so
    /// whether it carries a `clippy.toml` of its own.
    pub bans: Bans,
    /// Whether it starts an async runtime: names one of [`RUNTIMES`] as a
    /// dependency of its own code. A crate that does not is awaited on the
    /// runtime of the crate that calls it, and may still reach one through a
    /// dependency (an HTTP client is built on one); only its tests may name
    /// one, to drive what they await.
    pub runtime: bool,
}

/// Which of the bans in the workspace's `clippy.toml` a crate is under.
///
/// Clippy reads the nearest `clippy.toml` and no other, so a crate with a
/// file of its own is under the bans that file repeats and no others. A copy
/// made by hand drifts from the root's file the first time a ban is added
/// there, so what a copy may leave out is declared here and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bans {
    /// Every ban: the crate carries no `clippy.toml` of its own.
    Workspace,
    /// Every ban but the ones listed: the crate carries a `clippy.toml` that
    /// is the workspace's without exactly these, each named by the path it
    /// bans. It may ban more, and it keeps every other setting.
    Lifts(&'static [&'static str]),
    /// Whatever its own `clippy.toml` says. Only the tooling.
    Own,
}

const fn core(name: &'static str, layer: Layer) -> Component {
    Component {
        name,
        layer,
        role: Role::Core,
        siblings: &[],
        bans: Bans::Workspace,
        runtime: false,
    }
}

const fn host(name: &'static str, layer: Layer) -> Component {
    Component {
        role: Role::Host,
        ..core(name, layer)
    }
}

/// Every crate of the workspace. A crate that is not listed here fails the
/// placement rule, and so does a row whose crate no longer exists.
pub const COMPONENTS: &[Component] = &[
    core("kepler-model", Layer::Model),
    core("kepler-shapes", Layer::Foundation),
    // Parsing reaches nothing: the text is handed in. The doctor checks
    // reach the network through `lunarlight-egress-reqwest`, which brings
    // reqwest and tokio (one read-only GET per surface, held to the
    // surface's egress policy), and read directories through `glob`, to
    // match the import and consumer globs. Neither lifts a ban: both are
    // reached through those crates, never through `std::fs` or `std::net`.
    host("kepler-config", Layer::Foundation),
    host("kepler-store", Layer::Foundation),
    host("kepler-capture", Layer::Gather),
    host("kepler-signals", Layer::Gather),
    host("kepler-act", Layer::Deliver),
    host("kepler-export", Layer::Deliver),
    Component {
        // The binary is the caller every other crate is handed its I/O by,
        // so it lifts what it does itself, and no more:
        // - `std::env::args_os`: it reads its own argv;
        // - `std::fs::read_to_string`: `kepler doctor` reads kepler.toml;
        // - `std::fs::create_dir_all`, `std::fs::OpenOptions`,
        //   `std::fs::rename` and `std::fs::remove_file`: `kepler init`
        //   writes its two files beside their places and moves each into
        //   place (removing what it wrote when that fails), and makes
        //   `.github/workflows` where it is missing. What it writes is text
        //   compiled into it, never a captured byte, so rule 1 is not at
        //   stake; captured bytes reach the disk through kepler-store;
        // - `std::process::Command`: its tests run it as a user does, as a
        //   process.
        bans: Bans::Lifts(&[
            "std::env::args_os",
            "std::fs::read_to_string",
            "std::fs::create_dir_all",
            "std::fs::rename",
            "std::fs::remove_file",
            "std::fs::OpenOptions",
            "std::process::Command",
        ]),
        // The one crate that starts a runtime: the doctor's checks are
        // async, and `lunarlight-egress-reqwest` sends on tokio, so `main`
        // builds tokio's current-thread runtime (with the I/O and timer
        // drivers reqwest needs) and blocks on the command. Every library
        // below it stays runtime-agnostic and is awaited on this one.
        runtime: true,
        ..host("kepler-cli", Layer::Binary)
    },
    Component {
        name: "kepler-arch",
        layer: Layer::Tooling,
        role: Role::Tooling,
        siblings: &[],
        // It reads the manifests and the sources from disk, and runs cargo.
        bans: Bans::Own,
        runtime: false,
    },
];

/// What a core crate may not reach through its normal dependencies, each
/// with what it is. An async runtime or a network stack is a runtime the
/// core may not carry (AGENTS.md rule 4); a filesystem walker is I/O; a
/// source of randomness makes output differ between runs (rule 3), and does
/// not build for `wasm32-unknown-unknown` without a host to ask.
pub const FORBIDDEN_IN_CORE: &[(&str, &str)] = &[
    ("tokio", "an async runtime"),
    ("async-std", "an async runtime"),
    ("smol", "an async runtime"),
    ("async-executor", "an async runtime"),
    ("async-io", "an async runtime"),
    ("mio", "an async runtime"),
    ("hyper", "an HTTP stack"),
    ("reqwest", "an HTTP stack"),
    ("ureq", "an HTTP stack"),
    ("isahc", "an HTTP stack"),
    ("curl", "an HTTP stack"),
    ("socket2", "a socket library"),
    ("walkdir", "a filesystem walker"),
    ("glob", "a filesystem walker"),
    ("tempfile", "filesystem I/O"),
    ("notify", "filesystem I/O"),
    ("getrandom", "a source of randomness"),
    ("rand", "a source of randomness"),
];

/// The async runtimes a crate starts by naming one as a dependency of its
/// own code, which only a crate whose row says `runtime` may do.
pub const RUNTIMES: &[&str] = &["tokio", "async-std", "smol", "async-executor"];

/// What every package name of the workspace starts with.
pub const PREFIX: &str = "kepler-";

/// The row for `name`, if the table places it.
#[must_use]
pub fn component(name: &str) -> Option<&'static Component> {
    COMPONENTS.iter().find(|component| component.name == name)
}

/// The core crates, in the table's order. These are the crates the wasm32
/// builds compile and the no-runtime rule reads.
pub fn core_crates() -> impl Iterator<Item = &'static str> {
    COMPONENTS
        .iter()
        .filter(|component| component.role == Role::Core)
        .map(|component| component.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_layers_are_ordered_as_spec_3_2_orders_them() {
        assert!(Layer::Model < Layer::Foundation);
        assert!(Layer::Foundation < Layer::Gather);
        assert!(Layer::Gather < Layer::Deliver);
        assert!(Layer::Deliver < Layer::Binary);
    }

    #[test]
    fn the_core_is_the_model_and_the_shapes() {
        let core: Vec<&str> = core_crates().collect();
        assert_eq!(core, ["kepler-model", "kepler-shapes"]);
    }

    #[test]
    fn every_crate_of_spec_3_2_has_its_row() {
        let rows: Vec<(&str, Layer)> = COMPONENTS
            .iter()
            .map(|component| (component.name, component.layer))
            .collect();
        assert_eq!(
            rows,
            [
                ("kepler-model", Layer::Model),
                ("kepler-shapes", Layer::Foundation),
                ("kepler-config", Layer::Foundation),
                ("kepler-store", Layer::Foundation),
                ("kepler-capture", Layer::Gather),
                ("kepler-signals", Layer::Gather),
                ("kepler-act", Layer::Deliver),
                ("kepler-export", Layer::Deliver),
                ("kepler-cli", Layer::Binary),
                ("kepler-arch", Layer::Tooling),
            ]
        );
    }

    #[test]
    fn only_the_binary_starts_a_runtime() {
        let starting: Vec<&str> = COMPONENTS
            .iter()
            .filter(|component| component.runtime)
            .map(|component| component.name)
            .collect();
        assert_eq!(starting, ["kepler-cli"]);
    }

    #[test]
    fn no_crate_is_listed_twice() {
        for component in COMPONENTS {
            let rows = COMPONENTS
                .iter()
                .filter(|other| other.name == component.name);
            assert_eq!(
                rows.count(),
                1,
                "{} is listed more than once",
                component.name
            );
        }
    }

    #[test]
    fn every_sibling_is_a_row_of_the_same_layer() {
        for component in COMPONENTS {
            for name in component.siblings {
                let other = super::component(name).expect("a named crate is in the table");
                assert_eq!(other.layer, component.layer, "{name} is not a sibling");
            }
        }
    }
}
