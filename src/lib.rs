#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
//! # llmserde
//!
//! Parse a model reply into a Serde type. [`parse_with_report`] records the
//! selected byte range, syntax changes and checks that ran. Your application still
//! owns schema validation, factual checks and authorization.
//!
//! [Try a reply in the browser](https://llmserde.org/#try).
//!
//! ## Design
//!
//! 1. **Select** a JSON candidate from the reply. The default policy rejects
//!    competing candidates before checking the target type.
//! 2. **Normalize** comments, trailing commas and a byte order mark outside
//!    strings. [`normalize`] preserves JSON whitespace, including CRLF, and
//!    can borrow unchanged input.
//! 3. **Decode** with Serde after checking duplicate keys and numeric limits.
//!    JSON5 syntax requires both the `json5` feature and explicit configuration.
//!
//! Truncation repair and nested salvage are independent opt-ins. The report
//! identifies recovered results so callers can handle them separately.
//!
//! ## Companion crates
//!
//! Provider adapters and schema generation are available through feature flags
//! on this crate, or as standalone crates:
//!
//! - **`llmserde-providers`** — canonical chat types and provider adapters
//!   (OpenAI, Anthropic, Google, Mistral, Ollama, llama.cpp, vLLM Chat). Disabled by
//!   default; enable adapters with `openai`, `anthropic`, `google`,
//!   etc.
//! - **`llmserde-jsonschema`** — JSON Schema generation helpers for structured
//!   output. Available via the `schema` feature.
//!
//! ## Limitations
//!
//! - Object, array and scalar roots are accepted. Candidate selection precedes
//!   deserialization and does not search again on a type mismatch. Parsing a
//!   selected value is not strict whole-document validation.
//! - `repair_truncated_json` is best-effort for streaming display: it closes
//!   open delimiters/strings, pads truncated `\uXXXX` escapes, and trims
//!   incomplete number literals (`1.5e+` → `1.5`). Repaired output should
//!   not be treated as a final value.
//! - The JSON5 fallback is optional (`json5` feature) and covers the `json5`
//!   crate's subset, not arbitrary JavaScript.
//!
//! ## Quick start
//!
//! ```rust
//! use llmserde::{parse_with_report, ParseConfig};
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Document {
//!     tags: Vec<String>,
//! }
//!
//! let reply = r#"Suggested tags:
//! {"tags":["rust","json"],}"#;
//! let accepted = parse_with_report::<Document>(reply, ParseConfig::new()).unwrap();
//! assert_eq!(accepted.value.tags, ["rust", "json"]);
//! assert_eq!(accepted.report.checks["original_syntax"], "failed");
//! assert_eq!(accepted.report.checks["deserialization"], "passed");
//! ```
//!
//! ## SSE streaming
//!
//! ```rust
//! use llmserde::{SseEventAssembler, SseFrameParser};
//!
//! let mut parser = SseFrameParser::with_capacity(4096);
//! let mut assembler = SseEventAssembler::new();
//!
//! // Simulate a network read
//! let raw = "event: message_start\ndata: {\"type\":\"message_start\"}\n\n";
//! parser.push(raw).expect("within the buffer limit");
//!
//! let mut events = Vec::new();
//! parser.drain_assembled(&mut assembler, |event| events.push(event));
//!
//! assert_eq!(events.len(), 1);
//! assert_eq!(events[0].event_type.as_deref(), Some("message_start"));
//! ```
//!
//! Provider-aware stream semantics such as OpenAI's `data: [DONE]`, Google
//! snapshot normalization, or Anthropic thinking deltas live in
//! `llmserde-providers`, not in the core parser.

/// Partial acceptance evidence shared by language surfaces.
pub mod acceptance;
pub use acceptance::{
    parse_with_report, validate_acceptance_envelope_consistency, Acceptance,
    AcceptanceConsistencyError, AcceptanceReport, ParseRejection,
};

pub mod sanitize;

pub use sanitize::{
    candidate_is_from_fence, extract_all_candidates, extract_candidate, extract_last_candidate,
    find_incomplete_reason, is_json_complete, parse_llm_json, parse_llm_json_with_outcome,
    parse_sse_chunk, parse_sse_data, parse_sse_field, parse_sse_line, repair_truncated_json,
    CandidateSelection, IncompleteJsonError, IncompleteJsonReason, JsonSanitizer, ParseConfig,
    ParseOutcome, ReconnectDecision, SanitizeError, SseAssembledEvent, SseBufferError, SseChunk,
    SseData, SseEvent, SseEventAssembler, SseField, SseFrameParser, SseReconnectPolicy,
    DEFAULT_MAX_BUFFER_BYTES, DEFAULT_MAX_EVENT_BYTES,
};

/// Remove comments and trailing commas while preserving JSON whitespace.
///
/// Returns `Cow::Borrowed` when the input needs no modification (the common
/// case for well-formed JSON), avoiding any heap allocation.
pub use sanitize::scanner::normalize;

// Compatibility facade only: provider implementations live in llmserde-providers.
// These are feature groups, not a server inventory: `openai` includes llama.cpp
// and vLLM. New endpoint profiles do not need new core features. Native Responses
// is available directly from llmserde-providers, not through this Chat facade.
#[cfg(any(
    feature = "openai",
    feature = "anthropic",
    feature = "google",
    feature = "mistral",
    feature = "ollama",
))]
#[cfg_attr(
    docsrs,
    doc(cfg(any(
        feature = "openai",
        feature = "anthropic",
        feature = "google",
        feature = "mistral",
        feature = "ollama",
    )))
)]
pub use llmserde_providers::{convert, providers, stream, types};

#[cfg(feature = "schema")]
#[cfg_attr(docsrs, doc(cfg(feature = "schema")))]
pub use llmserde_providers::schema;
