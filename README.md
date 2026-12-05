# Kepler

**Watches the APIs you depend on but don't own.** It learns their shape from
real exchanges, keeps that shape in git, probes the live API and follows every
signal the vendor gives (Deprecation/Sunset headers, OpenAPI changes,
changelogs, SDK releases, status pages). When an API moves, Kepler opens the
issue and the PR, naming the adapters that will break, before they do.

Capture → learn → watch → act (v0.1), then **describe** your own APIs in any
language as OpenAPI/AsyncAPI/JSON Schema/TypeSpec/Arazzo (v0.2) and
**generate** dependency-free SDKs through WASM language packs (v0.3). Formats
only, never a docs site. It runs as a CLI and a GitHub Action, with the
repository as the database. Built on [Lunarlight](../lunarlight).

> **Status: planned. Public source, all rights reserved.** [SPEC.md](SPEC.md) is the design, and
> [TODO.md](TODO.md) is the work, split per agent.
