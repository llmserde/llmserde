# Provider compatibility & contributions

**0.1.0 candidate · [provider registry from the release manifest](#reviewed-declarations-and-upstream-watch).** Find the protocol your application uses.
Open a row to see the implementation,
the fixture or deployment behind its evidence, and one way to improve it.
An SDK version identifies a decoder. A deployment observation also needs the
server or endpoint, model, configuration and date. Each row lists only the
evidence recorded for that surface.

**Release-candidate live checks:** `not_run` for OpenAI Chat Completions,
OpenAI Responses and Anthropic Messages. Historical observations retain their
own source identities. [Release gates](LAUNCH.md#release-gates)

## What still needs a deployment check

**No API subscription is needed to contribute.** You can reproduce a saved
response, test a local server or check a public specification. If you already
use a hosted model, pick one row and report what you observed. A fixture tests
a decoder. Loopback HTTP exercises the real client against a local test server.
Historical observations apply to the model and revision shown.

| Route | Tested locally | Still needs confirmation on a named deployment |
|---|---|---|
| [Gemini](#google-generate-content) | JSON schema sent on both GenerateContent routes, filtered output and signed calls | Check the selected model accepts the schema. Replay a signed call through the last Part, including an empty final Part. |
| [Qwen](#qwen-chat) | Summarized thinking, a separate encrypted value and conflicts | Identify the region and model. Confirm a second tool turn accepts the original opaque continuation. |
| [DeepSeek](#deepseek-chat) | Separate JSON and tool requests, blank output and incomplete replies | Check JSON mode and a forced tool with thinking disabled. Record any filtering after text appears. |
| [Kimi](#kimi-chat) | K3.1 Pro options, streamed reasoning and tool history | Confirm a second turn with the full assistant message and no thinking switch. |
| [Mistral](#mistral-chat) | Mixed thinking and answer lists in whole replies and streams | Compare the answer and terminal state at a stated Large 4 effort level. |
| [OpenRouter](#openrouter-chat) | Ordered reasoning details in accumulated tool history | Identify the upstream and check that it accepts the next request. |
| [Anthropic](#anthropic-messages) | Schema and effort share one output configuration | Check model support for the combination and record the refusal or truncation control. |

For [Gemini GenerateContent](https://ai.google.dev/api/generate-content),
LLMSerde sends `generationConfig.responseFormat.text` with `APPLICATION_JSON`
and an optional schema. Older JSON fields normalize to this shape. Check
the model's schema subset separately. The adapter does not translate
OpenAPI keywords. Keep the original stream events if you need safety ratings
or a verbatim transcript. Vertex and the Interactions API need their own checks.

[How to share a result](#contribute-a-result) · [All wire codecs](#wire-codecs) ·
[Client profiles](#named-client-profiles) · [Documented endpoints](#documented-endpoints) ·
[Open integrations](#open-integration-work)

Generating in Python on your own GPU? In the 30 November AirLLM experiment
a completed reply and a reply cut off at the closing brace produced the same typed order.
The application could tell them apart from the returned token IDs.
[Replay the two replies and inspect their reports](REPRODUCE.md#replay-an-airllm-receiving-note).

<!-- BEGIN PROVIDER REGISTRY -->

## Wire codecs

<details class="provider-entry" id="openai-chat">
<summary><strong>OpenAI</strong> · Chat Completions v1<small>Offline fixture · SDK replay</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/openai.rs">Scope and source</a> · <a href="#openai-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Chat tool arguments and repeated stream deltas. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/openai/stream_repeated_token.json">Evidence</a></p>
<p><strong>SDK replay</strong> · OpenAI Python 3.10.0 parsed seven selected Chat fixtures via in-memory HTTP. The other 23 corpus cases were not run by this bridge. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/examples/openai_sdk/README.md">Evidence</a></p>
<p><strong>Limit</strong> · The seven inputs span four serving implementations. First-party SDK replay establishes neither live service behavior nor independent adoption.</p>
<p><strong>External check requested (E01)</strong> · Report the model, reasoning effort and one accepted and one truncated tool call.</p>
</details>

<details class="provider-entry" id="openai-responses">
<summary><strong>OpenAI</strong> · Responses v1<small>Offline fixture</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/responses/mod.rs">Scope and source</a> · <a href="#openai-responses">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Native output items, interleaved events and truncated arguments. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/openai_responses/stream_truncated_function_call.json">Evidence</a></p>
<p><strong>Offline fixture</strong> · Eight additional output items retained as opaque JSON in whole replies and individual output_item.done events. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/december_contracts.rs">Evidence</a></p>
<p><a href="#review-openai-items">Pinned upstream declaration and digest</a></p>
<p><strong>Limit</strong> · The SDK watch checks union membership. It does not execute tools or verify complete stream lifecycles.</p>
<p><strong>External check requested (E03)</strong> · Check explicit strictness and a multi-item continuation. Record which final message supplied the answer.</p>
</details>

<details class="provider-entry" id="anthropic-messages">
<summary><strong>Anthropic</strong> · Messages 2023-06-01<small>Offline fixture · Historical deployment</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/anthropic.rs">Scope and source</a> · <a href="#anthropic-messages">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Thinking, signature deltas, message termination and tool use. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/anthropic/stream_thinking_and_signature.json">Evidence</a></p>
<p><strong>Historical deployment</strong> · 15 October 2026 · claude-haiku-5-5. Eight Messages requests, thinking disabled, including an inert continuation and truncation. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/PROVIDER_MAINTENANCE.md#anthropic-messages-deployment-observation">Evidence</a></p>
<p><strong>Offline fixture</strong> · Native tool results preserve running, completed and failed status. The application owns the async wait lifecycle. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/december_contracts.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · One output_config carries both schema and effort. Conflicting formats fail before transmission. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/anthropic_output_config.rs">Evidence</a></p>
<p><a href="#review-anthropic-tool-result">Pinned upstream declaration and digest</a></p>
<p><strong>Limit</strong> · The historical run retained canonical captures. Its raw receipt is private. The managed agent and Claude Code surfaces are outside this observation.</p>
<p><strong>External check requested (L05)</strong> · Check schema plus effort on a named model, then a completed tool turn and a refusal.</p>
</details>

<details class="provider-entry" id="google-generate-content">
<summary><strong>Google Gemini</strong> · GenerateContent v1beta<small>Offline fixture</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/google.rs">Scope and source</a> · <a href="#google-generate-content">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Signed text, native call IDs and ordered parallel tool results in complete and accumulated replies. Incomplete signed turns fail replay. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/google_conversion.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Native usage retains serviceTier. Unsupported cache and logging settings fail explicitly. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/december_contracts.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · GenerateContent v1beta JSON requests use responseFormat.text. Tests cover legacy JSON inputs, filtered candidates, prompt blocks, usage-only frames and argumentless calls. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/google_generate_content.rs">Evidence</a></p>
<p><a href="#review-google">Pinned upstream declaration and digest</a></p>
<p><strong>Limit</strong> · Replay requires intact assistant metadata and ordered tool results. Compound media, server toolCall Parts, partial arguments and automatic continuation remain unsupported.</p>
<p><strong>External check requested (G01)</strong> · Check responseFormat.text on a named model. Separately replay a signed call through the last Part and record a filtered or incomplete control.</p>
</details>

<details class="provider-entry" id="mistral-chat">
<summary><strong>Mistral</strong> · Chat Completions v1<small>Offline fixture</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/mistral.rs">Scope and source</a> · <a href="#mistral-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Opaque usage.prompt_tokens_details on the tested native, canonical and accumulated paths. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/mistral_metadata.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Watermarking and service-tier options serialize via extras, including omitted and false values. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/december_contracts.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Whole and streamed thinking lists separate reasoning from answer text. Mixed events, null tool lists and malformed chunks have controls. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/mistral_reasoning.rs">Evidence</a></p>
<p><a href="#review-mistral">Pinned upstream declaration and digest</a></p>
<p><strong>Limit</strong> · Text inside thinking is supported. Reference chunks fail. For exact multi-turn replay keep the native frames, including signature and closed fields.</p>
<p><strong>External check requested (L05)</strong> · Check Large 4 with an explicit reasoning effort. Compare whole and streamed answers across the thinking-to-text transition.</p>
</details>

<details class="provider-entry" id="ollama-native">
<summary><strong>Ollama</strong> · Native /api/chat · NDJSON<small>Offline fixture · Historical deployment</small></summary>
<p>Native codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/ollama.rs">Scope and source</a> · <a href="#ollama-native">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Terminal native NDJSON and whole tool calls. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/ollama/native_stream.json">Evidence</a></p>
<p><strong>Historical deployment</strong> · 13 October 2026 · Ollama 0.33.3, Qwen3:8b Q4_K_M, Vulkan and NDJSON. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/TRANSPORT-VERIFICATION.md#local-qwen-matrix-13-october-2026">Evidence</a></p>
<p><strong>Offline fixture</strong> · Native and locally assigned tool IDs remain distinct across full replies, NDJSON frames and replay. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/ollama_native_identity.rs">Evidence</a></p>
<p><strong>Limit</strong> · The recorded outcome belongs to this engine, model and configuration.</p>
<p><strong>External check requested (L01)</strong> · Replay a native terminal event on an identified Ollama deployment.</p>
</details>

<details class="provider-entry" id="ollama-compatible">
<summary><strong>Ollama</strong> · Compatible Chat /v1 · SSE<small>Offline fixture · Historical deployment</small></summary>
<p>Compatibility codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/ollama.rs">Scope and source</a> · <a href="#ollama-compatible">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Reasoning and continuation on the compatible Chat route. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/ollama_compatible_reasoning.rs">Evidence</a></p>
<p><strong>Historical deployment</strong> · 13 October 2026 · Ollama 0.33.3, Qwen3:8b Q4_K_M, Vulkan and SSE. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/TRANSPORT-VERIFICATION.md#local-qwen-matrix-13-october-2026">Evidence</a></p>
<p><strong>Limit</strong> · This surface has adapter regressions and a historical run. The native NDJSON corpus case measures a different route.</p>
<p><strong>External check requested (L05)</strong> · Contribute a compatible Chat reasoning/history regression.</p>
</details>

<details class="provider-entry" id="vllm-chat">
<summary><strong>vLLM</strong> · Compatible Chat /v1 · SSE<small>Offline fixture · Historical deployment</small></summary>
<p>Compatibility codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/vllm.rs">Scope and source</a> · <a href="#vllm-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Named reasoning fields and fragmented tool arguments. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/vllm/stream_reasoning_tool_call.json">Evidence</a></p>
<p><strong>Historical deployment</strong> · 13 October 2026 · vLLM 0.31.0+rocm723, Qwen/Qwen3-4B BF16, ROCm 7.2.3. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/TRANSPORT-VERIFICATION.md#local-qwen-matrix-13-october-2026">Evidence</a></p>
<p><strong>Limit</strong> · Coverage depends on the server, model, parsers and chat template. The canonical captures are not original HTTP bytes.</p>
<p><strong>External check requested (L05)</strong> · Submit one metadata-retention case with the server version and template.</p>
</details>

<details class="provider-entry" id="llamacpp-chat">
<summary><strong>llama.cpp</strong> · Compatible Chat /v1 · SSE<small>Offline fixture · Historical deployment</small></summary>
<p>Compatibility codec · <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/src/providers/llama_cpp.rs">Scope and source</a> · <a href="#llamacpp-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Native timing fields on the selected Chat path. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/transcripts/llama_cpp/response_with_timings.json">Evidence</a></p>
<p><strong>Historical deployment</strong> · 13 October 2026 · upstream llama.cpp 411d548515017ca75c2a12c39659b6e7e1551dd7, Qwen3 8B Q4_K_M GGUF, Vulkan. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/TRANSPORT-VERIFICATION.md#local-qwen-matrix-13-october-2026">Evidence</a></p>
<p><strong>Limit</strong> · The upstream run is distinct from the earlier Ollama-bundled llama-server observation.</p>
<p><strong>External check requested (L05)</strong> · Contribute an identified server, model and expected timing or streaming observation.</p>
</details>

## Named client profiles

<details class="provider-entry" id="omlx-chat">
<summary><strong>oMLX</strong> · Local compatible Chat<small>Offline fixture</small></summary>
<p>Client profile · <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/OMLX.md">Scope and source</a> · <a href="#omlx-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Source-derived reasoning, null-content and tool-call controls. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/omlx_wire_tests.rs">Evidence</a></p>
<p><strong>Limit</strong> · The profile uses the shared Chat codec. The client does not expose the successful-response warning header when schema generation falls back.</p>
<p><strong>External check requested (L03)</strong> · Contribute an identified oMLX server and model with its schema-fallback observation.</p>
</details>

<details class="provider-entry" id="hugging-face-chat">
<summary><strong>Hugging Face</strong> · Inference Providers · compatible Chat<small>Loopback HTTP</small></summary>
<p>Client profile · <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/HUGGING_FACE.md">Scope and source</a> · <a href="#hugging-face-chat">Link to this surface</a></p>
<p><strong>Loopback HTTP</strong> · Model and upstream forwarding on the configured HTTP route. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/tests/hugging_face.rs">Evidence</a></p>
<p><strong>Limit</strong> · The serving upstream and selected model matter. Responses beta is a separate surface.</p>
<p><strong>External check requested (P01)</strong> · Identify the upstream and model in a reproduction.</p>
</details>

<details class="provider-entry" id="qwen-chat">
<summary><strong>Qwen</strong> · Alibaba Model Studio · compatible Chat<small>Loopback HTTP</small></summary>
<p>Client profile · <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/QWEN_KIMI.md">Scope and source</a> · <a href="#qwen-chat">Link to this surface</a></p>
<p><strong>Loopback HTTP</strong> · Region paths, fragmented tool arguments and textless encrypted continuation. Conflicting values suppress replay even after a normal stop. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/tests/qwen_kimi.rs">Evidence</a></p>
<p><strong>Limit</strong> · Local Qwen weights run in another engine do not qualify this hosted endpoint.</p>
<p><strong>External check requested (P02)</strong> · Confirm region and model. Replay a summarized tool turn with its opaque continuation and report whether the next turn succeeded.</p>
</details>

<details class="provider-entry" id="kimi-chat">
<summary><strong>Kimi</strong> · Moonshot · compatible Chat<small>Loopback HTTP</small></summary>
<p>Client profile · <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/docs/QWEN_KIMI.md">Scope and source</a> · <a href="#kimi-chat">Link to this surface</a></p>
<p><strong>Loopback HTTP</strong> · K3.1 Pro request options, streamed reasoning and tool-result continuation. Filtered and truncated replies retain their stop reasons. <a href="https://github.com/llmserde/llmserde-client/blob/eff26efd87b3ad4a21ed31c9e5712b49c3617930/tests/qwen_kimi.rs">Evidence</a></p>
<p><strong>Limit</strong> · Model-specific capability and live enforcement remain unverified.</p>
<p><strong>External check requested (P03)</strong> · On K3.1 Pro omit the thinking switch. Confirm the full assistant reasoning and tool result survive a second turn.</p>
</details>

## Documented endpoints

<details class="provider-entry" id="deepseek-chat">
<summary><strong>DeepSeek</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/deepseek_openai_compatible.rs">Scope and source</a> · <a href="#deepseek-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Limit</strong> · Required function selection needs non-thinking mode. Check the selected model before using the example.</p>
<p><strong>External check requested (L05)</strong> · Record the model, JSON mode and a separate required-tool request with thinking disabled. Check blank output and terminal filtering.</p>
</details>

<details class="provider-entry" id="openrouter-chat">
<summary><strong>OpenRouter</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/openrouter_openai_compatible.rs">Scope and source</a> · <a href="#openrouter-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Stream replay keeps ordered reasoning_details with tool calls. The accumulator reports invalid sequences per choice. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/openrouter_reasoning_details.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Synthetic smoke controls check stop reasons, object shape and complete search_code arguments. The real deployment tests are opt-in. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/hosted_completion.rs">Evidence</a></p>
<p><strong>Limit</strong> · The upstream and route matter. Check has_invalid_reasoning_details before replay. A locally reconstructed history has no proof of upstream acceptance.</p>
<p><strong>External check requested (L05)</strong> · Report the route, upstream model and whether ordered reasoning blocks survive a streamed tool continuation.</p>
</details>

<details class="provider-entry" id="groq-chat">
<summary><strong>Groq</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/groq_openai_compatible.rs">Scope and source</a> · <a href="#groq-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Synthetic smoke controls check stop reasons, object shape and complete search_code arguments. The real deployment tests are opt-in. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/hosted_completion.rs">Evidence</a></p>
<p><strong>Limit</strong> · Endpoint configuration gives no model-level tool or schema guarantee.</p>
<p><strong>External check requested (L05)</strong> · Check max_completion_tokens on the selected model. Test schema support and tool selection separately.</p>
</details>

<details class="provider-entry" id="xai-chat">
<summary><strong>xAI</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/xai_openai_compatible.rs">Scope and source</a> · <a href="#xai-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Synthetic smoke controls check stop reasons, object shape and complete search_code arguments. The real deployment tests are opt-in. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/hosted_completion.rs">Evidence</a></p>
<p><strong>Limit</strong> · The separate Responses surface is outside this Chat target.</p>
<p><strong>External check requested (L05)</strong> · Check the visible output cap and tool completion for the named Chat model. Record the finish reason.</p>
</details>

<details class="provider-entry" id="together-chat">
<summary><strong>Together AI</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/together_openai_compatible.rs">Scope and source</a> · <a href="#together-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Synthetic smoke controls check stop reasons, object shape and complete search_code arguments. The real deployment tests are opt-in. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/hosted_completion.rs">Evidence</a></p>
<p><strong>Limit</strong> · The model ID and extra request controls are deployment-specific.</p>
<p><strong>External check requested (L05)</strong> · Identify a current model and a control showing whether the service honors the requested parameter.</p>
</details>

<details class="provider-entry" id="cohere-chat">
<summary><strong>Cohere</strong> · Documented compatible Chat endpoint<small>Documented route · Offline fixture</small></summary>
<p>Documented route · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/examples/cohere_openai_compatible.rs">Scope and source</a> · <a href="#cohere-chat">Link to this surface</a></p>
<p><strong>Offline fixture</strong> · Local example checks require the requested object and completion. Truncated, filtered, refused and blank responses fail. <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/tests/hosted_examples.rs">Evidence</a></p>
<p><strong>Offline fixture</strong> · Synthetic smoke controls check stop reasons, object shape and complete search_code arguments. The real deployment tests are opt-in. <a href="https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/tests/hosted_completion.rs">Evidence</a></p>
<p><strong>Limit</strong> · The example offers a tool without forcing selection. A text response can be valid API behavior but cannot qualify the tool path.</p>
<p><strong>External check requested (L05)</strong> · Check the JSON object with its sibling schema. Record whether the model actually selected the offered tool.</p>
</details>

## Open integration work

<details class="provider-entry" id="lm-studio">
<summary><strong>LM Studio</strong> · Local Chat profile<small>Open target</small></summary>
<p>Open target · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/ROADMAP.md">Scope and source</a> · <a href="#lm-studio">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · A loopback imitation cannot qualify an installed LM Studio server.</p>
<p><strong>External check requested (L02)</strong> · Bring a local model, server version and one stream/failure control.</p>
</details>

<details class="provider-entry" id="sglang">
<summary><strong>SGLang</strong> · Local compatible deployment<small>Open target</small></summary>
<p>Open target · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/ROADMAP.md">Scope and source</a> · <a href="#sglang">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · This is a proposed deployment profile.</p>
<p><strong>External check requested (P10)</strong> · Provide an identified server and a synthetic fixture usable offline.</p>
</details>

<details class="provider-entry" id="azure-openai">
<summary><strong>Azure OpenAI</strong> · Azure deployment, routing and credentials<small>Open target</small></summary>
<p>Open target · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/ROADMAP.md">Scope and source</a> · <a href="#azure-openai">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · The public OpenAI endpoint does not qualify Azure deployment names or token behavior.</p>
<p><strong>External check requested (C01)</strong> · Describe a deployment route and one authentication boundary using synthetic values.</p>
</details>

<details class="provider-entry" id="amazon-bedrock">
<summary><strong>Amazon Bedrock</strong> · Converse / ConverseStream<small>Open target</small></summary>
<p>Open target · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/ROADMAP.md">Scope and source</a> · <a href="#amazon-bedrock">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · Native Converse and AWS authentication require separate design.</p>
<p><strong>External check requested (C02)</strong> · Map a documented lifecycle event to an independent expectation.</p>
</details>

<details class="provider-entry" id="google-vertex">
<summary><strong>Google Cloud Vertex AI</strong> · Project/location routing and cloud authentication<small>Open target</small></summary>
<p>Open target · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/ROADMAP.md">Scope and source</a> · <a href="#google-vertex">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · Gemini API-key GenerateContent coverage does not qualify Vertex routing or partial arguments.</p>
<p><strong>External check requested (C03)</strong> · Identify the Vertex route. Report partialArgs and willContinue separately from Gemini GenerateContent.</p>
</details>

<details class="provider-entry" id="codex-harness">
<summary><strong>Codex</strong> · SDK / app-server integration idea<small>Proposed agent integration</small></summary>
<p>Proposed agent integration · <a href="https://github.com/llmserde/llmserde/blob/ad2205d4014af698e00830ed74ef6c04a8d9ca49/docs/rfcs/0004-acceptance-report.md">Scope and source</a> · <a href="#codex-harness">Link to this surface</a></p>
<p>Execution evidence for this entry: none recorded.</p>
<p><strong>Limit</strong> · A proposed consumer of structured results. The project has no implemented harness integration or adoption evidence.</p>
<p><strong>External check requested</strong> · Share an inert result and a lifecycle expectation that an acceptance record should express.</p>
</details>

## Reviewed declarations and upstream watch

<p id="review-google"><a href="https://github.com/googleapis/go-genai/blob/5f4fcf05e2d0533830799dcc90796423d662d707/types.go">googleapis/go-genai · types.go</a>. Part, FunctionCall, FunctionResponse, usage tier and request settings. Synthetic tests cover signed text, complete function calls and unsupported media modifiers. SHA-256 <code>e715591a6566daf27b18aca32915b913c33bfff989d60194bff0c049148f95b7</code>.</p>

<p id="review-mistral"><a href="https://github.com/mistralai/client-python/blob/6e9e31ac6f982c1fdfe177787ded223f458c9f69/docs/models/usageinfo.md">mistralai/client-python · docs/models/usageinfo.md</a>. UsageInfo.prompt_tokens_details declaration. Synthetic controls distinguish an object, null and absence. SHA-256 <code>19f355ad6cc56d227d42c1f65031e6f6bab6616f69e1f73657047956d550978d</code>.</p>

<p id="review-anthropic-tool-result"><a href="https://github.com/anthropics/anthropic-sdk-python/blob/aa42e66e3bee28e1786f4dc652973fd5d3689765/src/anthropic/types/tool_result_block_param.py">anthropics/anthropic-sdk-python · src/anthropic/types/tool_result_block_param.py</a>. Native tool results with status. Extended blocks are preserved as opaque JSON. SHA-256 <code>752a9a259415380a67079da34daa9423767939ab848666f647d21cc854f038bc</code>.</p>

<p id="review-openai-items"><a href="https://github.com/openai/openai-python/blob/483af36fe85320b20a20b4d59710e2787c0ca488/src/openai/types/responses/response_output_item.py">openai/openai-python · src/openai/types/responses/response_output_item.py</a>. Response output union. Synthetic cases check opaque retention for eight deadline, time, clock and video item variants. SHA-256 <code>1153f52df8f7f87e63843c76af8319486627249e74c01102a99fdad54f6885e1</code>.</p>

<p id="review-mistral-request"><a href="https://github.com/mistralai/client-python/blob/5af31d9b22a108478afafe9c9347c725fb918c07/docs/models/chatcompletionrequest.md">mistralai/client-python · docs/models/chatcompletionrequest.md</a>. Request fields including watermarking and service tier. Serialization tests do not establish service eligibility. SHA-256 <code>b96bed6cee3743c837117c1fdfd4d4a02e31e5b424f6467ce52fb284a7229244</code>.</p>

The [scheduled comparison](https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/scripts/check-vendor-contracts.py) watches moving upstream documents. It checks selected names and types. The shared Rust field inventory can hide a same-named field in another adapter. The [Gemini v1beta REST check](https://generativelanguage.googleapis.com/$discovery/rest?version=v1beta) checks the JSON response format, MIME enum, signed Parts and function arguments separately from the SDK. Separate SDK checks compare selected Google tool and generation types, Anthropic tool results, Ollama messages and calls, Mistral requests and tiers, and OpenAI Responses output and stream union members. Deployment behavior and full event lifecycles need independent verification.

[Provider registry](https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/provider-registry.json) · [Registry schema](https://github.com/llmserde/llmserde-providers/blob/a37bddbb9c24efdf77be5d6f1adc5d1c492e977f/conformance/provider-registry.schema.json) · format `1`, provider commit `a37bddbb9c24efdf77be5d6f1adc5d1c492e977f`, registry SHA-256 `2c808a9f6629c7a4ca04d3c7700ae3af21206611d2643b585cfb6fac4d8b066f`.

<!-- END PROVIDER REGISTRY -->

## Contribute a result

Pick a field in a published SDK declaration, derive a synthetic fixture, or
replay an existing case through an installed SDK with an in-memory transport.
All three routes work without buying model access. A volunteer who already
operates a deployment can also submit an authorized, redacted observation.
Use a synthetic request and a harmless control, such as a saved reply cut
off just before its last brace. Report what you expected and what actually
happened, including a failed result. Keep credentials, account identifiers,
private transcripts, raw reasoning, signatures and encrypted values out of
submissions. Replace opaque data with invented placeholders and report whether
the unchanged original worked on the next turn.

```text
Route and model (include upstream or region if relevant)
Date, server or SDK version and LLMSerde commit
Request settings and synthetic input
Expected result and observed result
Final stop reason, refusal or error, and whether streaming ended cleanly
Control, outcome and any feature left untested
```

Include the protocol and route, upstream revision, LLMSerde revision, input
provenance, independent expectation, actual result and limits. A reproducible
disagreement is welcome. [Replay the corpus](REPRODUCE.md#replay-the-provider-corpus)
or [run the SDK bridge](REPRODUCE.md#run-the-sdk-bridge).

The contribution tasks are open invitations. The [stewardship and adoption
milestones](ROADMAP.md#community-milestones) distinguish volunteering to review
a surface from independently maintaining an integration. The board records no
independent adoption. Adding that label requires a public independently maintained
integration or an owner-confirmed report authorized for disclosure.
