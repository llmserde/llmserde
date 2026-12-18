# Changelog

All notable changes to the `llmserde` ecosystem are documented here.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.1.0

Five Rust libraries are on crates.io at `0.1.0` (`llmserde-jsonschema`,
`llmserde-providers`, `llmserde`, `llmserde-typed` and `llmserde-client`).
The [CLI](https://crates.io/crates/llmserde-cli/0.1.0) is also published. See [installation and usage](GETTING_STARTED.md#inspect-a-cli-result).
[Python wheels for 0.1.0](https://pypi.org/project/llmserde/0.1.0/) are available on PyPI.
[`llmserde@0.1.0` is on npm](https://www.npmjs.com/package/llmserde/v/0.1.0). Seven native npm packages are public.
Windows x64 requires a [Node.js source build](GETTING_STARTED.md#typescript-infer-from-runtime-validation).
See the [release record](LAUNCH.md).
The acceptance report (`acceptance-report/0.1`) and the provider corpus format
(`v1`) have independent versions. The family MSRV is Rust 1.88.

The scope is model input and output: turn what a model emitted into a typed
value, keep the evidence for why it was accepted, and carry a canonical request
to a provider and back. There is no agent loop, model routing, provider retry
loop or orchestration. Core's optional SSE reconnection policy computes delays;
the caller still owns reconnection execution.

### Provider compatibility before first release

- Preserve extended Anthropic tool results, Cohere JSON-object schemas,
  signed Gemini text and function turns, native Ollama IDs and Qwen encrypted
  continuation. Gemini refuses unsupported cache and logging controls.
- Fix incremental Gemini stream examples. The six hosted gateway examples
  now print requests offline and require a selected model, key and `--live`
  to send them.
- Extend the daily vendor comparison to selected SDK request and response
  declarations. See the [provider board](PROVIDER-COMPATIBILITY.md).

### Fixed before first release — core acceptance and SSE

- Acceptance consistency checks reject recovery operations that contradict
  policy or an available outcome, while retaining partial rejection evidence.
- Normalization preserves valid CR/CRLF JSON whitespace, so the MCP recipe's
  existing `NativeStrict` rule need not admit normalization to accept it.
- Generic compatible CLI endpoints require explicit credential selection rather
  than inheriting ambient OpenAI keys. Repair and salvage remain independent
  opt-ins; the CLI documentation now describes them separately.
- Google text Parts concatenate without inserted separators. Complete streamed
  calls receive distinct synthetic identities rather than merged arguments;
  partial-argument markers remain unsupported. Malformed outgoing argument JSON
  is rejected rather than replaced by null. These are offline regression fixes,
  not native-ID/signature continuation or live Gemini coverage.
- The shared Chat client decodes native response types before constructing a
  `raw` JSON value, preserving their duplicate-known-field checks. This does not
  establish a universal duplicate-key policy for opaque native objects.

- Core's optional provider dependency no longer enables OpenAI implicitly for
  `anthropic`-only or `schema`-only consumers. Code relying on that accidental
  feature activation must explicitly enable `openai`. Existing re-export paths
  remain; isolated consumer checks cover all nine facade configurations.
- Provider message decoding accepts absent Chat `content` as `Content::None`,
  without changing application parsing policy. The client adds an explicit
  oMLX profile over the existing OpenAI transport; wire and loopback checks are
  not live inference verification. See the
  [oMLX integration guide](https://github.com/llmserde/llmserde-client/blob/main/docs/OMLX.md).

- Fenced scalar discovery uses the structural scanner's string, comment and
  nesting context. Nested fragments require salvage opt-in and retain recovery
  evidence; fence markers hidden in strings or comments cannot create proposals.
- Extraction recognizes bare CR as well as LF comment endings, matching
  normalization and preserving ambiguity and source-order selection.
- The low-level `extract_all_candidates` and `extract_last_candidate` helpers
  preserve source ordering when complete roots and heuristic salvage coexist.
- Reported parser routes come from the value-policy preflight that actually
  ran. A strict parser recursion refusal is no longer reported as a successful
  effective preflight; explicitly enabled JSON5 fallback retains its own route.
- JSON5 integers dispatched through 128-bit visitors receive the same
  `unsafe_integer` policy rejection as other out-of-safe-range integral values,
  including otherwise ignored fields. Rejection remains before typed conversion.
- SSE jitter uses separately seeded per-policy state and advancing draws,
  including capped backoff and fixed server retry hints. Bounded integer
  arithmetic handles `Duration::MAX`; NaN configuration disables jitter instead
  of forcing an immediate retry. Jitter is not a cryptographic primitive or a
  guarantee of distinct schedules. The public API is unchanged.
- `SseEventAssembler::clear()` is explicitly documented and tested as a reset of
  both state and configuration, including its custom data-size ceiling. Ordinary
  event boundaries retain that ceiling; `clear()` behavior itself is unchanged.

### Added — `llmserde` (core)

- **Sanitization.** Extraction of JSON from markdown fences, delimiters and
  prose; normalization of `//` and `/* */` comments, trailing commas and BOM.
  Valid JSON whitespace, including CRLF, is preserved. The normalizer is a single-pass lazy copy, so clean JSON returns
  `Cow::Borrowed` with no allocation. Extraction, top-level reduction and source
  ordering are linear in the input and candidate counts.
- **`parse_with_report`.** A value together with an acceptance report: the
  checks that ran, the ones that did not, the observed pipeline operations with
  their source spans, and a preservation status that stays `unknown` rather than
  being asserted. Value-only helpers (`parse_llm_json`) discard that evidence
  deliberately.
- **Selection before deserialization.** Multiple top-level values are refused as
  `ambiguous_candidates` by default; `CandidateSelection::First`/`Last` pick by
  source position. Duplicate keys and unsafe integers are decided before any
  conversion. JSON5 requires explicit configuration.
- **Opt-in approximation.** `repair_truncated` and `salvage_nested` are off by
  default and reported through the outcome when used, so a repaired parse is
  never mistaken for a clean one. `is_json_complete`, `find_incomplete_reason`
  and `repair_truncated_json` expose the same judgement directly.
- **Protocol-neutral SSE.** `SseFrameParser`, `SseEventAssembler`, `SseField`
  and `parse_sse_field()` implement the WHATWG framing rules without provider
  semantics: a block with no `data:` field dispatches no event, and `id:` and
  `retry:` are read from `last_event_id()` and `retry_ms()`. Deferred carriage
  returns survive arbitrary fragment boundaries and EOF, and pending framing
  state is exposed for transport finalization.
- **Low-level discovery.** `extract_candidate`, `extract_last_candidate` and
  `extract_all_candidates` return heuristic fragments without applying the
  acceptance policy.
- **Feature flags.** The default feature set is empty: a sanitizer-only consumer
  compiles no provider code. Provider re-exports are available behind explicit
  flags (`openai`, `anthropic`, …, `all-providers`).

### Added — `llmserde-providers`

- Canonical chat types — `ChatRequest`, `ChatResponse`, `ChatStreamChunk`,
  `Message`, `ToolCall` — and the conversion traits `IntoProviderRequest`,
  `FromProviderResponse`, `FromProviderStreamEvent` and `ProviderMeta`.
  Conversion returns `Result<_, ConvertError>`: failure is explicit.
- Adapters for OpenAI Chat Completions, OpenAI Responses, Anthropic Messages,
  Google, Mistral, Ollama (compatible SSE and native NDJSON), llama.cpp and
  vLLM Chat. The vLLM codec maps native reasoning in both directions and rejects
  conflicting aliases; its named client/CLI path reuses existing HTTP/SSE.
- Stream decoding and reassembly: `GenericStreamDecoder`, `StreamDecoder` and
  `StreamAccumulator`, with per-provider delta-versus-snapshot and tool-call
  fragmentation semantics declared by the adapter rather than assumed.
- `extra` maps on extensible received types for unmodeled fields,
  and `#[serde(untagged)] Unknown(serde_json::Value)` catch-alls that round-trip
  an unrecognised variant verbatim. `Role::Other(String)` and
  `FinishReason::Other` keep an unfamiliar vocabulary from failing a decode.
  Every public enum is `#[non_exhaustive]`.
  This does not guarantee retention inside every nested typed wrapper or after
  stream accumulation; retain original JSON/events when that evidence matters.
- A vendor-derived conformance corpus: format v1, 30 cases (including two
  synthetic vLLM cases), with a
  standard-library reference replay, a deterministic archive, a generated
  mirror, execution companions that bind a report to runner/schema/corpus
  identity, and negative controls for the runner itself.
- An OpenAI Python SDK bridge that replays the `openai_chat` cases through the
  externally maintained SDK over an in-memory transport, with SDK-level
  negative controls.
- Optional `schema` feature for `structured_output_for<T>()`, and a
  provider-native deserialization fuzz target covering every adapter.

### Added — `llmserde-jsonschema`

- `json_schema_for::<T>()` generates a JSON Schema from a Rust type, with no
  dependency on `llmserde` or `llmserde-providers`.
- `structured_output_for::<T>()` builds a `ResponseFormat::JsonSchema` for
  provider APIs.
- `gbnf_for(schema, GrammarMode)` requires an explicit mode. `Exact` accepts a
  deliberately small subset and refuses unsupported constraints rather than
  dropping them; `Approximate` permits documented normalization and returns
  every issue with an RFC 6901 pointer, a stable code and a local effect.
- `normalize_for_constrained_output_with_report()` returns the constrained-output
  projection together with the structural diff against the original schema, with
  no grammar compiled. Normalization is bounded, measures structural depth
  independently of reference cycles, preserves boolean references, and no longer
  corrupts schemas whose fields are named `title`, `default` or `properties`.

### Added — `llmserde-typed`

- `FromLlm` with a per-type `parse_config()` hook, `impl_from_llm!`, and the
  free `from_llm::<T>(raw)` for types that need no impl. There is no blanket
  `impl<T: DeserializeOwned>`: the one explicit line is what makes the per-type
  hook possible.

### Added — `llmserde-client`

- The transport layer: a canonical `ChatRequest` becomes an actual model call
  over HTTP, with SSE streaming through core's own frame parser. It owns
  transport and nothing above it — no retry loops, no model aliases, no
  orchestration.
- Named deployment profiles reusing OpenAI Chat conversion: Hugging Face
  Inference Providers, Qwen / Alibaba Model Studio and Kimi / Moonshot, each
  with dedicated credentials and no OpenAI-key fallback.
- `ResponsesClient::respond` and `respond_stream` behind an independent
  `openai-responses` feature, preserving native output items and lifecycle
  status; a Responses stream that reaches EOF before a terminal event fails.
- An offline `acceptance_chain` example and an `mcp-host` recipe (`rmcp 3.4.0`,
  MCP protocol revision `2026-07-28`) that projects a tool's advertised
  `inputSchema` for the model and still validates proposed arguments against the
  **original** schema before deserialization.

### Added — `llmserde-cli`

- Offline commands that need no network and start no async runtime: `sanitize`,
  `validate`, `batch` and `preflight`. `preflight` describes local configuration
  only and never calls a model or prints a secret.
- Network commands over the client: `chat`, `stream`, `responses` and
  `ollama-native`. Provider failures, incomplete or cancelled responses and
  truncated streams exit 4.
- Bounded record-by-record JSONL parsing: one acceptance or rejection envelope
  per record, with record framing errors kept distinct from parser rejections,
  and no overwriting of the input.

### Added — `llmserde-bindings`

- Python and Node packages exposing core parsing and the full acceptance report,
  including `find_incomplete_reason`, structured rejection and serialized
  recovery flags. Node bindings use napi 3; TypeScript inference is checked.
- Recipes executing the report against Pydantic and Zod, where strictness,
  unknown-field handling, numeric representation differences between Python and
  JavaScript, and application refusal of a recovered value are all explicit.

### Contracts

- **`acceptance-report/0.1`.** A returned value carries the checks that ran and
  those that did not. Recovery stays visible through downstream refusal,
  serialization and display. `provider: unavailable` and `schema: not_run` are
  correct answers, not gaps to be filled in by a consumer. Exceeding the
  extraction depth is a `nesting_too_deep` limit rejection and must not be
  repaired past the limit. See
  [RFC 0004](rfcs/0004-acceptance-report.md).
- **Three separate claims.** Grammar generation, parser acceptance and
  original-schema validation are distinct, and a terminal provider event is not
  evidence of successful generation. See
  [SCHEMA-GUARANTEES.md](SCHEMA-GUARANTEES.md).
- **Approximation is opt-in and reported.** See
  [RFC 0001](rfcs/0001-approximations-are-opt-in.md).
- **Fixtures come from vendor contracts,** not from what this implementation
  happens to emit. See [RFC 0002](rfcs/0002-fixtures-come-from-vendors.md).

### Security and limits

- Hard limits on line, event, stream, choice, tool-call, schema-node and
  grammar-output sizes. Non-streaming HTTP bodies default to 16 MiB for success
  and 64 KiB for errors, configurable through `ResponseLimits`; an oversized
  error body retains status and retry metadata with an explicit
  body-unavailable marker.
- Stream limits bound allocation before copying: an oversized SSE read or event
  payload is rejected before the allocation, a rejected `push_bytes` is atomic,
  and incomplete UTF-8 bytes count toward the frame ceiling and cannot be
  reordered by mixing string and byte ingestion.
- SSE `retry:` controls require the exact digit grammar, are clamped to the
  configured delay bounds, and cannot schedule beyond the remaining reconnect
  budget.
- `Debug` formatting redacts caller strings and credentials, and authenticated
  clients do not follow redirects. Raw candidates and normalized strings are
  logged at `TRACE` only behind the `trace-payloads` feature.
- Grammar construction charges its work budget before large literal allocations.
- Audit and fuzz regressions are retained in focused tests and Chaos Corpus
  vectors, so the checked behavior is executable rather than anecdotal.

### Performance

- Three quadratic paths removed: fenced extraction (127 KiB: 592 ms → 230 µs),
  candidate dedup (17.2 s → 1.1 ms) and normalization (3.16 s → 9.26 ms).
- Candidate reduction and source ordering are linear for large sets of tiny
  values, keeping comparison sorts off the untrusted-input path.
- A scoped cost record (`cost/*` in `benches/core_benchmarks.rs`) compares
  `serde_json::from_str`, `parse_llm_json`, `parse_with_report` and `jsonschema`
  original-schema validation on matched clean, messy and ambiguous inputs.
  Numbers and machine identity are in [BENCHMARKS.md](BENCHMARKS.md).

### Documentation and tooling

- [GETTING_STARTED.md](GETTING_STARTED.md) for Rust, Python, TypeScript and the
  CLI; [INTEGRATION-REFERENCE.md](INTEGRATION-REFERENCE.md) as a compact API
  reference for coding-assistant integrations, with
  [ASSISTANT-INTEGRATION-CHECK.md](ASSISTANT-INTEGRATION-CHECK.md) as a
  repeatable check that an integration can be built from that reference alone.
- [REPRODUCE.md](REPRODUCE.md) turns every evidence claim into a command that
  runs offline; [PUBLIC-EVIDENCE.md](PUBLIC-EVIDENCE.md) states what that
  evidence does and does not establish.
- [ARCHITECTURE.md](ARCHITECTURE.md) for the crate split, boundaries and
  dependency graph; [SUPPORT.md](SUPPORT.md) for the per-surface support policy;
  [LAUNCH.md](LAUNCH.md) for the ordered release gates.
- Releases are gated on frozen sibling inputs recorded in each repository's
  `release/manifest.json` and on verification of the packaged artifact before
  publishing and of a fresh registry consumer afterwards. CI toolchains and
  privileged SBOM generators are pinned, workflow lint rejects movable action
  references, and the default CI token is read-only.
- The llmserde.org website source, renderer and exporter live in
  [`llmserde/llmserde.github.io`](https://github.com/llmserde/llmserde.github.io),
  which renders this repository's `docs/` and `docs/rfcs/` from a pinned commit.

### Installation

```toml
llmserde = "0.1.0"                                                # sanitize only
llmserde = { version = "0.1.0", features = ["openai"] }           # one provider
llmserde = { version = "0.1.0", features = ["all-providers"] }    # five Chat feature groups; native Responses is separate
```

The default feature set is empty, so the first line compiles no provider code.
`default-features = false` is the same thing and is not needed.
