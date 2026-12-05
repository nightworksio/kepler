# AGENTS.md — kepler

Read [SPEC.md](SPEC.md), then take your package from [TODO.md](TODO.md).
Public repository, all rights reserved.

## What this repo is

A Rust CLI + GitHub Action that watches third-party APIs for drift and
deprecation. Built on Lunarlight (`../lunarlight`): use its components
instead of writing your own secret handling, HTTP values, egress policy,
redaction, cassettes, problems or doctor reports. If a component is missing
something, change it in Lunarlight first.

## The rules you cannot break

1. **Nothing reaches disk unscrubbed.** Every exchange goes through
   `lunarlight-redact`, and through the cassette leak gate, before any write.
2. **Probes are read-only** unless `mutating = true` *and* the surface is
   `sandbox`. Probes reach configured surfaces only.
3. **Deterministic output.** The same input gives byte-identical files, so PR
   diffs show only real change.
4. `kepler-model` and `kepler-shapes` have no runtime and build for wasm32.
5. Lunarlight's code rules: no `unsafe`, no `unwrap`/`expect`/`panic!`/`todo!`
   outside tests, no `#[allow]` in `src/`.

6. **Never a docs site.** Kepler emits formats only. Don't add HTML
   rendering, themes or hosted docs.
7. **Plugins are sandboxed and deterministic**: no fs, net, clock or random
   inside a plugin, and the same input gives the same bytes out.

## Before you open a PR

`just ci`. Tick your box in TODO.md. One package per PR, each in its own
worktree.

## Agent definitions

The Claude Code agents named in TODO.md are defined in [`agents/`](agents/).
Install them once with `mkdir -p .claude/agents && cp agents/*.md .claude/agents/`.
