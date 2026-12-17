# Acceptance-report verification

## What the 0.1.0 source passes

These checks ran against identified development revisions across seven
repositories. The public source snapshots have their own commit identifiers.
Use [REPRODUCE.md](REPRODUCE.md) to repeat the checks with the inputs in
each repository’s `release/manifest.json`.

| Area | What was run |
|---|---|
| Rust suites | All-feature test suites in core, typed, providers, jsonschema, client and CLI |
| Static analysis | `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` on every Rust repository |
| MSRV | Rust 1.88 builds where the repository runs an MSRV check |
| Release scripts | Each repository's `scripts/test_release.py` and `scripts/ci-siblings.py --check-siblings` |
| Bindings | On 26 November, 120 Python and 68 Node tests passed at bindings `d31a54c55a4cc9b1c077e21f4a0b0470cec48054`. Fresh local wheel and npm consumers on Linux x86_64 each matched 18 complete envelopes. |
| MCP host recipe | On 26 November, 33 offline tests passed at client `a05a38462f6b7e4ae94a50d7253a0bd856be556a` with `rmcp 3.4.0` / MCP `2026-07-28`. [Reproduce the host checks](REPRODUCE.md#run-the-mcp-host-recipe) |
| Provider corpus | Reference replay refreshed 22 September 2026: 27 pass, 3 unsupported, 30 cases; two synthetic vLLM cases added |
| MCP-boundary suite | 9 of 9 cases decided with an importable `jsonschema`; 3 pass / 6 unsupported without it |
| SDK bridge | Refreshed 22 September 2026: OpenAI Python 3.10.0 over 7 `openai_chat` cases, 23 not run; reasoning-only corruption fails both vLLM cases |

These are local runs on one Linux x64 machine. They establish that the source at
these revisions passes its own checks. They are not registry installation, not a
platform matrix and not a live-provider result. Separately, the non-publishing
bindings rehearsal on 3 October (run `37112134938`)
passed eight Node/five Python target builds and installed-artifact smoke jobs
on Linux, macOS and Windows (Python 3.10/3.13). Build-only cross targets are
not native-host execution. Registry installation and live deployment checks
remain open in [LAUNCH.md](LAUNCH.md)'s release gates.

The launch contract is `acceptance-report/0.1`. The dated runs below retain the
contract and source identity of the artifacts they actually exercised.
Package versions are `0.1.0` (Python `0.1.0`) and the provider corpus format is
v1; the three are independent axes. Preservation stays explicitly unknown where
a conversion is opaque, and parser acceptance, original-schema validation and
provider completion remain three separate claims — see
[SCHEMA-GUARANTEES.md](SCHEMA-GUARANTEES.md) and the
[contract](rfcs/0004-acceptance-report.md).

## Local Qwen deployment check (9 October 2026)

This is a bounded live inference observation, separate from the synthetic
corpus and the release-day checks. Nine generation requests used the already
installed Qwen 3 8B Q4_K_M weights: one nonstream request, one stream and one
one-token truncation control on each route. No model was downloaded, no cloud
request or tool action was made, and no retry was used. Both temporary servers
bound only to loopback and were stopped after verification.

| Route selected by the CLI | Identified local server | Observed result |
|---|---|---|
| `ollama-native`, `/api/chat` | Ollama 0.33.3, `qwen3:8b`, Vulkan on AMD Radeon RX 9070 XT | Native nonstream and NDJSON stream completed; one-token generation refused as incomplete |
| `ollama`, `/v1/chat/completions` | Same Ollama installation/model; `reasoning_effort: "none"` | Compatible nonstream and SSE stream completed; one-token generation refused as incomplete |
| `llama-cpp`, `/v1/chat/completions` | **Ollama-distributed** `llama-server` 0.3.0-dev, build 1, reported commit `0f3a71be1`; same GGUF, six CPU threads | Nonstream and SSE stream completed; invalid temporary credential rejected; explicitly selected credential accepted; one-token generation refused |

The last row does **not** establish compatibility with an unmodified upstream
llama.cpp release. Both servers used a 4096-token context and one slot. Thinking
was disabled (`think: false` for native Ollama; `--reasoning off` and template
configuration for llama-server). Successful requests had a 128-token ceiling
and 120-second timeout. Linux x86_64, Ryzen 9 7900, approximately 61 GiB of
reported usable RAM.

The synthetic issue prompt requested `{"kind":"bug","urgent":true}`. Each
completed response yielded that value. Parsing reports kept `schema: not_run`;
separate CLI validation against the original schema accepted it. Changing only
that schema to require `urgent: false` rejected the same text. All six captured
answers were subsequently decoded into the website's Rust `Triage` shape,
on Rust 1.98.1 and 1.88.0, without another model request. Replacing the boolean
with `"yes"` rejected at deserialization. This is not a classification-accuracy
test, comprehensive schema-enforcement test, tool-continuation test, or evidence
about any other model/version/backend.

Execution identities (not a new combined release manifest):

- CLI `220f4d5341c37f307c17d1ff0ebc04a4fbf1c8b8`, built in an isolated clean
  clone with its selected core `3b0b47d096e7013406812896c49b925f6f540643`,
  providers `9f439ca267f6532981e15f48ba28ae37ba29c4da`, client
  `ad8375a6fcac3c60688afb975a821c9dc241da9e` and schema
  `a9d5d13bc50ac0505efa0cd68fc7a712f8d58106`. The source-built debug executable
  SHA-256 is `911ca26daab9255620d4fef22b2c912d53af29df8312d66a3f1636300b3451a4`.
  This was not a registry install or performance benchmark.
- Typed capture consumer: `llmserde-typed` `216e2fac1473b9332521f59a90ec12c599ab1d9a`,
  core `3b0b47d`, providers manifest sibling `507bd200ee1907028abf4d71c597efd9b95045e8`
  and schema `a9d5d13`. Providers/transport are not used by this offline decoder.
- Ollama model-manifest digest:
  `500a1f067a9f782620b40bee6f7b0c89e17ae61f686b92c24933e4ca4b2b8b41`.
  The shared 5,225,374,496-byte GGUF's SHA-256 was independently recomputed:
  `a3de86cd1c132c822487ededd47a324c50491393e6565cd14bafa40d0b8e686f`.

Each execution record is retained separately. It is not a published corpus asset
or a website build input. The table gives the SHA-256 digest of each result file.

| Record | SHA-256 |
|---|---|
| Native Ollama | `8a5cb79f2ab2895aaa7b2b811bda1a8b990a959ccfbcc83f5dc75442ff4973df` |
| Compatible Ollama | `4be43cad65eaa3c5426e7e9c7c185b01840a9698850f7f5e3c6e6b5055a4b8ed` |
| Bundled llama-server | `f32e3c2d8ae34f476b2ca2ba6e9f351ad10196570503de5fe4313ae5381ce37e` |

Model generation is not deterministic replay. Rechecking captured output with
identified parser configuration is a different operation. Original-schema and
application checks remain caller-owned; these observations add no certification,
authorization, arbitrary-language binding or hosted-provider guarantee.
