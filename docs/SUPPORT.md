# Provider support and expansion

**The public 0.1.0 source covers specific provider endpoints and protocols.**
The Rust adapters and HTTP client are on crates.io as
[`llmserde-providers` 0.1.0](https://crates.io/crates/llmserde-providers/0.1.0)
and [`llmserde-client` 0.1.0](https://crates.io/crates/llmserde-client/0.1.0).
The [release record](LAUNCH.md) tracks package installation checks and live
deployment evidence separately.

Coverage is recorded per wire surface and named configuration. Fixture replay,
loopback transport checks and live deployment checks establish different
claims. Request acceptance does not establish schema enforcement or continuation
compatibility. A test definition is not evidence that the test was executed.

## Priority surfaces

| Surface | Rust execution | CLI | Evidence at the launch baseline |
|---|---|---|---|
| OpenAI Chat protocol, including selected compatible implementations | `OpenAiClient` and compatible Chat codecs, `openai` feature | `chat`, `stream` | 7 authoring cases: 3 OpenAI, 1 Mistral, 1 llama.cpp, 2 vLLM; shared transport regressions |
| OpenAI Responses | `ResponsesClient`, `openai-responses` feature | `responses`, optionally `--stream` | 12 corpus cases; native HTTP and CLI regressions |
| Anthropic Messages | `AnthropicClient`, `anthropic` feature | `chat`, `stream` | 8 corpus cases; request-contract and transport regressions |

The vendor-derived corpus contains 30 cases: these 27 plus 2 Google and
1 native Ollama case. Counts describe selected fixtures, not comprehensive API
coverage. Source:
[conformance index](https://github.com/llmserde/llmserde-providers/blob/main/conformance/index.json).
Corpus format v1 and the crate's 0.1.0 version are separate contracts.

Responses preserves native output items and lifecycle status. Built-in tools
and future event/item types can be retained without claiming that llmserde
executes or semantically understands those tools. Chat uses canonical types.
The conversion between these contracts is not implicit.

For Anthropic, structured schema output maps to `output_config.format`.
Schema-less `json_object` mode is refused. Thinking signatures, tool-call IDs,
strict flags and text citations must survive the documented conversion paths.
A native Anthropic tool result with a status or other extension round-trips as
an opaque block. The application still owns asynchronous tools and waits.

## Available adapters with limited evidence

Gemini GenerateContent can return [thought signatures](https://ai.google.dev/gemini-api/docs/thought-signatures?generate-content=true)
on text and function calls. Keep the assistant message intact, including
`google_parts` and `google_call_ids`. Read the entire stream even when the last
visible text has arrived. An empty Part can carry the signature. For a tool
turn, provide the matching names and call IDs in the original order. Signed
snapshots require a successful `STOP` before replay. The adapter checks visible
text and calls against the retained Parts. It cannot authenticate signatures,
recover discarded metadata or prove delivery of the full response.

Google, Mistral, Ollama and llama.cpp remain optional features. Their adapter
tests and the small Google/Ollama corpus are useful evidence, but do not grant
the same launch priority or claim complete compatibility. Native Ollama
`/api/chat` now has `OllamaNativeClient` and CLI `ollama-native`, with bounded
NDJSON transport and installed loopback verification. `OllamaClient` / CLI
`ollama` remain the separate OpenAI-compatible SSE surface. Both surfaces are
covered by loopback NDJSON and SSE tests and by installed-CLI checks against a
local listener; structured JSON, streaming, truncation refusal and tool
continuation with synthetic result data are exercised there. Separately,
[9 October local Qwen checks](ACCEPTANCE-VERIFICATION.md#local-qwen-deployment-check-9-october-2026)
executed native and compatible Chat on Ollama 0.33.3, plus its bundled
llama-server through the CLI's `llama-cpp` route. The record names exact
weights/configuration, schema/type checks, completion and authentication limits.
It is not an upstream llama.cpp release test or live tool-continuation evidence.
Release-day checks on the final artifacts remain in [LAUNCH.md](LAUNCH.md).

An OpenAI-compatible base URL is configuration, not certification. Qwen, Kimi,
DeepSeek, OpenRouter, vLLM and other gateways may accept fields while ignoring
semantics. Never infer structured-output or strict-tool guarantees merely from
a successful HTTP response.

## Named compatible profiles

oMLX Chat has an explicit `omlx_config(base_url)` profile in the Rust client,
reusing OpenAI Chat conversion and transport. Source-derived tests cover absent
content, reasoning and tool replies; loopback tests cover forwarding and stream
failure behavior. See the [oMLX guide](https://github.com/llmserde/llmserde-client/blob/main/docs/OMLX.md).
Live oMLX/model verification is **NOT RUN**. This adds neither a dedicated CLI
selector nor a new protocol/corpus count, and does not cover oMLX's other APIs.

Hugging Face Inference Providers now has a named Rust client configuration and
CLI `--provider hugging-face`, reusing OpenAI Chat conversion. HF credential
selection, explicit model/upstream forwarding and errors are covered by synthetic
HTTP tests and the installed CLI. See the
[public evidence](PUBLIC-EVIDENCE.md) and
[profile guide](https://github.com/llmserde/llmserde-client/blob/main/docs/HUGGING_FACE.md).
Live model/provider enforcement is **NOT RUN**. This is not a new wire protocol,
a corpus case, or a claim that every Hub model/task is supported.

Qwen / Alibaba Model Studio and Kimi / Moonshot have named Chat profiles in the
client and the CLI, with dedicated credentials and no OpenAI-key fallback. Qwen requires the selected region/workspace endpoint; Kimi has an
explicitly overridable international endpoint. Synthetic HTTP tests cover
request options, full tested assistant continuation, fragmented reasoning/tool
arguments, usage and terminal errors. See the
[profile guide](https://github.com/llmserde/llmserde-client/blob/main/docs/QWEN_KIMI.md).
Live deployment enforcement remains **NOT RUN**. These tests do not add cases to
the canonical corpus or claim every model/API offered by either vendor.
CLI `preflight` describes local configuration only; it never promotes deployment
support based on successful construction.

## vLLM Chat

vLLM has a named Chat adapter in `llmserde-providers`, a `VllmClient` and explicit
`vllm_config(base_url)` in `llmserde-client`, and CLI `--provider vllm`. All use
the existing `openai` feature group; no new transport or model-server dependency
is added. The corpus identifies the protocol as `openai_chat` and the
implementation as `vllm`; the client's `wire_surface: vllm` identifies its codec.

The provider adapter maps native `reasoning` into canonical `reasoning_content`
for responses and streamed deltas, and maps it back for outgoing messages.
Legacy spelling is accepted; conflicting dual spellings and malformed reasoning
are rejected. The client reuses generic HTTP/SSE transport. The CLI requires an
explicit server URL and reads only dedicated vLLM credentials unless another
credential variable is explicitly selected. Core parsing and Python/Node
runtime decoders remain independent of this model transport.

Two synthetic corpus fixtures cover reasoning/text and streamed reasoning/tool
arguments, with independent expectations. Codec, loopback HTTP and CLI tests
exercise conversion, completion, refusal and truncation separately from local
schema acceptance. The vendor canary monitors the selected upstream fields.
These are not live model results or evidence that a server enforces generation
constraints. The [integration guide](https://github.com/llmserde/llmserde-client/blob/main/docs/VLLM.md)
identifies exact mappings, server/template requirements and retention limits.

Use current `response_format` or documented `structured_outputs` settings.
The existing `guided_json`/`guided_grammar` helpers target legacy field names,
removed from vLLM in 0.12.0; they have not been silently repurposed. Keep the
original schema and validate locally. Responses, embeddings and other vLLM APIs
are outside this Chat adapter's tested scope. On 13 October 2026 the project
exercised vLLM `0.31.0+rocm723` with Qwen/Qwen3-4B BF16, its Qwen3 reasoning
parser and Hermes tool parser. The [deployment record](https://github.com/llmserde/llmserde-client/blob/main/docs/TRANSPORT-VERIFICATION.md#local-qwen-matrix-13-october-2026)
identifies the source graph and capture limits. Live verification on the
current candidate remains **NOT RUN**.

## Extension sequence

The maintained [delivery and integration list](ROADMAP.md) owns ordering,
stable task IDs and completion criteria. Do not maintain a second provider
backlog here.

The [provider compatibility and contribution board](PROVIDER-COMPATIBILITY.md)
links each selected surface to its evidence, limitations and next contribution.

Native Ollama transport and the HF/Qwen/Kimi Chat profiles already exist.
Their remaining live-deployment evidence is not an instruction to implement
them again. The roadmap tracks LM Studio onboarding and later compatible
profiles; a documented route alone is not tested support. Cloud-specific Azure,
Bedrock and Google deployment work still needs a concrete use case and owner.

Google's signed history support covers text and complete function calls
with object arguments. Native IDs are echoed only when provided. Non-null
`partialArgs` or `willContinue`, server tool Parts, thought summaries, signed
media and `speechMetadata` remain unsupported. The adapter refuses explicit
request-level cache or logging settings it cannot send. A native
`continuationToken` does not trigger a new request.
[Remaining Gemini checks](ROADMAP.md#gemini-native-state-design-checkpoint)

Strengthen existing Google/Mistral and compatible gateway evidence before
promoting their support. Prefer configuration to a new codec; typed extensions
need recurring representational evidence, and a native adapter needs a materially
different contract. Planned profiles are not newly verified integrations.

## Promotion checklist

Each new supported deployment needs a named maintainer, an identified source contract,
model/server identifiers, redacted fixtures with provenance, independent
expected values, regression tests that fail for the defect they guard, and a
fresh client/CLI smoke result. Test errors, truncation and unknown fields as well
as the happy path. Publish known limitations alongside successful cases.

Keep live tests opt-in: normal CI must be reproducible without paid API calls.
Conformance reports identify both protocol and implementation and must disclose
skipped cases. A fixture cannot prove a provider honors a guarantee that its
payload format cannot express.
