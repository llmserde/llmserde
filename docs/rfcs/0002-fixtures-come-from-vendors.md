# RFC 0002: Fixtures come from vendor contracts, never from this implementation

- Status: accepted
- Date: 2026-07-26

## Problem

An external audit found the test suite fully green while the library was
rejecting documented OpenAI tool-call responses, silently discarding Gemini's
`finishReason`, `usageMetadata` and `modelVersion`, and failing on Anthropic's
documented terminal stream event.

The suite passed because the fixtures had been written to match the
implementation. A Gemini fixture used snake_case because the Rust structs did;
a GBNF test searched for a substring, so a grammar that could not parse anything
still passed.

A fixture derived from the implementation cannot detect that the implementation
is wrong. It measures self-consistency, which is not the property anyone cares
about.

## Proposal

1. **Provenance is required.** Every conformance case records a `source` naming
   the vendor documentation or captured response it came from. A test enforces
   this; a case with no provenance fails.
2. **Expectations describe canonical values**, written from the vendor's
   semantics — not "what the code returns today".
3. **Assertions are structural or executable**, never substring searches. GBNF
   grammars are run by an interpreter against inputs that must be accepted and
   rejected. Schema normalization is compared against an independent validator.
4. **Every harness must be shown to fail.** Each includes a case proving it
   rejects the previously broken behaviour. A test that cannot fail is not
   evidence.

## What this breaks

Nothing at runtime. It makes some tests harder to write, which is the point.

## Alternatives

**Implementation-approved snapshots.** Rejected: recording what the code does
and approving it as the expected result repeats the failure mode being fixed.
The file format is not the problem. Independently specified golden envelopes
are valid expectations when reviewed against the contract, not regenerated to
match a failing implementation.

**Live vendor calls in CI.** Rejected as the primary mechanism: billable,
flaky, and unavailable to contributors. Live tests exist but are `#[ignore]`;
the corpus is what runs on every push. The vendor canary covers drift on a
schedule.

## Fixture scope

The vendor provenance requirement above concerns provider-protocol conformance.
For synthetic adversarial parser-policy cases, the governing oracle is the
project's acceptance contract, not a vendor response. The existing
[acceptance fixtures](../../contract/README.md) are synthetic policy tests with
independently specified expected envelopes, not vendor captures. Their README
links the governing clauses; no per-case provenance field is implied here.
Both kinds of test need independently justified expectations; neither establishes
live deployment compatibility. This clarification changes no corpus format or
provenance enforcement.

## Unresolved

Capturing full request→response→stream transcripts from real accounts, and
whether they can be published without leaking account-specific data.
