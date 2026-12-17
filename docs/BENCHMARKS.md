# Benchmarks

`llmserde` tracks four performance surfaces:

1. Sanitizer throughput on clean and messy model output.
2. Canonical-to-provider conversion overhead on the hot request/response path.
3. Stream decode + accumulate overhead on the canonical SSE pipeline.
4. Service-backed stress workloads for real providers and local provider/model pairings.

Absolute numbers are hardware-dependent, so the benchmark suite is treated as a reproducible workload definition rather than a fixed leaderboard checked into git.

The library's default feature set is empty. The benchmark target separately
uses a provider dev-dependency and includes its OpenAI, llama.cpp, Anthropic,
Google, Mistral and Ollama conversion workloads even without `--all-features`.
That benchmark graph is not the dependency graph of a parsing-only consumer.

## Current Suite

| Benchmark | What it measures | Why it matters |
|---|---|---|
| `sanitize/parse_clean_json` | Baseline parse cost on already-valid JSON | Detects accidental overhead added to the happy path |
| `sanitize/parse_messy_json` | End-to-end extraction, normalization, and parse on realistic LLM output | Measures the main reason this crate exists |
| `convert/openai_request` | Canonical OpenAI request conversion | Baseline clone / serialization prep cost |
| `convert/llama_cpp_request` | llama.cpp typed request conversion | Measures the overhead of typed compatibility logic |
| `convert/llama_cpp_response` | llama.cpp typed response -> canonical response conversion | Keeps typed extras from regressing the canonical path |
| `convert/anthropic_request` | Anthropic Messages request conversion | Exercises system extraction, tool mapping, and block allocation |
| `convert/anthropic_response` | Anthropic response -> canonical response conversion | Measures content-block flattening and tool-call extraction |
| `convert/google_request` | Gemini request conversion | Exercises role remapping, tool config wiring, and response schema mapping |
| `convert/google_response` | Gemini response -> canonical response conversion | Measures candidate / part flattening on the native wire format |
| `convert/mistral_request` | Mistral request conversion | Keeps the thin OpenAI-compatible hosted path honest |
| `convert/mistral_response` | Mistral response -> canonical response conversion | Baseline hosted-compatible response path |
| `convert/ollama_request` | Ollama typed request conversion | Measures `think` promotion and local-runtime request wrapping |
| `convert/ollama_response` | Ollama response -> canonical response conversion | Baseline local pass-through response path |
| `stream/openai_decode_accumulate` | SSE event assembly + OpenAI-compatible decode + accumulation | Measures the full recommended streaming path on true deltas |
| `stream/google_delta_decode_accumulate` | SSE event assembly + Google chunk conversion + accumulation | Measures the canonicalization cost of Gemini's envelope-per-chunk stream |
| `cost/<input>/baseline_serde_json_value` | `serde_json::from_str::<Value>` on the raw text | The strict-parser floor a report-returning path is compared against |
| `cost/<input>/parse_llm_json_value` | `parse_llm_json::<Value>` (value only, no report) | Cost of extraction + normalization without evidence construction |
| `cost/<input>/parse_with_report_value` | `parse_with_report::<Value>` | Cost of the recommended evidence-carrying path |
| `cost/schema/jsonschema_compile` | Compiling the original schema with `jsonschema` | Schema compilation is a one-time cost, kept separate from validation |
| `cost/<input>/jsonschema_validate_cached` | Validating the accepted value against a pre-compiled `jsonschema` validator | Original-schema validation cost, separate from parsing |

`<input>` is one of `small_valid` (~100 B), `medium_valid` (~10 KB), `small_messy`
and `medium_messy` (the same two objects wrapped in prose with a trailing
comma), and `ambiguous` (two top-level candidates; rejected before a value
exists, so it has no `jsonschema_validate_cached` case). See the
"Scoped cost record" section below for numbers, machine identity and claim
limits.

## How To Run

```bash
cargo bench --bench core_benchmarks
cargo bench --bench core_benchmarks --all-features
cargo bench --bench live_stress --all-features -- --list
```

The first command runs the benchmark suite. The second additionally enables all
core feature paths; both include the provider conversion workloads above.

The third command lists the long-running live stress cases. These are not Criterion microbenchmarks; they are service-backed workloads organized by provider and, for local backends, by provider/model coupling.

The runner also accepts grouped aliases. `hosted` expands to the currently supported hosted cases, and `local` expands to the local OpenAI-compatible servers plus the Ollama model matrix enabled by the current build. Duplicate selections are deduplicated before execution.

Examples:

```bash
cargo bench --bench live_stress --all-features -- hosted
cargo bench --bench live_stress --all-features -- local
cargo bench --bench live_stress --all-features -- hosted ollama:mistral
```

Criterion output is written under `target/criterion`.

To compare a local change against a saved baseline:

```bash
cargo bench --bench core_benchmarks -- --save-baseline main
cargo bench --bench core_benchmarks -- --baseline main
```

## Benchmark Policy

- Prefer relative comparisons over absolute wall-clock claims.
- Publish the Rust version, CPU, and command line with any benchmark numbers.
- Keep the benchmark inputs small enough to run locally, but realistic enough to catch behavioral regressions.
- Keep ignored smoke and compatibility coverage in `tests/`.
- Keep long-running provider stress workloads in `benches/live_stress.rs`, organized by provider and local provider/model pairing.
- Keep Criterion focused on crate-local CPU work.

## Scoped cost record

One machine, one run. No cross-environment claim follows from these numbers,
and binding overhead (Python, Node) is **not** measured here — this is the
Rust core only. Criterion's `[low high]` confidence band collapses to a single
median-ish point estimate below; see the raw Criterion output under
`target/criterion` for the full interval and outlier counts.

**Machine identity**

| | |
|---|---|
| `rustc --version` | `rustc 1.98.1` |
| `cargo --version` | `cargo 1.98.1` |
| CPU | AMD Ryzen 9 7900 12-Core Processor |
| Kernel | Linux 7.0.0-31-generic |

**Command**

```bash
cargo bench --bench core_benchmarks -- cost/
```

**Input sizes (bytes), as generated by the bench**

| Input | Bytes |
|---|---|
| `small_valid` | 101 |
| `medium_valid` | 9238 |
| `small_messy` (small_valid, prose + fence + trailing comma) | 191 |
| `medium_messy` (medium_valid, prose + fence + trailing comma) | 9328 |
| `ambiguous` (two candidates) | 57 |

**Per-input medians (Criterion point estimate)**

| Input | `serde_json::from_str::<Value>` | `parse_llm_json::<Value>` | `parse_with_report::<Value>` | `jsonschema` validate (cached) |
|---|---|---|---|---|
| `small_valid` | 702.78 ns | 1.2942 µs | 6.2629 µs | 65.912 ns |
| `medium_valid` | 2.0764 µs | 21.672 µs | 26.959 µs | 101.64 ns |
| `small_messy` | 22.669 ns (fails immediately: fence/prose is not valid JSON) | 2.6093 µs | 7.1037 µs | 55.161 ns |
| `medium_messy` | 31.883 ns (fails immediately) | 12.570 µs | 30.589 µs | 101.62 ns |
| `ambiguous` | 168.93 ns (parses the first object, then fails on trailing data) | 312.38 ns (fails at extraction: two candidates) | 2.9822 µs (rejected: `ambiguous_candidates`/`selection`) | not applicable — rejected before a value exists |

`jsonschema` schema compilation (`cost/schema/jsonschema_compile`, measured
once, separate from validation): 8.4054 µs.

**What this does and does not show**

- The `serde_json` baseline numbers on `*_messy` and `ambiguous` rows are
  fast because they fail fast, not because they did equivalent work: a
  strict parser that rejects prose/fences/trailing-commas/multiple-values
  outright is answering a different, narrower question than the sanitizer.
  Comparing wall-clock time across rows with different accept/reject
  outcomes is not a comparison of equivalent work.
- `parse_with_report` costs more than `parse_llm_json` on every accepted
  input (roughly 2–5x here) because it additionally re-checks original vs.
  effective syntax, records selection/transformation spans, and builds a
  serializable envelope. That is the price of the evidence, not overhead
  that could be removed while keeping the report.
- `jsonschema` validation against a pre-compiled validator is cheap relative
  to parsing (tens to ~100 ns here) and compilation is a one-time several-µs
  cost; both are independent of whether the parser normalized anything.
- These are cold-process-warm-loop microbenchmarks on one machine on one
  run. No claim is made about other hardware, other input shapes, other
  Rust versions, cross-run variance, or the cost of the Python/Node
  bindings, which are not exercised by this bench at all.
