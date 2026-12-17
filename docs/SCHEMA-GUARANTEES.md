# Keep your original schema

A model-facing schema helps request the shape you want. Your original schema
defines the shape your application accepts. Keep both when the provider needs
a projection: changing what you send to a model should not silently change the
contract you check locally.

This complements [getting a typed value](GETTING_STARTED.md). In the
[MCP host recipe](https://github.com/llmserde/llmserde-client/tree/main/recipes/mcp-host),
`ForecastArgs.days` is a Rust unsigned integer, while the original tool schema
also requires a value from 1 to 14. A typed value of `30` can fit the Rust field
and still fail the application contract. The recipe validates the parsed value
against the original schema, converts it to `ForecastArgs`, and revalidates the
serialized value intended for dispatch. You can inspect each decision.

## Choose the checks your application needs

| You retain | What you can decide |
|---|---|
| Your type or runtime decoder | Which values your application code can consume |
| Original schema, dialect and validator configuration | Which values satisfy the schema you authored or discovered |
| Provider-facing projection and its change report | What contract you actually sent to the model |
| Parsing policy and complete acceptance envelope | Whether extraction, normalization or explicit recovery fits this use |
| Application rules and their own result | Whether a structurally valid proposal should proceed |

Your existing SDK can keep making model requests. The standalone parser checks
text you supply; your selected validator and application code complete the
boundary. The report API does not automatically orchestrate these checks.

`llmserde-jsonschema` 0.1.0 can generate a schema from a Rust type, project one
for constrained output with a change report, and compile a grammar under an
explicit exactness mode. None of those operations validates an instance.
Grammar generation, parser acceptance and original-schema validation remain
separate claims.

## Three separate checks

| Evidence | What it establishes | What it does not establish |
|---|---|---|
| Provider lifecycle | The identified API surface reported the required successful completion state; refusal and incomplete states were checked | Truth of the output, schema validity, or authority to act |
| Parser acceptance | The selected input passed the recorded parsing, interoperability and deserialization policy; recovery remains visible | Original-schema validation or opaque decoder preservation |
| Original-schema validation | The parsed value passed the identified local validator against the original schema and dialect | Application invariants, permissions or side effects |

A compiled grammar is an input to constrained decoding. It is not a fourth
acceptance check on a returned value. A terminal event alone is not evidence of
successful generation: a terminal failure or incomplete response is still a
failure for a final-value consumer.

## Choose exact translation or explicit approximation

The grammar API requires a mode and returns an inspectable result:

```rust,ignore
use llmserde_jsonschema::{gbnf_for, GrammarMode};
let original = serde_json::json!({"type":"integer", "minimum":0, "maximum":10});
assert!(gbnf_for(&original, GrammarMode::Exact).is_err());
let compiled = gbnf_for(&original, GrammarMode::Approximate)?;
// Retain compiled.issues and their scope/pointer with the original schema.
// Only compiled.grammar is sent to a grammar-capable model backend.
```

`Exact` bypasses lossy provider normalization. It accepts a deliberately small
subset and refuses unsupported constraints rather than quietly dropping them.
Exactness concerns accepted **JSON instance values**, not all equivalent wire
spellings, property orders, whitespace or original bytes. For example, JSON
Schema considers `1` and `1.0` the same integer value; a grammar may emit one
representation. This does not guarantee that generated numbers fit a Rust,
Python or JavaScript decoder; numeric interoperability remains a separate parser
policy. Numeric/cardinality bounds outside the implemented subset are
refused, even if a particular constraint might be redundant.

`Approximate` permits the documented normalization and grammar compilation.
Its result exposes issues with JSON pointers and an explicit input/normalized
schema scope. It can both weaken constraints (ignored bounds) and strengthen
them (requiring optional fields or sealing objects). An empty issue list does
not promote an approximate result to verified preservation.

The projection report is a structural comparison, not an exhaustive semantic
diff. A `reference_expanded` issue summarizes replacing a `$ref`; changes
inside its expanded subtree are not necessarily itemized. Inspect both schema
values and validate against the original, even when no issue names a particular
constraint you rely on.

For `minimum`/`maximum`, grammar success in approximate mode does not rule out
`-1` or `999`. For `minItems`/`maxItems`, the general repetition rule does not
establish cardinality. Use the original authored schema for local validation.
The [schema crate documentation](https://github.com/llmserde/llmserde-jsonschema/blob/main/README.md)
defines the supported subset and the executable tests.

Provider grammar attachment wrappers also require `GrammarMode` and return the
complete `GrammarOutput`. They put only its grammar text on the wire. Exact
compilation concerns the schema passed to the wrapper: it cannot restore
constraints already lost by `structured_output_for(..., strict = true)` or
another earlier normalization. Preserve the original schema separately; the
provider's `strict` flag and a compiler mode describe different operations.

## Projection report without a grammar

`normalize_for_constrained_output_with_report(schema, budget)` runs the same
approximation as `normalize_for_constrained_output_with` and returns a
`NormalizedSchema { schema, issues }`: the projected schema, plus the structural
diff between the original and that projection. No grammar is compiled.

```rust,ignore
use llmserde_jsonschema::{normalize_for_constrained_output_with_report, NormalizeBudget};
let report = normalize_for_constrained_output_with_report(original.clone(), NormalizeBudget::default())?;
for issue in &report.issues {
    // issue.scope, issue.pointer, issue.code, issue.effect
}
// Send report.schema to a provider. Keep `original` for instance validation.
```

`issues` uses exactly the vocabulary `gbnf_for(..., GrammarMode::Approximate)`
reports for its `InputSchema` scope: a `scope`, an RFC 6901 `pointer`, a stable
`code` and a local `effect`. Codes name what the normalizer did — a keyword it
removed (`normalizer_keyword_removed`), an object it sealed (`object_sealed`),
a changed `required` membership (`required_set_changed`) — and each effect says
locally whether the projection was weakened, strengthened or merely stripped of
an annotation. `required` is compared **as a set of member names**: the
normalizer sorts `required`, and a reordering alone is not a change in
membership, so it is not reported as one.

The report is bounded in what it can tell you:

- It is not validation. Projection can admit instances the original schema
  rejects and reject instances the original permits; keep the original schema
  and validate against it when its constraints matter.
- It diffs **schemas**. It says nothing about whether a provider's strict mode
  enforces the keywords that survived unflagged. A `maximum` that the projection
  kept is not a `maximum` a decoder was shown to honour.
- It describes llmserde's normalizer, not a vendor contract. An empty issue list
  is not a preservation claim.
- `GrammarIssueScope::NormalizedSchema` compiler-omission entries never appear
  here, because no compiler runs.

The `mcp-host` recipe in `llmserde-client` uses it exactly this way: it projects
the tool's advertised `inputSchema` for the model, records the issue list and the
digest of the projected schema verbatim in its host record, and still validates
the model's proposed arguments against the **original** advertised schema before
typed conversion. It then validates the converted value intended for dispatch
against that same original schema. See [RFC 0005](rfcs/0005-mcp-acceptance-boundary.md)
and [run the projection example](REPRODUCE.md#inspect-a-projection-report).

## Keep the chain inspectable without extending the parser contract

The client includes an offline, synthetic
[acceptance-chain example](https://github.com/llmserde/llmserde-client/blob/main/examples/acceptance_chain.rs).
It uses the existing native Responses representation and an independent local
JSON Schema validator; it does not introduce a production validation framework.
From the client checkout:

```bash
cargo run --locked --example acceptance_chain --features openai-responses
cargo test --locked --example acceptance_chain --features openai-responses
```

The application-owned record keeps provider evidence, the complete parser
acceptance/rejection envelope, and the original-schema check separately. It
refuses unsuccessful generation before parsing final output, and does not
silently concatenate competing output messages. A later rejection of recovery
retains the parser's `recovered` disposition rather than rewriting it as if
parsing had failed.

The parser's `provider: unavailable` and `schema: not_run` remain correct: those
checks happened outside it. Do not overwrite its report to make external checks
appear to have run inside the parser. Record the validator identity, dialect,
options and original schema alongside its result. If a later custom decoder
coerces, defaults or discards fields, schema validation of its input does not
establish preservation of its output.

For Chat consumers, retain the selected choice and finish reason as well as the
parsing result. `ChatResponse::raw` is skipped by its serializer; explicitly
include it in a caller-owned record if its retention is needed. Native response
serialization and a parsed raw JSON value are not original wire bytes. Avoid
putting retained payloads into ordinary logs by default.

A consumer runtime's conversion of a structured rejection into a generic error
belongs to that consumer. Preserve the structured upstream rejection before
converting an error for display, and store an application policy rejection
alongside any upstream acceptance. Business
rules, memberships, semantic identities and execution authority remain outside
llmserde.

## Recheck the boundary you own

Retaining the input, original schema, parser policy, decoder and validator
identities lets you rerun the local checks over a captured output. It helps
separate what the model supplied from what your parsing and conversion stages
accepted. Keep the results of different configurations separately so a changed
policy is visible. The [reproduction guide](REPRODUCE.md#recheck-captured-output)
starts with one captured input, then links to the complete-envelope and MCP
fixtures. Replay does not rerun the model or reproduce external side effects,
and a report does not authenticate its author or certify truth or preservation.

## Contract sources

The normative sources for this page are
[JSON Schema Draft 2020-12 validation](https://json-schema.org/draft/2020-12/json-schema-validation)
and [numeric instance semantics](https://json-schema.org/understanding-json-schema/reference/numeric).
Tests use an independent validator and execute the generated grammar; a test
that merely finds a prelude rule would not establish constraint enforcement.

## Verification

The behaviour on this page is executed by `llmserde-jsonschema`'s own suite,
including its doctests, and by the acceptance-chain example in
`llmserde-client` shown above; both run offline and are listed in
[REPRODUCE.md](REPRODUCE.md). Those runs establish that the projection report,
the grammar modes and the separation of the three checks behave as described.
They are not a packaging result, a registry installation or a live-provider
observation: what each piece of evidence does and does not establish is in
[PUBLIC-EVIDENCE.md](PUBLIC-EVIDENCE.md).
