//! Partial, versioned evidence carried alongside accepted values and rejections.
use crate::sanitize::parse::ParserRoute;
use crate::{CandidateSelection, JsonSanitizer, ParseConfig, ParseOutcome, SanitizeError};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};

/// A contradiction inside a structurally valid acceptance envelope.
///
/// This error establishes only internal consistency. It does not authenticate
/// the reporter or prove that any recorded check actually ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("inconsistent acceptance envelope at {path}: {reason}")]
pub struct AcceptanceConsistencyError {
    /// JSON-style location of the contradictory field.
    pub path: &'static str,
    /// Stable human-readable reason for refusal.
    pub reason: &'static str,
}

fn inconsistent(path: &'static str, reason: &'static str) -> AcceptanceConsistencyError {
    AcceptanceConsistencyError { path, reason }
}

fn check_span(
    value: &Value,
    path: &'static str,
    raw_utf8_bytes: Option<usize>,
) -> Result<(), AcceptanceConsistencyError> {
    if value.is_null() {
        return Ok(());
    }
    let span = value
        .as_array()
        .filter(|span| span.len() == 2)
        .ok_or_else(|| inconsistent(path, "span is not a two-element array or null"))?;
    let start = span[0]
        .as_u64()
        .ok_or_else(|| inconsistent(path, "span start is not a non-negative integer"))?;
    let end = span[1]
        .as_u64()
        .ok_or_else(|| inconsistent(path, "span end is not a non-negative integer"))?;
    if start > end {
        return Err(inconsistent(path, "half-open UTF-8 span is reversed"));
    }
    if raw_utf8_bytes.is_some_and(|limit| end > limit as u64) {
        return Err(inconsistent(
            path,
            "span exceeds the supplied original UTF-8 byte length",
        ));
    }
    Ok(())
}

/// Check cross-field consistency in an `acceptance-report/0.1` envelope.
///
/// Validate structure with `contract/acceptance-report.schema.json` first.
/// Pass the original input's UTF-8 byte length when it is available so spans
/// can also be checked against their source. This function never establishes
/// provenance, honest execution, provider completion, or application authority.
pub fn validate_acceptance_envelope_consistency(
    envelope: &Value,
    raw_utf8_bytes: Option<usize>,
) -> Result<(), AcceptanceConsistencyError> {
    let status = envelope
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| inconsistent("/status", "missing or invalid envelope status"))?;
    let report = envelope
        .get("report")
        .and_then(Value::as_object)
        .ok_or_else(|| inconsistent("/report", "missing or invalid report"))?;
    let disposition = report
        .get("disposition")
        .and_then(Value::as_str)
        .ok_or_else(|| inconsistent("/report/disposition", "missing disposition"))?;
    let policy = report
        .get("policy")
        .and_then(Value::as_object)
        .ok_or_else(|| inconsistent("/report/policy", "missing or invalid policy"))?;
    let checks = report
        .get("checks")
        .and_then(Value::as_object)
        .ok_or_else(|| inconsistent("/report/checks", "missing or invalid checks"))?;
    let outcome = report.get("outcome").and_then(Value::as_object);

    let check = |name: &'static str| {
        checks
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| inconsistent("/report/checks", "missing or invalid check"))
    };
    let policy_enabled = |name: &'static str| {
        policy
            .get(name)
            .and_then(Value::as_bool)
            .ok_or_else(|| inconsistent("/report/policy", "missing or invalid policy flag"))
    };

    if status == "accepted" {
        if !matches!(disposition, "accepted" | "recovered") {
            return Err(inconsistent(
                "/report/disposition",
                "accepted envelope has a contradictory disposition",
            ));
        }
        for name in ["effective_syntax", "value_policy", "deserialization"] {
            if check(name)? != "passed" {
                return Err(inconsistent(
                    "/report/checks",
                    "accepted envelope requires all parser checks to pass",
                ));
            }
        }
        for name in ["schema", "application_type", "application_rules"] {
            if check(name)? == "failed" {
                return Err(inconsistent(
                    "/report/checks",
                    "accepted envelope cannot contain a failed downstream check",
                ));
            }
        }
        let outcome = outcome.ok_or_else(|| {
            inconsistent(
                "/report/outcome",
                "accepted envelope requires an observed outcome",
            )
        })?;
        let recovered = outcome.get("was_repaired").and_then(Value::as_bool) == Some(true)
            || outcome.get("was_salvaged").and_then(Value::as_bool) == Some(true);
        if (disposition == "recovered") != recovered {
            return Err(inconsistent(
                "/report/disposition",
                "recovery disposition disagrees with observed recovery",
            ));
        }
    } else if status == "rejected" {
        if disposition != "rejected" {
            return Err(inconsistent(
                "/report/disposition",
                "rejected envelope has a contradictory disposition",
            ));
        }
    } else {
        return Err(inconsistent("/status", "unsupported envelope status"));
    }

    if let Some(outcome) = outcome {
        let repaired = outcome.get("was_repaired").and_then(Value::as_bool);
        let salvaged = outcome.get("was_salvaged").and_then(Value::as_bool);
        if repaired == Some(true) && !policy_enabled("repair_truncated")? {
            return Err(inconsistent(
                "/report/outcome/was_repaired",
                "truncation repair occurred with its policy disabled",
            ));
        }
        if salvaged == Some(true) && !policy_enabled("salvage_nested")? {
            return Err(inconsistent(
                "/report/outcome/was_salvaged",
                "nested salvage occurred with its policy disabled",
            ));
        }
    }
    if check("parser_route")? == "json5" && !policy_enabled("json5_fallback")? {
        return Err(inconsistent(
            "/report/checks/parser_route",
            "JSON5 route requires enabled JSON5 policy",
        ));
    }

    let selection = report
        .get("selection")
        .and_then(Value::as_object)
        .ok_or_else(|| inconsistent("/report/selection", "missing or invalid selection"))?;
    if let Some(attempt) = selection
        .get("attempt_ordinal")
        .filter(|value| !value.is_null())
    {
        if attempt.as_u64() != Some(0) {
            return Err(inconsistent(
                "/report/selection/attempt_ordinal",
                "select-once contract permits only decoding attempt zero",
            ));
        }
    }
    check_span(
        selection.get("input_span").unwrap_or(&Value::Null),
        "/report/selection/input_span",
        raw_utf8_bytes,
    )?;
    if status == "rejected" {
        let error_span = envelope
            .get("error")
            .and_then(Value::as_object)
            .and_then(|error| error.get("input_span"))
            .unwrap_or(&Value::Null);
        check_span(error_span, "/error/input_span", raw_utf8_bytes)?;
    }
    if let Some(operations) = report
        .get("transformations")
        .and_then(Value::as_object)
        .and_then(|transformations| transformations.get("operations"))
        .and_then(Value::as_array)
    {
        for (code, flag, policy_flag) in [
            ("truncation_repair", "was_repaired", "repair_truncated"),
            ("nested_salvage", "was_salvaged", "salvage_nested"),
        ] {
            let observed = operations.iter().any(|operation| operation["code"] == code);
            if observed && !policy_enabled(policy_flag)? {
                return Err(inconsistent(
                    "/report/transformations/operations",
                    "recovery operation occurred with its policy disabled",
                ));
            }
            // A rejection may observe recovery before decoding fails, leaving
            // outcome null. Compare flags only when an outcome is available.
            if outcome
                .is_some_and(|outcome| outcome.get(flag).and_then(Value::as_bool) != Some(observed))
            {
                return Err(inconsistent(
                    "/report/transformations/operations",
                    "recovery operation disagrees with the observed outcome",
                ));
            }
        }
        for operation in operations {
            check_span(
                operation.get("input_span").unwrap_or(&Value::Null),
                "/report/transformations/operations/input_span",
                raw_utf8_bytes,
            )?;
        }
    }
    Ok(())
}

/// A value accepted by the requested deserializer, with partial evidence.
#[derive(Debug, Serialize)]
pub struct Acceptance<T> {
    /// Always `accepted`; recovery is distinguished in the report disposition.
    pub status: &'static str,
    /// Deserialized value. Application invariants require additional checks.
    pub value: T,
    /// Observations and explicitly unknown coverage.
    pub report: AcceptanceReport,
}

/// Language-neutral evidence draft. JSON objects allow instrumentation to evolve.
#[derive(Debug, Clone, Serialize)]
pub struct AcceptanceReport {
    /// Draft contract version, not a claim of full proposed-contract compliance.
    pub contract_version: &'static str,
    /// `accepted`, `recovered`, or `rejected`.
    pub disposition: &'static str,
    /// Effective normalized parser configuration and interoperability policy.
    pub policy: Value,
    /// Existing outcome metadata, or null when no outcome exists.
    pub outcome: Value,
    /// Separate check outcomes. Unobserved parser routes remain unknown.
    pub checks: Value,
    /// Selection coverage; attempt index is not a source offset.
    pub selection: Value,
    /// Operation coverage, not an empty assertion of no transformations.
    pub transformations: Value,
    /// Preservation has no oracle in this report version.
    pub preservation: Value,
    /// Offline parsing has no provider lifecycle evidence.
    pub provider: Value,
}

/// Structured parse failure without including captured input in ordinary reports.
#[derive(Debug, Serialize)]
pub struct ParseRejection {
    /// Always `rejected`.
    pub status: &'static str,
    /// Stable code and the most specific observable failure stage.
    pub error: Value,
    /// Partial evidence, retained on rejection.
    pub report: AcceptanceReport,
}

impl std::fmt::Display for ParseRejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            self.error["code"].as_str().unwrap_or("parse_failed")
        )
    }
}
impl std::error::Error for ParseRejection {}

impl AcceptanceReport {
    fn pending(config: &ParseConfig) -> Self {
        Self {
            contract_version: "acceptance-report/0.1",
            disposition: "rejected",
            policy: json!({"profile":"normalized", "repair_truncated":config.repair_truncated,
                "salvage_nested":config.salvage_nested,
                "duplicate_keys":"reject", "numbers":"safe_integers_binary64_fractions",
                "json5_fallback":config.json5_fallback && cfg!(feature="json5"),
                "candidate_selection":match config.candidate_selection {
                    CandidateSelection::RejectAmbiguous => "reject_ambiguous",
                    CandidateSelection::First => "first",
                    CandidateSelection::Last => "last"},
                "max_raw_input_bytes":config.max_raw_input_bytes,"max_json_bytes":config.max_json_bytes,
                "max_nesting_depth":config.max_nesting_depth}),
            outcome: Value::Null,
            checks: json!({"original_syntax":"unknown","effective_syntax":"unknown",
                "deserialization":"not_run","value_policy":"not_run","schema":"not_run","application_type":"not_run",
                "application_rules":"not_run","parser_route":"unknown"}),
            selection: json!({"coverage":"unknown","input_span":null,"candidate_ordinal":null,
                "attempt_ordinal":null,"attempts":null}),
            transformations: json!({"coverage":"unknown","operations":null}),
            preservation: json!({"status":"unknown","scope":null,"losses":null}),
            provider: json!({"status":"unavailable"}),
        }
    }

    fn accepted<T>(mut self, outcome: &ParseOutcome<T>) -> Self {
        self.disposition = if outcome.was_repaired || outcome.was_salvaged {
            "recovered"
        } else {
            "accepted"
        };
        self.outcome = json!({"was_repaired":outcome.was_repaired,"was_salvaged":outcome.was_salvaged,
            "was_extracted":outcome.was_extracted,"candidate_index":outcome.candidate_index,
            "incomplete_reason":outcome.incomplete_reason.map(|r| match r {
                crate::IncompleteJsonReason::UnclosedString => "unclosed_string",
                crate::IncompleteJsonReason::UnclosedDelimiters => "unclosed_delimiters"})});
        self.checks["deserialization"] = json!("passed");
        self.checks["value_policy"] = json!("passed");
        self
    }
}

/// Select before decoding and return a serializable acceptance or rejection report.
/// Custom Serde transformations and ignored fields are opaque: preservation is unknown.
pub fn parse_with_report<T: DeserializeOwned>(
    raw: &str,
    config: ParseConfig,
) -> Result<Acceptance<T>, Box<ParseRejection>> {
    let mut report = AcceptanceReport::pending(&config);
    let result = JsonSanitizer::with_config(config).parse_observed(
        raw,
        |candidate, effective, ordinal, repaired, salvaged, observation| {
            let start = candidate.as_ptr() as usize - raw.as_ptr() as usize;
            let end = start + candidate.len();
            report.selection = json!({"coverage":"observed", "input_span":[start,end],
            "candidate_ordinal":if repaired { None } else { Some(ordinal) },
            "attempt_ordinal":0,"attempts":null});
            let mut operations = Vec::new();
            if start != 0 || end != raw.len() {
                operations.push(json!({"code":"extract_candidate","input_span":[start,end]}));
            }
            if salvaged {
                operations.push(json!({"code":"nested_salvage","input_span":[start,end]}));
            }
            if repaired {
                operations.push(json!({"code":"truncation_repair","input_span":[start,end]}));
            } else if candidate != effective {
                operations.push(json!({"code":"syntax_normalization","input_span":[start,end]}));
            }
            report.transformations =
                json!({"coverage":"observed_pipeline", "operations":operations});
            report.checks["original_syntax"] = json!(
                if serde_json::from_str::<serde::de::IgnoredAny>(candidate).is_ok() {
                    "passed"
                } else {
                    "failed"
                }
            );
            // A successful preflight establishes syntax for its actual route.
            // A policy refusal can stop before the input ends, so only that
            // case needs a syntax-only probe of the already observed route.
            // IgnoredAny must never select a route: serde_json skips nested
            // values iteratively there, bypassing the preflight recursion cap.
            let effective_syntax = observation.syntax_complete
                || match observation.route {
                    Some(ParserRoute::SerdeJson) => {
                        serde_json::from_str::<serde::de::IgnoredAny>(effective).is_ok()
                    }
                    #[cfg(feature = "json5")]
                    Some(ParserRoute::Json5) => {
                        json5::from_str::<serde::de::IgnoredAny>(effective).is_ok()
                    }
                    None => false,
                };
            let route = match observation.route {
                Some(ParserRoute::SerdeJson) => "serde_json",
                #[cfg(feature = "json5")]
                Some(ParserRoute::Json5) => "json5",
                None => "unknown",
            };
            report.checks["effective_syntax"] =
                json!(if effective_syntax { "passed" } else { "failed" });
            report.checks["parser_route"] = json!(route);
        },
    );
    match result {
        Ok(outcome) => Ok(Acceptance {
            status: "accepted",
            report: report.accepted(&outcome),
            value: outcome.value,
        }),
        Err(error) => {
            let mut report = report;
            let stage = match &error {
                SanitizeError::NoJsonFound | SanitizeError::ExtractionFailed => "extraction",
                SanitizeError::AmbiguousCandidates { .. } => "selection",
                SanitizeError::ValuePolicy { .. } => {
                    report.checks["value_policy"] = json!("failed");
                    "value_policy"
                }
                SanitizeError::InputTooLarge { .. } | SanitizeError::NestingTooDeep { .. } => {
                    "limit"
                }
                SanitizeError::ParseFailed {
                    deserialization_attempted,
                    ..
                } => {
                    if *deserialization_attempted {
                        report.checks["deserialization"] = json!("failed");
                        report.checks["value_policy"] = json!("passed");
                        "deserialization"
                    } else {
                        "syntax"
                    }
                }
            };
            Err(Box::new(ParseRejection {
                status: "rejected",
                error: json!({"code":error.kind(),"stage":stage,
                "input_span":report.selection["input_span"],"path":null}),
                report,
            }))
        }
    }
}
