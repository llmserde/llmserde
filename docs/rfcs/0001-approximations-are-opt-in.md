# RFC 0001: Approximations are opt-in and reported

- Status: accepted
- Date: 2026-07-26

## Problem

The pipeline could return a value that was not in the input, with no signal that
it had done so.

Truncation repair closed open delimiters and strings, turning `{"key": "trunc`
into `{"key": "trunc"}` — valid JSON carrying a value the model never emitted.
Separately, a complete value found inside a delimiter that never closed was
returned as though it were the whole document: `{"tool":"x","args":["a","b"]`
could yield `["a","b"]`, which deserializes happily into a permissive type such
as `serde_json::Value`.

Both are useful behaviours. Neither is acceptable as a silent default in a
library that admits supplied model output under documented parsing checks.

## Proposal

In the policy-bearing parsing pipeline, truncation repair and nested salvage are:

1. **off by default**, so neither recovery mechanism runs without opt-in;
2. **individually enabled** — `ParseConfig::repair_truncated`,
   `ParseConfig::salvage_nested`;
3. **reported** — `ParseOutcome::was_repaired`, `ParseOutcome::was_salvaged`.

With both off, incomplete input that cannot be accepted after permitted syntax
normalization returns an error rather than a recovered value. Depending on candidate discovery and
deserialization this may be `ExtractionFailed`, `NoJsonFound`, or `ParseFailed`.

Disabling these recovery mechanisms does not establish preservation. The default
path can still extract a candidate and apply permitted syntax normalization;
application deserializers may ignore fields, supply defaults or transform values.
The [acceptance report](0004-acceptance-report.md) records observed pipeline
stages, not every decoder effect. Acceptance establishes only the recorded checks,
not factual truth, provider completion or permission to act.

## What this breaks

Input that previously round-tripped through implicit salvage now fails unless
opted in. That is the intended change: it was previously impossible to tell
those results apart from exact ones.

## Alternatives

**Keep repair on by default, report it in the outcome.** Rejected: `parse`
returns `T`, not `ParseOutcome<T>`, so the taint would be invisible on the most
common call.

**Infer intent from the input shape.** Rejected: a valid object nested inside a
stray brace and a fragment of a truncated object are structurally identical.
There is no signal to infer from, so the honest move is to ask the caller.

## Unresolved

Whether a future `RepairOutcome` should carry the individual actions taken
(`ClosedString`, `ClosedArray`, …) rather than a boolean.

## Current low-level API scope

`extract_candidate`, `extract_last_candidate`, and `extract_all_candidates` are
heuristic discovery helpers, not policy-bearing acceptance APIs. They can return
a nested fragment from incomplete input without ParseConfig or an envelope.
Use `parse_with_report` to apply the policy above and retain its evidence.
Value-only parsing helpers still require recovery opt-in but discard outcome
metadata by design; discovering a fragment never establishes a completed value.
