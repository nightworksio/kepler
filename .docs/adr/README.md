# Architecture Decision Records

An ADR records a decision where a reasonable engineer could have chosen
otherwise. It gives the alternatives and why they lost, so that revisiting
the decision starts from evidence rather than from scratch.
[SPEC.md](../../SPEC.md) says what Kepler is, and these say why it is shaped
that way.

## Rules

1. **An ADR states the decision as it stands.** Until the first release is
   tagged, a changed decision is written in place.
2. **The numbers run without gaps.** Until that release, an ADR that goes away
   takes its number with it, and the rest are renumbered.
3. **A pull request that implements a decision names it** in its body, so
   the squash commit on `main` carries the link.

## Index

| # | Decision | Status |
|---|----------|--------|
| [0001](0001-the-repository-is-the-database.md) | The repository is the database: state is a directory in git, with no server | Accepted |
| [0002](0002-everything-is-scrubbed-before-disk.md) | Every byte is scrubbed by `lunarlight-redact` and passes the leak gate before it reaches disk | Accepted |
| [0003](0003-probes-are-read-only.md) | Probes are read-only and reach configured surfaces only, unless `mutating = true` on a `sandbox` surface | Accepted |
| [0004](0004-built-on-lunarlight.md) | Kepler is built on Lunarlight's components, and a missing piece is added there first | Accepted |
