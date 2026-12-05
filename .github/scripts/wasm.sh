#!/usr/bin/env bash
# Builds every core crate for both wasm32 targets, with every warning an
# error (AGENTS.md rule 4). The list of core crates is asked of kepler-arch,
# whose table is the one place that says which crates are core.
set -euo pipefail

cd "$(dirname "$0")/../.."

packages=()
while IFS= read -r name; do
  packages+=(-p "$name")
done < <(cargo run --quiet --locked -p kepler-arch -- core)

if [[ "${#packages[@]}" -eq 0 ]]; then
  echo "wasm: kepler-arch named no core crate, so nothing would be built" >&2
  exit 1
fi

for target in wasm32-unknown-unknown wasm32-wasip2; do
  echo "wasm: ${target}: ${packages[*]}"
  RUSTFLAGS="-D warnings" cargo build --locked --target "$target" "${packages[@]}"
done
