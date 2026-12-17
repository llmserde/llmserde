# Reproduce the evidence

You can check how model JSON becomes an application object without asking the
model to generate it again. Start with captured text and an identified parsing
configuration, then inspect the same acceptance or rejection locally. The
[typed quickstarts](GETTING_STARTED.md) show the object used by application code;
this page shows how to revisit a decision and check the published fixtures.

Suite commands come from the README or script each section cites. Nothing on
this page needs an account, an API key, a paid call or a network request to a model. The
runs recorded below were executed locally on one Linux x64 machine: AMD Ryzen 9
7900, rustc 1.98.1, Linux.

## Prerequisites

- **Rust 1.88 or newer** for the Rust checks, with `cargo`. The family's MSRV is
  1.88; newer stable toolchains also work.
- **`python3` 3.10 or newer** for the corpus and boundary replays. The reference
  replay needs the standard library and nothing else.
- **Optional: an importable `jsonschema` module**, to decide every boundary case
  rather than reporting its schema stage `unsupported`.
- **Optional: `uv`** (or `venv` plus `pip`) to build the SDK bridge environment
  and to install `jsonschema` without touching the system interpreter.
- Source checkouts laid out as in [CONTRIBUTING-SETUP.md](CONTRIBUTING-SETUP.md).
  Paths below are relative to those checkouts.

## Recheck captured output

With the identified Python wheel installed as in the
[quickstart](GETTING_STARTED.md#python-compose-a-runtime-decoder), run this
example. The string stands in for model output your application already holds:

```python
import json
import llmserde

raw = '{"location":"Boston, MA","days":3}'
options = {
    "candidate_selection": "reject_ambiguous",
    "repair_truncation": False,
    "salvage_nested": False,
}
record = {"raw": raw, "options": options,
          "envelope": llmserde.parse_with_report(raw, **options)}
# Serialize only this JSON-valued example; no custom decoder objects are present.
captured = json.loads(json.dumps(record))
replayed = llmserde.parse_with_report(captured["raw"], **captured["options"])
assert json.dumps(replayed, sort_keys=True) == json.dumps(captured["envelope"], sort_keys=True)
assert replayed["report"]["checks"]["schema"] == "not_run"
print(replayed["status"], replayed["report"]["disposition"])

# Keep a changed-policy run separate from the captured result.
incomplete = '{"location":"Boston, MA","days":3'
refused = llmserde.parse_with_report(incomplete, **options)
recovered = llmserde.parse_with_report(incomplete, **{**options, "repair_truncation": True})
assert refused["status"] == "rejected"
assert recovered["report"]["disposition"] == "recovered"
print(refused["status"], recovered["report"]["disposition"])
```

Expected output: `accepted accepted`, then `rejected recovered`. The first
assertion compares the complete JSON result under the same installed parser;
the second part makes the effect of opting into truncation repair visible.
Recovery does not decide whether your application should use the result.

For a durable application record, also retain the exact package artifact or
source revision, report version, effective `report.policy`, and identities of
any decoder, original schema, validator, options and application rules used.
Recheck those additional stages with their own retained inputs and results.
The parser report does not capture the original text for you or contain all
those dependencies. Captured text can contain sensitive data; keep it under
your application's retention and access policy.

Replay means rerunning identified local checks over retained input. It does
not rerun a model, automatically intercept SDK traffic, sandbox a tool, undo an
action or reproduce external side effects. Reports are inspectable records,
not authenticated proofs that the recorded checks ran honestly.

For a shared oracle across implementations, continue with
[the eighteen complete envelopes](#replay-the-acceptance-contract-envelopes).
For original-schema and before-dispatch checks, run
[the MCP host recipe](#run-the-mcp-host-recipe). The provider suites below
exercise separate optional provider-conversion surfaces.

## Replay an AirLLM receiving note

“Eight cartons came on the afternoon truck. Order number to follow.”
Qwen3-4B, running locally through AirLLM, returned
`{"order_ref":"ORDERNUMBERTOFOLLOW","cartons":8}` for this fictional note.
A Python `DeliveryDraft` accepts the proposed string. Replay applies two rules
to the same draft. Presence qualifies it for human confirmation. Looking up
the reference in an example register containing only `00417` sends it for
review. A matching register entry would still need to belong to this delivery.

For launch replay, install the Python wheel built against this core. Run the
command below from the matching core checkout. The script checks for
`acceptance-report/0.1` and prints the installed binding’s identity. With
`--reports` it prints five proposal envelopes and one joined-prompt control.
The two captured generations remain usable offline with Python 3.10+.

The November execution used the replay script at core `a2bd9eaade84`
and a Linux x64 wheel from bindings `933ab37ef20b`. The historical wheel
is outside this public distribution. Its SHA-256 is
`3d992a7d34c4b43fa11dc656426a4a49b523dddbbda75690229d2d615db2f639`.
Its `llmserde.abi3.so` has SHA-256
`c041e9f833fdbe8c5c944207a68de5fe8127f5ac20040bf05bb9b02e326c5f58`.
The wheel came from rehearsal `46316906592`. Use the [public replay script](../examples/airllm_receiving/replay.py) for a new check.

```sh
python3 examples/airllm_receiving/replay.py --reports
```

| Captured generation | Parser | Receiving application |
|---|---|---|
| Twelve cartons for order `00417`, ending in EOS | Typed draft preserves the leading zeros | Ready for human confirmation |
| Eight cartons with an invented reference | Typed draft | Presence check accepts it. The order register sends it for review. |
| No count supplied. Asked to reply `UNKNOWN`, the model returned `{"cartons": "UNKNOWN"}`. | Decoder rejects the string count | Review the reply |
| One token of the twelve-carton reply | Extraction fails | Hold the incomplete generation |
| Sixteen tokens through the closing brace of that reply | Same text, value and complete parser envelope as the EOS case | Hold it. The token budget ended before EOS. |

The application reads the new token IDs and the configured end-of-sequence
(EOS) IDs. LLMSerde receives only the decoded new tokens. Feeding the entire
sequence to the parser in the missing-count case included the prompt's example
order and produced `ambiguous_candidates`. Schema and application rules stay
`not_run` in the parser report. The host owns both the order lookup and the
decision to advance a draft. The prompt requested both a JSON object and a
bare `UNKNOWN` for a missing count. The capture shows the model's response to
those competing instructions. [Historical capture](../examples/airllm_receiving/capture.json) · [Decoder, routing rules and replay checks](../examples/airllm_receiving/replay.py)

**Generation conditions, 30 November 2026.** AirLLM 4.0.1 ran Qwen3-4B BF16
on a Radeon RX 9070 XT using ROCm. PyTorch saw 15.92 GiB of device memory.
The three original weight shards totaled 7.49 GiB. With a 4 GiB allocator
limit, PyTorch reserved at most 1.03 GiB. The 17-token reply, including EOS,
took 50.65 seconds. The allocator figure excludes memory outside PyTorch.
The historical generator requested greedy decoding and the checkpoint's chat
template with thinking disabled. A preliminary run supplied the sixteen-token
cutoff. That particular closing brace depends on the observed generation.
[Generator source](https://github.com/llmserde/llmserde/blob/main/examples/airllm_receiving/generate.py) · [AirLLM release](https://github.com/lyogavin/airllm/releases/tag/v4.0.1) · [Pinned model and tokenizer](https://huggingface.co/Qwen/Qwen3-4B/tree/1cfa9a7208912126459214e8b04321603b3df60c)

**A second GPU run** recorded the exact prompt IDs, the SHA-256 of the three
example scripts and 8,044,982,000 bytes of verified weight files. All five
generated token sequences matched the first run, including the invented
order reference. Replay either capture with the same binding.
[Second capture](../examples/airllm_receiving/verified-run.json) · [Generator source](https://github.com/llmserde/llmserde/blob/main/examples/airllm_receiving/generate.py)

```sh
python3 examples/airllm_receiving/replay.py examples/airllm_receiving/verified-run.json
```

**To make a fresh observation**, use Python 3.11+, AirLLM, GPU-enabled PyTorch
and the pinned local checkpoint. Point `TMPDIR` at a disk with room for roughly
15 GiB of temporary data in addition to the checkpoint. The generator copies
the ten listed input files, verifies the copies and lets AirLLM split those
weights in a separate empty directory. New captures include exact prompt
token IDs. The historical capture retained counts, and the tokenizer can
reconstruct those prompts from the recorded messages. [Generator and settings](../examples/airllm_receiving/generate.py) · [Checkpoint and tokenizer verification](../examples/airllm_receiving/checkpoint.py)

```sh
python3 examples/airllm_receiving/generate.py /path/to/Qwen3-4B new-capture.json
python3 examples/airllm_receiving/replay.py new-capture.json --observe /path/to/Qwen3-4B --reports
```

Use Python 3.11+, the binding and Transformers together for the second command.
It needs only the six tokenizer/configuration files from the checkpoint.
It reconstructs the prompts, checks any saved prompt IDs and decodes the
returned IDs. It also parses the joined prompt and reply as a separate
control. You see every routing decision, including a legitimate answer that
differs from the historical run. To require agreement with the recorded tokens,
text and outcomes, omit `--observe`. The checks establish what the supplied
data says. Authenticating who ran the model requires separate evidence.

## Replay the acceptance contract envelopes

`contract/acceptance-cases.json` holds 18 portable inputs;
`contract/expected-envelopes.json` holds the complete, independently specified
reference report for each one. They are compared across all three language
surfaces at once. Build the CLI and the Node addon, install the matching wheel
into the interpreter you run it with, put Node on PATH, then from the core
checkout:

```sh
python3 scripts/verify-acceptance-parity.py
```

A passing run prints `18 complete envelopes agree across Rust, Python and Node`.
The comparison is of complete envelopes, not selected fields, and it distinguishes
JSON kinds: a boolean never equals a number. Expected envelopes are reviewed
independently and are never regenerated from actual output to make a test pass.

The bindings carry their own installed-artifact smoke checks, run from the
`llmserde-bindings` checkout after its packed artifacts are built:

```sh
node scripts/smoke-node.mjs
python3 scripts/smoke-python.py
```

Each installs the packed artifact into a fresh consumer outside the source tree
and checks the report entry points, a structured rejection and the boundary
cases there.

## Replay the provider corpus

The [current mirrored source record](https://github.com/llmserde/llmserde-conformance/blob/main/SOURCE.json) identifies the provider commit and fixture index digest. The December refresh updates the surface registry and preserves the provider and MCP fixture indexes. [Explore the board](PROVIDER-COMPATIBILITY.md).

The 26 November review used the 30-case index in the generated mirror at
`90a655be7892`. Its source record names providers `fa68a7f96208` and the
SHA-256 of the authoring index. The same commands work from that mirror's
root, an extracted copy, or the matching `llmserde-providers/conformance`
directory. [Mirror source record](https://github.com/llmserde/llmserde-conformance/blob/main/SOURCE.json)

```sh
python3 examples/replay.py --report independent-report.json
python3 examples/validate_report.py independent-report.json
```

The first command prints:

```json
{"fail": 0, "not_run": 0, "pass": 27, "unsupported": 3}
```

and the validator prints `"selected_cases": 30` with no missing cases. The
canonical corpus is **30 cases**; the reference implementation passes 27 and
reports 3 unsupported — the two Google cases and the one native Ollama case.

The negative control is the same run under a stricter question:

```sh
python3 examples/replay.py --require-complete
```

It exits **unsuccessfully, by design**, because three cases are unsupported. A
normal successful exit means a nonempty scoped run without failed assertions; it
does not mean complete-suite conformance.

Report and companion destinations must both be new — existing files, symlinks
and hardlink aliases are refused, and there is no overwrite flag. Choose a new
filename for each run and keep `independent-report.json.execution.json`
alongside the report: it binds the report bytes to the runner, schema and index
identity. It is an execution record, not an attestation.

## Replay the boundary suite

The MCP-boundary suite is a **sibling suite, not part of the corpus**: a corpus
case says what a provider payload means, a boundary case says what a host should
do about a tool call a model proposed. It has its own schema, its own index and
its own count of **9 cases**. From the same conformance root:

```sh
python3 examples/replay.py --suite boundary --require-complete --report boundary-report.json
python3 examples/validate_report.py boundary-report.json --suite boundary
```

With an importable `jsonschema`, the replay prints:

```json
{"fail": 0, "not_run": 0, "pass": 9, "unsupported": 0}
```

Without one, the reference decoder marks the schema stage `unsupported` and the
run prints `{"fail": 0, "not_run": 0, "pass": 3, "unsupported": 6}`. That is a
different fact from deciding a case wrongly: six cases were not decided, not
decided incorrectly.

Two negative controls show the suites cannot stand in for each other. A report
names the index it was produced against, so both of these are refused with
`INVALID: report names a different corpus`:

```sh
python3 examples/validate_report.py boundary-report.json
python3 examples/validate_report.py independent-report.json --suite boundary
```

From the **providers repository root**, the same nine cases are replayed through
the Rust parser and the `jsonschema` crate, so the two implementations are
checked against the cases rather than against each other:

```sh
cargo test --test boundary_tests
```

Passing this suite is **not** MCP conformance. It says that one implementation
reached the same decisions the suite's authors argue for, on nine authored
synthetic cases, and nothing wider.

## Run the MCP host recipe

From `llmserde-client/recipes/mcp-host`:

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

At the 26 November client candidate, `cargo test` runs **33 tests**. The
18 tests in `cases.rs` exercise the ten hashed fixtures, host controls and
protocol assertions. The 15 in `admission.rs` vary refusals, identities and
finish states while counting actual handler calls.
[Public recipe source](https://github.com/llmserde/llmserde-client/tree/main/recipes/mcp-host)

`cargo fetch` needs the network once; after that `cargo test --offline` passes.
Nothing here opens a socket, starts a server, spawns a child process or calls a
model, and `Cargo.lock` is committed.

The November recipe used `rmcp 3.4.0`. The December refresh uses `rmcp 3.13.0`
and passed the same 33 offline tests on Rust 1.88 and stable. Both runs
negotiated MCP revision `2026-07-28` over the in-process transport.

What the fixtures show:

- **Cases 1 and 10** are the only two whose argument text is a strict JSON text —
  case 1 plainly, case 10 with JSON whitespace around the value, which RFC 8259
  permits. Both are admitted, validated against the **original** advertised
  schema, deserialized and dispatched. Across the ten cases `tools/call` reaches
  the server exactly twice, and the test asserts that count alongside a per-case
  expected disposition, so a wrong dispatch cannot be absorbed by a right one.
- **Cases 9, 11, 12 and 13** are the refusals the parser will not make for you.
  Case 9 is prose-wrapped with a trailing comma: the parser *accepts* it, and the
  `NativeStrict` argument profile refuses it at `checks.original_syntax`. Case 11
  isolates the wrapper alone (`non_whitespace_prefix`), case 12 the trailing
  comma alone (`checks.original_syntax`), and case 13 never reaches the profile
  at all, because two complete values are rejected by the parser as
  `ambiguous_candidates`. Each has its own fixture so that a broken check cannot
  hide behind a working one.

## Run the SDK bridge

The bridge replays the seven `openai_chat` cases through an installed **OpenAI
Python 3.10.0**, using its real response parser and stream accumulator. The lock
resolves for CPython 3.12 on Linux x86_64; other environments need their own
reviewed lock and do not inherit this result. From the corpus/distribution root:

```sh
python3.12 -m venv /tmp/llmserde-sdk-consumer
/tmp/llmserde-sdk-consumer/bin/python -m pip install --require-hashes -r examples/openai_sdk/requirements.lock
```

`uv venv /tmp/llmserde-sdk-consumer` followed by
`uv pip install --python /tmp/llmserde-sdk-consumer/bin/python --require-hashes -r examples/openai_sdk/requirements.lock`
produces the same environment. Then the three commands:

```sh
/tmp/llmserde-sdk-consumer/bin/python examples/replay.py --adapter examples/openai_sdk/adapter.py --reporter openai-python@3.10.0 --protocol openai_chat --dependency-lock examples/openai_sdk/requirements.lock --report /tmp/sdk-report.json
python3 examples/validate_report.py /tmp/sdk-report.json --protocol openai_chat --require-complete --execution /tmp/sdk-report.json.execution.json --adapter examples/openai_sdk/adapter.py --dependency-lock examples/openai_sdk/requirements.lock
/tmp/llmserde-sdk-consumer/bin/python examples/openai_sdk/verify.py --out /tmp/sdk-negative-controls
```

The selected result is **7 passes with 23 cases not run**: a complete selected
Chat scope, not a complete 30-case corpus result. `verify.py` observes **seven
calls to the SDK's create method and three calls to its stream finalizer**, then
corrupts the returned SDK objects at those entry points — corrupting
non-streaming SDK content fails four cases, corrupting the accumulated stream
text fails all three stream cases, and corrupting only SDK-returned reasoning
fails both vLLM cases. That is what makes this a test of the SDK rather
than of a new parser wearing its name. Patches are process-local and restored.

The output directory must be new. Initial wheel acquisition uses the network;
replay and verification need none, use a synthetic key and an in-memory
transport, and never dispatch to a network endpoint. This evaluates externally
maintained software; it is not independent adoption, a provider endorsement or a
live OpenAI observation.

## Inspect a projection report

`normalize_for_constrained_output_with_report` runs the constrained-output
projection and returns the structural diff against the original schema, without
compiling a grammar. Against `llmserde-jsonschema` 0.1.0:

```rust
use llmserde_jsonschema::{normalize_for_constrained_output_with_report, NormalizeBudget};

let original = serde_json::json!({
    "title": "ForecastArgs",
    "type": "object",
    "properties": {
        "location": {"type": "string", "minLength": 1},
        "days": {"type": "integer", "minimum": 1, "maximum": 14}
    },
    "required": ["location", "days"]
});
let report = normalize_for_constrained_output_with_report(original.clone(), NormalizeBudget::default())?;
for issue in &report.issues {
    println!("{:?} {} {} {:?}", issue.scope, issue.pointer, issue.code, issue.effect);
}
```

prints exactly two issues:

```text
InputSchema /title normalizer_keyword_removed AnnotationOmitted
InputSchema /additionalProperties object_sealed Strengthened
```

`report.schema` is what you send to a provider; `original` is what you keep for
instance validation. Note what is **not** reported: `maximum: 14` survives the
projection byte-identically, so the report says nothing about whether a provider
told `strict: true` will actually refuse `days: 30`. The report diffs schemas. It
is not validation, and it describes llmserde's normalizer rather than any
vendor's enforcement. `required` is compared as a set, so the normalizer's sorted
rewrite of `required` is not reported as a change.

## Measure the cost

From the core checkout:

```sh
cargo bench --bench core_benchmarks -- cost/
```

This compares `serde_json::from_str`, `parse_llm_json`, `parse_with_report` and
`jsonschema` original-schema validation on matched clean, messy and ambiguous
inputs. Criterion output lands under `target/criterion`. Absolute numbers are
hardware-dependent: the recorded medians, the machine identity and the claim
limits are in [BENCHMARKS.md](BENCHMARKS.md), and the fast `serde_json` rows on
messy input are fast because they fail immediately, not because they did
equivalent work.

## What passing does and does not establish

A full pass means the source at these revisions does what its own documentation
says, on the inputs recorded here, on the machine you ran it on. The corpus
replay establishes that 27 of 30 vendor-derived payloads are interpreted as their
independently written expectations require, and names the other three as
unsupported rather than hiding them. The boundary suite and the MCP host recipe
establish that one implementation reaches nine, respectively ten, recorded
decisions about tool-call admission. The SDK bridge establishes that an
externally maintained SDK, not a stand-in, produced the observations for the seven
Chat cases. The contract replay establishes that Rust, Python and Node emit
structurally equivalent acceptance envelopes for the same eighteen inputs,
with JSON-kind-aware comparison; serialized byte equality is not required.

None of it is a live-provider result: every fixture here is a recorded or
synthetic payload, and no command on this page contacts a model. A fixture cannot
prove that a deployment honours a guarantee its payload format cannot even
express. Passing the boundary suite is not MCP conformance, passing the corpus is
not complete vendor API coverage, and a projection report is not schema
validation. Parser acceptance, original-schema validation and provider completion
stay three separate claims — see
[SCHEMA-GUARANTEES.md](SCHEMA-GUARANTEES.md). Registry installation and
cross-platform installs are not established by anything here; they are performed
and recorded on release day in [LAUNCH.md](LAUNCH.md).
