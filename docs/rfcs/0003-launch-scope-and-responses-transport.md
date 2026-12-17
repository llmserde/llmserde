# RFC 0003: Focused launch and native Responses transport

- Status: accepted
- Date: 2026-09-06
- Accepted: 2026-10-01, maintainer decision (theovert), recorded in this document on `main`
- Implementation: native Responses transport, CLI `responses` command and the
  scoped provider set are implemented in 0.1.0 (see the index).

## Problem

The adapter corpus covers OpenAI Chat, OpenAI Responses and Anthropic, but
Responses cannot yet be executed through the client or CLI. Available adapters
are easily mistaken for equally verified deployment targets. Unpublished
packages also prevent a fresh consumer from using the ecosystem even when local
tests pass.

## Proposal

Launch a deliberately scoped first release: OpenAI Chat Completions, OpenAI
Responses, and Anthropic Messages. Preserve existing optional adapters, but describe
Google, Mistral, Qwen, Kimi, Ollama and llama.cpp as expansion candidates until
each has traceable compatibility evidence. Corpus v1 is a fixture format,
not a claim that every provider feature is supported.

Expose `ResponsesClient::respond` and `respond_stream` behind an independent
`openai-responses` feature. They use the existing `ResponseRequest`, `Response`
and `ResponseStreamEvent` types. Do not implement `ProviderClient`: that trait
is the canonical Chat contract. Reuse the transport SSE pump with a decoder
callback; Responses streams must report EOF before a terminal event as an error.
Unknown events, output items, reasoning and lifecycle statuses remain visible.

Add a `responses` CLI command accepting a native JSON request file, with optional
streaming as JSON lines. Full objects are the default output. Chat remains the
canonical cross-provider command. Request mode is selected by the method/flag,
not an ambiguous stream field in a supplied request.

Publish RFCs and the launch/support policies as a small static site for
llmserde.org. Keep the source in the core repository, with no runtime service,
analytics or paid hosting dependency. Release readiness requires clean CI,
registry-consumer checks and public documentation, not merely local tests.

Non-streaming HTTP bodies default to 16 MiB for success and 64 KiB for errors,
configurable through `ResponseLimits`. Oversized
assembled SSE events fail explicitly instead of disappearing. The shared pump
also cancels a blocked socket read when its receiver is dropped.

## What this breaks

No existing API or command is removed. Responses larger than the new HTTP
body cap are rejected; oversized error bodies retain status and retry metadata
with an explicit body-unavailable marker. The CLI's all-providers feature gains
Responses. Additional adapters retain their features; their launch support
claims become explicitly limited. New API names remain provisional until merge.

## Alternatives

- Flatten Responses into Chat: loses ordered heterogeneous output and status.
- Add every vendor before launch: increases promises faster than evidence.
- Remove optional adapters: unnecessary breakage for existing consumers.
- Launch a website first: leaves installation and execution gaps behind it.

## Unresolved

Maintainer review, registry trusted-publisher configuration, sibling checkout
credentials, public visibility, and domain DNS.

## Launch hardening

Configuration structs gain a response-limit field; direct struct literals need
to supply it or use the constructors/builders. Debug formatting redacts caller
strings and credentials, and authenticated clients disable redirects. Provider
traits gain default completion-policy hooks so clean HTTP EOF cannot silently
accept partial output. Core framing exposes pending UTF-8/event state and
revisits deferred carriage returns at EOF.

Schema normalization now measures structural depth independently of reference
cycles, preserves boolean references, and compiles container type unions before
container specialization. Grammar construction charges a bounded work budget
before large literal allocations. These changes correct the behaviour
described above; they do not expand the documented JSON Schema subset.

## Superseded in part

The static site this RFC proposed keeping in the core repository now lives in
[`llmserde/llmserde.github.io`](https://github.com/llmserde/llmserde.github.io),
which builds the published pages from this repository's `docs/` and `docs/rfcs/`
at a pinned revision. The reasoning above is retained as written; only the
location of the site source changed. No runtime service, analytics or paid
hosting dependency was added.
