# RFC 0004: A value with its acceptance evidence

Status: accepted, 2026-10-01, maintainer decision (theovert), recorded in this document on `main`; implemented in 0.1.0; report 0.1.
Package version: `0.1.0` (Python `0.1.0`); independent of the report version.
Report identifier: `acceptance-report/0.1`. The first public release uses the
select-once policy below. An earlier private prototype used this identifier for
type-dependent search. Its legacy policy and incomplete fields do not satisfy
the release schema. For archived reports, retain the original source revision.

## Promise

A returned value was accepted by the checks recorded in its report. Recovery
stays visible. A check not run is `not_run`; preservation without an oracle is
`unknown`. Acceptance does not establish factual truth, model intent, provider
completion, application authority, membership, approval, or semantic identity.

Success carries `status: accepted`, `value`, and `report`. Recovery changes the
report disposition to `recovered`. Rejection carries `status: rejected`, `error`,
and a partial report, without a value. Rust uses `Result`; Python and TypeScript
use a discriminated result. Serialization uses the same snake_case report keys.

Reading guide: an accepted outer envelope can therefore contain a recovered
value. Inspect `report.disposition` as well as `status`; neither substitutes for
the application's admission decision. A host can refuse that value while keeping
the complete upstream envelope unchanged beside its own decision. Separate
schema or application checks do not turn the parser's `not_run` into `passed`.

## Select once, then decode

The default `reject_ambiguous` policy MUST reject more than one discovered
candidate before deserializing any candidate. Explicit `first` and `last` select
by source order. A syntax or type rejection of that selection MUST NOT cause a
search for another value. Fences do not override source order. Identical text in
two source ranges remains two candidates; the same source range is counted once.

Discovery includes balanced top-level objects and arrays, scalar contents of
fences, and a scalar occupying the whole trimmed input. It does not tokenize
arbitrary prose into scalar candidates. Candidates are structural proposals,
not values filtered by syntax or by the requested application type. Nested
fragments are candidates only when `salvage_nested` is enabled. Repair is tried
only when no candidate was selected. Selection ambiguity is never repaired away.

Rust: `ParseConfig::with_candidate_selection(CandidateSelection::First)`.
Python report API: `candidate_selection="first"`. Node options:
`candidateSelection: "first"`. CLI: `sanitize --report --candidate-selection first`.
Omitting the option refuses ambiguity throughout the family.

## Check before conversion

Duplicate decoded object names MUST be rejected before map construction or
application deserialization, including nested and otherwise ignored fields.
Escaped names such as `work\u0073pace` and `workspace` are the same name. The
rejection code is `duplicate_key`; this is an interoperability restriction,
not a statement that JSON grammar itself forbids duplicate names.

The current numeric policy is `safe_integers_binary64_fractions`. Integral
numbers outside ±9,007,199,254,740,991 MUST be rejected with `unsafe_integer`,
including exponent and decimal notation that evaluates outside that range.
Decimal parsing uses correctly rounded binary64 conversion. Fractional numbers
use binary64 and may be rounded; this is not an exact decimal
or arbitrary-precision mode. Numeric representation and custom conversion
preservation remain unknown. Applications requiring exact decimal identifiers
or quantities should represent and validate them as strings. Non-finite JSON5
numbers are rejected. This policy applies equally to Rust and the bindings.

The value-policy visitor runs before the requested decoder, including for
fields that decoder would ignore. JSON5 is disabled by default, regardless of
build features; enabling it explicitly cannot bypass duplicate/numeric checks.
Parser selection depends on syntax, never on a type decoder failing.

## Inspect the evidence

Selected spans are zero-based, half-open UTF-8 byte offsets in the original
input. `candidate_ordinal` is source order, not an attempt count. A repaired
whole-input candidate has no source candidate ordinal. There is at most one
decoding attempt. Selection and operations remain unknown if failure precedes
selection. Type and policy rejections retain the selected span.

Observed pipeline operations have stable codes: `extract_candidate`,
`nested_salvage`, `truncation_repair`, and `syntax_normalization`. Each identifies
the affected source range. `syntax_normalization` records that normalization
changed the selected text; it is a stage observation, not an exact byte-edit
log or a claim to identify every removed comment or comma. Repair records the
repair stage, which includes normalizing its output. Raw payloads are not
included in ordinary reports.

An envelope claiming acceptance MUST have passed effective syntax, value
policy, and deserialization checks, and MUST NOT contain a failed schema,
application-type, or application-rules check. A recovered disposition requires
an observed repair or salvage, and those observations require their respective
policy controls to have been enabled. The JSON5 route likewise requires the
JSON5 policy. There is at most decoding attempt zero. Every half-open span MUST
have its start no greater than its end and, when the original input is
available, its end MUST fall within that input's UTF-8 byte length.

The JSON Schema enforces the relationships expressible in Draft 2020-12.
`validate_acceptance_envelope_consistency` enforces the complete set above,
including span ordering and optional source extent. These checks establish
internal consistency only. They do not authenticate the reporter or prove that
the recorded checks ran honestly.

Original JSON syntax and effective syntax are checked separately; the effective
parser route is `serde_json` or explicitly enabled `json5`. Value policy,
deserialization, schema, application type, and application rules are separate
checks. Syntax, selection, value-policy, and deserialization rejections have
separate stages and stable codes. Locations unavailable to instrumentation
remain null rather than being inferred.

`was_repaired` means truncation repair, and `was_extracted` means fence origin.
Neither flag describes all transformations. `preservation.status` remains
`unknown`, even with observed operations: Serde can ignore fields or apply
custom defaults/coercions. Python/TypeScript runtime decoders are synchronous;
their failures retain the parse report. A type assertion is not a validator.
Schema and application rules are not run by the report API. Offline provider
evidence is `unavailable`. No-loss-required acceptance is not implemented.

## Recovery and consumer boundaries

Truncation repair and nested salvage are independent, default-off controls.
Enabling repair no longer implicitly enables salvage in value-only helpers.
A recovered value retains its disposition through report serialization.

Consumers retain the complete rejection envelope alongside their own decisions,
including a downstream refusal of a recovered value. Consumer authorization
remains outside this parser contract.

## Evidence and release scope

The portable fixtures compare complete envelopes for clean, normalized, fenced,
repaired, salvaged, ambiguous, duplicate-key, numeric-policy, Unicode, and syntax
cases. Rust additionally tests source selection before a target-type rejection,
unknown fields/defaults, and explicit JSON5 policy enforcement. These tests do
not prove exact preservation outside their oracles.

[Acceptance-report verification](../ACCEPTANCE-VERIFICATION.md) lists the
checks this contract's envelopes pass across the three language surfaces. The
`0.1.0` package release must build and install the frozen source set before
public publication. OpenAI Chat, OpenAI Responses, and Anthropic remain the launch
provider scope. Further provider coverage, exact-decimal handling, detailed edit
logs, schema identities, and provider-aware final-value composition need their
own evidence. Public distribution and real consumer trials remain release gates.

## Limit and disposition clarifications

Exceeding the configured extraction depth is a `nesting_too_deep` limit
rejection. It MUST NOT be treated as truncation and repaired past the limit.

When a Python or Node runtime decoder rejects an already parsed value, the
outer report disposition becomes `rejected`, while
`error.upstream_disposition` retains the original `accepted` or `recovered`
disposition. Existing repair/salvage observations remain intact. A consumer may
also wrap the complete upstream envelope in its own execution evidence; it must
not rewrite that upstream evidence as though recovery never occurred.

Node decoders must return a value: `undefined` is refused because JSON envelope
serialization would omit the required value. `null` is a supported JSON value.
Arbitrary application object serialization remains the application's concern;
acceptance reports do not certify custom decoder output as lossless JSON.
These clarify report 0.1; no new format version is introduced.
