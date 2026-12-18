# llmserde

**Turn LLM output into typed values with inspectable acceptance evidence.**

> **Rust libraries 0.1.0 are on [crates.io](https://crates.io/crates/llmserde/0.1.0).**
> Run `cargo add 'llmserde@=0.1.0'` in a Rust project to add the parser.
> In a fresh virtual environment, run `python -m pip install llmserde==0.1.0` for [Python](https://pypi.org/project/llmserde/0.1.0/).
> [Install the Node.js package](https://llmserde.org/install.html#nodejs-and-npm) on seven targets.
> [Build from source](https://llmserde.org/getting-started.html#typescript-infer-from-runtime-validation) for Windows x64.
> Check [package availability](https://llmserde.org/launch.html),
> [what a returned value guarantees](https://llmserde.org/rfcs/0004-acceptance-report.html)
> and the [verification evidence](https://github.com/llmserde/llmserde/blob/main/docs/ACCEPTANCE-VERIFICATION.md).

LLMs wrap JSON in markdown fences, add `// comments`, leave trailing commas,
emit UTF-8 BOMs, or truncate mid-stream. `llmserde` handles all of that so
your code can use one parser. Recovery requires explicit opt-in; the report
distinguishes its observations from transformations it cannot yet observe.

```rust
use llmserde::{parse_with_report, ParseConfig};
use serde::Deserialize;

#[derive(Deserialize)]
struct Action { tool: String, args: Vec<String> }

let messy = r#"Sure! Here you go:
```json
{"tool": "read_file", "args": ["src/lib.rs",],}
```"#;

let accepted = parse_with_report::<Action>(messy, ParseConfig::new())?;
assert_eq!(accepted.value.tool, "read_file");
assert_eq!(accepted.report.checks["deserialization"], "passed");
assert_eq!(accepted.report.preservation["status"], "unknown");
# Ok::<(), Box<llmserde::ParseRejection>>(())
```

No HTTP client. No async. No opinions on how you call your LLM.

`llmserde` owns two things only:

1. JSON sanitization, and opt-in truncation repair.
2. SSE protocol parsing and event assembly.

Provider-aware streaming semantics, canonical chat types, and provider
normalization live in `llmserde-providers`.

## Scope boundaries

`llmserde` intentionally does **not** own:

- HTTP clients, auth, or request signing
- provider-specific stream semantics such as `[DONE]`
- retries beyond protocol-shaped SSE reconnect policy
- heartbeat/liveness detection
- transcript persistence, resume-time repair, or UI stream state

## How it works

Three stages, borrowing input where possible. Candidate discovery, top-level
reduction and source ordering are linear in the input and candidate counts:

| Stage | What it does |
|---|---|
| **Extract** | Locate JSON inside fences, delimiters, or raw prose. One linear, comment-aware pass records every balanced region; fences are collected in a single forward pass. |
| **Normalize** | Strip `//` and `/* */` comments, trailing commas and BOM. Preserve valid JSON whitespace, including CRLF. Single-pass lazy copy — clean JSON returns `Cow::Borrowed` with **zero allocation**. |
| **Parse** | Select once; reject ambiguity, duplicate keys and unsafe integers before conversion. JSON5 requires explicit configuration. |

Handles: markdown fences · trailing commas · line & block comments · prose wrappers ·
multiple JSON blocks · BOM/CRLF · nested fences · top-level arrays.
Truncated streams are handled too, but only when you ask — see **Approximations** below.

## Configuration

```rust
use llmserde::{JsonSanitizer, ParseConfig, CandidateSelection};

// Pick the last JSON block (useful for chain-of-thought outputs)
let config = ParseConfig::new()
    .with_candidate_selection(CandidateSelection::Last);
let sanitizer = JsonSanitizer::with_config(config);

let normalized = sanitizer.extract_json(raw)?;
# Ok::<(), llmserde::SanitizeError>(())
```

For confidential input, use `ParseConfig::new().with_error_input_capture(false)`.
A `ParseFailed` error then preserves the stage and source location,
returns `None` from `sanitized_input()`, and omits text quoted by the decoder.
The default retains the bounded diagnostic snapshot.

## Streaming

Parse protocol-level SSE fields and assemble spec-shaped events:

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
# Ok::<(), Box<dyn std::error::Error>>(())
```

The recommended end-to-end streaming stack is:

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
use llmserde::{is_json_complete, find_incomplete_reason, repair_truncated_json};

assert!(!is_json_complete(r#"{"key": "val"#));
if let Some(repaired) = repair_truncated_json(r#"{"key": "val"#) {
    // → {"key": "val"}
}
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

```rust
use llmserde::{parse_with_report, ParseConfig};

match parse_with_report::<serde_json::Value>("not json at all", ParseConfig::new()) {
    Ok(accepted) => println!("{}", serde_json::to_string(&accepted)?),
    Err(rejected) => eprintln!("{}", serde_json::to_string(&rejected)?),
}
# Ok::<(), serde_json::Error>(())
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

Provider adapters live in [`llmserde-providers`](https://github.com/llmserde/llmserde-providers) and are available through feature flags:

Recommended parsing-only consumer (save as `Cargo.toml`):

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

Alternative dependency selection: OpenAI conversion.

```toml
[dependencies]
llmserde = { version = "=0.1.0", features = ["openai"] }
```

Alternative dependency selection: all providers and schema generation.

```toml
[dependencies]
llmserde = { version = "=0.1.0", features = ["all-providers", "schema"] }
```

Surfaced modules/backends in 0.1.0: OpenAI, Anthropic, Google Gemini, Mistral,
Ollama, and the llama.cpp and vLLM Chat compatibility modules. The vLLM adapter
maps native reasoning fields in the provider layer; HTTP remains in the
optional client. Other OpenAI-compatible endpoints can reuse the OpenAI
surface where their contracts match; a configurable URL is not a guarantee
of every host's features. See [provider support](docs/SUPPORT.md).

See [llmserde-providers](https://github.com/llmserde/llmserde-providers) for the full provider matrix, tool calling, streaming, and OpenAI-compatible gateway docs.

## Cargo features

Alternative dependency selection: optional JSON5 support (also requires explicit
`ParseConfig` opt-in). Replace the dependency entry; do not append duplicate keys.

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

These optional features are a compatibility facade over `llmserde-providers`,
not a list of every server. Native Responses is enabled directly on the provider
or client crate with `openai-responses`; core's `all-providers` selects only the
five Chat groups above. Each group is opt-in without enabling provider defaults.

There are **no default features**: a sanitizer-only dependant compiles no
provider code. Enable the providers you actually call.

MSRV: **1.88**

## When to use llmserde

| Situation | Recommendation |
|---|---|
| Input is always valid JSON, one provider | `serde_json` is enough |
| LLM output has fences, comments, trailing commas | `parse_with_report` |
| Multiple backends, mostly OpenAI-compatible | One canonical `ChatRequest` via `llmserde-providers` |
| Backend exposes recurring extras beyond `ChatRequest::extra` | Typed compatibility module |

`llmserde` is unnecessary when you only talk to one provider, only consume valid JSON, and per-provider DTO maintenance is acceptable.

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

let outcome = sanitizer.parse_with_outcome::<serde_json::Value>(r#"{"key": "val"#)?;
assert!(outcome.was_repaired);
# Ok::<(), llmserde::SanitizeError>(())
```

With both off — the default — anything that cannot be parsed exactly returns
`SanitizeError::ExtractionFailed` rather than an approximation.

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
- [Reproduce the evidence](docs/REPRODUCE.md) — every evidence claim as a
  command you can run.
- [Provider support](docs/SUPPORT.md) · [Roadmap](docs/ROADMAP.md) ·
  [Benchmarks](docs/BENCHMARKS.md) · [Changelog](docs/CHANGELOG.md)

## Contributing and security

Patches, fixtures and provider reports are welcome — see
[CONTRIBUTING.md](CONTRIBUTING.md) and, for the local sibling checkout layout,
[CONTRIBUTING-SETUP.md](docs/CONTRIBUTING-SETUP.md). Design changes to the
public API, the approximation policy or the threat model go through an
[RFC](docs/rfcs/README.md).

[SECURITY.md](SECURITY.md) explains how we handle vulnerability reports.

### Working on the family locally

The crates depend on each other through sibling `path` dependencies, so clone
them next to one another:

```bash
mkdir llmserde-family && cd llmserde-family
for repo in llmserde llmserde-providers llmserde-jsonschema llmserde-typed llmserde-client llmserde-cli llmserde-bindings; do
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
