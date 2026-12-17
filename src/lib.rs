#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
//! # llmserde
//!
//! **Parse model output into your Rust types, with explicit acceptance evidence.**
//!
//! LLMs don't always return clean JSON. They wrap it in markdown fences, add
//! `// comments`, leave trailing commas, emit UTF-8 BOMs, or truncate mid-stream.
//! `llmserde` supplies explicit parsing policies and separate, opt-in truncation
//! recovery. Deserialization is not factual verification or automatic JSON Schema
//! or application-rule validation.
//!
//! ## Design
//!
//! The sanitization pipeline runs in **three stages**. Candidate discovery,
//! reduction, and source ordering are linear in the configured input ceiling:
//!
//! 1. **Extract** — discover source candidates and refuse ambiguity by default,
//!    using fenced scalar roots and balanced-delimiter
//!    detection. Depth-limited to prevent stack exhaustion. The scanner breaks
//!    immediately on incomplete input to avoid O(n²) re-scanning.
//!
//! 2. **Normalize** — strip `//` line comments, `/* block */` comments, trailing
//!    commas, and CRLF/BOM artifacts. Uses a single-pass lazy-copy algorithm:
//!    the input is scanned byte-by-byte tracking string/escape context, and an
//!    output buffer is only allocated at the first byte that actually changes.
//!    Clean JSON (the common case) returns `Cow::Borrowed` with **zero heap
//!    allocation**.
//!
//! 3. **Parse** — deserialize via `serde_json`, with an optional `json5` fallback
//!    for unquoted keys, hex literals, and other non-strict constructs.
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
//! use llmserde::parse_llm_json;
//! use serde::Deserialize;
//!
//! #[derive(Debug, Deserialize, PartialEq)]
//! struct Action {
//!     tool: String,
//!     args: Vec<String>,
//! }
//!
//! let raw = r#"Sure:
//! ```json
//! {"tool":"read_file","args":["Cargo.toml",],}
//! ```"#;
//!
//! let action: Action = parse_llm_json(raw)?;
//! assert_eq!(action.tool, "read_file");
//! # Ok::<(), llmserde::SanitizeError>(())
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

/// Normalize candidate JSON by removing comments, trailing commas, and
/// normalizing line endings.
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
