# LLMSerde

LLMSerde parses untrusted LLM output into typed objects with an audit report.

[Try a reply in the browser](https://llmserde.org/#try) ·
[Language quickstarts](https://llmserde.org/getting-started.html) ·
[Report contract](https://llmserde.org/rfcs/0004-acceptance-report.html)

Pass the original reply from your SDK to the parser. You get a value or a
rejection, plus a report showing which JSON the parser selected, what changed
and which checks ran. Your application decides whether to act on the result.

## Install

Choose one package. Both Rust entry points use the same parser and Serde
types. Python and Node.js accept a runtime decoder for application types.

**Rust** · [crates.io](https://crates.io/crates/llmserde/0.1.0)

```sh
cargo add 'llmserde@=0.1.0'
```

Use `llmserde` for `parse_with_report`, low-level extraction or server-sent
events (SSE). For a smaller API with `from_llm_with_report` and the `FromLlm`
trait, install [llmserde-typed](https://docs.rs/llmserde-typed/0.1.0/llmserde_typed/)
instead. Import it as `llmserde_typed`.

```sh
cargo add 'llmserde-typed@=0.1.0'
```

**Python** · [PyPI](https://pypi.org/project/llmserde/0.1.0/) · Use a virtual environment.

```sh
python -m pip install llmserde==0.1.0
```

**Node.js** · [npm](https://www.npmjs.com/package/llmserde) · [Supported platforms](https://llmserde.org/install.html#nodejs-and-npm)

```sh
npm install --save-exact llmserde@0.1.0
```

## Try the Rust parser

With the core `llmserde` crate installed, save this as `src/main.rs` and run
`cargo run`. The input is the [document tagger reply](https://llmserde.org/#try).

```rust
use llmserde::{parse_with_report, ParseConfig};
use std::collections::BTreeMap;

fn main() {
    let reply = "Suggested tags:\n{\"tags\":[\"rust\",\"json\"],}";
    type TagLists = BTreeMap<String, Vec<String>>;
    let parsed = parse_with_report::<TagLists>(reply, ParseConfig::new()).unwrap();
    assert_eq!(parsed.value["tags"], ["rust", "json"]);
    println!("{}", parsed.report.checks["original_syntax"]);
    println!("{}", parsed.report.transformations["operations"]);
}
```

Remove the trailing comma and rerun. The tags stay the same. The
`original_syntax` check changes from `failed` to `passed`.
Both inputs record `extract_candidate` for the text selected after the prose.
Only the first records `syntax_normalization`.

The map checks that each value is a list of strings. Use a struct with a
required `tags` field if missing tags should fail deserialization. The example
unwraps a fixed reply. [Handle both outcomes](#error-handling) for real input.

## Scope

The core parses replies into Serde types, reports acceptance decisions and
assembles SSE events. Its default build includes no provider code or HTTP client.

## Scope boundaries

[Provider features](#cargo-features) re-export adapters and schema helpers
from companion crates. The adapters interpret provider-specific events such as
`[DONE]`. [llmserde-client](https://github.com/llmserde/llmserde-client)
handles HTTP. Keep retries, conversation state, application rules and permission
to act in your application.

## How it works

| Stage | What happens by default |
|---|---|
| Select | Find candidates in prose, Markdown fences or bare JSON. Reject competing candidates before checking their types. |
| Normalize | Remove comments, trailing commas and a byte order mark outside strings. Preserve JSON whitespace, including CRLF. Unchanged text can be borrowed. |
| Decode | Reject duplicate keys and integers outside ±(2⁵³ − 1). Deserialize the selected value with Serde. A type mismatch ends the attempt. |

In 0.1.0, `was_extracted` specifically records a Markdown fence.
`transformations.operations` lists extraction from surrounding text and syntax
changes. `was_repaired` tracks opt-in [truncation repair](#approximations).

## Configuration

```rust
use llmserde::{CandidateSelection, JsonSanitizer, ParseConfig};

// Use Last only when the protocol explicitly gives the last object priority.
let raw = r#"{"draft":true} {"draft":false}"#;
let config = ParseConfig::new()
    .with_candidate_selection(CandidateSelection::Last);
let sanitizer = JsonSanitizer::with_config(config);

let normalized = sanitizer.extract_json(raw).unwrap();
assert_eq!(normalized, r#"{"draft":false}"#);
```

For confidential input, use `ParseConfig::new().with_error_input_capture(false)`.
A `ParseFailed` error then preserves the stage and source location,
returns `None` from `sanitized_input()`, and omits text quoted by the decoder.
The default retains the bounded diagnostic snapshot.

## Streaming

Feed chunks to the frame parser and collect complete SSE events.

```rust
use llmserde::{SseEventAssembler, SseFrameParser};

let mut parser = SseFrameParser::with_capacity(4096);
let mut assembler = SseEventAssembler::new();

parser.push("event: message_start\ndata: {\"type\":\"message_start\"}\n\n").expect("within the buffer limit");

let mut events = Vec::new();
parser.drain_assembled(&mut assembler, |event| {
    events.push(event);
});

assert_eq!(events.len(), 1);
assert_eq!(events[0].event_type.as_deref(), Some("message_start"));
assert_eq!(events[0].data, "{\"type\":\"message_start\"}");
```

A streaming client can pass the assembled events to a provider decoder.

```text
HTTP / socket bytes
  -> llmserde::SseFrameParser + SseEventAssembler
  -> llmserde-providers::stream::GenericStreamDecoder
  -> delta-only ChatStreamChunk values
  -> llmserde-providers::stream::StreamAccumulator
  -> ChatResponse
```

OpenAI `[DONE]`, Anthropic thinking deltas, per-provider delta-vs-snapshot
semantics and other provider behaviour belong to `llmserde-providers`, not to
the core SSE parser.

```rust
use llmserde::{is_json_complete, repair_truncated_json};

assert!(!is_json_complete(r#"{"key": "val"#));
let repaired = repair_truncated_json(r#"{"key": "val"#).unwrap();
assert_eq!(repaired, r#"{"key": "val"}"#);
```

## Low-level fragment discovery

This helper returns heuristic fragments, including possible nested salvage.
It does not apply the acceptance policy; prefer `parse_with_report` for values.

```rust
use llmserde::extract_all_candidates;

let all = extract_all_candidates(r#"{"a":1} and also {"b":2}"#);
assert_eq!(all.len(), 2);
```

## Error handling

With `serde_json = "1"` in your dependencies, serialize either result as JSON.

```rust
use llmserde::{parse_with_report, ParseConfig};

match parse_with_report::<serde_json::Value>("not json at all", ParseConfig::new()) {
    Ok(accepted) => println!("{}", serde_json::to_string(&accepted).unwrap()),
    Err(rejected) => eprintln!("{}", serde_json::to_string(&rejected).unwrap()),
}
```

Value-only helpers such as `parse_llm_json` deliberately discard acceptance
metadata. Use them only when the caller does not need that evidence.

| Variant | `should_retry()` | `counts_against_budget()` |
|---|---|---|
| `NoJsonFound` | true | false |
| `ExtractionFailed` | true | false |
| `ParseFailed` | true | true |
| `InputTooLarge` | false | false |
| `NestingTooDeep` | false | false |
| `AmbiguousCandidates` | false | false |
| `ValuePolicy` | false | false |

Tracing spans at `DEBUG` cover each pipeline step. Raw candidates and normalized
strings are logged at `TRACE` only with the `trace-payloads` feature enabled —
those payloads routinely carry user data, credentials and PII, so they are not
written to your logs by default.

## Provider adapters

For a parsing-only consumer with Serde derive support, save the following as
`Cargo.toml`. Provider features are optional.

```toml
[package]
name = "llmserde-example"
version = "0.1.0"
edition = "2021"

[dependencies]
llmserde = "=0.1.0"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

This manifest uses the published parser and Serde's derive macros. For
development across repositories, see the [source setup](#working-on-the-family-locally).

For OpenAI conversion, use this dependency instead.

```toml
[dependencies]
llmserde = { version = "=0.1.0", features = ["openai"] }
```

For all five Chat groups and schema generation, use the following.

```toml
[dependencies]
llmserde = { version = "=0.1.0", features = ["all-providers", "schema"] }
```

The [provider support guide](docs/SUPPORT.md) lists which features have
been checked for each endpoint. OpenAI-compatible servers vary in their
handling of tools and streams. See [llmserde-providers](https://github.com/llmserde/llmserde-providers)
for the adapters and wire formats.

## Cargo features

For JSON5 syntax, replace the dependency entry as follows and enable
`ParseConfig::new().with_json5_fallback(true)` on your parser.

```toml
[dependencies]
llmserde = { version = "=0.1.0", features = ["json5"] }
```

| Feature | Adds |
|---|---|
| `openai` | OpenAI types + llama.cpp and vLLM Chat compatibility modules |
| `anthropic` | Anthropic Messages API adapter |
| `google` | Google Gemini / Vertex AI adapter |
| `mistral` | Mistral La Plateforme adapter |
| `ollama` | Ollama local provider adapter |
| `all-providers` | All five provider feature groups (`openai` also exposes llama.cpp and vLLM) |
| `schema` | `structured_output_for<T>()` via `schemars` |
| `json5` | Makes explicitly configured JSON5 syntax parsing available; default remains off |
| `trace-payloads` | Log raw and normalized model output at `TRACE` |

Provider and schema features re-export code from `llmserde-providers`.
For native Responses, enable `openai-responses` directly on the provider
or client crate. The core’s `all-providers` enables the five Chat groups.

The minimum supported Rust version is **1.88**.

## When to use llmserde

| Situation | Recommendation |
|---|---|
| One JSON document, existing decoder and validation meet your needs | Keep using `serde_json` |
| Fenced JSON, surrounding prose, ambiguous replies or a need to inspect changes | `llmserde::parse_with_report` |
| Shared request types across providers | `llmserde-providers::types::ChatRequest` |

## Approximations

In the policy-bearing parsing APIs, recovery is off by default; report-returning
APIs retain its disposition. Low-level `extract_candidate`, `extract_last_candidate`
and `extract_all_candidates` are heuristic discovery helpers: they may return a
balanced fragment from incomplete input without opt-in or evidence. Finding such
a fragment does not establish an accepted or completed value.

| Setting | Default | What it allows |
|---|---|---|
| `salvage_nested` | off | Accept a complete value found *inside* a delimiter that never closed. Recovers an object following a stray `{` in prose; also means `{"tool":"x","args":["a","b"]` could yield `["a","b"]`, so it is opt-in. Reported via `ParseOutcome::was_salvaged`. |
| `repair_truncated` | off | Close open delimiters and strings to make truncated output parse. `{"key": "trunc` becomes `{"key": "trunc"}` — valid, but the value is not what the model meant. Reported via `ParseOutcome::was_repaired`. |

```rust
use llmserde::{JsonSanitizer, ParseConfig};

let sanitizer = JsonSanitizer::with_config(
    ParseConfig::new()
        .with_salvage_nested(true)
        .with_repair_truncated(true),
);

let outcome = sanitizer.parse_with_outcome::<serde_json::Value>(r#"{"key": "val"#).unwrap();
assert!(outcome.was_repaired);
```

With both options off, an incomplete object such as the one above returns
`SanitizeError::ExtractionFailed`. Ordinary syntax normalization still applies.

## Known limitations

- Scalar roots (`42`, `"hello"`, `true`, `null`) are accepted, matching RFC 8259, but only when the whole input — or a fenced block — is that scalar. A number embedded in prose is not extracted.
- `repair_truncated_json` is best-effort for streaming display — repaired output should not be treated as a final value.
- The `json5` fallback covers the `json5` crate's subset, not arbitrary JavaScript.

## Architecture

This repository contains the `llmserde` crate only. The family is split across
one repository per crate:

| Crate | Repository | Owns |
|---|---|---|
| [`llmserde`](https://github.com/llmserde/llmserde) | [llmserde/llmserde](https://github.com/llmserde/llmserde) | sanitization, truncation repair, SSE parsing |
| [`llmserde-typed`](https://github.com/llmserde/llmserde-typed) | [llmserde/llmserde-typed](https://github.com/llmserde/llmserde-typed) | smallest ergonomic typed API over `llmserde` |
| [`llmserde-providers`](https://github.com/llmserde/llmserde-providers) | [llmserde/llmserde-providers](https://github.com/llmserde/llmserde-providers) | canonical chat types and provider adapters |
| [`llmserde-client`](https://github.com/llmserde/llmserde-client) | [llmserde/llmserde-client](https://github.com/llmserde/llmserde-client) | HTTP transport and streaming against providers |
| [`llmserde-jsonschema`](https://github.com/llmserde/llmserde-jsonschema) | [llmserde/llmserde-jsonschema](https://github.com/llmserde/llmserde-jsonschema) | JSON Schema generation helpers |
| [`llmserde-cli`](https://github.com/llmserde/llmserde-cli) | [llmserde/llmserde-cli](https://github.com/llmserde/llmserde-cli) | the shell surface: model calls, repair and extraction |
| `llmserde` (Python / Node) | [llmserde/llmserde-bindings](https://github.com/llmserde/llmserde-bindings) | PyO3 and NAPI native bindings |

See [ARCHITECTURE.md](docs/ARCHITECTURE.md) for the rationale behind the split.

## Documentation

- [Getting started](docs/GETTING_STARTED.md) — Rust, Python, TypeScript and the CLI.
- [Integration reference](docs/INTEGRATION-REFERENCE.md) — crate names, default
  policy, one accepted example and one explained rejection.
- [What a returned value guarantees](docs/rfcs/0004-acceptance-report.md) and
  [scope and limits of guarantees](docs/SCHEMA-GUARANTEES.md).
- [Verification evidence](docs/ACCEPTANCE-VERIFICATION.md) and
  [steps to reproduce it](docs/REPRODUCE.md).
- [Provider support](docs/SUPPORT.md) · [Roadmap](docs/ROADMAP.md) ·
  [Benchmarks](docs/BENCHMARKS.md) · [Changelog](docs/CHANGELOG.md)

## Contributing and security

[Report a surprising parser decision](https://github.com/llmserde/llmserde/issues/new?template=bug.yml)
with a small synthetic reply, your version and the expected and observed behavior.
A browser test file contains the raw reply. Keep personal or confidential data private.

For patches, fixtures and provider reports, see
[CONTRIBUTING.md](CONTRIBUTING.md) and, for the local sibling checkout layout,
[CONTRIBUTING-SETUP.md](docs/CONTRIBUTING-SETUP.md). Design changes to the
public API, the approximation policy or the threat model go through an
[RFC](docs/rfcs/README.md).

[SECURITY.md](SECURITY.md) explains how we handle vulnerability reports.

### Working on the family locally

For core development, clone these three repositories side by side so Cargo
can resolve local `path` dependencies. See [the full family layout](CONTRIBUTING.md#the-family-layout)
for work spanning more components.

```bash
mkdir llmserde-family && cd llmserde-family
for repo in llmserde llmserde-providers llmserde-jsonschema; do
  git clone "https://github.com/llmserde/$repo.git"
done
cd llmserde && cargo test --all-features
```

CI reproduces this layout by checking out the sibling repositories alongside
the one under test.

## Contact

General questions go to [hello@llmserde.org](mailto:hello@llmserde.org).
Report suspected vulnerabilities privately to [security@llmserde.org](mailto:security@llmserde.org).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
