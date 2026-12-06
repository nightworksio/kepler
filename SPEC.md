# Kepler — specification

Status: **planned**, nothing built. Public repository
(`github.com/nightworksio/kepler`), all rights reserved. Written
2026-12-04. Where this and the code later differ, the code is what is, and this
file is updated in the same PR.

---

## 1. Product

### 1.1 The gap

Every integration you write talks to an API whose owner will never sign a
contract with you. Discord, Slack, GitHub, Sonarr, Shopify, Mollie, Trengo,
Enable Banking, and Euclid's 118 integration packages all change shape,
deprecate endpoints and add enum values on their own schedule. You find out
when production breaks.

The tools that exist leave this open:

- **Consumer-driven contract testing** (Pact and the like) needs the provider
  to run your contracts. A third-party vendor won't.
- **VCR-style recorders** freeze a response once. The frozen fixture then goes
  on passing long after the real API has moved.
- **OpenAPI diff tools** only help when the vendor publishes an accurate spec,
  and most of the APIs above publish none, or a stale one.
- **API observability products** that inferred shapes from traffic (Optic,
  Akita) were acquired and wound down, were hosted services, and watched your
  own APIs rather than the ones you depend on.

Kepler watches **the APIs you depend on but don't own**. It learns their
shape from real exchanges, keeps that shape in git next to your code, probes
the live API and listens to every signal the vendor gives. When the API moves,
it tells you which of your adapters will break, before they do, with the
updated fixtures already in a PR.

### 1.2 Who it is for

1. NightWorks first: Euclid (the largest surface by far), Herald (forges,
   registries, Discord/Slack/Matrix/Mastodon), Lemonfiber (Servarr,
   qBittorrent, Jellyfin, Seerr…), Beatrax (Enable Banking, mail providers).
2. Later, if published: any team with a test suite full of recorded fixtures
   for third-party APIs.

### 1.3 The loop (all four parts are in v0.1)

1. **Capture.** Real exchanges come in from three places: cassettes your
   tests already record (via `lunarlight-cassette` in Rust, PHP or TS),
   scheduled **probes** Kepler makes itself, and an optional local
   **recording proxy**. Everything passes through `lunarlight-redact` before it
   touches disk, and the cassette leak gate refuses to write a known secret.
2. **Learn.** For each endpoint (method + path template) Kepler infers a
   **shape**: a JSON Schema subset with observation statistics (how often a
   field was present, null or a given type; candidate enum values; string
   formats). Shapes are committed in `.kepler/shapes/`.
3. **Watch.** On a schedule it re-probes and diffs against the committed
   shapes. It also collects **vendor signals**:
   - `Deprecation` (RFC 9745) and `Sunset` (RFC 8594) headers, and `Link:
     rel="deprecation"/"sunset"`, seen in any captured or probed response;
   - the vendor's published OpenAPI/AsyncAPI document, if it has one, diffed
     release by release;
   - changelog pages and RSS/Atom feeds, as feed entries or as a watched HTML
     region (CSS selector, content hash, extracted text diff);
   - SDK releases from npm, crates.io, Packagist, PyPI and GitHub Releases;
   - status pages (Atlassian Statuspage `/api/v2/incidents.json` and
     `/scheduled-maintenances.json`, otherwise the page's RSS feed).
4. **Act.** Every drift and signal becomes a **finding**, classified by
   severity and mapped to the **consumers** (adapters in your repositories)
   that use the endpoint. Output: a Markdown report, JSON findings (schema
   published), a GitHub issue per new finding and a PR that updates shapes and
   fixtures. Optionally, an announcement through Herald's HTTP API. It also
   **exports** fixtures for Rust, PHP and TS tests, and **serves** recordings as
   a local mock server.

### 1.3a Beyond v0.1: describe and generate

The same machinery (shapes, diffs, cassettes, signals) describes APIs from
both sides:

- **v0.2 Describe.** Kepler extracts a full API description from *your own*
  code in PHP, Rust or TypeScript. It merges that with recorded traffic,
  official specs and the shapes it learned of vendors, then emits standard
  formats (OpenAPI 3.1/3.0, AsyncAPI 3, JSON Schema, TypeSpec, Arazzo). Gates
  keep the description honest. This is what Scramble does for Laravel, but in
  any language, and checked against real traffic (§7).
- **v0.3 Generate.** From any description (yours, a vendor's official one, one
  Kepler inferred, or a reconciled one) Kepler generates dependency-free SDKs.
  Languages are WASM plugins, so adding a language means writing one plugin
  (§8).

### 1.4 Non-goals

- **Never a documentation site.** Kepler outputs formats; rendering them is
  someone else's tool. No HTML, no hosted docs, no docs theme, ever.
- Not uptime monitoring. Status pages are a signal, not a product.
- Not load or performance testing. Latency is recorded, but it is not
  alerted on in v0.1.
- Not a hosted service. It runs in your CI and on your machine, and the
  repository is the database, as Herald's Actions-only layer is.
- It never writes to a vendor in a probe unless the probe is explicitly
  marked `mutating = true` **and** aimed at an environment marked `sandbox`.

### 1.5 Licence

Source public, all rights reserved, for now. It is built on Lunarlight
(Hippocratic 3.0), which allows that.


---

## 2. Concepts

| Term | Meaning |
|---|---|
| **Vendor** | An API owner, e.g. `discord`, `mollie`, `sonarr`. Has surfaces and signal sources. |
| **Surface** | A base URL + auth scheme + environment (`live`, `sandbox`). |
| **Endpoint** | Method + path template (`GET /channels/{id}/messages`). Templates come from config, or are inferred (numeric ids, UUIDs, snowflakes, slugs seen in many values). |
| **Exchange** | One recorded request/response, scrubbed, in `lunarlight-cassette` format. |
| **Shape** | The learned schema for one endpoint + status class, with observation stats. |
| **Baseline** | The shape committed in git, which every new observation is compared against. |
| **Drift** | A difference between an observation and the baseline. |
| **Signal** | Something the vendor told the world (header, spec change, changelog, SDK release, incident). |
| **Consumer** | Code that depends on an endpoint: a repository + path (+ symbol), declared in config or discovered from which test cassettes contain the endpoint. |
| **Finding** | A drift or signal, with a severity and its affected consumers. Has a stable id so it is reported once. |

### 2.1 Drift classes and default severity

| Drift | Severity |
|---|---|
| Field removed / never seen in N consecutive observations (N configurable, default 3) | **breaking** |
| Type changed (incl. number → string, object → array) | **breaking** |
| Field became nullable or optional (was present in 100%) | **breaking** for consumers that read it, otherwise **risky** |
| New enum value on a field marked enum-like | **risky** (exhaustive matches break) |
| Status code for the same probe changed class | **breaking** |
| Content-Type changed | **breaking** |
| New field | **additive** (info) |
| Format change (date format, id length) | **risky** |
| Rate-limit headers changed | **info** |

Each row is one `DriftKind` in `kepler-model`, except "became nullable or
optional", which is two (`became_nullable`, `became_optional`): a shape keeps
absent and null apart (3.5), and a consumer may handle one and not the other.

Signals: `Sunset` date within 90 days is **breaking**; `Deprecation` is
**risky**; a breaking change in a published OpenAPI document is **breaking**; a
changelog entry mentioning a watched endpoint or field is **risky**; a major SDK
release is **risky**; an incident is **info**.

---

## 3. Technical design

### 3.1 Shape and runtime

- Rust, one workspace, built on Lunarlight components: `secret`, `http`,
  `egress` (+ reqwest), `redact`, `cassette`, `problem`, `doctor`, `testkit`,
  `clock`.
- Ships as a CLI (`kepler`, static musl + macOS builds), a **GitHub Action**
  (composite action running the CLI, the same pattern as Herald's
  `action.yml`), and a container image later.
- The state store is a directory in a git repository. No server and no
  database. The state can live in the consumer repository itself, or in one
  central "watch" repository that watches many repositories (the default for
  NightWorks; see 3.8).

### 3.2 Crates

```
crates/
  kepler-model     Vendor, Surface, Endpoint, Shape, Drift, Signal, Finding, Consumer (+ JSON Schemas)
  kepler-config    kepler.toml parsing, validation, `doctor` checks
  kepler-capture   cassette import, probe runner, recording proxy
  kepler-shapes    inference, merge, path templating, diff + classification
  kepler-signals   headers, OpenAPI diff, feeds/HTML watch, registries, status pages
  kepler-act       report, findings JSON, GitHub issues/PRs, Herald handoff
  kepler-export    fixtures for Rust / PHP / TS; mock server
  kepler-store     the .kepler/ directory: layout, atomic writes, cursors, finding ids
  kepler-cli       the binary
  kepler-arch      architecture tests
```

The core (`model`, `shapes`, the diff in `signals`) has no runtime and
builds for wasm32, so a Workers deployment stays possible later.

The crates are layered, and a crate names only crates of lower layers:
`model` ← `shapes`, `config`, `store` ← `capture`, `signals` ← `act`,
`export` ← `cli`. `kepler-arch` is tooling outside the layers. Its table
(`crates/kepler-arch/src/table.rs`) is the code form of this paragraph, and
the two change together.

### 3.3 `kepler.toml`

```toml
[kepler]
store = ".kepler"           # where shapes, cassettes and cursors live
schedule = "0 5 * * *"        # used by the Action template

[[vendor]]
id = "mollie"
docs = "https://docs.mollie.com"

  [[vendor.surface]]
  id = "sandbox"
  base = "https://api.mollie.com/v2"
  environment = "sandbox"
  auth = { scheme = "bearer", secret = "MOLLIE_TEST_KEY" }   # via lunarlight-secret

  [[vendor.endpoint]]
  path = "/payments/{id}"
  method = "GET"
  enum_like = ["status", "method"]

  [[vendor.endpoint]]
  path = "/payments"
  method = "GET"

  [[vendor.probe]]
  surface = "sandbox"
  endpoint = "GET /payments"
  query = { limit = "5" }
  every = "1d"

  [[vendor.signal]]
  kind = "changelog"
  url = "https://docs.mollie.com/changelog"
  select = "main article"

  [[vendor.signal]]
  kind = "sdk"
  registry = "packagist"
  package = "mollie/mollie-api-php"

  [[vendor.signal]]
  kind = "status"
  url = "https://status.mollie.com"

[[consumer]]
repo = "conversiemeester/euclid"
path = "packages/integrations/checkout-*/src"
uses = ["mollie:GET /payments/{id}"]

[[import]]                    # cassettes your tests already record
glob = "../euclid/packages/**/__cassettes__/*.json"
vendor_by_host = { "api.mollie.com" = "mollie" }
```

An `auth` scheme is `bearer`, `basic` (the secret is the `user:password`
pair) or `header` (with `header = "X-Api-Key"`); `secret` is always the name
of a secret, never its value. A `[[vendor.signal]]` kind is `changelog` (a
feed, or a page region when `select` is given), `sdk` (registry `npm`,
`crates-io`, `packagist`, `pypi` or `github`), `status`, or `spec` (an
OpenAPI or AsyncAPI document at `url`). Vendor and surface ids are lowercase
ASCII letters, digits, `-` and `_`.

What `kepler-config` holds the file to, beyond the example:

- Every key is one of the above, and nothing else is read: an unknown key
  is an error, never ignored. `[kepler]` and both its keys may be left out
  (`store = ".kepler"`, `schedule = "0 5 * * *"`); `store` is relative, and
  `schedule` is five cron fields.
- A surface's `base` is an https URL with no user, password, query,
  fragment or trailing `/`. `internal = true` (off by default) marks a
  surface on Kepler's own network, such as a local Sonarr: its requests may
  reach internal addresses, and its base may be plain http.
- A probe names a surface and a declared `[[vendor.endpoint]]` of its own
  vendor. `params = { id = "…" }` gives a value to each parameter of the
  endpoint's template, and to no other. `every` is a whole number and a
  unit (`s`, `m`, `h`, `d`, `w`); without it a probe runs on every run. A
  probe whose method is not GET, HEAD or OPTIONS needs `mutating = true`,
  and `mutating = true` needs a `sandbox` surface.
- A consumer's `repo` is `owner/name`, its `path` a glob relative to the
  repository that does not leave it, `symbol` optional, and `uses` at least
  one `vendor:METHOD /path` of a declared vendor. An import's `glob` is
  relative to the directory `kepler.toml` is in (`..` is allowed), and each
  `vendor_by_host` entry maps a lowercase host (with a port, where there is
  one) to a declared vendor.
- Ids, endpoints, probes, signal sources, consumers and imports are each
  declared once.

Every error names its code (`ERRORS.md`), its line and column, what it
means and what to do, and one reading reports every error the file has.

`kepler doctor` runs, in order: `config.valid` (one finding per error),
`secrets.resolvable` (each secret named, read through `lunarlight-secret`
and never shown; it fails where a probe needs the secret and warns where
none does yet), `surfaces.reachable` (one GET to each base, with no
credential, through the surface's egress policy; a 5xx warns),
`imports.match` and `consumers.match` (each glob matched on disk; nothing
matched warns, and a consumer whose repository is not checked out is
skipped). When the file is not valid, the other four are skipped. It
reports in the shared doctor schema (`lunarlight-doctor`).

### 3.4 Capture

- **Import.** Reads `lunarlight-cassette` v1 files, maps hosts to vendors,
  normalises paths to templates and re-runs `redact`, in case a cassette was
  recorded before scrubbing was tightened.
- **Probes.** Run through `lunarlight-egress` with the vendor's surface as
  the only allowed host (an outward policy plus an explicit allow-list).
  Read-only methods by default. Per-vendor rate limit (token bucket, configurable,
  default 1 request/2 s) and a per-run budget. Response bodies are capped. An
  auth failure is a finding (`probe.auth`), not a crash.
- **Recording proxy** (`kepler record -- <command>`): an HTTP(S) proxy on
  localhost. It generates a per-run CA, writes it to a temp file, exports
  `HTTPS_PROXY`/`HTTP_PROXY`, and passes the CA to the child through
  `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS` and `CURL_CA_BUNDLE`. It deletes the
  CA after the run. Only hosts of configured vendors are intercepted; everything
  else is tunnelled untouched. This is the piece most likely to slip, so it
  comes last in the capture milestone (see TODO).

### 3.5 Learn: shape inference

- Input: N exchanges for one endpoint + status class (2xx, 4xx).
- Output: a `Shape`, which is a JSON Schema 2020-12 subset (`type`, `properties`,
  `required`, `items`, `enum`, `format`, `nullable` via type arrays) plus
  `x-kepler` statistics per node: `seen`, `present`, `null`, per-type counts,
  value cardinality (capped), a format guess (date-time, date, uuid, uri, email,
  snowflake, iso-currency, iban-shaped) and `enum_candidate` when cardinality
  stays ≤ 12 across ≥ 20 samples, or when the config says `enum_like`.
- The file (`schemas/shape.schema.json`) holds the vendor, the endpoint and
  the status class, the count of each `Content-Type` media type and the names
  of the rate-limit headers seen (the two drifts of 2.1 that are not in a
  body), and the body's schema under `schema`. The format guess is the node's
  own `format` keyword, not repeated under `x-kepler`. Per-type counts count
  non-null values; `null` counts the nulls. Cardinality stops at 13, the least
  that tells "≤ 12" from more. Every count is an integer.
- Rules: arrays are merged over all items. Absent and null are kept apart. Map-
  like objects (keys that look like ids) are detected and modelled as
  `additionalProperties`. A merge is commutative and associative, which is
  tested with proptest, so the order of observations never changes a shape.
- No values are stored in shapes, except enum candidates on fields marked
  enum-like, and those go through `redact` first.
- What the code pins down (`kepler-shapes`, the rules the PHP port of 7.5
  follows):
  - **Merge.** Each response becomes a sketch; sketches merge as a
    commutative monoid (counts add, sets unite), and a sketch is finished into
    the shape. Merging a sketch with itself doubles every count and changes
    nothing else; once finished, only `enum_candidate` can differ, from false
    to true, since doubled samples can reach 20.
  - **`seen`** is the objects a property's parent was, the items of an array,
    the entries of a map, or the responses, for the root. A property is
    `required` when it was present, null or not, in every one of its objects.
    An empty array adds no `items`.
  - **Cardinality** counts distinct non-null scalars (`1`, `"1"`, `1.0` and
    `true` are four). It is merged from a set of 64-bit fingerprints (SHA-256
    of a type tag and the value) that is dropped once it holds 13, since every
    union with it then holds 13 too. Fingerprints live only while sketches are
    merged; a shape stores the count.
  - **Formats.** Every non-empty string votes for the one format it has, or
    for none; a node has a format when every vote named the same one. The
    formats are disjoint and strict: RFC 3339 `date-time` with an offset and
    `full-date` (real dates), UUID `8-4-4-4-12`, an absolute URI with an
    authority (or `urn:`, `mailto:`), a dot-atom email at a dotted domain,
    snowflakes of 17–19 digits up to `i64::MAX`, ISO 4217 codes in capitals,
    and IBANs whose mod-97 check holds.
  - **Enum candidates.** Inferred when every non-null value is a string or an
    integer (not a boolean), at least 20 of them, at most 12 distinct; such a
    node keeps no values. `enum_like` names a property at any depth; when its
    value is an array, its items are the enum. Their values (strings and
    integers) are redacted under their own key, and at most 64 are kept: with
    more, none is.
  - **Keys.** A property's name is written into a shape, and a shape is
    committed, so a key is kept as a name only when it looks like one. The
    rule reads each key alone. A key is a name when all of these hold:
    it is 1–64 ASCII characters, the first a letter, `_`, `$` or `@`, the
    rest letters, digits, `_`, `-` or `.` (so `snake_case`, `camelCase`,
    `kebab-case`, `x-foo`, `_links`, `$ref`, `@type`, `@odata.nextLink`);
    it is not id-like (an integer of 1–20 digits, a UUID, a hex digest of
    16–128, a ULID, a prefixed id such as `tr_WDqYK6vllg`: lowercase
    prefix, `_`, 8+ characters with a digit, a capital and a small letter,
    or a date); it has none of the formats above; it is not a hostname
    (two or more DNS labels whose last is a common TLD, from a fixed list
    without the TLDs that are also words or field endings, so `user.id`,
    `created.at` and `host.name` stay names); it is not token-shaped (over
    16 letters and digits with a digit, and fewer than three characters a
    word, or capitals over 40% of its letters, or three runs of digits, a
    run of six capitals, three acronym runs, three small letters straight
    after digits, or a word of four letters without a vowel; long camelCase
    names such as `subscriptionCancellationReason` or `oauth2ClientIdV2Enabled`
    pass, and fewer than 1 in 1000 random base-62 tokens with a digit do);
    and `redact` leaves it as it is. Every other key is data (an address, a
    URL, a host, a date, an IBAN, a currency code, a token): its value
    merges into `additionalProperties` and the key is never written. An
    object whose keys are all data is a map. A credential's *name*
    (`password`, `access_token`) is a name; only its value is redacted.
  - **Maps by behaviour.** Keys spelled as names (usernames, a token of
    letters alone) are told from names only across samples. When a node is
    finished, an object with at least 8 names of which more than half are
    rare (present in at most half its objects) is a map, and is folded into
    `additionalProperties` as at the cap. The rule reads the merged counts,
    so it cannot depend on order or grouping, and only ratios, so a sketch
    merged with itself finishes the same. A map seen once, or whose keys
    come back every time, cannot be told from a record and keeps its keys;
    a record with many rarely-present fields (a polymorphic object) may be
    folded, which S6.2 will tune.
  - **Property cap.** A node keeps at most 256 named properties. An object
    with more names than that, counted over all its observations, is
    folded: every property merges into `additionalProperties`, for good,
    and its values there are no longer enum-like (they have no name). A
    node is folded exactly when the union of its names exceeds the cap, so
    folding does not depend on order or grouping, and the merge laws hold
    across it (proptested with bodies near and over the cap).
  - **Media types** are counted without parameters, in lowercase. A
    rate-limit header is one whose name has `ratelimit` or `rate-limit` in
    it, or `Retry-After`.
- Path templating: config first, then inference (a segment is a parameter when
  it varies across ≥ 3 exchanges and matches an id pattern). Each inferred
  template is written to `.kepler/templates.toml` for review.

### 3.6 Watch: diff and signals

- `diff(baseline, observation) -> Vec<Drift>`, classified by the table in 2.1,
  with a JSON Pointer to the node and before/after summaries.
- Hysteresis: a "removed" drift needs N consecutive observations without the
  field. One missing field in a sparse response is not breaking.
- OpenAPI: fetch, store the last version under `.kepler/specs/<vendor>/`,
  and classify the diff: removed path/operation, removed response property,
  new required request property, type change, enum narrowing, new security
  requirement.
- Feeds and HTML: feed entries with a cursor (as Herald's feed source does;
  read `herald-sources-feed` for the logic). HTML regions with a content hash
  and a text diff. An entry is matched against the vendor's watched endpoints
  and fields by token match, which turns the finding from info into risky.
- Registries: latest version per package with a cursor. A major bump is risky,
  anything else is info. Read `herald-sources-registry` for the per-registry
  APIs.
- Status pages: open incidents and scheduled maintenance, deduplicated by id.

### 3.7 Act

- Every finding has a stable id: a hash of the vendor, the kind, the pointer
  and the after-summary. `.kepler/findings.json` holds open findings, so a
  repeat is never re-reported. A finding closes when the drift disappears or a
  PR accepting the new shape merges.
  - The id is 16 lowercase hex digits: the first 8 bytes of SHA-256 over
    `kepler.finding.v1` followed by each of the four parts as a big-endian
    `u64` byte length and its UTF-8 bytes. `FindingId` in `kepler-model` is
    the one implementation, and a test pins its vector.
  - The kind is `drift.<kind>`, `signal.<kind>` or `probe.auth`. The pointer
    of a drift is qualified by its endpoint and status class
    (`GET /payments/{id} 2xx#/status`), so the same field of two endpoints is
    two findings; a signal's pointer is what it is about (its endpoint,
    document pointer, feed, `registry:package` or status page), and its
    after-summary is what tells a new one apart (a date, an entry id, a
    version, an incident id). `Cause::pointer` and `Cause::after` list each.
- Findings and runs are published as JSON Schemas,
  `schemas/{shape,finding,run}.schema.json`, generated from the types; the
  suite fails while a checked-in file differs, and `just schemas` rewrites
  them.
- `kepler report` prints Markdown (for job summaries) and JSON.
- GitHub: one issue per new breaking or risky finding, labelled by vendor
  and severity, listing the affected consumers with links to their paths. One
  rolling PR per run that updates shapes, fixtures and cursors. Auth goes
  through the Action's `GITHUB_TOKEN` or an app token. Uses the GitHub REST
  API through `lunarlight-http`, without an SDK.
- Herald handoff (optional): `[act.herald] url = …, secret = …` posts each
  new breaking finding to Herald's HTTP API, which announces it to
  Discord/Slack/Matrix.
- `kepler export --lang rust|php|ts --vendor mollie --out <dir>` writes
  cassette files plus a tiny language-specific loader (Rust:
  `lunarlight-cassette::Replay`; PHP: the `nightworksio/lunarlight-cassette`
  replayer for Guzzle/Symfony HttpClient; TS: `@nightworksio/lunarlight-cassette`
  fetch replayer, usable in Vitest and Miniflare).
- `kepler serve --vendor mollie --port 8710` runs a local mock server that
  answers from cassettes by the same matching rules as `Replay`, and returns a
  `501` problem+json for unmatched requests.

### 3.8 Store layout

```
.kepler/
  shapes/<vendor>/<METHOD> <template>/<status-class>.json
  cassettes/<vendor>/<yyyy-mm>/<run-id>.json     (scrubbed, rotated: keep 3 months)
  specs/<vendor>/<version-or-date>.json
  signals/<vendor>/cursors.json
  templates.toml
  findings.json
  runs/<run-id>.json                              (what ran, budget used, errors)
```

All writes are atomic (temp file + rename). Every file is deterministic (sorted
keys, stable float formatting), so PR diffs show only real changes. The stored
types hold no floats at all: every statistic is an integer count.

A run record holds the run's id, its start and end, each probe made (vendor,
surface, endpoint, status), each signal source read and how many signals it
gave, each vendor's requests used of its budget, and the errors met.

For NightWorks, the recommended setup is one private watch repository with a
`kepler.toml` covering every vendor across Euclid, Herald, Lemonfiber and
Beatrax, whose consumers point into each repo.

### 3.9 Security

- Every byte captured goes through `redact` before it is written. The leak
  gate checks every secret Kepler holds for the run.
- Probes reach only configured surfaces (egress allow-list + outward guard).
- The recording proxy binds to 127.0.0.1 only. The CA is per run and deleted
  afterwards, and it never enters a trust store.
- Secrets reach the tool only through `lunarlight-secret` (env, `_FILE`,
  secrets dir). In the Action they come from repository secrets.

---

## 4. Quality bar

Lunarlight's rules apply here too: no `unsafe`, no `unwrap` in `src`, no
`#[allow]`, an arch test, nextest, deny, typos, and fuzzing on the inference,
the diff and the cassette import. Inference and diff get property tests (merge
laws, diff(a, a) = ∅, and diff is stable under reordering). End-to-end tests run
the CLI against a fake vendor server: a local listener that answers from
`lunarlight-cassette`'s `Replay::repeating()`, with the `lunarlight-testkit`
fakes for secrets, clock and HTTP in unit tests.

## 5. Dependencies on Lunarlight

Kepler needs Lunarlight P1 (secret, clock, http, problem), P2.1 (redact) and
P3 (egress, cassette, doctor, testkit), all done. Until they are on `origin`,
Kepler uses path dependencies on `../lunarlight`. The **cassette v1 freeze**
(Lunarlight P3.8; the format is a draft until then) is the one hard blocker for
capture/import. The generic pieces Kepler still needs from Lunarlight are
listed at the top of TODO.md.

## 6. Decisions taken by default (change them here if wrong)

- The repository is the database. No server in v0.1.
- One central watch repository for NightWorks.
- Severity defaults as in 2.1, all configurable per vendor.
- Probes are read-only unless `mutating = true` + a `sandbox` surface.
- v0.1 includes the full loop: capture (import, probes, proxy), learn, watch
  (diff + all five signal kinds), act (report, issues, PR, Herald handoff,
  export for three languages, mock server).

---

## 7. v0.2 — Describe

### 7.1 The API model (Kepler IR)

One versioned model every source converts into and every format is emitted
from (`schemas/ir.schema.json`):

- **operations**: id, method, path template, parameters (path, query, header,
  cookie), request bodies per media type, responses per status, headers,
  auth requirements, tags, deprecation;
- **types**: named JSON Schema 2020-12 types, shared by reference;
- **auth schemes**, **errors** (problem+json and vendor shapes), **pagination**
  hints, **webhooks/events** (payloads, delivery, signature scheme);
- **provenance on every node**: source (`code` · `runtime` · `traffic` ·
  `official` · `inferred`), location (file:line, route name, cassette id) and
  confidence. A spec can always say *why* it claims something.

### 7.2 Sources

1. **Static extraction, parsed in Rust** (via `lunarlight-facts`, shared
   with Reef). The host parses source code with
   the fastest native Rust front end per language: **`php-rs-parser`** for PHP (Lunarlight
   ADR-0005), **oxc** for
   TypeScript/JavaScript, **syn** for Rust. It reduces the result to language
   *facts*: route registrations, handlers, type declarations,
   attributes/decorators, validation call sites, returned expressions and thrown
   errors. Framework **extractor plugins** (WASM, §8.2) turn facts into IR
   fragments. Parsing stays fast and in one place, and a framework is only an
   interpretation of facts. No PHP or Node runtime is needed for this step.
2. **Runtime dump (optional, per framework).** Here the framework answers what
   static analysis cannot see: dynamic route registration, macros, middleware
   stacks. Laravel: `php artisan route:list --json`. Symfony: `debug:router
   --format=json`. axum: a tiny `kepler-axum` helper crate that dumps the
   `Router` and `schemars` types from a test. Hono: the app's route table, via a
   one-file script. The output is one more fact source, never a requirement.
3. **Traffic**: cassettes from test suites, the `kepler record` proxy in
   front of a dev or staging server, and **production sampling** (§7.5).
4. **Official specs**: OpenAPI 3.0/3.1, AsyncAPI 2/3 and JSON Schema imported
   into the IR.
5. **Inferred vendor shapes** from the v0.1 loop.

### 7.3 Merge and reconcile

- Structure and names come from code and runtime dumps. Optionality, real
  status codes and examples come from traffic. A disagreement is never resolved
  silently: it becomes an honesty finding (§7.6).
- **Reconciled vendor spec** = official spec ⊕ observed reality. Every
  correction is marked `x-kepler-observed` with its evidence.
- Arazzo workflows come from call sequences observed in cassettes (for
  example create → get → pay), so multi-call flows are described too.

### 7.4 First-party extractor plugins

| Plugin | Reads |
|---|---|
| `laravel` | routes (incl. resource/apiResource), FormRequest rules → request schema, `JsonResource`/resource collections and Data objects → response schema, `abort`/`ValidationException`/policies → 4xx, Sanctum/Passport → auth, `paginate()`/`cursorPaginate()` → pagination |
| `symfony` (+ plain PSR-15) | routing attributes, `#[MapRequestPayload]`/`#[MapQueryString]` DTOs, serializer groups, `HttpException`s |
| `axum` | `Router` builder chains, extractor types (`Json<T>`, `Query<T>`, `Path<T>`, `TypedHeader`), `schemars` types, `IntoResponse` impls, Lunarlight `problem` codes |
| `hono` / `workers` / `emdash` | Hono routes + zod/valibot validators, `fetch` handler URL matching, Euclid's `defineModule` routes (`packages/core/routes`) |

### 7.5 Production sampling

- Middleware for Laravel/PSR-15, axum (a tower layer) and Hono/Workers.
- **Per-route mode.** `shapes` is the default: shapes are inferred
  in-process and only shape statistics leave the server. `bodies` is allowed only
  on routes you list: redacted with `lunarlight-redact`, rate-capped, and passed
  through the leak gate.
- In-process inference uses the same algorithm everywhere: native in Rust,
  the wasm build of `kepler-shapes` in Workers, and a PHP port of the merge
  algorithm. All three pass shared vectors (Lunarlight's pattern).
- Sample rate, a per-minute budget and a kill switch per route. Statistics
  are flushed to a file or an endpoint you choose, and `kepler collect` pulls
  them.

### 7.6 Gates and reports (all in the Lunarlight `doctor` format)

- **Honesty**: the spec and recorded traffic disagree (a required field
  missing in N% of responses, an undeclared status code, a type mismatch).
- **Breaking change**: the spec is diffed on every PR with the v0.1 drift
  classification. A breaking change needs an `info.version` major bump or an
  acknowledgement entry in `.kepler/acks.toml` with a reason.
- **Lint**: undeclared errors, missing problem+json, naming consistency,
  untyped bodies, missing auth on non-public routes.
- **Changelog**: merged spec diffs become a Markdown + JSON API changelog,
  optionally announced through Herald.

### 7.7 Formats

| Out | Notes |
|---|---|
| OpenAPI 3.1 | primary |
| OpenAPI 3.0 | downgrade, with a report of what was lost |
| AsyncAPI 3 | webhooks, events |
| JSON Schema 2020-12 | bundled type schemas |
| TypeSpec | `.tsp` source |
| Arazzo 1.0 | workflows from observed call sequences |

In: OpenAPI 3.0/3.1, AsyncAPI 2/3, JSON Schema. Every emitter has round-trip
tests (IR → format → IR).

### 7.8 CLI

`kepler describe` (sources → IR), `kepler emit --format …`, `kepler gate`,
`kepler lint`, `kepler changelog`, `kepler collect`.

---

## 8. v0.3 — Generate

### 8.1 The SDK model

Built from the IR, whatever its source: client and resource groups,
operations with typed inputs and outputs, and:

- **auth**: bearer, basic, API key (header/query), OAuth2 client credentials;
- **retries and timeouts**: idempotent methods, plus `Idempotency-Key` where
  the spec declares it, with exponential backoff and jitter that honours
  `Retry-After`;
- **pagination**: cursor, offset, page, `Link` header. Detected from the spec
  and from observed `next`/`cursor` fields; exposed as language-native iterators;
- **typed errors**: problem+json and vendor error shapes as a typed union per
  operation;
- **webhook handlers**: typed payloads, with verification wired to the
  Lunarlight `webhook` scheme for that vendor.

**Inputs**: your own extracted description, inferred vendor specs (with
`--only-used`, trimmed to the endpoints your consumers call), any official
OpenAPI, or the reconciled spec.

### 8.2 Plugins: WASM components

- One plugin system for **extractors** (v0.2) and **language packs** (v0.3).
  wasmtime runs WebAssembly components with WIT interfaces in the world
  `kepler:plugin`:
  - `extractor`: facts + runtime dumps in, IR fragments + diagnostics out;
  - `language-pack`: SDK model in, a file tree + diagnostics out.
- **Sandboxed and deterministic**: no filesystem, no network, no clock or
  randomness; fuel and memory limits. The host writes the files. The same input
  gives byte-identical output.
- **Authoring on day one in Rust** (`cargo component`, the reference
  plugins), **TypeScript/JS** (`jco` / componentize-js) and **Python**
  (componentize-py). A `kepler-plugin-sdk` per language holds the WIT bindings
  and helpers: identifier casing and reserved words, type mapping, a code
  writer with indentation and doc comments. `kepler plugin new --lang
  rust|ts|py --kind pack|extractor` scaffolds one.
- **Distribution**: first-party plugins are embedded in the binary.
  Third-party plugins come from an OCI registry (ghcr), pinned by digest in
  `kepler.toml`.

### 8.3 Zero-dependency output

A generated SDK depends only on its language's HTTP standard:

- **TypeScript**: `fetch`. Runs in Workers, Node and browsers.
- **PHP**: PSR-18/PSR-17 *interfaces*. You bring the client.
- **Rust**: a generated `Transport` trait, with optional adapters behind
  features (`lunarlight-http`, reqwest). wasm-safe.

Retries, pagination, auth and errors are emitted into the SDK itself. There is
no shared runtime package to keep in step.

### 8.4 Conformance

Every language pack must pass the SDK conformance suite. That suite is a set
of reference descriptions covering every SDK-model feature (auth kinds,
pagination kinds, error unions, webhooks, unusual names), each with cassettes.
Kepler generates the SDK, compiles it, and runs the SDK's generated tests
against `kepler serve`. A pack declares a feature matrix. An unsupported
feature is an explicit diagnostic, never a silent gap.

Each generated SDK ships its own tests (from cassettes) and its mock fixtures,
and a CHANGELOG built from description diffs. It ships no documentation site.

### 8.5 Regeneration

When a vendor drifts (v0.1) or your own description changes (v0.2), the
rolling PR also regenerates the affected SDKs, so the compiler points at every
call site that breaks.

### 8.6 CLI

`kepler generate --lang ts|rust|php --from own|vendor:<id>|spec:<path>
[--reconciled] [--only-used] --out <dir>`, `kepler plugin new|test|publish`.

### 8.7 Decisions for v0.2/v0.3 (from the planning session)

- Rust static extraction + optional runtime dump; `php-rs-parser`, oxc, syn.
- Everything lives inside Kepler.
- Formats only, never a docs site.
- WASM plugins for both extractors and language packs; Rust, TS and Python
  authoring from day one; bundled + OCI distribution.
- First frameworks: Laravel, Symfony/PSR-15, axum, Hono/Workers/EmDash.
  First SDK languages: TypeScript, Rust, PHP.
- Zero-dependency SDK output.
- Production sampling: shapes by default, scrubbed bodies only on allowed routes.
- v0.2 = Describe (including the plugin host's extractor world),
  v0.3 = Generate.

