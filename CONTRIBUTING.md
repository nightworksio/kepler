# Contributing

This page says what a contribution needs, how to check one before you push
it, and where the design is written down. A vulnerability is reported
privately, as [SECURITY.md](SECURITY.md) says, and everyone here keeps the
[code of conduct](CODE_OF_CONDUCT.md). Kepler's source is public and all
rights are reserved, as [LICENSE](LICENSE) says.

## Setup

- **Rust through rustup.** `rust-toolchain.toml` pins the toolchain, with
  rustfmt, clippy, `llvm-tools-preview` and the `wasm32-unknown-unknown` and
  `wasm32-wasip2` targets, and rustup installs it on the first `cargo`
  command. The oldest supported toolchain, `rust-version` in `Cargo.toml`, is
  installed with `rustup toolchain install 1.95 --profile minimal`.
- **[just](https://just.systems)** runs the gates.
- **cargo-nextest** runs the suite. **cargo-deny**, **typos**,
  **actionlint**, **zizmor** and **shellcheck** run the checks beside it. A
  recipe whose tool is missing fails; none is skipped.

## The local gate

`just ci` runs what CI runs and stops at the first failure. Run it before
you open a pull request. Each step is a recipe of its own:

| Recipe | What it holds |
|--------|---------------|
| `just fmt` | `cargo fmt --all --check` |
| `just clippy` | clippy, pedantic, with every warning an error, without and with every feature |
| `just test` | the suite under nextest, the architecture tests among it, and the doctests |
| `just arch` | the architecture tests alone |
| `just msrv` | the workspace checked on the oldest supported toolchain |
| `just wasm` | the core crates built for both wasm32 targets |
| `just deny` | licences, advisories, bans and sources of every dependency |
| `just typos` | spelling |
| `just workflows` | actionlint, zizmor and shellcheck over `.github` |

Four recipes are not part of the gate. `just schemas` rewrites the JSON
Schemas under `schemas/` from the types of `kepler-model`; `just test` fails
while a checked-in schema differs from what the types generate, so a change
to a stored type runs it and commits the result. `just links` checks every
link in the Markdown and asks the network. `just fuzz` and `just e2e` say
what will live there and fail until it does: the fuzz targets arrive with
TODO S2.1, S3.1 and S3.3, the end-to-end suite with S2.2.

Each tool reads its configuration from the repository's root: `clippy.toml`,
`rustfmt.toml`, `deny.toml`, `typos.toml`, `lychee.toml`, `cliff.toml` and
`.config/nextest.toml`. The tools CI installs are pinned by version and
SHA-256 in [`.github/scripts/install-tool.sh`](.github/scripts/install-tool.sh),
and every action by its full commit SHA.

## The rules a change is held to

[AGENTS.md](AGENTS.md) lists the rules you cannot break. Each is held by a
test or a CI step, so a change that breaks one fails rather than waits for a
reviewer to notice. `kepler-arch` reads this table and fails while a rule of
AGENTS.md has no row here, or a row quotes words its rule no longer says.
The last column is what only a later package can test, with that package.

| # | Rule | Held by | Still to come |
|---|------|---------|---------------|
| 1 | Nothing reaches disk unscrubbed | `kepler-arch` over every `src/`: no type derives `Debug` or `Serialize` over a field named like a credential unless it is a `Secret`. `clippy.toml` bans every file write, and `kepler-arch` refuses a crate's own `clippy.toml` that lifts a ban without its row in the table. `kepler-store` writes a cassette only as a `Scrubbed`, which only `lunarlight-cassette`'s scrub and leak gate make (a `compile_fail` doctest), refuses every file that holds a secret the run knows, and scrubs a run's error messages; its tests write a known secret every way and find it on disk in none | S2.1: the second `redact` pass on import |
| 2 | Probes are read-only | `clippy.toml` bans sockets and name resolution outside an egress adapter, and `kepler-arch` keeps HTTP stacks out of the core | S2.2: a mutating probe to a surface that is not `sandbox`, and a host no surface configures, are both refused, tested end to end |
| 3 | Deterministic output | `clippy.toml` bans reading the clock outside a clock port, and `kepler-arch` keeps every source of randomness out of the core. `kepler-store` writes every JSON file in one canonical form (every key sorted, two-space indents, one final newline) and its tests write every file twice, and back from what they read, byte-identical. `deny.toml` refuses serde_json's `preserve_order`, which would unsort them | S3.1, S3.3: the merge and diff laws under proptest |
| 4 | have no runtime and build for wasm32 | `kepler-arch` over `cargo metadata`: no async runtime, HTTP stack, socket, filesystem walker or randomness reachable from the core. The `wasm` job and `just wasm` build it for `wasm32-unknown-unknown` and `wasm32-wasip2` | |
| 5 | no `unsafe` | The workspace lints (`unsafe_code` forbidden; `unwrap_used`, `expect_used`, `panic`, `todo` denied) and `kepler-arch` over every `src/`: no `#[allow]` or `#[expect]`, no `unwrap(`, `expect(`, `panic!` or `todo!` outside `#[cfg(test)]`, no `unsafe`, every crate on the workspace lints and every root with `#![forbid(unsafe_code)]` | |
| 6 | Never a docs site | `kepler-arch` over every file: no page, stylesheet, page template, site generator configuration or GitHub Pages workflow outside test inputs. `deny.toml` bans the crates that build sites or render pages | |
| 7 | Plugins are sandboxed and deterministic | `deny.toml` bans native plugin loaders, script engines and every WASM host but wasmtime | D2: the sandbox (no fs, net, clock or random), fuel and memory limits, and the same-bytes-out test |

Four more rules of the workspace's shape are held the same way:

| Rule | Held by |
|------|---------|
| Every crate is in a layer, and names only crates of lower layers: model ← shapes, config, store ← capture, signals ← act, export ← cli | `kepler-arch`, over `cargo metadata` |
| Every dependency is declared in `[workspace.dependencies]`, and a crate names it with `workspace = true` | `kepler-arch`, over every manifest |
| Only a crate the table allows carries a `clippy.toml` of its own, and it is the workspace's file less exactly the bans the table lifts | `kepler-arch`, over every `clippy.toml` |
| Nothing is publishable | `kepler-arch`, over `cargo metadata` |

A new crate is placed in the table in
[`crates/kepler-arch/src/table.rs`](crates/kepler-arch/src/table.rs) before
it builds. That table is the one place that says which layer a crate is in,
whether it is part of the core, and which of the workspace's bans on ambient
I/O it lifts.

## Commits and pull requests

- **One package per pull request,** each in its own worktree, and it ticks
  its box in [TODO.md](TODO.md).
- **Conventional subjects.** Every commit subject, and the pull request's
  title, is `type(scope): subject`. The type is one of `feat`, `fix`, `docs`,
  `refactor`, `test`, `chore`, `ci`, `perf`, `build`, `style` and `revert`.
  The scope is optional and lowercase, and a `!` before the colon marks a
  breaking change.
- **Commits are signed.**
- **A pull request that adds a rule or a gate proves it**: its body shows
  the command that fails when the rule is broken, and the lines it fails
  with.
- **A change that follows a decision names it** in the body, by its ADR
  number.

## Finding your way

- **[SPEC.md](SPEC.md) is the design** and [TODO.md](TODO.md) is the work.
- **[The decisions](.docs/adr/README.md)** give each choice a reasonable
  engineer could have made otherwise, the alternatives and why they lost.

## Maintainers and decisions

- **There is one maintainer,** as [`.github/CODEOWNERS`](.github/CODEOWNERS)
  says.
- **Design is decided by ADR.** Until the first release is tagged, a changed
  decision is written in place in its ADR.
