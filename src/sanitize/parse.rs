use serde::de::DeserializeOwned;

use crate::sanitize::error::SanitizeError;

/// Parser selected by the value-policy preflight, before application decoding.
#[derive(Debug, Clone, Copy)]
pub(crate) enum ParserRoute {
    SerdeJson,
    #[cfg(feature = "json5")]
    Json5,
}

/// Execution evidence with no captured input or application value.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ParseObservation {
    pub route: Option<ParserRoute>,
    /// A policy error can stop the visitor before the remaining syntax is read.
    pub syntax_complete: bool,
}

/// Which JSON candidate to select when multiple are present.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum CandidateSelection {
    /// Refuse multiple discovered candidates before any deserialization.
    #[default]
    RejectAmbiguous,
    /// Select the first candidate in source order, even if its type is rejected.
    First,
    /// Select the last candidate in source order, even if its type is rejected.
    Last,
}

/// Parser configuration for the sanitizer pipeline.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ParseConfig {
    /// Enable JSON5 fallback parsing when the `json5` feature is enabled.
    pub json5_fallback: bool,
    /// Maximum size accepted for the raw LLM response in bytes.
    pub max_raw_input_bytes: usize,
    /// Maximum size accepted for the extracted JSON candidate in bytes.
    pub max_json_bytes: usize,
    /// Retain a bounded input snapshot and the original decoder diagnostic on parse failure.
    pub capture_error_input: bool,
    /// Which candidate to select when multiple source proposals are present.
    pub candidate_selection: CandidateSelection,
    /// Accept a complete value found *inside* a delimiter that never closed.
    ///
    /// Defaults to `false`. Such a value is structurally valid JSON but is a
    /// fragment of something truncated: for `{"tool": "x", "args": ["a","b"]`
    /// the fragment is `["a","b"]`, which deserializes happily into a
    /// permissive type like `serde_json::Value` while being nothing the model
    /// meant to return. Enabling this trades that risk for the ability to
    /// recover a real object that follows a stray `{` in prose. Salvaged
    /// results are flagged by [`ParseOutcome::was_salvaged`].
    ///
    /// [`ParseOutcome::was_salvaged`]: crate::ParseOutcome::was_salvaged
    pub salvage_nested: bool,
    /// Attempt truncation repair when no complete candidate was selected.
    ///
    /// Defaults to `false`. Repair produces a syntactically valid value that
    /// may be **semantically incomplete** — `{"key": "trunc` becomes
    /// `{"key": "trunc"}`, which parses but has lost the real value. Returning
    /// that from `parse` as though it were the model's output would be an
    /// invisible approximation, so it is opt-in, and every repaired result is
    /// flagged by [`ParseOutcome::was_repaired`].
    ///
    /// [`ParseOutcome::was_repaired`]: crate::ParseOutcome::was_repaired
    pub repair_truncated: bool,
    /// Maximum JSON nesting depth (objects/arrays) before extraction fails.
    ///
    /// Prevents resource exhaustion from deeply nested structures. Defaults to
    /// `512`. Lower values (e.g., 64) are appropriate for resource-constrained
    /// environments where deeply-nested JSON is unexpected and likely adversarial.
    pub max_nesting_depth: usize,
}

impl Default for ParseConfig {
    fn default() -> Self {
        Self {
            capture_error_input: true,
            json5_fallback: false,
            max_raw_input_bytes: 2 * 1024 * 1024,
            max_json_bytes: 1024 * 1024,
            candidate_selection: CandidateSelection::default(),
            salvage_nested: false,
            repair_truncated: false,
            max_nesting_depth: 512,
        }
    }
}

impl ParseConfig {
    /// Create a parser configuration with the crate defaults.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Choose whether parse errors retain input. Disable for confidential data.
    #[must_use]
    pub fn with_error_input_capture(mut self, capture: bool) -> Self {
        self.capture_error_input = capture;
        self
    }

    fn parse_failure(
        &self,
        source: serde_json::Error,
        clean: &str,
        deserialization_attempted: bool,
    ) -> SanitizeError {
        // A decoder diagnostic can itself quote an input value or field name.
        let source = if self.capture_error_input {
            source
        } else {
            serde::de::Error::custom(format_args!(
                "parse failed at line {} column {}",
                source.line(),
                source.column()
            ))
        };
        SanitizeError::ParseFailed {
            source,
            deserialization_attempted,
            sanitized_input: self.capture_error_input.then(|| truncate_for_error(clean)),
        }
    }

    /// Enable or disable JSON5 fallback parsing.
    #[must_use]
    pub fn with_json5_fallback(mut self, json5_fallback: bool) -> Self {
        self.json5_fallback = json5_fallback;
        self
    }

    /// Set the maximum accepted raw input size in bytes.
    #[must_use]
    pub fn with_max_raw_input_bytes(mut self, max_raw_input_bytes: usize) -> Self {
        self.max_raw_input_bytes = max_raw_input_bytes;
        self
    }

    /// Set the maximum accepted extracted JSON size in bytes.
    #[must_use]
    pub fn with_max_json_bytes(mut self, max_json_bytes: usize) -> Self {
        self.max_json_bytes = max_json_bytes;
        self
    }

    /// Set which JSON candidate is chosen when multiple are present.
    #[must_use]
    pub fn with_candidate_selection(mut self, candidate_selection: CandidateSelection) -> Self {
        self.candidate_selection = candidate_selection;
        self
    }

    /// Accept complete values nested inside an unclosed delimiter.
    ///
    /// Salvaged results are always reported through
    /// [`ParseOutcome::was_salvaged`].
    ///
    /// [`ParseOutcome::was_salvaged`]: crate::ParseOutcome::was_salvaged
    #[must_use]
    pub fn with_salvage_nested(mut self, salvage_nested: bool) -> Self {
        self.salvage_nested = salvage_nested;
        self
    }

    /// Enable best-effort repair of truncated JSON.
    ///
    /// Repaired values are always reported through
    /// [`ParseOutcome::was_repaired`].
    ///
    /// [`ParseOutcome::was_repaired`]: crate::ParseOutcome::was_repaired
    #[must_use]
    pub fn with_repair_truncated(mut self, repair_truncated: bool) -> Self {
        self.repair_truncated = repair_truncated;
        self
    }

    /// Set the maximum permitted nesting depth for extracted JSON.
    #[must_use]
    pub fn with_max_nesting_depth(mut self, max_nesting_depth: usize) -> Self {
        self.max_nesting_depth = max_nesting_depth;
        self
    }
}

/// Parse normalized JSON into a strongly-typed value.
pub fn parse<T: DeserializeOwned>(clean: &str, config: &ParseConfig) -> Result<T, SanitizeError> {
    parse_observed(clean, config, &mut ParseObservation::default())
}

pub(crate) fn parse_observed<T: DeserializeOwned>(
    clean: &str,
    config: &ParseConfig,
    observation: &mut ParseObservation,
) -> Result<T, SanitizeError> {
    *observation = ParseObservation::default();
    if clean.len() > config.max_json_bytes {
        return Err(SanitizeError::InputTooLarge {
            size: clean.len(),
            max: config.max_json_bytes,
        });
    }

    // Validate before a map or application decoder can erase evidence. Parser
    // choice depends on syntax, never on whether T happens to accept the value.
    // Strict JSON numbers are checked from token spelling below, never from
    // feature-dependent Serde numeric/synthetic-map dispatch. JSON5 retains
    // its separate numeric visitor because its syntax is explicitly opt-in.
    let syntax = serde_json::from_str::<super::value_policy::Checked<false>>(clean);
    match syntax {
        Ok(_) => {
            observation.route = Some(ParserRoute::SerdeJson);
            observation.syntax_complete = true;
            super::value_policy::check_json_numbers(clean)?;
            serde_json::from_str::<T>(clean)
                .map_err(|source| config.parse_failure(source, clean, true))
        }
        Err(source) => {
            if let Some(policy) = super::value_policy::rejection(&source.to_string()) {
                observation.route = Some(ParserRoute::SerdeJson);
                return Err(policy);
            }
            #[cfg(feature = "json5")]
            if config.json5_fallback {
                match json5::from_str::<super::value_policy::Checked>(clean) {
                    Ok(_) => {
                        observation.route = Some(ParserRoute::Json5);
                        observation.syntax_complete = true;
                        return json5::from_str::<T>(clean)
                            .map_err(|_| config.parse_failure(source, clean, true));
                    }
                    Err(error) => {
                        if let Some(policy) = super::value_policy::rejection(&error.to_string()) {
                            observation.route = Some(ParserRoute::Json5);
                            return Err(policy);
                        }
                    }
                }
            }
            Err(config.parse_failure(source, clean, false))
        }
    }
}

/// Byte budget for the input snapshot captured on [`SanitizeError::ParseFailed`].
const ERROR_SNAPSHOT_BYTES: usize = 1024;

/// Capture at most [`ERROR_SNAPSHOT_BYTES`] of `clean` for error reporting.
///
/// Truncation floors to the nearest UTF-8 character boundary. Slicing a `&str`
/// at a fixed byte offset panics when that offset lands inside a multi-byte
/// character, which is routine for non-ASCII model output.
fn truncate_for_error(clean: &str) -> String {
    if clean.len() <= ERROR_SNAPSHOT_BYTES {
        return clean.to_owned();
    }

    let mut end = ERROR_SNAPSHOT_BYTES;
    while end > 0 && !clean.is_char_boundary(end) {
        end -= 1;
    }

    const SUFFIX: &str = "...[truncated]";
    let mut truncated = String::with_capacity(end + SUFFIX.len());
    truncated.push_str(&clean[..end]);
    truncated.push_str(SUFFIX);
    truncated
}

/// Validate raw input size against configuration limits.
pub fn ensure_raw_size(raw: &str, config: &ParseConfig) -> Result<(), SanitizeError> {
    if raw.len() > config.max_raw_input_bytes {
        return Err(SanitizeError::InputTooLarge {
            size: raw.len(),
            max: config.max_raw_input_bytes,
        });
    }

    Ok(())
}

/// Validate candidate JSON size against configuration limits.
pub fn ensure_candidate_size(candidate: &str, config: &ParseConfig) -> Result<(), SanitizeError> {
    if candidate.len() > config.max_json_bytes {
        return Err(SanitizeError::InputTooLarge {
            size: candidate.len(),
            max: config.max_json_bytes,
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::truncate_for_error;

    #[test]
    fn short_input_is_captured_whole() {
        assert_eq!(truncate_for_error("{\"a\":1}"), "{\"a\":1}");
    }

    #[test]
    fn truncation_does_not_split_multibyte_characters() {
        // 'é' is two bytes and is positioned to straddle the 1024-byte cut,
        // which is exactly where a naive `&clean[..1024]` panics.
        let mut input = String::from("{\"k\":\"");
        while input.len() < 1023 {
            input.push('a');
        }
        input.push('é');
        input.push_str("\", bad}");
        assert!(!input.is_char_boundary(1024));

        let captured = truncate_for_error(&input);
        assert!(captured.ends_with("...[truncated]"));
        // Floored to the boundary below 1024, so 'é' is dropped entirely
        // rather than sliced in half.
        assert!(!captured.contains('é'));
    }

    #[test]
    fn truncation_handles_wide_characters_at_the_boundary() {
        // Four-byte characters exercise a deeper floor than one byte back.
        let input = "𝄞".repeat(600);
        let captured = truncate_for_error(&input);
        assert!(captured.ends_with("...[truncated]"));
        assert!(captured
            .chars()
            .all(|c| c == '𝄞' || "._[trunacted]".contains(c)));
    }
}
