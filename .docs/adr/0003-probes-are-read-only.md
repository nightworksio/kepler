# ADR-0003: Probes are read-only and reach configured surfaces only

**Status:** Accepted
**Date:** 2026-12-05

## Context

To see an API move, Kepler re-probes it on a schedule and diffs the answer
against the committed shape (SPEC 1.3, step 3). A probe runs unattended, in
CI, with real credentials, against an API whose owner has no contract with
the user (SPEC 1.1). A probe that creates a payment, sends a message or
deletes a record does so for real, every day. A probe that follows a
redirect, or a configuration typo, to another host hands that host a
credential.

Some endpoints can only be observed by writing: a create call's response
shape is only seen after a create.

## Decision

1. **A probe is read-only by default.** It uses read-only methods only
   (SPEC 3.4).

2. **A probe may write only when it is marked `mutating = true` and aimed
   at a surface whose environment is `sandbox`.** Both are needed; either
   alone is refused (AGENTS.md rule 2, SPEC 1.4, 6).

3. **A probe reaches only the surfaces configured for its vendor.** Probes
   run through `lunarlight-egress` with the surface as the only allowed host:
   an outward policy plus an explicit allow-list (SPEC 3.4, 3.9).

4. **A probe is bounded.** A per-vendor rate limit (token bucket, default one
   request every two seconds), a per-run budget, and capped response bodies
   (SPEC 3.4).

5. **An auth failure is a finding, not a crash** (`probe.auth`, SPEC 3.4),
   so an expired key is reported and the rest of the run goes on.

## Alternatives

**Trust the configuration: any method the user writes is sent.** Simplest,
and the user knows their vendor. It lost because the cost of a mistake falls
on a third party and on real customers, and because the configuration is
often written once and run for months.

**Allow writes against live surfaces with a confirmation flag.** It lost
because the probes run unattended in CI, where nobody is there to confirm,
and because a sandbox gives the same shapes without the side effects.

**Let probes go wherever the vendor redirects.** It lost because the
allow-list is what stops a credential from reaching a host it was not
issued for.

## Consequences

**Some endpoints are only learned from captured traffic.** A create call on
a vendor without a sandbox is observed through imported cassettes or the
recording proxy, not by probing.

**The rule is enforced in the runner, not in the configuration.** TODO S2.2
builds the check and an end-to-end test against a fake vendor server that a
mutating probe to a live surface, and a request to an unconfigured host, are
both refused. Until then `kepler-arch` keeps HTTP stacks out of the core and
`clippy.toml` bans raw sockets outside an egress adapter.

## Related

- [ADR-0004](0004-built-on-lunarlight.md): where `egress` comes from
- AGENTS.md rule 2; SPEC 1.4, 3.4, 3.9 and 6, which this records
