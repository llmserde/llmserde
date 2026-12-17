# Architecture

## Why one crate per concern?

`llmserde` started as a single crate that did two things:

1. **Sanitization** — extract, normalize, and parse the messy JSON that LLMs produce.
2. **Provider adapters** — convert between canonical Rust types and provider-specific wire formats (OpenAI, Anthropic, Google, etc.).

These two concerns have different audiences, dependency footprints, and release cadences. Combining them forced every user to pay the compile-time cost of provider types even when they only needed the sanitizer, and it made the crate's identity confusing: was it a JSON-repair library or an LLM API compatibility layer?

The split separates these concerns into five focused library crates, with the binary and the language bindings alongside them:

```
llmserde                  ← broken LLM JSON in, typed Rust value out
llmserde-typed            ← smallest ergonomic typed API over llmserde
llmserde-providers        ← canonical chat types + provider adapters
llmserde-client           ← HTTP transport: actually send the request
llmserde-jsonschema       ← JSON Schema generation for structured outputs
llmserde-cli              ← the human surface over the libraries
llmserde-bindings         ← the Python and Node parsing surface
```

## Crate boundaries

### `llmserde`

The core crate. Owns the three-stage sanitization pipeline (extract → normalize → parse), protocol-neutral SSE field parsing, SSE event assembly, protocol-shaped reconnect policy, and incompleteness/truncation tooling. Zero-copy where possible, no HTTP, no async.

Dependencies: `serde`, `serde_json`, `memchr`, `thiserror`, `tracing`. Optional: `json5`.

Provider features (`openai`, `anthropic`, etc.) are convenience re-exports that pull in `llmserde-providers` as an optional dependency. With `default-features = false`, the crate compiles with only the sanitizer.

The facade preserves existing imports; it does not move provider implementation
into core. Features name protocol groups, not every deployment: `openai` also
exposes llama.cpp and vLLM. `all-providers` here enables the five Chat groups;
native Responses is selected directly in `llmserde-providers` or
`llmserde-client` with `openai-responses`. Core disables provider dependency
defaults, so `anthropic`-only and `schema`-only consumers do not acquire OpenAI
adapters. `scripts/verify-feature-consumers.py` checks isolated consumer graphs;
core's own all-provider dev dependencies must not mask a feature leak.

### `llmserde-typed`

Thin ergonomic wrapper over `llmserde`. Exposes the smallest intended developer-facing API for typed parsing without owning any parsing internals, provider logic, schema generation, or runtime orchestration.

Depends on `llmserde` and reuses its `ParseConfig` and `SanitizeError` directly.

### `llmserde-providers`

Owns all provider logic:

- Canonical types: `ChatRequest`, `ChatResponse`, `ChatStreamChunk`, `Message`, `ToolCall`, etc.
- Conversion traits: `IntoProviderRequest`, `FromProviderResponse`, `FromProviderStreamEvent`.
- Stream decoding and accumulation: `GenericStreamDecoder`, `StreamDecoder`, `StreamAccumulator`.
- Provider adapters: OpenAI, Anthropic, Google Gemini, Mistral, Ollama, llama.cpp and vLLM Chat.

`llmserde-providers` intentionally does **not** own transport or transcript concerns. No HTTP, no auth, no retry loops, no UI event model, no transcript persistence, and no resume-time repair logic. Transport lives one crate up, in `llmserde-client`.

For vLLM, native `reasoning` fields map to canonical `reasoning_content` here,
including streamed deltas and the reverse conversion for request messages.
The existing stream accumulator consumes those canonical fields; the client
does not duplicate the mapping. The CLI selects the client and presents its
results. Core parsing, typed conversion, schema utilities and Python/Node
decoders require no vLLM-specific behavior.

`llmserde-providers` has no runtime dependency on `llmserde` (only a path-only dev-dependency for tests), so the two crates are independent at runtime and cannot form a cycle. Provider conversion errors are explicit (`ConvertError`) rather than silently coercing unsupported features.

### `llmserde-client`

The transport layer, and the only crate in the family permitted an HTTP dependency. Owns the reqwest/rustls client, endpoint and header assembly, status and `Retry-After` classification, and the SSE pump that feeds `llmserde`'s frame parser into a provider's stream decoder.

Providers whose chat endpoint is a single POST URL share one generic `ChatCompletionsClient<P>`; Anthropic and Google get their own clients because they differ in ways the generic shape cannot express — `x-api-key` auth, and a model encoded in the URL path.

It stops at one interaction. No retry loops (`ClientError::should_retry` classifies, the caller decides), no model aliases, no conversation state, no tools, no graph. Composing model calls into application behaviour belongs above this crate, and keeping it out is what lets the transport be embedded on its own.

Depends on `llmserde` and `llmserde-providers`.

Its human surface is `llmserde-cli`, which depends on both `llmserde-client` and `llmserde` — a diamond, deliberately: `sanitize` and `validate` need no network and start no async runtime, while `chat` and `stream` go through the client. The CLI implements no transport and stops short of orchestration; `chat` belongs there, `agent`/`graph`/`workflow` do not.

### `llmserde-jsonschema`

Standalone JSON Schema generation. Owns `json_schema_for::<T>()` and the raw schema-generation dependency on `schemars`. Provider-facing `ResponseFormat::JsonSchema` construction lives in `llmserde-providers::schema` and reuses this crate behind the `schema` feature.

It also owns the constrained-output projection and its report: `normalize_for_constrained_output_with_report` returns the projected schema together with the structural diff against the original, without compiling a grammar. See [schema guarantees](SCHEMA-GUARANTEES.md).

### `llmserde-cli`

The single binary over the libraries: offline `sanitize`, `validate`, `batch` and `preflight` need no network, while `chat`, `stream` and `responses` go through `llmserde-client`. It implements no transport and no orchestration of its own.

### `llmserde-bindings`

The Python wheel and npm addon. They expose the core parsing subset and the `acceptance-report/0.1` envelope over the native library. They do not expose the Rust client's provider APIs, call models or execute tools.

### Recipes

Executable recipes live in a `recipes/` directory in the repository whose surface they demonstrate, never in a library graph: `llmserde-client/recipes/mcp-host` for the Rust MCP host boundary, and `llmserde-bindings/recipes/` for the Pydantic and Zod callback recipes. A recipe is excluded from its host workspace, is never published, and no llmserde library depends on one.

## Dependency graph

```
llmserde-typed ───────────────→ llmserde ──(optional)──→ llmserde-providers ──(optional)──→ llmserde-jsonschema
                                     │                         │                                   │
                                     └── serde                 └── serde, serde_json, thiserror    └── schemars, serde, serde_json
                                     ↑                         ↑
                                     └──── llmserde-client ────┘
                                                │
                                                └── reqwest, rustls, tokio  ← the family's only transport dependencies
```

There are no circular dependencies. Each crate can be published and consumed independently. `llmserde-cli` sits on top of this graph and `llmserde-bindings` on top of the core; neither is depended on by a library.

## Design principles

1. **Transport is opt-in, and lives in exactly one crate.** Every crate here except `llmserde-client` is pure data transformation or thin ergonomic delegation: no HTTP, no async, no runtime. A caller who wants to bring their own HTTP client still can, and pays nothing for the one shipped here. `llmserde-client` is the single place `reqwest`, `rustls` and `tokio` are allowed, which is what keeps that choice available -- and `llmserde-client/tests/layering.rs` fails if a transport crate ever appears in `llmserde-providers`.
2. **Explicit over silent.** Provider conversions that cannot preserve caller intent return errors, not fallbacks.
3. **Zero-copy where possible.** The normalizer returns `Cow::Borrowed` when input is already clean. The SSE frame parser minimizes allocations, and provider-aware decoding is layered above it.
4. **Feature-gated compilation.** Unused providers add zero compile-time cost.

## Recommended streaming composition

The intended streaming stack is:

```text
transport / HTTP client        <- llmserde-client, or your own
  -> llmserde::SseFrameParser + SseEventAssembler
  -> llmserde_providers::stream::GenericStreamDecoder
  -> ChatStreamChunk (canonical deltas)
  -> llmserde_providers::stream::StreamAccumulator
  -> ChatResponse
```

Everything above the transport line is crate scope. Everything below it is downstream application scope:

- reconnect orchestration beyond protocol policy
- heartbeat/liveness timers
- transcript or resume repair
- UI-specific stream state such as “thinking” or “tool-input”

## License

Dual-licensed under [MIT](https://github.com/llmserde/llmserde/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/llmserde/llmserde/blob/main/LICENSE-APACHE).
