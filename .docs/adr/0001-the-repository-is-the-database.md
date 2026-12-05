# ADR-0001: The repository is the database

**Status:** Accepted
**Date:** 2026-12-05

## Context

Kepler keeps state between runs: the learned shape of every endpoint, the
scrubbed exchanges they were learned from, the last version of each vendor's
OpenAPI document, the cursors of feeds and registries, inferred path
templates, the findings already reported, and a record of each run (SPEC
3.8).

That state is also what a team reviews. When a vendor drops a field, the
useful artefact is a diff of the shape next to the code that reads it, and a
pull request that updates the fixtures (SPEC 1.3, step 4).

The tools that inferred shapes from traffic before (Optic, Akita) kept their
state in a hosted service, and were acquired and wound down (SPEC 1.1).

## Decision

1. **The state store is a directory, `.kepler/`, in a git repository.**
   There is no server and no database in v0.1 (SPEC 1.4, 3.1, 6). The
   layout is SPEC 3.8's, and `kepler-store` owns it.

2. **The state lives where the team chooses**: in the consumer repository
   itself, or in one central watch repository that watches many. NightWorks
   uses one private watch repository whose consumers point into each
   project (SPEC 3.1, 3.8).

3. **A change of state is a commit.** Kepler's GitHub integration opens one
   rolling pull request per run with the new shapes, fixtures and cursors
   (SPEC 3.7). Accepting a shape is merging it; a finding closes when the
   drift disappears or that pull request merges.

4. **Every file is deterministic and every write atomic.** Sorted keys,
   stable float formatting, temp file plus rename (SPEC 3.8, AGENTS.md
   rule 3), so a diff shows only real change and an interrupted run leaves
   no half-written file.

## Alternatives

**A hosted service.** It would see every user's vendors at once and need no
CI setup. It lost because Kepler is explicitly not a hosted service (SPEC
1.4): it runs in your CI and on your machine, and the products that took
this route did not outlive their acquisitions.

**A database beside the CLI (SQLite or Postgres).** Queries over history
would be easier. It lost because a change would then be a row nobody
reviews: the shape diff, the reason to look, would live outside the pull
request where the adapter code is.

**The Actions cache or artefacts.** Nothing to commit, nothing to merge. It
lost because both expire and neither is reviewed; a baseline that silently
disappears turns every field into "new".

## Consequences

**State is reviewable and revertible.** `git log .kepler/` is the history of
a vendor's API as Kepler saw it, and a wrong baseline is reverted like any
commit.

**Determinism is a correctness rule, not a nicety.** A file that changes
without its content changing is noise in every pull request, so AGENTS.md
rule 3 is held by tests (S1.3) and the core cannot read the clock or a
source of randomness (`kepler-arch`).

**The repository holds recorded traffic**, so ADR-0002 is what makes it
safe to commit.

**History grows.** Cassettes are rotated, keeping three months (SPEC 3.8).

## Related

- [ADR-0002](0002-everything-is-scrubbed-before-disk.md): what may be written
  into the repository
- SPEC 1.4, 3.1, 3.7, 3.8 and 6, which this records
