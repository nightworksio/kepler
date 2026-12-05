#!/usr/bin/env bash
# Installs one CI tool into ~/.cargo/bin from its release, pinned by version and
# by the SHA-256 of the asset. Where a release lists checksums, the pin is the
# one it lists; where it lists none, the one first downloaded. The pins are
# Lunarlight's.
set -euo pipefail

tool="${1:?usage: install-tool.sh <cargo-nextest|cargo-deny>}"

case "$tool" in
  cargo-nextest)
    version="0.9.152"
    url="https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-${version}/cargo-nextest-${version}-x86_64-unknown-linux-gnu.tar.gz"
    sha256="d039b43c3e0958441b6ad0a39c8884d018b3d2e8fb9928f209074b1100b5e17a"
    member="cargo-nextest"
    ;;
  cargo-deny)
    version="0.22.2"
    url="https://github.com/EmbarkStudios/cargo-deny/releases/download/${version}/cargo-deny-${version}-x86_64-unknown-linux-musl.tar.gz"
    sha256="9f831cfb5d03a5093c0810091a7bd3b5e4724a1288cbe5718d8ce8cef2590adf"
    member="cargo-deny-${version}-x86_64-unknown-linux-musl/cargo-deny"
    ;;
  *)
    echo "no pin for ${tool}" >&2
    exit 2
    ;;
esac

archive="${RUNNER_TEMP:-/tmp}/${tool}.${url##*.}"
curl -sSfL --proto '=https' --tlsv1.2 --retry 3 --retry-delay 2 --retry-all-errors -o "$archive" "$url"
sha256sum --check --strict <<<"${sha256}  ${archive}"
mkdir -p "${HOME}/.cargo/bin"
tar xzf "$archive" -C "${HOME}/.cargo/bin" --strip-components="$(tr -cd '/' <<<"$member" | wc -c)" "$member"
rm -f "$archive"
echo "${tool} ${version}"
