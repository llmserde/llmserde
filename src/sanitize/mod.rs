//! Sanitization pipeline for converting messy LLM output into typed values.

/// Error types emitted by the sanitization pipeline.
pub mod error;
/// JSON candidate extraction from raw LLM output.
pub mod extract;
/// Normalization and deserialization of extracted JSON.
pub mod parse;
pub(crate) mod scanner;
/// Protocol-level Server-Sent Events frame parsing.
pub mod sse;
/// Assembly of parsed SSE frames into spec-shaped events.
pub mod sse_event;
/// Protocol-shaped SSE reconnection policy.
pub mod sse_reconnect;
mod value_policy;

use serde::de::DeserializeOwned;

pub use error::SanitizeError;
pub use extract::{
    candidate_is_from_fence, extract_all_candidates, extract_candidate, extract_last_candidate,
    find_incomplete_reason, is_json_complete, repair_truncated_json, IncompleteJsonError,
    IncompleteJsonReason,
};
pub use parse::{CandidateSelection, ParseConfig};
pub use sse::{
    parse_sse_chunk, parse_sse_data, parse_sse_field, parse_sse_line, SseBufferError, SseChunk,
    SseData, SseEvent, SseField, SseFrameParser, DEFAULT_MAX_BUFFER_BYTES,
};
pub use sse_event::{SseAssembledEvent, SseEventAssembler, DEFAULT_MAX_EVENT_BYTES};
pub use sse_reconnect::{ReconnectDecision, SseReconnectPolicy};

/// Parsed value and details about its origin and any recovery steps.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ParseOutcome<T> {
    /// The successfully parsed value.
    pub value: T,
    /// `true` if [`repair_truncated_json`] was needed to complete the JSON.
    pub was_repaired: bool,
    /// `true` when the selected candidate came from a Markdown code fence.
    /// Selection from surrounding prose alone leaves this flag false. See
    /// [`crate::parse_with_report`] for the `extract_candidate` operation.
    pub was_extracted: bool,
    /// `true` if the value was salvaged from inside a delimiter that never
    /// closed, and is therefore a fragment of truncated output rather than a
    /// value the model finished emitting.
    ///
    /// Only ever `true` when [`ParseConfig::salvage_nested`] is enabled.
    ///
    /// [`ParseConfig::salvage_nested`]: crate::ParseConfig::salvage_nested
    pub was_salvaged: bool,
    /// Zero-based source candidate ordinal, selected before type validation.
    /// Truncation repair records a synthetic zero.
    pub candidate_index: usize,
    /// Why the source was incomplete when repair or nested salvage was used.
    pub incomplete_reason: Option<IncompleteJsonReason>,
}

/// Main entry point for sanitizing and parsing LLM JSON output.
#[derive(Debug, Clone, Default)]
pub struct JsonSanitizer {
    config: ParseConfig,
}

impl JsonSanitizer {
    /// Build a sanitizer with default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a sanitizer with custom configuration.
    #[must_use]
    pub fn with_config(config: ParseConfig) -> Self {
        Self { config }
    }

    /// Parse raw LLM output into `T`.
    ///
    /// Input must be valid UTF-8 because this API accepts `&str`.
    pub fn parse<T: DeserializeOwned>(&self, raw: &str) -> Result<T, SanitizeError> {
        self.parse_with_outcome(raw).map(|o| o.value)
    }

    /// Parse raw LLM output into `T` with rich metadata about what happened.
    ///
    /// Returns a [`ParseOutcome`] that tells you whether the JSON was
    /// extracted from a markdown fence, whether truncation repair was needed,
    /// and which candidate matched.
    pub fn parse_with_outcome<T: DeserializeOwned>(
        &self,
        raw: &str,
    ) -> Result<ParseOutcome<T>, SanitizeError> {
        self.parse_observed(raw, |_, _, _, _, _, _| {})
    }

    pub(crate) fn parse_observed<T: DeserializeOwned>(
        &self,
        raw: &str,
        mut observe: impl FnMut(&str, &str, usize, bool, bool, parse::ParseObservation),
    ) -> Result<ParseOutcome<T>, SanitizeError> {
        let _span =
            tracing::debug_span!("llmserde::sanitize::parse", input_len = raw.len()).entered();

        parse::ensure_raw_size(raw, &self.config)?;

        tracing::debug!("extraction start");
        let max_depth = self.config.max_nesting_depth;
        let single_quotes = self.config.json5_fallback && cfg!(feature = "json5");
        let found = extract::candidates_in_preference_order(raw, max_depth, single_quotes);
        if found.depth_exceeded {
            return Err(SanitizeError::NestingTooDeep { max: max_depth });
        }

        let salvage = if self.config.salvage_nested {
            found.salvage.as_slice()
        } else {
            &[]
        };
        let ordered = candidates_in_source_order(&found.top_level, salvage);
        if self.config.candidate_selection == CandidateSelection::RejectAmbiguous
            && ordered.len() > 1
        {
            return Err(SanitizeError::AmbiguousCandidates {
                count: ordered.len(),
            });
        }
        let index = if self.config.candidate_selection == CandidateSelection::Last {
            ordered.len().saturating_sub(1)
        } else {
            0
        };
        if let Some(&(candidate, was_salvaged)) = ordered.get(index) {
            parse::ensure_candidate_size(candidate, &self.config)?;
            let normalized = scanner::normalize_with_quotes(candidate, single_quotes);
            let mut observation = parse::ParseObservation::default();
            let result = parse::parse_observed::<T>(&normalized, &self.config, &mut observation);
            observe(
                candidate,
                &normalized,
                index,
                false,
                was_salvaged,
                observation,
            );
            let value = result?;
            return Ok(ParseOutcome {
                value,
                was_repaired: false,
                was_salvaged,
                was_extracted: found.is_from_fence(candidate),
                candidate_index: index,
                incomplete_reason: if was_salvaged { found.incomplete } else { None },
            });
        }

        // Repair is an explicit approximation: opt-in, and always flagged.
        if self.config.repair_truncated {
            if let Some(reason) = found.incomplete {
                let trimmed = raw.trim();
                if let Some(repaired) = extract::repair_truncated_json(trimmed) {
                    parse::ensure_candidate_size(&repaired, &self.config)?;
                    let normalized = scanner::normalize_with_quotes(&repaired, single_quotes);
                    let mut observation = parse::ParseObservation::default();
                    let result =
                        parse::parse_observed::<T>(&normalized, &self.config, &mut observation);
                    observe(trimmed, &normalized, 0, true, false, observation);
                    {
                        let value = result?;
                        tracing::debug!("parse succeeded after truncation repair");
                        return Ok(ParseOutcome {
                            value,
                            was_repaired: true,
                            was_salvaged: false,
                            was_extracted: false,
                            candidate_index: 0,
                            incomplete_reason: Some(reason),
                        });
                    }
                }
            }
        }

        Err(
            if found.incomplete.is_some() || found.mismatched || !found.salvage.is_empty() {
                SanitizeError::ExtractionFailed
            } else {
                SanitizeError::NoJsonFound
            },
        )
    }

    /// Extract and normalize JSON without constructing an application value.
    ///
    /// Input must be valid UTF-8 because this API accepts `&str`.
    pub fn extract_json(&self, raw: &str) -> Result<String, SanitizeError> {
        let mut normalized = String::new();
        self.parse_observed::<serde::de::IgnoredAny>(raw, |_, text, _, _, _, _| {
            normalized = text.to_owned();
        })?;
        Ok(normalized)
    }
}

/// Merge the two already source-ordered candidate classes without sorting.
///
/// Candidate count is attacker-controlled up to the raw input byte ceiling.
/// A comparison sort made ambiguity rejection O(n log n) on inputs such as
/// `[] [] [] ...`, even though discovery itself is a linear scan.
fn candidates_in_source_order<'a>(
    top_level: &[&'a str],
    salvage: &[&'a str],
) -> Vec<(&'a str, bool)> {
    let mut indices = [0usize; 2];
    let mut ordered: Vec<(&'a str, bool)> = Vec::with_capacity(top_level.len() + salvage.len());

    loop {
        let choices = [
            top_level
                .get(indices[0])
                .map(|candidate| (*candidate, false, 0usize)),
            salvage
                .get(indices[1])
                .map(|candidate| (*candidate, true, 1usize)),
        ];
        let Some((candidate, was_salvaged, class)) = choices
            .into_iter()
            .flatten()
            .min_by_key(|(candidate, _, class)| (candidate.as_ptr() as usize, *class))
        else {
            break;
        };
        indices[class] += 1;

        let identity = (candidate.as_ptr() as usize, candidate.len());
        if ordered
            .last()
            .is_none_or(|(previous, _)| (previous.as_ptr() as usize, previous.len()) != identity)
        {
            ordered.push((candidate, was_salvaged));
        }
    }

    ordered
}

/// Convenience helper using default sanitizer settings.
///
/// Input must be valid UTF-8 because this API accepts `&str`.
pub fn parse_llm_json<T: DeserializeOwned>(raw: &str) -> Result<T, SanitizeError> {
    JsonSanitizer::default().parse(raw)
}

/// Convenience helper that returns full [`ParseOutcome`] metadata.
///
/// Input must be valid UTF-8 because this API accepts `&str`.
pub fn parse_llm_json_with_outcome<T: DeserializeOwned>(
    raw: &str,
) -> Result<ParseOutcome<T>, SanitizeError> {
    JsonSanitizer::default().parse_with_outcome(raw)
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::{parse_llm_json, JsonSanitizer, ParseConfig, SanitizeError};

    #[derive(Debug, Deserialize, PartialEq)]
    struct Payload {
        a: i32,
    }

    #[test]
    fn parses_via_convenience_api() {
        let parsed: Payload = parse_llm_json("{\"a\":1}").expect("valid");
        assert_eq!(parsed, Payload { a: 1 });
    }

    #[test]
    fn rejects_large_raw_input() {
        let sanitizer = JsonSanitizer::with_config(ParseConfig {
            max_raw_input_bytes: 3,
            ..ParseConfig::default()
        });

        let err = sanitizer
            .parse::<Payload>("{\"a\":1}")
            .expect_err("should exceed limit");

        assert!(matches!(
            err,
            SanitizeError::InputTooLarge { size: _, max: 3 }
        ));
    }

    #[test]
    fn rejects_large_candidate_input() {
        let sanitizer = JsonSanitizer::with_config(ParseConfig {
            max_json_bytes: 5,
            ..ParseConfig::default()
        });

        let err = sanitizer
            .parse::<Payload>("{\"a\":1}")
            .expect_err("should exceed candidate limit");

        assert!(matches!(
            err,
            SanitizeError::InputTooLarge { size: _, max: 5 }
        ));
    }
}
