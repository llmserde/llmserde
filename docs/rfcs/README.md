# RFCs

Design decisions that shape the public API, the approximation policy, provider
contracts, or the security model are written down here before they land.

The point is not process for its own sake. It is that a future maintainer — or
a user deciding whether to depend on this — can find out *why* something is the
way it is, rather than reverse-engineering it from the code.

If you are evaluating the library rather than proposing a change, start with
[RFC 0004](0004-acceptance-report.md): it explains what a returned value does
and does not establish. The [language quickstart](../GETTING_STARTED.md) shows
that contract in Rust, Python, TypeScript, and the CLI.

## When an RFC is needed

- adding, removing or reshaping public API
- changing what the pipeline does with ambiguous input
- adding or changing a provider contract
- anything affecting the threat model in `SECURITY.md`

Bug fixes, new tests, documentation and dependency updates do not need one.

## Process

1. Copy `0000-template.md` to `NNNN-short-name.md`.
2. Open a pull request. Discussion happens there.
3. Acceptance requires an explicit maintainer decision recorded with date and
   discussion/PR link in the RFC. Merging a draft or implementation does not
   itself accept a proposal or publish a package. Until that record exists, its
   stated draft/candidate status remains authoritative. Superseded decisions
   retain their reasoning and replacement link.

## Document index

These are **project RFCs**, not IETF RFCs or certification. Status describes the
source document; an implemented RFC describes source behaviour; package
availability is recorded in the release status.

| RFC | Topic | Source status |
|---|---|---|
| [0001](0001-approximations-are-opt-in.md) | Opt-in and reported approximation | Accepted |
| [0002](0002-fixtures-come-from-vendors.md) | Contract-derived fixtures | Accepted |
| [0003](0003-launch-scope-and-responses-transport.md) | Launch scope and native Responses | Accepted 2026-10-01; implemented in 0.1.0 |
| [0004](0004-acceptance-report.md) | A value with acceptance evidence | Accepted 2026-10-01; implemented in 0.1.0; report 0.1 |
| [0005](0005-mcp-acceptance-boundary.md) | llmserde at the MCP model boundary | Draft; one Rust host recipe exercised (rmcp 3.13.0, MCP 2026-07-28); no adapter or interoperability claim |
| [0006](0006-typed-admission-across-languages.md) | Typed admission across languages via a C ABI | Draft open for community review; no C ABI ships; existing Rust, Python and Node integrations are separate |

[Template](0000-template.md) · [Scope and limits of guarantees](../SCHEMA-GUARANTEES.md)
