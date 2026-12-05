# Security policy

## Reporting a vulnerability

Report it privately, through GitHub:
[Report a vulnerability](https://github.com/nightworksio/kepler/security/advisories/new)
on this repository's *Security* tab. Where you cannot use GitHub, email
<info@nightworks.io>.

Do not open a public issue or pull request for a vulnerability.

## What happens next

- Your report is acknowledged within three working days.
- A fix is published as a GitHub security advisory, with a CVE.

## Supported versions

The latest minor release of the current major version gets security fixes.
Once a new major version is released, the previous major's last minor gets
security fixes for six months.

No version is tagged yet; the first release is 0.1.0. Until it is tagged, a
fix lands on `main`, and a project that pins Kepler by commit takes it by
moving its pin.

## Scope

In scope is what this repository ships:

- the `kepler` CLI and every crate in this workspace;
- the GitHub Action and the workflow template `kepler init` writes, once they
  exist;
- **a secret that reaches disk**: a credential, token or personal value from
  a captured, probed, imported or proxied exchange that is written to
  `.kepler/`, an exported fixture, a report, an issue or a pull request
  without being scrubbed, or that the cassette leak gate lets through
  (AGENTS.md rule 1);
- **a probe that writes or wanders**: a probe that sends a non-read-only
  request without `mutating = true` and a `sandbox` surface, or that reaches
  a host no surface configures (rule 2);
- **the recording proxy**: a listener on anything but 127.0.0.1, a per-run CA
  that outlives its run or enters a trust store, or interception of a host no
  vendor configures;
- **a plugin that escapes its sandbox**: filesystem, network, clock or
  randomness reached from inside a plugin (rule 7).

A vulnerability in a vendor's API, in Lunarlight or in a dependency belongs to
that project. Where Kepler's use of it is what makes it exploitable, report it
here.
