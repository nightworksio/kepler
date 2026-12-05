# ADR-0004: Kepler is built on Lunarlight

**Status:** Accepted
**Date:** 2026-12-05

## Context

Kepler handles secrets, makes outbound HTTP calls under a policy, scrubs
recorded traffic, reads and writes cassettes, explains its errors and
reports on its own configuration. Every NightWorks project needs the same
pieces, and Lunarlight (`../lunarlight`) exists to provide them once, as
independent components with one answer in every language.

Kepler's own outputs are consumed outside Rust: exported fixtures are
replayed in PHP and TypeScript tests (SPEC 3.7), and the cassette format is
the one those test suites already record.

## Decision

1. **Kepler uses Lunarlight's components instead of writing its own** secret
   handling, HTTP values, egress policy, redaction, cassettes, problems,
   doctor reports, fakes and clock (AGENTS.md, SPEC 3.1): `secret`, `http`,
   `egress` with its reqwest adapter, `redact`, `cassette`, `problem`,
   `doctor`, `testkit` and `clock`.

2. **A missing piece is added to Lunarlight first.** When a component lacks
   something Kepler needs, the change is a Lunarlight pull request, and
   Kepler takes it from there (AGENTS.md). The same holds for source-code
   facts in v0.2, which come from `lunarlight-facts` (TODO D1).

3. **Kepler's formats are Lunarlight's.** Exchanges are `lunarlight-cassette`
   v1 files, problems are `lunarlight-problem`, and `kepler doctor` reports
   in the shared doctor schema (SPEC 3.3, 3.4).

4. **Kepler holds Lunarlight's code rules** (AGENTS.md rule 5) and its
   workspace conventions, checked by its own `kepler-arch`.

## Alternatives

**Write the pieces inside Kepler.** Faster to start, no cross-repository
change. It lost because the scrubber and the egress policy are the
security-critical parts, and a second copy follows slightly different rules;
a fix in one would never reach the other.

**Use general-purpose crates directly (reqwest, a regex scrubber, VCR-style
fixtures).** It lost because the cassette format has to be replayed by PHP
and TypeScript test suites that already use Lunarlight's loaders, and
because the leak gate and the outward egress check are Lunarlight's, not a
crate's default.

## Consequences

**Kepler waits on Lunarlight.** S1 onward needs Lunarlight P1 (secret,
clock, http, problem), P2.1 (redact) and P3 (egress, cassette, doctor,
testkit); the frozen cassette v1 schema (P3.4) is the hard blocker for
import (SPEC 5, TODO).

**How the dependency is declared is settled when the first one is added.**
SPEC 5 names a path dependency on the in-progress Lunarlight branch until
the crates land; S0 adds no Lunarlight dependency, and the first package
that does records the form it takes here.

**Licences combine.** Lunarlight is under the Hippocratic License 3.0,
which allows a source-public, all-rights-reserved project to build on it
(SPEC 1.5). Lunarlight's terms apply to Lunarlight's code.

## Related

- [ADR-0002](0002-everything-is-scrubbed-before-disk.md): `redact`, the leak
  gate and `secret`
- [ADR-0003](0003-probes-are-read-only.md): `egress`
- AGENTS.md; SPEC 1.5, 3.1 and 5, which this records
