# Public evidence

Start with a typed object your code can use, then inspect why it was accepted.
The [Rust, Python and TypeScript quickstarts](GETTING_STARTED.md) parse proposed
JSON tool arguments into `ForecastArgs`, the object used by the existing MCP
host recipe. The full recipe checks the original schema before dispatch. This
page connects each step to executable evidence.

## Follow a claim to its evidence

| What you want to build | Start here | What the check establishes |
|---|---|---|
| Application logic that consumes your own types | [Typed quickstarts](GETTING_STARTED.md) and [runtime-validator recipes](https://github.com/llmserde/llmserde-bindings/blob/main/recipes/README.md) | Serde conversion or the selected Python/Node callback accepts the value; native type semantics can differ |
| A contract that survives provider projection | [Original-schema guide](SCHEMA-GUARANTEES.md) and [projection example](REPRODUCE.md#inspect-a-projection-report) | Which schema changes were reported; validation against the original schema is a separate step |
| A reproducible check on captured model output | [Captured-input recheck](REPRODUCE.md#recheck-captured-output) and [complete-envelope replay](REPRODUCE.md#replay-the-acceptance-contract-envelopes) | Identified local parsing behavior, without another model request |
| An MCP host that checks arguments before dispatch | [Run the host recipe](REPRODUCE.md#run-the-mcp-host-recipe) | The recipe validates the parsed value and the typed value intended for dispatch against the original tool schema |

The model supplies a proposal; your code owns these choices. Evidence explains
which checks ran and what remained unknown. It does not certify factual truth,
authenticate the reporter or authorize execution.

## What the tests established

Dated observations identify the development snapshots used in each test.
The public source starts with fresh Git history.

Evaluating the parser shown in the quickstart? Start with the complete-envelope
comparison below. It checks the parsing contract; provider replay and the MCP
suites answer different questions, and their counts are not combined.

| Evidence | What 0.1.0 runs | Where it is described |
|---|---|---|
| Parser acceptance envelopes | 18 reference cases compared across the Rust CLI, Python and Node with JSON-kind-aware structural equality; independently specified expectations | [Commands and expected output](REPRODUCE.md#replay-the-acceptance-contract-envelopes), [acceptance contract](rfcs/0004-acceptance-report.md) |
| Bindings packaging rehearsal | 29 November 2026 at bindings `933ab37ef20b7b2ae73ab229823d7212ef035396`: eight Node targets and five wheels built. Nine installed-archive jobs each matched 18 parser envelopes on Linux x64, macOS arm64 and Windows x64. | Historical packaging rehearsal `46316906592`. Other architectures have build evidence only. |
| Provider corpus | 30 cases; reference replay 27 pass / 3 unsupported, including two synthetic vLLM cases; SDK bridge has its own stated scope | [REPRODUCE.md](REPRODUCE.md), [SUPPORT.md](SUPPORT.md) |
| vLLM Chat integration | Synthetic codec/HTTP/CLI checks. Separate historical deployment on 13 October with vLLM 0.31.0+rocm723 and Qwen3-4B BF16. Current-candidate live check not run. | [Deployment and capture boundaries](SUPPORT.md#vllm-chat) |
| Local Qwen inference | 9 October 2026: Qwen 3 8B through Ollama 0.33.3 native/compatible Chat and its bundled llama-server; bounded nonstream/stream, schema/type checks and truncation controls | [Exact deployment identities and limits](ACCEPTANCE-VERIFICATION.md#local-qwen-deployment-check-9-october-2026); not general model or upstream llama.cpp compatibility |
| Local AirLLM generation | 30 November 2026 · AirLLM 4.0.1, Qwen3-4B BF16, Radeon RX 9070 XT. Five captured replies from the PyTorch allocator-limited run. A presence check accepted an invented reference. A lookup in the example order register sent the same draft for review. | [Generated text, token IDs, parser reports and reproduction](REPRODUCE.md#replay-an-airllm-receiving-note) |
| MCP-boundary suite | 9 authored cases, decided in full with an importable `jsonschema` | [rfcs/0005-mcp-acceptance-boundary.md](rfcs/0005-mcp-acceptance-boundary.md) |
| MCP host recipe | `rmcp 3.4.0`, MCP `2026-07-28`. The 26 November candidate passed 33 offline tests of the host recipe, including handler-call controls. | [Reproduce the host checks](REPRODUCE.md#run-the-mcp-host-recipe) |
| Projection report | `normalize_for_constrained_output_with_report`: the structural diff between an original schema and its constrained-output projection | [SCHEMA-GUARANTEES.md](SCHEMA-GUARANTEES.md) |
| Cost record | Scoped `cargo bench` comparison of strict parsing, sanitizing, report-returning parsing and schema validation, on one identified machine | [BENCHMARKS.md](BENCHMARKS.md) |
| Assistant integration check | An integration built from the reference alone, with what it got right and wrong recorded | [ASSISTANT-INTEGRATION-CHECK.md](ASSISTANT-INTEGRATION-CHECK.md) |

The October Qwen deployments and November AirLLM capture describe local
inference on the identified machines and model configurations. The provider
corpus and SDK bridge replay fixtures. Public registry installation has its
own release gate.
Hosted artifact smoke tests cover their runner architectures, not every
cross-compiled target. Live deployment verification and
registry installation remain planned release checks; see
[LAUNCH.md](LAUNCH.md).

## What the release has no evidence for

These are stated so they are not mistaken for the rows above:

- **Unlisted live deployments and universal enforcement.** The named local Qwen
  checks do not transfer to other models, versions or hosted endpoints. Corpus
  fixtures remain recorded or synthetic payloads, not fresh model calls. A
  provider accepting a field is not evidence that it enforces its meaning.
- **Public registry installation and native execution on every target.** Local
  Linux checks and the hosted packaging rehearsal install built artifacts, not
  published packages. Cross-compiled targets without a matching smoke host
  remain build-only evidence.
- **Preservation through an opaque conversion.** It stays reported as unknown
  rather than asserted.
- **External adoption or endorsement.** The OpenAI SDK bridge evaluates
  externally maintained software; it is maintained here, and no provider has
  reviewed or endorsed any expectation in the corpus.
- **Conformance to an external standard.** The provider corpus and the
  MCP-boundary suite are this project's own cases, not a certification.
