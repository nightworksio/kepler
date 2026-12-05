# ADR-0002: Everything is scrubbed before it reaches disk

**Status:** Accepted
**Date:** 2026-12-05

## Context

Kepler records real traffic to third-party APIs: requests carrying bearer
tokens and API keys, responses carrying customer data. It gets that traffic
from three places: cassettes test suites already recorded, probes it makes
itself, and a recording proxy in front of any command (SPEC 1.3, 3.4). Under
ADR-0001 what it records is committed to a git repository, often a shared
watch repository, and quoted in issues and pull requests. A secret that is
written once is in the history for good.

## Decision

1. **Every exchange passes through `lunarlight-redact` before any write**,
   and through the cassette leak gate, which refuses to write a secret Kepler
   holds for the run (AGENTS.md rule 1, SPEC 3.9). There is no write path
   around them.

2. **Imported cassettes are scrubbed again.** A cassette may have been
   recorded before scrubbing was tightened, so import re-runs `redact`
   (SPEC 3.4).

3. **Shapes store no values**, except enum candidates on fields marked
   enum-like, and those go through `redact` first (SPEC 3.5).

4. **Secrets reach Kepler only through `lunarlight-secret`**: the
   environment, `_FILE` variables or a secrets directory (SPEC 3.9).

5. **Production sampling sends shapes by default.** Scrubbed bodies leave a
   server only on routes that are listed, rate-capped and passed through the
   leak gate (SPEC 7.5).

6. **The rule is held by tests, not by review.** `kepler-arch` refuses a
   type that derives `Debug` or `Serialize` over a field named like a
   credential unless it is held in a `Secret`; the workspace's `clippy.toml`
   bans file writes in every crate whose row in the architecture table does
   not lift them; and the store's own tests (TODO S1.3) prove that nothing
   unscrubbed is written.

## Alternatives

**Scrub on export, store raw locally.** Raw recordings would help debugging.
It lost because "locally" is a git working tree under ADR-0001: one
`git add .` publishes it.

**Exclude sensitive headers by name only.** Simple and fast. It lost because
credentials also appear in query strings, bodies and error messages, which
is what `lunarlight-redact`'s rules and the leak gate's known-secret check
cover.

**Encrypt recordings at rest instead of scrubbing.** It lost because a
committed ciphertext is still a committed secret, readable by whoever ever
gets the key, and because fixtures exported to tests must be readable.

## Consequences

**A recording is never byte-for-byte what the vendor sent.** Exported
fixtures and the mock server answer with scrubbed values, so a test that
depends on a real token's shape uses a placeholder of the same shape.

**A missing redaction rule is a Lunarlight change**, made there first
(ADR-0004), so every project that scrubs with it gains it.

**Every crate that writes is visible.** Lifting the write ban for a crate
is a row in `crates/kepler-arch/src/table.rs`, reviewed like any other
change.

## Related

- [ADR-0001](0001-the-repository-is-the-database.md): why what is written
  is public to everyone with the repository
- [ADR-0004](0004-built-on-lunarlight.md): where `redact`, the leak gate and
  `secret` come from
- AGENTS.md rule 1; SPEC 1.3, 3.4, 3.5, 3.9 and 7.5, which this records
