# RFC 0005: llmserde at the MCP model boundary

- Status: **draft; minimal recipe stage reached**. One Rust host recipe exists: [`llmserde-client/recipes/mcp-host`](https://github.com/llmserde/llmserde-client/tree/main/recipes/mcp-host), exercised offline with `rmcp 3.13.0` at protocol revision `2026-07-28`. No MCP adapter, published MCP package, MCP conformance result, or evidence about any other SDK, revision, provider or transport is established by this RFC.
- Date: September 15, 2026.
- Protocol baseline: MCP `2026-07-28`; older revisions require separately identified compatibility tests.
- Launch relationship: an additive integration direction for the October 1, 2026 target, not a new prerequisite for the standalone release.

## Summary

**MCP connects applications to tools and context. llmserde makes the acceptance of model-generated values inspectable.** These responsibilities complement one another; neither replaces the other.

Keep llmserde independently useful for ordinary model output. Add recipes, and then an optional adapter if the recipes demonstrate a shared need, for the model-data boundaries inside MCP hosts and model-backed MCP servers. Keep MCP messages strict, preserve original schemas, refuse execution from incomplete or recovered proposals by default, and retain evidence without presenting it as authorization.

This is a project RFC, not an MCP specification extension, endorsement, certification, or claim of current end-to-end MCP support.

## Why this boundary matters to the project

Provider APIs offer strict modes, native schemas and SDK-specific tool-call objects. An MCP host may use several providers, and a model-backed MCP server may call a model internally. When response interpretation is distributed across those integrations, applications can accumulate inconsistent parsing and acceptance behavior. A shared, explicit policy can make differences easier to test and reduce repeated integration decisions. The project's aim is to keep that policy provider-neutral, inspectable and replayable: parsing that runs offline on text the application already holds, a versioned acceptance contract, and fixtures any implementation can check. MCP is one concrete setting where provider semantics, runtime-discovered schemas and an execution decision meet, not the only reason to use llmserde.

This is a statement of intent, not of standing. Nothing in this RFC makes llmserde an MCP standard, a reference implementation, or an achieved community position. The aim is served by narrow claims with evidence; the claim gates below exist to protect it.

## Problem

An MCP deployment contains boundaries with different contracts:

1. An LLM produces text or proposed function arguments. Syntax, completion, interpretation and recovery may need inspection.
2. A host and server exchange MCP messages. These are protocol data, not prose to repair.
3. Applications validate arguments and results, enforce domain rules, authorize access, and decide whether to execute an operation.

A parser returning a value does not establish all three contracts. A valid JSON-RPC envelope does not establish that model-generated content is complete, matches the original tool schema, or is authorized. Conversely, an ordinary deterministic MCP tool returning valid structured data may need only its SDK and a validator, with no llmserde parser at all.

## Existing foundations and gaps

The [acceptance contract](0004-acceptance-report.md) already distinguishes parser acceptance, explicit recovery, unrun checks and unknown preservation. The [architecture](../ARCHITECTURE.md) separates parsing, provider conversion and model HTTP transport.

| Foundation | Reuse in an MCP application | Limit that remains |
|---|---|---|
| Core report-returning parser | Inspect model text and raw generated argument strings | Not a JSON-RPC validator, authorization engine, or provider-completion check |
| Python and Node parsing bindings | Compose with an existing MCP SDK and runtime decoder | These bindings do not expose provider clients or an MCP client/server |
| Provider tool definitions and calls | Project discovered tools into supported model APIs and retain provider call identity | Canonical function types are not a complete MCP tool/result representation |
| Schema utilities | Generate schemas for owned Rust application types; explicitly prepare provider-facing projections | Provider normalization can strengthen or weaken constraints; it is not runtime validation of discovered MCP schemas |
| Provider/client stream handling | Retain model completion, refusal and terminal-error evidence | Not MCP Streamable HTTP, MCP lifecycle handling, or a tool executor |
| Portable fixtures and reports | An existing pattern for independently replayable boundary tests | Existing provider cases are not MCP interoperability evidence |

The inspected canonical `FunctionDef` holds name, description, parameters and a provider strictness flag. It has no complete representation of MCP output schemas, annotations, content blocks or protocol metadata. A new integration must not pretend that copying a tool into this type preserves the entire MCP contract.

The parsing report does not run schema validation or application rules. Separate APIs and application validators must retain their own results rather than changing the upstream parser report to claim checks it did not perform. See [schema guarantees](../SCHEMA-GUARANTEES.md).

## Protocol version basis

The official specification's current stable target as of the date above is [MCP 2026-07-28](https://modelcontextprotocol.io/specification/2026-07-28). Important differences from older integration examples include:

- Structured tool results can contain any JSON value, including arrays, scalar values and null. Do not impose an object-only result representation on this revision.
- JSON Schema defaults to Draft 2020-12 when `$schema` is absent. Unsupported dialects and unresolved references require explicit handling; provider schema subsets are not the MCP schema contract.
- The protocol uses self-contained requests with per-request version/capability metadata. Results distinguish `complete` from `input_required`; intermediate results are not completed tool outputs.
- SDK negotiation detail observed with `rmcp 3.4.0`: its legacy `initialize` handshake only reaches `2025-11-25`; `2026-07-28` is negotiated through the stateless `server/discover` path with per-request metadata. A recipe that reports `2026-07-28` must show which path it used.
- Sampling is deprecated in this revision. New implementations should integrate directly with provider APIs rather than build a new sampling dependency. A compatibility bridge for existing sampling deployments is a separate, lower-priority proposal.
- Streamable HTTP no longer uses SSE event IDs or `Last-Event-ID` for resumability. Generic SSE parsing is not sufficient to implement its request and failure semantics.

These details belong to the MCP SDK. The adapter records the actual protocol/SDK revision rather than inventing a universal `MCP supported` flag. References: [key changes](https://modelcontextprotocol.io/specification/2026-07-28/changelog), [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools), [schema and metadata rules](https://modelcontextprotocol.io/specification/2026-07-28/basic), [sampling](https://modelcontextprotocol.io/specification/2026-07-28/client/sampling), and [Streamable HTTP](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http).

## Proposal

### 1. Put the integration beside the core, not inside its transport

Start with application recipes using an existing MCP SDK. Extract repeated boundary logic into an optional adapter, provisionally named `llmserde-mcp`, only after its public API and fixtures are reviewed. That name denotes a proposed component, not an available dependency.

The adapter may depend on the parsing core and optionally provider conversion. SDK-specific bindings belong in optional features or example packages. It must not make MCP, model HTTP, an async runtime, or agent orchestration a mandatory dependency of offline parsing. Python and TypeScript recipes should keep their existing SDKs and parsing bindings rather than imply that Rust provider clients are already exposed through those bindings.

MCP discovery, version handling, transports, authentication, subscriptions, cancellation and multi-round-trip control flow remain in the MCP SDK and host. Application authorization, retries, idempotency and execution remain outside llmserde. No MCP wire-protocol change is required.

### 2. Support two primary application flows

**Host-side proposed tool arguments**

```text
MCP SDK discovers tool and retains its original contract
  -> explicit, reported projection into the chosen model API
  -> provider emits a completed tool-call proposal
  -> inspect original argument text when available
  -> validate the uncoerced value against the original MCP inputSchema
  -> application decoding, domain checks and authorization
  -> MCP SDK sends tools/call
```

The useful addition is not executing tools. It is making the decision before execution inspectable: which server/tool contract was used, whether arguments were complete, what was normalized, what was refused, and which checks actually ran.

This flow contributes most when the provider supplies argument text or a streamed sequence of partial JSON, where completion and candidate selection are real questions. When an SDK supplies only an already decoded object, apply the decoded-value rule in section 4 and validate that object directly.

**Model-backed MCP server output**

```text
MCP SDK receives a valid, authorized tool request
  -> existing model SDK or optional llmserde-client calls the provider
  -> retain successful terminal state and refusal/error evidence
  -> llmserde parses selected model output and retains its full envelope
  -> separate validator checks the original tool outputSchema
  -> application checks the result
  -> MCP SDK returns structuredContent
```

MCP `structuredContent` is server-produced JSON, not itself a constrained-generation feature. A model-backed server may use constrained generation internally, but still validates the actual result against its original output contract. A deterministic server with an already valid typed result does not need an extra text-repair stage.

A secondary client-side recipe can validate received `structuredContent`. Prefer that structured value over reparsing a text duplicate. If a legacy tool intentionally returns model-generated JSON in a text block, parsing that particular block is an explicit content-processing policy, not protocol repair. Do not concatenate multiple blocks, parse image/audio content as JSON, fetch resource links automatically, or turn an `isError` result into success.

### 3. Preserve the original MCP contract

Keep the SDK-native tool descriptor and result alongside any provider projection. The retained contract includes original input/output schemas, metadata, annotations, unknown fields and content-block identity. Unsupported content must be preserved or explicitly refused, not silently flattened into chat text.

Tool schemas are discovered at runtime. Rust type-derived schema generation alone cannot handle that boundary. A runtime validator supporting the advertised dialect is needed, with schema validity checks and bounded resource use.

Provider projection must retain the original schema and describe any refused or approximated features. In particular, never replace the MCP schema with `normalize_for_constrained_output` output. That function can seal objects, change required properties and remove or rewrite constraints. A provider's strictness setting is not evidence that the original MCP schema was enforced. A provider-incompatible tool should be explicitly excluded or use an explicit approximation policy, followed by original-schema validation before invocation.

Use a host-controlled binding between the model-visible name and the actual server/tool identity. Tool names can collide across servers. Keep provider tool-call identifiers separate from MCP JSON-RPC request identifiers. Discovery changes, cache expiry, schema changes and authorization-context changes must invalidate affected bindings; a generated name must not select an arbitrary server.

Schemas must not trigger automatic network `$ref` retrieval. Unresolved references are errors, not permission to accept anything. Bound input bytes, nesting, schema complexity, compilation and validation work, and diagnostic sizes. Do not strip transport-relevant schema annotations such as `x-mcp-header` from the retained MCP descriptor; their protocol enforcement remains the SDK's responsibility.

### 4. Define an execution-boundary profile

The following is a **proposed adapter policy**, not a claim that `ParseConfig::new()` implements an MCP-specific mode today.

Before dispatching a model-proposed tool call, the integration should require:

- Completed provider tool-call identity and argument assembly, without refusal, terminal failure or truncation. A syntactically complete prefix is not a completed generation.
- Exactly one selected proposal; ambiguity rejection, duplicate-key rejection and the documented numeric policy. Truncation repair, nested salvage and JSON5 remain disabled for execution by default.
- Whole-input strict JSON for native argument text by default. A separately enabled text-extraction/normalization policy may accept wrappers or trailing commas with evidence; parser acceptance alone must not silently enable this execution policy. The core parser has no strict profile: `ParseConfig::new()` still extracts a candidate from surrounding text and normalizes syntax. The recipe therefore enforces strictness from the report's own evidence as a host `ArgumentProfile`: `NativeStrict` (default) requires `checks.original_syntax == passed`, permits only JSON-defined whitespace (space, tab, CR, LF) outside `selection.input_span` so that an `extract_candidate` operation is acceptable exactly when the surrounding bytes are that whitespace, refuses `syntax_normalization` and every other or unknown operation code by allowlist, and refuses reports whose `contract_version` it does not know; `TextAdmission` lifts the whole-input requirements for model prose. Accepting JSON whitespace is implementing the JSON grammar, not relaxing it. Note that `outcome.was_extracted` records fenced-block extraction only and does not witness a bare prose wrapper; the operations list and span do.
- Validation of the original value against the bound tool's original schema, before a decoder can drop fields, supply defaults or coerce types. Any transformed value intended for execution must itself be revalidated and recorded.
- A separate application decision for domain constraints and authorization. Structurally valid arguments never establish permission to execute.

The existing safe-integer/binary64-fraction policy is an llmserde acceptance restriction, not a universal MCP numeric guarantee. It can reject otherwise schema-valid numbers; exact decimal quantities and opaque identifiers may need validated strings or a future explicit numeric profile. Never silently round or stringify identifiers to make a call pass.

When an SDK supplies an already decoded JSON value, validate that value directly. Re-serialization cannot recover original duplicate keys, number spelling, source spans or lost fields. Record that source evidence is unavailable instead of fabricating a raw-text parse history. An acceptance report's unknown preservation must remain unknown.

Recovered values can remain useful for inspection or explicitly reviewed workflows. Their recovered disposition must survive downstream refusal, serialization and display. They must not automatically cross an action boundary.

### 5. Compose evidence without changing MCP results

Keep the full parser acceptance or rejection envelope locally, alongside separate records for provider completion, original-schema validation, application checks and the final dispatch decision. Record tool binding, schema identity, validator configuration and tested protocol/SDK versions in the integration record. A rejected parse has no executable value.

Do not mutate an upstream report to make its `schema: not_run` or unavailable provider evidence look verified. Do not insert an acceptance envelope into `structuredContent` when that changes the advertised output schema. If a tool deliberately returns an envelope as its application result, its output schema must explicitly describe it.

An optional, bounded, redacted summary may be carried in application metadata under a project-controlled key such as `org.llmserde/acceptance`. This is a proposed convention, not an MCP-standard field. It requires an explicit disclosure policy and peer interoperability tests. Metadata is not automatically confidential, authenticated evidence, or visible to the model in every host. Keep raw prompts, credentials, personal data and the full value-bearing envelope out of ordinary diagnostics.

Reports explain a parsing decision; they do not prevent prompt injection, authenticate the reporter, prove factual truth, or authorize an action. Untrusted tool descriptions and content remain untrusted even when their JSON is valid.

## Open-source evidence surface

Publish portable MCP-boundary fixtures with independently specified expected decisions. Other MCP implementations should be able to replay them without adopting llmserde, using ordinary JSON plus a documented harness contract.

Keep this evidence distinct from the existing provider corpus. Author each case once; do not create a second handwritten mirror. Record protocol revision, SDK/validator versions, policy, origin of each payload, expected retained fields and explicit unsupported cases. Name synthetic adversarial cases as synthetic rather than vendor captures.

Initial cases should cover clean arguments; duplicate and escaped duplicate keys; competing candidates; truncation and unsuccessful generation; schema constraints lost by provider projection; unresolved references and resource limits; same-name tools on different servers; expired bindings; preservation of tool errors and content blocks; decoded-value evidence limits; and array, scalar and null structured results for MCP 2026-07-28. Include an `input_required` result that must not be mistaken for completion.

An independent replay must contain negative controls and fail on missing, unsupported or unexecuted required cases. Passing selected boundary fixtures is not full MCP conformance, complete schema support, live-provider verification or whole-payload preservation.

## October 1 scope and claim gates

| Stage | Deliverable | Claim permitted after its evidence exists |
|---|---|---|
| This proposal | RFC plus discoverable home/ecosystem explanation | Proposed integration for MCP applications; existing independently usable primitives |
| Minimal recipe (reached) | One SDK-pinned, offline-replayable host or model-backed-server example with an actual SDK exchange and positive/negative assertions. Delivered: the Rust host recipe above, ten cases, three policy-flip controls, one Rust type as the tool contract at both ends | That identified recipe was exercised with `rmcp 3.13.0` / `2026-07-28`; nothing wider |
| Reusable adapter | Reviewed optional API, original-schema validation, policy and preservation tests, independent consumer | Experimental MCP boundary adapter for the documented subset |
| Distribution | Installed artifacts, supported-target execution, owner clearance and public availability verification | Publicly available integration at the evidenced scope |

Distinguish three surfaces when deciding scope. The adoption surface grows when more people can solve a concrete problem with a small integration. The contribution surface grows when more people can add fixtures, adapters, documentation or independent validation. The maintenance surface grows with every behavior that must stay correct, compatible, documented and supported. The first two are worth expanding; the third is a cost to manage. One recipe expands the first two by a bounded case. A general adapter expands the third before its need is shown.

Do not postpone the standalone parser release to build a complete MCP stack. October 1, 2026 was the original target, not a publication record. The narrow recipe remains additive; current release evidence is governed by the [launch record](../LAUNCH.md), and this RFC closes none of those gates.

Expand useful adoption paths, not unsupported compatibility checkmarks. No project-wide `MCP compliant`, automatic safety, universal provider support or performance claim follows from this document. Keep the standalone message: **typed values with inspectable acceptance evidence; keep your existing SDK**.

## What this breaks

This documentation-only proposal changes no runtime API, dependency graph, package version or acceptance-report/0.1 envelope. A future adapter is opt-in.

The proposed execution profile is intentionally stricter than permissive parsing: it can refuse normalized, recovered, numerically unsupported or schema-invalid values that another application chooses to display. Schemas unsupported by a provider must no longer disappear silently during projection. Existing native MCP results must not be rewrapped or narrowed to objects without an explicit application contract.

## Alternatives

**Do nothing beyond generic parsing.** This keeps the smallest scope but leaves repeated host/server boundary decisions undocumented. A recipe is a low-cost way to test whether the integration deserves a shared adapter.

**Make llmserde a complete MCP SDK or agent framework.** Rejected: transport, authorization and orchestration would duplicate other projects and weaken independently usable parsing.

**Expose only a JSON-repair MCP server.** Possible as an optional demonstration, but not the primary integration. Ordinary in-process parsing should not require another service, protocol round trip or disclosure of model text. Never advertise repair as an action-safety guarantee.

**Use only the existing MCP SDK and validator.** Often the right choice for deterministic tools and valid structured values. llmserde should be added only where model-text handling, provider-boundary inspection or portable evidence contributes something concrete.

**Build a sampling bridge first.** Deferred: the current protocol deprecates sampling. Existing deployments can motivate a separately tested compatibility adapter; it is not the new-integration launch story.

## Unresolved

Choose the first SDK/version and host-versus-server recipe based on a real consumer; choose the runtime validator and its numeric/dialect/resource limits; decide whether two independent recipes justify a package; specify schema-identity and name-binding invalidation rules; and decide whether cross-peer evidence metadata is useful enough to standardize within this project.

Acceptance requires an explicit maintainer decision with date and discussion link under the [RFC process](README.md). Merging this draft, building the site, or retaining local artifacts does not establish implementation, publication or endorsement.
