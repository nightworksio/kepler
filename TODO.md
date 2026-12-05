# Kepler — TODO

The one working list. Each package names its agent (`.claude/agents/`), its
sources and when it is done. Read `SPEC.md` and `AGENTS.md` first. One package
per PR; tick the box in the same PR. Source paths are relative to `~/Development`.

**Lunarlight first.** Lunarlight P1, P2.1, P2.5 and P3.1–P3.7/P3.9 are done,
but most of that work is not on `origin` yet. Until it is pushed, use path
dependencies on `../lunarlight` and say so in the PR. After the push, use git
dependencies pinned by `rev`, with an untracked `[patch]` back to
`../lunarlight` for local work. When Kepler needs something generic that
Lunarlight lacks, it goes into Lunarlight first (AGENTS.md):

| Lunarlight change | Crate | Blocks |
|---|---|---|
| Push `main` to `origin` (reword the commits that name other projects first) | — | CI for S1.2 onwards |
| A `problem` feature: a doctor `Finding` from a `Problem` and a `Location` | doctor | S1.2 |
| Layering checks that take the caller's layer table (optional; until then use `source::judge` and Kepler's own table) | arch | — |
| A host allow-list in `Policy`, checked on every redirect hop | egress | S2.2 |
| Pacing: a token-bucket `Http` wrapper and a request budget (or rule it Kepler's own) | egress | S2.2 |
| Freeze cassette v1 (P3.8; today it is a draft, `VERSION = 0`) | cassette | S2.1, S6.1 |
| `Link` (RFC 8288), `Sunset` (RFC 8594) and `Deprecation` (RFC 9745) parsing; `http_date` public | http | S4.1 |
| PHP and TS cassette packages with a recorder, scrubbing and the leak gate (P4.1/P4.4) | packages | S5.5; Euclid import in S2.1 |

---

## S0 — Skeleton (agent: `kepler-architect`)

- [x] **S0.1** Workspace (edition 2024, MSRV 1.95, `publish = false`, deps
      only in `[workspace.dependencies]`). Hygiene files copied from
      `nightworksio/herald`. A `justfile` (`ci`, `test`, `fuzz`, `e2e`).
      `LICENSE` = "All rights reserved, NightWorksIO"; the repository is public.
- [x] **S0.2** Empty crates per SPEC §3.2. `kepler-arch` tests: layering
      (model ← shapes/config/store ← capture/signals ← act/export ← cli), no
      runtime in model/shapes, the Lunarlight code rules (no unsafe/unwrap/allow).
- [x] **S0.3** CI (fmt, clippy, nextest, wasm32 build of model + shapes, deny,
      typos, arch). Actions pinned by SHA.
- [x] **S0.4** ADRs: 0001 repository as database, 0002 everything scrubbed
      before disk, 0003 read-only probes, 0004 built on Lunarlight.

## S1 — Model, config, store (agent: `kepler-core`)

- [x] **S1.1 `kepler-model`**: the types in SPEC §2 with serde + schemars.
      Generate `schemas/{shape,finding,run}.schema.json` and check them in CI.
- [x] **S1.2 `kepler-config`**: `kepler.toml` as in SPEC §3.3,
      `deny_unknown_fields`, validation that names the line and the fix (through
      `lunarlight-problem`), and `kepler doctor` checks (secrets resolvable,
      surfaces reachable, globs match) emitting the `lunarlight-doctor` report.
- [ ] **S1.3 `kepler-store`**: the `.kepler/` layout (SPEC §3.8), atomic
      writes, deterministic JSON, finding ids, cursors, cassette rotation.
- [ ] **S1.4 `kepler-cli`** skeleton: `init` (writes an example config and
      an Action workflow), `doctor`, and stubs for the other commands.

## S2 — Capture (agent: `kepler-capture`)

- [ ] **S2.1 Import** of `lunarlight-cassette` v1 files with host→vendor
      mapping, templating and a second `redact` pass. Test it on real cassettes
      recorded from `nightworksio/herald` fixtures (`herald-testing` recorded
      exchanges) once Lunarlight P5.4 is done; on hand-written ones before that.
- [ ] **S2.2 Probes**: runner over `lunarlight-egress` with the surface
      allow-list, rate limit, budget, read-only enforcement, and auth failures
      as findings. E2E against a fake vendor server: a local listener answering
      from `lunarlight_cassette::Replay::repeating()`.
- [ ] **S2.3 Recording proxy** `kepler record -- <cmd>`: per-run CA,
      intercepting only configured vendor hosts, env vars for curl/Node/OpenSSL,
      CA deleted after the run, bound to 127.0.0.1. E2E: run `curl` and a Node
      script through it.

## S3 — Learn (agent: `kepler-shapes`)

- [ ] **S3.1 Inference** per SPEC §3.5, with proptest merge laws
      (commutative, associative, idempotent on the same sample).
- [ ] **S3.2 Path templating**: config first, inference second, written to
      `templates.toml`.
- [ ] **S3.3 Diff + classification** per SPEC §2.1, with hysteresis. Property
      tests: diff(a,a)=∅, and the result is stable under reordering. Fuzz the diff.
- [ ] **S3.4 `kepler learn`** and `kepler diff` commands.

## S4 — Signals (agent: `kepler-signals`)

- [ ] **S4.1 Headers**: `Deprecation` (RFC 9745), `Sunset` (RFC 8594) and the
      `Link` relations, extracted from every captured or probed exchange.
- [ ] **S4.2 OpenAPI/AsyncAPI**: fetch, store, diff and classify (SPEC §3.6).
      Test with two real versions of a public spec (e.g. GitHub's
      `api.github.com` description, two tags apart).
- [ ] **S4.3 Feeds + HTML regions**: read `nightworksio/herald/crates/herald-sources-feed`
      for cursor and dedupe logic. HTML region by CSS selector (the `scraper`
      crate) with a hash and a text diff. Token match against watched endpoints
      and fields.
- [ ] **S4.4 SDK releases**: npm, crates.io, Packagist, PyPI, GitHub Releases.
      Read `herald-sources-registry` and `herald-sources-forge` for the APIs.
- [ ] **S4.5 Status pages**: Statuspage JSON API, then RSS fallback.
- [ ] **S4.6 `kepler watch`**: probes + diff + all signals in one run, with
      a run record in `runs/`.

## S5 — Act (agent: `kepler-act`)

- [ ] **S5.1 Report**: Markdown (fits `$GITHUB_STEP_SUMMARY`) and JSON
      findings.
- [ ] **S5.2 GitHub**: issues per new breaking/risky finding, one rolling PR
      per run, closing findings when the drift goes away or the PR merges. REST
      API via `lunarlight-http`.
- [ ] **S5.3 Action**: `action.yml` (composite, as in `nightworksio/herald/action.yml`)
      plus the workflow template written by `kepler init`.
- [ ] **S5.4 Herald handoff**: post new breaking findings to Herald's HTTP
      API. Read `nightworksio/herald` for the endpoint and the auth it expects.
- [ ] **S5.5 Export**: `kepler export --lang rust|php|ts`, using the
      Lunarlight cassette loaders in each language (needs Lunarlight P4.1/P4.4 for
      PHP/TS).
- [ ] **S5.6 Mock server**: `kepler serve`, using the same matching as
      `Replay`, with a 501 problem+json for unmatched requests.

## S6 — First real deployment (agent: `kepler-act`)

- [ ] **S6.1** Create the private `nightworksio/kepler-watch` repository
      with a `kepler.toml` for a first slice: Mollie, Calendly and Mailchimp
      (Euclid), Discord and GitHub (Herald), Sonarr (Lemonfiber, against a local
      instance only). Consumers point at the real paths.
- [ ] **S6.2** Run it daily for two weeks. Tune the enum thresholds,
      hysteresis and noise. Write `.docs/first-two-weeks.md`: every finding, true
      or false, and what changed because of it.

## Release 0.1.0 (agent: `kepler-architect`)

- [ ] S0–S6 ticked, fuzzers clean for 1h, the watch repo green for two weeks
      with no false breaking findings left open.

---

# v0.2 — Describe (SPEC §7)

Starts after 0.1.0 ships, except D0, which can start once S1 lands.

- [ ] **D0 IR** (agent: `kepler-core`): the API model of SPEC §7.1 in
      `kepler-model`, with provenance on every node, and
      `schemas/ir.schema.json`. Freeze v1 after review.
- [ ] **D1 Fact extraction** (agent: `kepler-extract`): the PHP (`php-rs-parser`), TS
      (oxc) and Rust (syn) facts now come from **`lunarlight-facts`** (Lunarlight
      P2.5), which Reef shares. Build on it; anything Kepler needs that it lacks
      is a PR to Lunarlight first. Here: map facts to Kepler's extractor-plugin
      input, and benchmark a full describe on Beatrax, Euclid and Lemonfiber
      (`.docs/extract-bench.md`).
- [ ] **D2 Plugin host, extractor world** (agent: `kepler-plugins`):
      wasmtime, the WIT `kepler:plugin` world `extractor`, sandbox (no fs/net/
      clock/random, fuel and memory limits), determinism test, plugin SDKs for
      Rust, TS (jco) and Python (componentize-py), and `kepler plugin new`.
- [ ] **D3 Extractor plugins** (agent: `kepler-extract`, one PR each):
      `laravel` (test on `beatrax-app/beatrax`), `symfony`, `axum` (test on
      `lemonfiber/lemonfiber`'s web API and Herald's server), `hono`/`workers`/
      `emdash` (test on `conversiemeester/euclid` `apps/console` and
      `packages/core/routes`). Each with fixtures from small sample apps under
      `tests/apps/<framework>/`.
- [ ] **D4 Runtime dumps** (agent: `kepler-extract`): Laravel and Symfony
      commands, the `kepler-axum` helper crate, the Hono route-table script.
- [ ] **D5 Own traffic + production sampling** (agent: `kepler-capture`): the
      middleware for Laravel/PSR-15, axum (tower) and Hono/Workers; per-route
      `shapes`/`bodies` mode; the PHP port of the shape merge with shared
      vectors; the wasm build of `kepler-shapes` for Workers; `kepler collect`.
- [ ] **D6 Merge + reconcile** (agent: `kepler-formats`): SPEC §7.3 precedence
      rules, honesty findings, reconciled vendor specs with
      `x-kepler-observed`, Arazzo workflows from call sequences.
- [ ] **D7 Formats** (agent: `kepler-formats`): emitters for OpenAPI 3.1, 3.0
      (with a loss report), AsyncAPI 3, JSON Schema, TypeSpec, Arazzo; importers
      for OpenAPI 3.0/3.1, AsyncAPI 2/3, JSON Schema; round-trip tests; output
      validated against each format's official schema.
- [ ] **D8 Gates** (agent: `kepler-gates`): honesty, breaking-change (with
      `.kepler/acks.toml`), lint, changelog + Herald handoff, all in the
      `lunarlight-doctor` format, plus Action steps for each.
- [ ] **D9 Dogfood** (agent: `kepler-gates`): describe Lemonfiber's API,
      Herald's server and Euclid's console, run the gates in their CI as
      non-blocking, and write `.docs/describe-dogfood.md`: what was right,
      what was wrong, and what the extractors missed.

## Release 0.2.0 (agent: `kepler-architect`)

- [ ] D0–D9 ticked; the extractor benchmarks meet budget (a full
      describe of Euclid in under 10 s on a laptop); the plugins are deterministic.

---

# v0.3 — Generate (SPEC §8)

- [ ] **G1 SDK model** (agent: `kepler-sdk`): built from the IR, with auth,
      retries/timeouts, pagination detection (spec + observed fields), typed
      errors and webhook handlers.
- [ ] **G2 Language-pack world** (agent: `kepler-plugins`): the WIT
      `language-pack` world and the plugin SDK helpers (casing, reserved words,
      type mapping, code writer) in Rust, TS and Python.
- [ ] **G3 Conformance suite** (agent: `kepler-sdk`): reference descriptions
      covering every SDK-model feature, with cassettes; a harness that
      generates, compiles and runs each SDK's tests against `kepler serve`; the
      feature-matrix diagnostics.
- [ ] **G4 TypeScript pack** (agent: `kepler-sdk`): `fetch` only; passes
      conformance in Node and workerd.
- [ ] **G5 Rust pack** (agent: `kepler-sdk`): a generated `Transport` trait, a
      `lunarlight-http` and reqwest adapter behind features; wasm32 builds.
- [ ] **G6 PHP pack** (agent: `kepler-sdk`): PSR-18/17 interfaces; passes
      conformance on PHP 8.4 and 8.5. Written as a **TypeScript or Python
      plugin**, to prove that authoring works outside Rust.
- [ ] **G7 Only-used + regeneration** (agent: `kepler-act`): `--only-used`
      trimming from consumers; the rolling PR regenerates affected SDKs.
- [ ] **G8 OCI distribution** (agent: `kepler-plugins`): `kepler plugin
      publish` to ghcr, pull pinned by digest, first-party plugins embedded.
- [ ] **G9 Dogfood** (agent: `kepler-act`): generate trimmed TS clients for
      three Euclid vendors (Mollie, Calendly, Mailchimp), swap one integration
      onto its generated client in a draft Euclid PR, and write
      `.docs/generate-dogfood.md`.

## Release 0.3.0 (agent: `kepler-architect`)

- [ ] G1–G9 ticked; all three packs pass conformance; regeneration PRs
      compile in the dogfood repos.

