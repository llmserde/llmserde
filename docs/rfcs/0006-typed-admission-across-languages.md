# RFC 0006: Typed admission across languages via a C ABI

- Status: **draft proposal, open for community review**. No C ABI, C header or C-ABI library artifact ships. Rust, Python and Node integrations exist; the Python and Node runtime-decoder recipes are separate from this proposal.
- Date: September 15, 2026.
- Launch relationship: not a prerequisite for 0.1.0. October 1, 2026 was a planned date, not a publication record.

## Summary

llmserde brings supplied model output into an application's own types, in process, with inspectable parsing evidence. Rust uses Serde deserialization; Python and Node compose runtime decoders around the same Rust core. This repository does not yet provide in-process bindings for other languages.

This RFC proposes one C ABI over the existing Rust core, exposing text in and the versioned acceptance envelope out. C++, Zig, Java, Go, C# and Swift are possible consumers, not a promised support matrix. The typed step stays in the consumer's language. Sharing parsing policy does not make native type, numeric or validation semantics identical across languages.

No gateway, service or sidecar is proposed. That is the shape this project exists to avoid.

## Decision status and feedback

Launch the existing, verified surfaces without waiting for every language. This
draft gives future users something concrete to challenge; it is not an accepted
ABI design, a delivery commitment or a requirement that the maintainer build
every integration. The first consumers, packaging and maintenance ownership
should follow real application needs and contributor feedback.

The current recommendation is to reuse one Rust core rather than maintain a
second parser. A Zig or C++ binding would improve access to that core; it would
not itself demonstrate a performance gain. Neither a Rust-to-Zig rewrite nor
language-specific parser implementations are proposed for 0.1.0. Community
feedback can change the design through the [RFC process](README.md#process);
merging this draft does not accept it.

A useful response describes an application that cannot use today's surfaces,
its language and deployment targets, linking or sandbox constraints, its type
decoder and numeric requirements, and whether someone can test or maintain a
small integration. A minimal example or a measured bottleneck is more useful
than a language popularity ranking. No implementation is required to contribute
that feedback. Do not include private prompts, credentials or user data.

## Problem

Three facts make the gap concrete.

1. The core's value is in-process typed admission with an inspectable report. A consumer that has to run a Python process or a proxy to reach it has lost the in-process property before starting.
2. The acceptance report is already a versioned JSON contract with a schema and golden envelopes: `contract/acceptance-report.schema.json`, `contract/expected-envelopes.json`, `contract/acceptance-cases.json`. Other languages can read those documents or consume CLI output today; the missing surface is a supported in-process foreign-function interface.
3. Separately maintained bindings add toolchains and packaging obligations. Existing PyO3 and napi bindings serve Python and Node. A shared C ABI is one way to reuse the core for additional languages without duplicating parser policy; target support and maintenance cost still need evidence.

## Proposal

### 1. One `llmserde-ffi` crate, `cdylib` and `staticlib`

A proposed crate in the bindings repository beside `python/` and `node/`, depending on the parsing core with provider defaults disabled. The following is an illustrative interface, not a compilable header or a stable API:

```text
llmserde_version() -> const char*
llmserde_parse_with_report(text, text_len, config_json, config_len, out_envelope, out_len) -> status
llmserde_find_incomplete_reason(text, text_len) -> enum { complete, unclosed_string, unclosed_delimiters }
llmserde_sanitize(text, text_len, repair_truncation, out_text, out_len) -> status
llmserde_free(ptr)
```

The proposed configuration format is JSON corresponding to `report.policy`; its supported fields and versioning need review. The result would use the `acceptance-report/0.1` contract, with structural equivalence as defined below, not a promise of identical serialization bytes. Library-owned result buffers must be freed by the library. Recoverable Rust panics must not unwind into the caller; panic strategy, allocation failure and error reporting need an explicit design. A generated, reviewed header is proposed. Buffer ownership, invalid input, concurrency and resource limits need ABI-specific tests in addition to envelope replay.

### 2. Conformance is envelope replay, not a new test suite

Parser-envelope conformance would reuse `contract/acceptance-cases.json` and `contract/expected-envelopes.json`: object member order immaterial, array order retained, strings compared exactly, booleans distinct from numbers. Conformance is not a canonical byte serialization; whitespace and member order are not envelope semantics. Python and Node already replay these fixtures. No new fixture format is proposed. Passing those cases would not establish ABI memory safety, complete input coverage or native type parity; boundary and platform tests remain necessary.

### 3. Typed admission stays in the consumer's language

The proposed adoption gate starts with standalone recipes; a maintained language package would require at least two independent consumers and an identified maintainer. That gate and the choice of languages remain open for review. These are possible integration shapes, not implemented APIs:

| Language | Foreign call | Typed step on the accepted value | Recorded as |
|---|---|---|---|
| C++ | direct header include | `nlohmann::json` or equivalent to a struct | `application_type` in the consumer's record |
| Zig | C-compatible foreign call | caller-selected JSON decoding into an application type | same |
| Java | Panama foreign function API or JNI | Jackson or equivalent to a record | same |
| Go | cgo | `encoding/json` to a struct | same |
| C# | P/Invoke | `System.Text.Json` to a record | same |

The parser envelope is never edited by the recipe. `checks.schema` and `checks.application_type` inside it stay `not_run`; the consumer's own record carries the typed outcome, following the separation in RFC 0005.

Implementation note: this proposed ABI recipe is distinct from the existing Python and Node callback APIs. Those bindings compose the runtime decoder before returning an envelope and record its outcome as `checks.application_type` inside that report, as described in RFC 0004. The Pydantic and Zod recipes retain that returned envelope and record their final application decision separately. This clarification changes neither the proposed ABI policy nor the existing callback contract.

### 4. Schema stays the consumer's

The ABI does not generate schemas for other languages' types. A C++ or Java consumer brings its own schema or hand-writes one; validation against it is the consumer's step. Tools that generate types from JSON Schema already exist and are not duplicated here.

## What this breaks

No change to the existing Rust, Python or Node APIs is proposed. The ABI would be a new artifact with its own compatibility policy. Two consumers replaying envelopes on two platforms are proposed minimum evidence before considering stabilization, not automatic proof that the boundary is ready.

## Alternatives

**A WebAssembly build of the core.** A possible alternative or complement for consumers whose deployment cannot load a native library. Runtime, packaging and host constraints should decide whether it comes before or after a C ABI. No Wasm artifact or delivery order is committed here.

**Native bindings per language.** Not the preferred default for expansion because each adds a maintenance surface, but the existing Python and Node bindings show that ecosystem-specific integration can be useful. A concrete consumer may justify one.

**A service or gateway.** Outside this proposal's in-process objective. Applications may choose their own service architecture, but no hosted dependency is needed to parse supplied text.

**A second parser in Zig or C++.** Not proposed for launch. An independent implementation could test the portability of the contract, but would also need to maintain candidate selection, recovery, numeric policy, limits and report semantics. A binding does not require that duplication. A rewrite should not be justified by an unmeasured assumption that a language is faster.

**Do nothing; the report is JSON, consumers can shell out to the CLI.** Possible for scripts, and `llmserde batch` already serves that path. It is not in-process typed admission.

## Performance evidence

No Zig-versus-Rust performance comparison has been established. Start with a
real workload and identified source revision; separate parsing, report
construction, boundary copies, envelope serialization, native decoding and
schema validation. Include clean, messy, ambiguous and near-limit inputs with
the same policies and outcomes. A faster rejection is not equivalent work to
an accepted value with a report. Use the existing [benchmark methodology](../BENCHMARK_METHODOLOGY.md)
and [scoped Rust measurements](../BENCHMARKS.md), whose results are not a
cross-language comparison or a current-version speed guarantee. Profile before
choosing an optimization or a new implementation language.

## Claim gates

| Stage | Deliverable | Claim permitted |
|---|---|---|
| This proposal | RFC and site row | A C ABI is proposed |
| Header and library | `llmserde-ffi` with generated header, envelope replay passing on Linux x86_64 | An unstable C ABI exists for one platform |
| Two recipes | Two languages replaying envelopes and admitting a typed value, hash-pinned toolchains | Typed admission demonstrated in those two languages |
| Distribution | Prebuilt libraries per platform, published with checksums | Available at the evidenced scope |

## Unresolved

Error and status code vocabulary; buffer ownership and lifetime; panic/allocation-failure behavior; thread safety; configuration and ABI versioning; encoding and input limits; static versus dynamic linking; supported platforms; whether a C ABI or Wasm best serves the first consumers; and who will test and maintain each integration. C++, Zig and the other languages above are candidates, not a selected implementation queue.
