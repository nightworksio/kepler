# Kepler's tasks. `just` lists them.
default:
    @just --list

# The architecture tests are part of `test`: they are ordinary tests of
# `kepler-arch`, so the suite cannot pass without them. `arch` runs them
# alone. CI (.github/workflows/ci.yml) runs the same gates, one job each.

# Everything CI's gate holds, stopping at the first failure.
ci: fmt clippy test msrv wasm deny typos workflows

# Formatting, checked and not rewritten.
fmt:
    cargo fmt --all --check

# Clippy, pedantic, with every warning an error, without and with features.
clippy:
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

# nextest runs each test in a process of its own. It runs no doctest, so
# cargo test runs those beside it.

# The suite, the architecture tests among it.
test:
    cargo nextest run --workspace --all-features --locked --profile ci
    cargo test --doc --workspace --all-features --locked

# The architecture tests alone: layering, runtimes, manifests, sources, the
# docs-site rule and the ledger of AGENTS.md's rules.
arch:
    cargo nextest run --all-features --locked --profile ci -p kepler-arch

# The oldest toolchain is `rust-version` in Cargo.toml. It builds into a
# directory of its own, so it does not make the pinned toolchain rebuild
# everything afterwards.

# The workspace on the oldest toolchain it promises.
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    declared="$(sed -n 's/^rust-version = "\(.*\)"$/\1/p' Cargo.toml)"
    echo "msrv: ${declared}"
    RUSTUP_TOOLCHAIN="${declared}" cargo check --workspace --all-targets --locked --target-dir target/msrv

# The core crates (AGENTS.md rule 4), built for both wasm32 targets.
wasm:
    .github/scripts/wasm.sh

# Licences, advisories, bans and sources of every dependency.
deny:
    cargo deny --locked check

# Spelling.
typos:
    typos

# `kepler init` writes crates/kepler-cli/src/init/kepler.yml into a user's
# repository, so it is held to the same checks as Kepler's own workflows.

# The workflows and the scripts, checked without the network.
workflows:
    actionlint
    actionlint crates/kepler-cli/src/init/kepler.yml
    zizmor --offline . crates/kepler-cli/src/init/kepler.yml
    shellcheck .github/scripts/*.sh

# Not part of `ci`: it rewrites files. `just test` holds `schemas/` to what
# the types generate and fails until this has been run and its result
# committed. Each file is written beside its place and moved there, so a
# failed run leaves the old one whole.

# Rewrite schemas/ from the types of kepler-model.
schemas:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --quiet --locked -p kepler-model --example schemas
    names="$(cargo run --quiet --locked -p kepler-model --example schemas < /dev/null)"
    for name in ${names}; do
        printf '%s' "${name}" | cargo run --quiet --locked -p kepler-model --example schemas > "schemas/${name}.schema.json.new"
        mv "schemas/${name}.schema.json.new" "schemas/${name}.schema.json"
        echo "schemas: schemas/${name}.schema.json"
    done

# Not part of `ci`: it rewrites files. `just test` holds `errors.json` and
# `ERRORS.md` to the problem codes Kepler declares, and refuses a published
# code that is removed or given to another problem.

# Rewrite the error index from the codes of kepler-config.
errors:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --quiet --locked -p kepler-config --example errors
    printf json | cargo run --quiet --locked -p kepler-config --example errors > errors.json.new
    printf page | cargo run --quiet --locked -p kepler-config --example errors > ERRORS.md.new
    mv errors.json.new errors.json
    mv ERRORS.md.new ERRORS.md
    echo "errors: errors.json, ERRORS.md"

# Not part of `ci`: it asks the network.

# Every link in the Markdown.
links:
    lychee --no-progress --config lychee.toml .

# Not part of `ci`: it needs the nightly toolchain and cargo-fuzz, and there
# is nothing to fuzz yet. SPEC 4 asks for fuzz targets over the shape
# inference and the diff (TODO S3.1, S3.3) and the cassette import (S2.1), in
# a `fuzz/` workspace of their own. Until the first lands, this says so and
# fails.

# Fuzz one target, or list the targets.
fuzz TARGET='' *ARGS='':
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ ! -f fuzz/Cargo.toml ]]; then
        echo "fuzz: there is no fuzz workspace yet; S2.1 (cassette import), S3.1 (inference) and S3.3 (diff) add its targets" >&2
        exit 1
    fi
    if [[ -z "{{TARGET}}" ]]; then
        cargo +nightly fuzz list --fuzz-dir fuzz
    else
        cargo +nightly fuzz run --fuzz-dir fuzz "{{TARGET}}" {{ARGS}}
    fi

# Not part of `ci` until it exists. SPEC 4: the CLI run end to end against a
# fake vendor server built from `lunarlight-testkit`, first for the probes
# (TODO S2.2) and the recording proxy (S2.3). Until the suite lands, this
# says so and fails.

# The end-to-end suite.
e2e *ARGS:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ ! -d crates/kepler-cli/tests/e2e ]]; then
        echo "e2e: there is no end-to-end suite yet; S2.2 adds it in crates/kepler-cli/tests/e2e, against a fake vendor server from lunarlight-testkit" >&2
        exit 1
    fi
    cargo nextest run --locked --profile ci -p kepler-cli --test e2e {{ARGS}}
