# Delivery milestones and integration priorities

The [support policy](SUPPORT.md) defines evidence and promotion rules.
The [Rust libraries](GETTING_STARTED.md#install) are on crates.io at version 0.1.0.
[LLMSerde 0.1.0 for Python](https://pypi.org/project/llmserde/0.1.0/) is on PyPI. [`llmserde@0.1.0` is on npm](https://www.npmjs.com/package/llmserde/v/0.1.0).
The Node.js release targets Linux x64 and ARM64 with glibc or musl, macOS x64 and ARM64, and Windows ARM64.
The Windows x64 npm binary is deferred. [Build from source](GETTING_STARTED.md#typescript-infer-from-runtime-validation) on that platform.

The order below guides work on integrations
and leaves room for changes based on deployment evidence.

The product remains independently usable: offline parsing first, local inference
second, and the caller's hosted provider third. No proprietary runtime, project
account or hosted llmserde service is required. Tool execution, authorization,
routing and retry policy remain with the caller.

## What 0.1.0 delivers

These are the capabilities the current source provides. Each one names its own
limit; [PUBLIC-EVIDENCE.md](PUBLIC-EVIDENCE.md) says what the evidence behind
them does and does not establish, and [REPRODUCE.md](REPRODUCE.md) has the
commands.

- **Inspectable acceptance across core, typed, CLI, Python and Node.** Report
  `0.1`; 18 complete envelopes agree across the three language surfaces.
  Selection precedes type checks; ambiguity, duplicate keys, unsafe integers and
  explicit recovery stay visible. Preservation can be unknown.
- **Optional provider boundaries.** Provider features are opt-in and compile
  independently, on stable and on the 1.88 MSRV; a parsing-only build resolves
  no HTTP or TLS dependency.
- **Native protocol paths, with their preservation limits.** A separate OpenAI
  Responses family, and Anthropic native content and continuation including
  server tools, signatures and citations. Modelled projections and JSON-value
  round-trips do not promise arbitrary metadata or original wire bytes. See
  providers' `PROVIDER_MAINTENANCE.md`.
- **Bounded transport and explicit failures.** The client and CLI suites
  exercise framing, incomplete streams, size bounds, cancellation, credential
  redaction and redirects over loopback HTTP. Live deployments are separate
  evidence.
- **Explicit schema guarantees.** Exact and Approximate grammar modes with issue
  reporting, and bounded normalization with a projection report. Original-schema
  validation stays distinct from provider constraints and from parser
  acceptance. See [schema guarantees](SCHEMA-GUARANTEES.md).
- **A portable provider corpus.** Format v1, 30 cases, including two synthetic
  vLLM cases, with a
  standard-library reference replay, a deterministic archive and negative
  controls for the runner itself.

All packages are 0.1.0; the acceptance report `0.1` and the provider corpus `v1`
are independent axes. Do not infer public availability from a version number.
Release-day gates are listed in [LAUNCH.md](LAUNCH.md).

## First work: existing users and local onboarding

All rows below are OPEN unless explicitly updated with a source revision and
execution evidence. Repository ownership is listed; individual owners are not
assigned by this plan. Implement one bounded change at a time.

| ID / order | Deliverable | Owning repositories | Completion evidence |
|---|---|---|---|
| L01 / implemented; scoped local execution recorded 9 October | Native Ollama `/api/chat` transport using the existing adapter | client, CLI; providers for actual conversion defects | Loopback NDJSON lifecycle checks plus [Qwen 3 8B on Ollama 0.33.3](ACCEPTANCE-VERIFICATION.md#local-qwen-deployment-check-9-october-2026): nonstream/stream, schema/type controls and truncation refusal. Compatible SSE was checked separately. Other models, live tool continuation and final release artifacts inherit no result. |
| L02 / alongside L01 | Make LM Studio a tested local onboarding path | client, CLI, core docs | Named configuration reusing Chat conversion; fresh installed example with server/model/version recorded, stream/tool and failure cases, explicit limitations. A loopback imitation alone does not establish LM Studio compatibility. |
| L03 / with first profiles | Small reusable deployment profiles | client/configuration, CLI/docs | Endpoint construction, credential conventions, protocol identity and model-specific limitations tested without paid keys. Reuse existing configuration first; introduce only necessary shared code. No new generic routing framework or adapter per brand. |
| L04 / before inviting newcomers | Consistent offline → local → hosted quickstarts and release wording | core, bindings, CLI, providers, reference site | Executed examples show value, full report and useful rejection; value-only helpers disclose discarded evidence. Distinguish local `chat --schema` validation from requested provider constraints. Recheck READMEs against actual state rather than assuming old “scaffold” findings still apply. Review vLLM examples against pinned versions. |
| L05 / before support promotion | Strengthen existing integration evidence | providers, client, CLI | Google/Mistral: tool round-trips, schema limitations, reasoning where applicable, refusals and terminal states. OpenRouter/Groq/DeepSeek and existing vLLM paths: named configurations, ignored/unsupported parameters and deployment-specific results. No duplicate codec. |
| L06 / before public release | Reproduce the advertised standalone distribution | all components | The release's required checks, fresh installs for each advertised platform, public stranger journey and separate approved live observations. Use [existing release gates](LAUNCH.md), not a new gate system. |

The first two items precede expansion into the new hosted-provider list. Extra
providers do not delay a truthful, usable release of the proven scope.

## Next integrations: ordered profiles, not assumed support

These are planned investigation and implementation scopes. Re-read and date the
primary contracts when implementing; the source links are starting points, not
live-test evidence or a permanent endorsement of every current model.

| ID / rank | Deployment | Starting scope and discriminating checks |
|---|---|---|
| P01 / 1 — implemented, live NOT RUN | [Hugging Face Inference Providers](https://huggingface.co/docs/inference-providers/index) | Client and CLI: Chat profile, `HF_TOKEN`, explicit model/upstream forwarding and five HTTP/configuration regressions. 71 client / 38 CLI tests, strict Clippy and Rust 1.88 checks pass; deployment enforcement remains NOT RUN. Record router and actual provider; no implication that all Hub tasks/models work. |
| P02 / 2 — implemented, live NOT RUN | [Qwen / Alibaba Model Studio](https://www.alibabacloud.com/help/en/model-studio/compatibility-of-openai-with-dashscope) | Client and CLI: explicit region/workspace Chat profile and dedicated credentials. Loopback tests cover options, continuation, UTF-8/tool fragments, errors and completion. Native Responses remains separately scoped; no live deployment claim. |
| P03 / 3 — implemented, live NOT RUN | [Kimi / Moonshot](https://platform.kimi.ai/docs/guide/kimi-k3-quickstart) | Client and CLI: Chat profile, dedicated Moonshot credentials, full tested assistant continuation and streamed reasoning/tool checks. Model-specific capabilities and live enforcement remain unverified. |
| P04 / 4 | [Z.AI / GLM](https://docs.z.ai/guides/overview/quick-start) | Credential and endpoint profiles; distinguish general API and Coding Plan scope; model-specific capability and rejection tests. |
| P05 / 5 | [MiniMax](https://platform.minimax.io/docs/api-reference/text-openai-api) | Compatible Chat first; full assistant continuation and streamed reasoning, including `reasoning_details` where used. Typed extension only if existing retention cannot meet a demonstrated recurring contract. |
| P06 / 6 | [Xiaomi MiMo](https://mimo.mi.com/docs/en-US/api/chat/openai-api) | Reasoning/tool cases; check whether requested `tool_choice` semantics are enforced, rejected or ignored. Accepted fields are not enforcement proof. |
| P07 / 7 | [Fireworks](https://docs.fireworks.ai/structured-responses/structured-response-formatting) | Structured-response profile; declare and test schema/grammar subset and local original-schema validation separately. |
| P08 / 8 | [Cerebras](https://inference-docs.cerebras.ai/resources/openai) | Model-specific parameter restrictions, especially tools combined with response formats; explicit negative cases. |
| P09 / 9 | [Cloudflare Workers AI](https://developers.cloudflare.com/workers-ai/configuration/open-ai-compatibility/) | Account-scoped endpoint/auth configuration and tested Chat example. Calling Workers AI does not establish execution of the Rust client inside Workers. |
| P10 / 10 | [SGLang](https://docs.sglang.ai/basic_usage/openai_api.html) | Contributor-led compatible deployment profile, with pinned server/model and configuration. |

### Uncommitted community extension lane

These targets remain outside the initial release scope. No owner,
implementation or live/local result is claimed. Revalidate the primary contracts
when a contributor proposes a concrete journey; reuse existing codecs first.
They follow the existing local journey and Qwen/Kimi priorities.

| ID | Deployment | Question and promotion evidence |
|---|---|---|
| P11 | [LocalAI](https://localai.io/) | Can a named server/backend/model complete the local journey? Require pinned configuration and actual local execution. |
| P12 | [Docker Model Runner](https://docs.docker.com/ai/model-runner/api-reference/) | Test host/container endpoint configuration and a pinned engine/model recipe. |
| P13 | [DeepInfra](https://docs.deepinfra.com/) | Investigate a direct Chat profile with explicit credentials, endpoint and model-specific evidence. |
| P14 | [Scaleway Generative APIs](https://www.scaleway.com/en/docs/generative-apis/api-cli/using-chat-api/) | Investigate Chat parameter limitations; scope Responses separately. |
| P15 | [Perplexity Sonar](https://docs.perplexity.ai/docs/sonar/openai-compatibility) | Prove citation/search-result retention on a named path; retained references do not establish factual truth. |

Cloud work follows a concrete user and an assigned integration owner:

| ID | Deployment | Boundary to investigate |
|---|---|---|
| C01 | [Azure OpenAI](https://learn.microsoft.com/en-us/azure/ai-foundry/openai/api-version-lifecycle) | Deployment naming, v1 endpoint and token lifecycle; reuse conversion where the protocol matches. |
| C02 | [Amazon Bedrock](https://docs.aws.amazon.com/bedrock/latest/userguide/conversation-inference.html) | Optional native Converse/ConverseStream and AWS authentication; materially different protocol warrants separate design and owner. |
| C03 | [Google Cloud Gemini](https://cloud.google.com/vertex-ai/generative-ai/docs/start/gcp-auth) | Reuse Google payload conversion; explicitly implement project/location routing and supported cloud authentication. API-key Gemini alone is not evidence for this path. |

## Gemini native-state design checkpoint

G01 · The GenerateContent adapter now retains ordered signed text and
complete function calls. The [compatibility board](PROVIDER-COMPATIBILITY.md#google-generate-content)
links to synthetic request, response and stream tests. Each tool result must
match its call in the same order. Only native IDs go back to Gemini. The adapter
rejects stale visible text and changed calls when the native snapshot is
present. Clearing it relinquishes the signed history.

For deployment evidence, capture the final Part, including an empty signed
text Part, on the same model and endpoint. Compare the next request with the
[GenerateContent signature rules](https://ai.google.dev/gemini-api/docs/thought-signatures?generate-content=true).
Check the effects of reordered or absent signatures separately. A signature is
opaque and cannot be authenticated locally. Thought summaries, compound media,
Vertex partial arguments, server tools and the Interactions API need their own
design and evidence.

## Community milestones

The [compatibility and contribution board](PROVIDER-COMPATIBILITY.md) gives
U02 and U03 a place to inspect an existing result or pick a first contribution.
Stewardship is open. The board assigns no volunteer and records no independent adoption.

Additional language access is an open design discussion in
[RFC 0006](rfcs/0006-typed-admission-across-languages.md), not another launch
deliverable. The recommendation is one Rust core with thin consumers; a C ABI,
Zig/C++ recipes and Wasm are proposals to evaluate against actual deployment
needs and available maintainers. Feedback need not include an implementation.

| ID | Deliverable | Completion evidence |
|---|---|---|
| U01 | One understandable contribution | A newcomer contributes a redacted sample or synthetic case with provenance, independent expectation and limits using a narrow offline command; no seven-repository checkout or paid account required for fixture-only work. |
| U02 | Visible evidence levels | Public matrix distinguishes documented, fixture-tested, transport-tested and live-tested; every capability names model/deployment and scope. No blanket provider checkmark or universal structured-output flag. |
| U03 | Lightweight provider stewardship | Volunteer owner/reviewer recorded for promoted profiles; contribution remains open without maintainer permission or purchased credits. No external outreach implied by this plan. |
| U04 | Independent adoption | Owner-confirmed extraction/ingestion and tool-input trials, onboarding friction recorded. Samples and first-party consumers do not substitute for independent adoption. |

## Evidence integrations after the first SDK bridge

| ID | State | Bounded outcome |
|---|---|---|
| E01 | Implemented and executed | OpenAI Python 3.10.0 parses/accumulates seven Chat cases; locked Linux/Python dependencies, SDK-level negative controls and a reproducible command. See [public evidence](PUBLIC-EVIDENCE.md). The bridge is still maintained by llmserde; U04 external adoption remains open. |
| E02 | Open; live capture needs applicable approval | HF observation recipe records requested model/upstream separately from observed upstream (unknown when not disclosed); compare decoders on the same reviewed capture, not separate model generations. No routing policy added. |
| E03 | Open | Pin an Open Responses specification/test revision and map overlap with existing native Responses behavior. No neutrality/compliance renaming before tests. HF Responses beta is a separate prospective surface from delivered HF Chat. |
| E04 | Open | Promote reviewed stream-integrity regressions with versioned expectations and provider/defensive/application normative basis. Keep provider, parser-acceptance and schema suites and denominators separate. |
| E06 | Rust MCP host recipe implemented and merged | `llmserde-client/recipes/mcp-host`: one Rust type is the tool contract at both ends; `rmcp 3.13.0`, protocol `2026-07-28` negotiated via `server/discover`; ten offline cases, three policy-flip controls, exactly-once `tools/call`; recipe excluded from every library graph. Supporting changes: `normalize_for_constrained_output_with_report` in jsonschema, streamed Chat tool-call corpus case in providers, `find_incomplete_reason` in both bindings. No adapter, no package, no MCP conformance claim. See [RFC 0005](rfcs/0005-mcp-acceptance-boundary.md). |
| E05 | Recipes implemented and installed; showcase remains open | Pydantic 2.13.5 and Zod 4.5.4 recipes execute against installed Linux binding artifacts. Strictness, unknown fields, numeric representation differences and recovery decisions are explicit. See [public evidence](PUBLIC-EVIDENCE.md). |

These outcomes do not postpone a truthful, scoped 0.1.0. HF directory
outreach, a dataset mirror, producer review and independently maintained consumers
need their own authorization/owners and evidence; no listing or endorsement is
claimed. A future dataset export must remain generated from the canonical corpus.

## Bounded product follow-ups (not additional release gates)

| ID | State | Acceptance boundary |
|---|---|---|
| UX-01 | Implemented in the CLI | Offline configuration preflight: distinguish missing feature, invalid endpoint, absent credential variable and unverified deployment. Never print secrets or call a model. The client rejects query/fragment/user-info/whitespace endpoints at construction; preflight reuses client configuration and never invokes a model. Owned by client/CLI. |
| UX-02 | Implemented in the CLI | JSONL records carrying model-output text produce one bounded acceptance/rejection envelope per record. Separate malformed record framing from parser rejection, preserve ordinal/ID and mixed-result exit semantics, forbid input overwrite. CLI delegates parsing to core; no provider Batch API. |

E04 additionally requires whitespace/framing equivalence, selected-choice
consistency, tool identity, refusal/failure persistence and scoped continuation
retention, with discriminating negative controls. Byte partitioning is not event
reordering. Expected errors still require an explicit successor or separate suite.
Clean consumer checks and first-contribution trials remain existing release and
community work; they are not replaced by another mechanism or provider count.

## Updating this list

Keep stable IDs. A completed item needs implementation SHA(s), exact artifact or
fixture identity, command/run result, platform/model/version scope and known
limits. “Implemented,” “built,” “installed,” “executed” and “publicly available”
are separate facts. Documented/fixture-tested/live-tested are evidence dimensions,
not a single score. Unsupported and NOT RUN remain visible.

For each deployment record host/provider, upstream provider if routed, endpoint
and region/workspace, wire surface, model/server/API version, date, owner,
primary-source retrieval/revision, fixtures, commands and limitations. Record
JSON mode, provider schema constraints, strict tool schemas and local validation
separately. No credentials in records. Live calls require applicable approval;
ordinary CI stays offline/loopback and credential-free.

The native Ollama adapter and the OpenAI-compatible client are separate
surfaces, and LM Studio is a configuration rather than an adapter. Primary
[Ollama framing](https://docs.ollama.com/api/streaming) and
[LM Studio compatibility](https://lmstudio.ai/docs/developer/openai-compat)
documentation are the sources for that distinction; reading a vendor's
documentation is not a deployment run. Other listed provider details remain
implementation questions to revalidate.
