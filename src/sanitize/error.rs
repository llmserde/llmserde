use thiserror::Error;

/// Errors emitted by JSON sanitization/parsing.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SanitizeError {
    /// No JSON candidate was found in the input.
    #[error("no JSON found in LLM response")]
    NoJsonFound,

    /// A JSON-like segment was found but extraction failed (mismatched or malformed structure).
    #[error("failed to extract a valid JSON candidate")]
    ExtractionFailed,

    /// JSON was found and normalized but could not be deserialized.
    #[error("parse failed after sanitization: {source}")]
    ParseFailed {
        /// The decoder diagnostic, reduced to its location when input capture is disabled.
        #[source]
        source: serde_json::Error,
        /// Whether value-policy validation passed and the application decoder ran.
        deserialization_attempted: bool,
        /// Bounded normalized input, when error input capture is enabled.
        sanitized_input: Option<String>,
    },

    /// Several source candidates require an explicit selection policy.
    #[error("ambiguous JSON: {count} candidates")]
    AmbiguousCandidates {
        /// Number of distinct source ranges discovered.
        count: usize,
    },

    /// A conversion would violate the interoperable value policy.
    #[error("value policy rejected: {code}")]
    ValuePolicy {
        /// Stable policy rejection code.
        code: &'static str,
    },

    /// Extraction exceeded its structural depth budget.
    #[error("JSON nesting exceeds the configured depth limit ({max})")]
    NestingTooDeep {
        /// Configured maximum structural depth.
        max: usize,
    },

    /// Input exceeds the configured maximum size.
    #[error("input too large: {size} bytes (max: {max})")]
    InputTooLarge {
        /// Actual input size, in bytes.
        size: usize,
        /// Configured maximum size, in bytes.
        max: usize,
    },
}

impl SanitizeError {
    /// Whether the caller should retry (e.g., with a stricter prompt).
    #[must_use]
    pub fn should_retry(&self) -> bool {
        matches!(
            self,
            Self::NoJsonFound | Self::ExtractionFailed | Self::ParseFailed { .. }
        )
    }

    /// Whether this error should consume retry budget.
    #[must_use]
    pub fn counts_against_budget(&self) -> bool {
        matches!(self, Self::ParseFailed { .. })
    }

    /// Stable short error kind label for metrics and structured logs.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::AmbiguousCandidates { .. } => "ambiguous_candidates",
            Self::ValuePolicy { code } => code,
            Self::NoJsonFound => "no_json_found",
            Self::ExtractionFailed => "extraction_failed",
            Self::ParseFailed { .. } => "parse_failed",
            Self::InputTooLarge { .. } => "input_too_large",
            Self::NestingTooDeep { .. } => "nesting_too_deep",
        }
    }

    /// Sanitized input payload captured for parse failures.
    #[must_use]
    pub fn sanitized_input(&self) -> Option<&str> {
        match self {
            Self::ParseFailed {
                sanitized_input, ..
            } => sanitized_input.as_deref(),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SanitizeError;

    #[test]
    fn exposes_kind_labels() {
        assert_eq!(SanitizeError::NoJsonFound.kind(), "no_json_found");
        assert_eq!(SanitizeError::ExtractionFailed.kind(), "extraction_failed");
        assert_eq!(
            (SanitizeError::InputTooLarge { size: 10, max: 5 }).kind(),
            "input_too_large"
        );
    }

    #[test]
    fn exposes_sanitized_input_when_available() {
        let parse_error =
            serde_json::from_str::<serde_json::Value>("{").expect_err("must fail for invalid json");
        let error = SanitizeError::ParseFailed {
            source: parse_error,
            deserialization_attempted: false,
            sanitized_input: Some("{\"a\":1,".to_owned()),
        };

        assert_eq!(error.sanitized_input(), Some("{\"a\":1,"));
    }
}
