# Integration reference

Version `0.1.0` · reference document, not a tutorial.

This is the compact surface a coding assistant or a human integrator needs to
wire `llmserde` into an application: crate names, the default policy, one
accepted example, one explained rejection, how to validate your original
schema, and how to gate dispatch on generation completion. Every snippet on
this page is taken from code compiled and run against the 0.1.0 source tree
(`llmserde`, `llmserde-typed`, `llmserde-providers`), not written from the
API docs alone. For a walkthrough with more prose, start at
[`GETTING_STARTED.md`](GETTING_STARTED.md) instead.

## Crates

| Crate | Version | Path declaration (source checkout) | crates.io declaration (exact version) |
|---|---|---|---|
| `llmserde` | 0.1.0 | `llmserde = { path = "../llmserde", default-features = false }` | `llmserde = { version = "=0.1.0", default-features = false }` |
| `llmserde-typed` | 0.1.0 | `llmserde-typed = { path = "../llmserde-typed" }` | `llmserde-typed = "=0.1.0"` |
| `llmserde-jsonschema` | 0.1.0 | `llmserde-jsonschema = { path = "../llmserde-jsonschema" }` | `llmserde-jsonschema = "=0.1.0"` |
| `llmserde-providers` | 0.1.0 | `llmserde-providers = { path = "../llmserde-providers", default-features = false, features = ["openai"] }` | `llmserde-providers = { version = "=0.1.0", default-features = false, features = ["openai"] }` |
| `llmserde-client` | 0.1.0 | `llmserde-client = { path = "../llmserde-client", default-features = false, features = ["openai"] }` | `llmserde-client = { version = "=0.1.0", default-features = false, features = ["openai"] }` |

All five Rust libraries are on crates.io. Choose only the crates your application
uses. The [quickstart](GETTING_STARTED.md#install) uses `llmserde-typed` with Serde.

`llmserde-typed` is the smallest typed entry point (`from_llm_with_report`,
`FromLlm`); reach for `llmserde` directly for lower-level extraction, SSE, and
the `ParseConfig`/`Acceptance`/`ParseRejection` types both re-export.

## Python and Node entry points

Install [LLMSerde 0.1.0 for Python](https://pypi.org/project/llmserde/0.1.0/) with `python -m pip install llmserde==0.1.0`
in a [fresh virtual environment](GETTING_STARTED.md#python-compose-a-runtime-decoder).
For Node 24, [check your platform](GETTING_STARTED.md#typescript-infer-from-runtime-validation) before running `npm install --save-exact llmserde@0.1.0`.
Windows x64 requires a source build.

The bindings expose parsing and runtime decoders, not the Rust provider codecs
or HTTP client. Their entry points serve different needs:

| API | Result | Evidence boundary |
|---|---|---|
| Python `parse_with_report`; Node `parseWithReport` | Acceptance/rejection envelope, optionally composed with your synchronous runtime decoder | Records parsing and application-type decisions; `checks.schema` remains `not_run` |
| Python `validate(raw, schema_dict)` | Native value after sanitization and a local schema check | No acceptance report; no recorded selection, normalization or recovery evidence |
| Node `validate(raw, schemaJsonString)` | JSON text after sanitization and a local schema check | No acceptance report; not a runtime-decoded application object |

The `validate` helpers use the bundled `jsonschema` validator's dialect
selection. Python additionally accepts `repair_truncation`; Node accepts an
options object for recovery and candidate selection. These options still return
no report; consult the linked signatures before choosing value-only recovery.
They do not run application rules or establish model completion,
factual truth or authorization. For an inspectable acceptance path, use the
report API and keep original-schema validation and application checks explicit.
See the bindings' [Python reference](https://github.com/llmserde/llmserde-bindings/blob/main/python/README.md)
and [Node reference](https://github.com/llmserde/llmserde-bindings/blob/main/node/README.md)
for signatures and runtime differences.

## Default policy

`ParseConfig::new()` (equivalently `ParseConfig::default()`) and the
`acceptance-report/0.1` envelope it produces:

| Setting | Default | Effect |
|---|---|---|
| `candidate_selection` | `RejectAmbiguous` | Multiple discovered top-level JSON candidates are refused, not guessed at |
| `repair_truncated` | `false` | No best-effort repair of unclosed delimiters/strings |
| `salvage_nested` | `false` | No acceptance of a complete value nested inside an unclosed delimiter |
| `json5_fallback` | `false` (and requires the `json5` feature) | JSON5 fallback is disabled; ordinary syntax normalization still applies |
| duplicate keys | reject | Never silently last-wins |
| numbers | safe integers (±2^53−1) + binary64 fractions | Unsafe integers are rejected before conversion |
| `max_raw_input_bytes` | 2 MiB | Caps the untouched input |
| `max_json_bytes` | 1 MiB | Caps the extracted candidate |
| `max_nesting_depth` | 512 | Caps extraction nesting; downstream parsers can refuse at a lower depth |

This is the profile a library caller gets by default. It is **not**
whole-input strict JSON: it still extracts a candidate out of surrounding
prose or a fence and still normalizes syntax such as a trailing comma before
deserializing — `report.policy.profile` is always `"normalized"`, because the
core has no stricter profile to select. A host that needs whole-input
strictness enforces it itself from the report's own evidence (`checks`,
`selection.input_span`, `transformations.operations`); see
`ArgumentProfile::NativeStrict` in
[`llmserde-client`'s `recipes/mcp-host`](https://github.com/llmserde/llmserde-client/tree/main/recipes/mcp-host)
for a worked example of that stricter host-side policy layered on top of this
crate's default. It is a recipe, not a reusable adapter this crate ships.

Selection is over the structural scanner's discovered candidates, not all
possible interpretations of prose. String/comment context affects discovery;
a complete candidate can coexist with an unfinished trailing proposal without
establishing whole-input or provider completion. `Last` selects the last
discovered candidate, not necessarily a complete final provider answer.

These source-level checks describe the text supplied to the parser. Native
object-valued arguments that a provider codec has decoded and re-encoded no
longer contain original wire whitespace, ordering or duplicate-member evidence.
Do not present a report over that new string as a report over the original
arguments. Validate the decoded value directly when source text is unavailable.

## Accepted example

```rust
use llmserde_typed::{from_llm_with_report, ParseConfig};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ToolCall {
    tool: String,
    args: Vec<String>,
}

let raw = r#"Sure, here you go:
```json
{"tool":"read_file","args":["Cargo.toml",],}
```"#;

let accepted = from_llm_with_report::<ToolCall>(raw, ParseConfig::new())?;

assert_eq!(accepted.value.tool, "read_file");
assert_eq!(accepted.report.disposition, "accepted");
assert_eq!(accepted.report.checks["deserialization"], "passed");
// Preservation is unknown by contract — not verified true, not verified false.
assert_eq!(accepted.report.preservation["status"], "unknown");
# Ok::<(), Box<llmserde_typed::ParseRejection>>(())
```

The fence, the trailing comma inside the object, and the trailing comma after
it are all normalized away without opting into repair or salvage. `disposition`
is `"accepted"`, not `"recovered"`, because normalization is always on and
`was_repaired`/`was_salvaged` are both `false` here.

## Explained rejection

```rust
use llmserde::{parse_with_report, ParseConfig};
use serde_json::Value;

// Two candidate JSON values in one response: the default
// `CandidateSelection::RejectAmbiguous` refuses to guess which one the model
// meant, before any deserialization is attempted.
let raw = r#"{"workspace":"x"} {"workspace":7}"#;

let rejection = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap_err();

assert_eq!(rejection.error["code"], "ambiguous_candidates");
assert_eq!(rejection.error["stage"], "selection");
assert_eq!(rejection.report.disposition, "rejected");
```

`error.code` is `ambiguous_candidates`; `error.stage` is `selection` — the
extraction step found two syntactically valid top-level values and stopped
before either was deserialized. Choosing `CandidateSelection::First` or
`::Last` picks a candidate by source position and can still fail later checks
(deserialization, then application rules); it never falls back to the other
candidate.

Other stable `error.code`/`error.stage` pairs from the same rejection path:
`no_json_found`/`extraction`, `extraction_failed`/`extraction`,
`input_too_large` or `nesting_too_deep`/`limit`, a `value_policy`-defined code
(e.g. duplicate keys, unsafe integers)/`value_policy`, and
`parse_failed`/either `syntax` (never reached `serde_json`/`json5`) or
`deserialization` (reached the target type and failed there).

## Validating your original schema

The parser has no opinion on your JSON Schema — `report.checks["schema"]`
stays `"not_run"` in every envelope. `days: 30` is representable in `u8` and
is syntactically valid JSON, so it is *accepted* by the parser; only a
schema check catches the out-of-range value:

```rust
use llmserde::{parse_with_report, ParseConfig};
use serde_json::{json, Value};

let original_schema = json!({
    "type": "object",
    "properties": { "days": { "type": "integer", "minimum": 1, "maximum": 14 } },
    "required": ["days"]
});

let raw = r#"{"days":30}"#;
let accepted = parse_with_report::<Value>(raw, ParseConfig::new())?;
assert_eq!(accepted.report.checks["schema"], "not_run");

let validator = jsonschema::options()
    .with_draft(jsonschema::Draft::Draft202012)
    .should_validate_formats(false)
    .build(&original_schema)
    .expect("schema compiles");

let errors: Vec<_> = validator.iter_errors(&accepted.value).collect();
assert!(!errors.is_empty(), "30 exceeds the schema's maximum of 14");
# Ok::<(), Box<llmserde::ParseRejection>>(())
```

Validate against the **original** `inputSchema`/response schema you gave the
provider, not a constrained-output projection of it (grammar projections can
legitimately drop keywords like numeric bounds that a grammar compiler
ignores but a validator must still enforce). Add `jsonschema` as a
dependency; version `0.49` with `default-features = false` is the version
already used as a dev-dependency for offline validation examples in both this
crate (`llmserde/Cargo.toml`) and `llmserde-client` (`examples/acceptance_chain.rs`,
`recipes/mcp-host`).

## Refusing dispatch on incomplete generation

This is deliberately **not** something `parse_with_report` can check:
`parse_with_report` runs entirely offline over text you already have, and has
no view of the provider stream that produced it. Gate dispatch on generation
completion at the provider layer, from `llmserde-providers`:

```rust
use llmserde_providers::stream::StreamAccumulator;
use llmserde_providers::types::{ChatStreamChunk, FinishReason, Role, StreamChoice, StreamDelta};

fn may_dispatch(accumulator: &StreamAccumulator) -> bool {
    if !accumulator.is_complete() {
        return false;
    }
    let response = accumulator.snapshot();
    response.choices.first().and_then(|c| c.finish_reason.clone())
        == Some(FinishReason::ToolCalls)
}
```

`StreamAccumulator::is_complete` only means *a* `finish_reason` was observed
for *some* choice — not that the choice you care about finished the way you
wanted, not that every choice finished, and not that a provider-level
terminal lifecycle event was seen. A response that ends with
`FinishReason::Stop` is `is_complete() == true` and must still not dispatch a
tool call: check the actual `FinishReason`, not just completeness. A
syntactically complete accepted value (a value `parse_with_report` would
accept right now) is not evidence that generation is done; it is evidence
that is available at every partial-argument frame in a stream that later
still gets cut off. Both a `FinishReason::Stop` completion and a
still-streaming (`is_complete() == false`) partial delta are refused by
`may_dispatch` above.

## See also

For a self-hosted vLLM Chat endpoint, the named `Vllm` provider adapter handles
wire conversion and `VllmClient` handles transport. Both use the existing
`openai` feature group. The CLI exposes that composition as `--provider vllm`.
This does not add a model client to the Python or Node parsing bindings: use
your existing SDK and pass its selected output text to their runtime decoder.
See [provider support and evidence limits](SUPPORT.md).

- [`GETTING_STARTED.md`](GETTING_STARTED.md) — narrative walkthrough across
  Rust, Python, TypeScript and the CLI.
- [`SCHEMA-GUARANTEES.md`](SCHEMA-GUARANTEES.md) — why grammar generation,
  parser acceptance and schema validation are three separate guarantees.
- [`rfcs/0004-acceptance-report.md`](rfcs/0004-acceptance-report.md) — the
  full `acceptance-report/0.1` contract.
- [`ASSISTANT-INTEGRATION-CHECK.md`](ASSISTANT-INTEGRATION-CHECK.md) — a
  repeatable check that builds a working integration from only this page plus
  `GETTING_STARTED.md`, with the recorded result and where the two fell short.
