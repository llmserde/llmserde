use llmserde::{CandidateSelection, JsonSanitizer, ParseConfig};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
// The field exists to give the deserializer a shape to reject; it is never read.
#[allow(dead_code)]
struct Action {
    workspace: u32,
}

#[test]
fn competing_actions_are_rejected_before_type_validation() {
    let raw = r#"{"workspace":"wrong"} {"workspace":7}"#;
    assert!(JsonSanitizer::new().parse::<Action>(raw).is_err());
    assert!(JsonSanitizer::new().parse::<Value>(raw).is_err());
}

#[test]
fn first_never_searches_for_a_matching_type() {
    let parser = JsonSanitizer::with_config(
        ParseConfig::new().with_candidate_selection(CandidateSelection::First),
    );
    assert!(parser
        .parse::<Action>(r#"{"workspace":"wrong"} {"workspace":7}"#)
        .is_err());
    assert_eq!(
        parser
            .parse::<Value>("{\"a\":1} ```json\n{\"a\":2}\n```")
            .unwrap(),
        json!({"a":1})
    );
}

#[test]
fn repeated_identical_candidates_are_still_ambiguous() {
    assert!(JsonSanitizer::new().parse::<Value>("{} {}").is_err());
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Value>("```json\n{}\n```")
            .unwrap(),
        json!({})
    );
}

#[test]
fn duplicate_identity_and_unsafe_integers_are_rejected() {
    for raw in [
        r#"{"workspace":1,"workspace":2}"#,
        r#"{"workspace":1,"work\u0073pace":2}"#,
        "9007199254740993",
        "9007199254740993.0",
        "9.007199254740993e15",
    ] {
        assert!(JsonSanitizer::new().parse::<Value>(raw).is_err(), "{raw}");
    }
}

// Lossy decoders keep one of the duplicate values, so a later member can flip a
// completion marker, erase a finding array or change a nested severity. Each
// path that converts the duplicate-bearing object must refuse it before
// conversion, including when normalization or opt-in repair also ran.
#[test]
fn duplicates_are_refused_on_every_path_that_converts_them() {
    let repair = ParseConfig::new().with_repair_truncated(true);
    for (raw, config, operation) in [
        (r#"{"done":false,"done":true}"#, ParseConfig::new(), None),
        (
            r#"{"f":[{"s":"critical"}],"f":[]}"#,
            ParseConfig::new(),
            None,
        ),
        (
            r#"{"f":[{"s":"critical","s":"nit"}],"done":true}"#,
            ParseConfig::new(),
            None,
        ),
        (
            r#"{"done":false,"done":true,}"#,
            ParseConfig::new(),
            Some("syntax_normalization"),
        ),
        (
            "```json\n{\"done\":false,\"done\":true}\n```",
            ParseConfig::new(),
            Some("extract_candidate"),
        ),
        (
            r#"{"done":false,"done":true,"f":["#,
            repair.clone(),
            Some("truncation_repair"),
        ),
        (
            r#"{"f":[{"s":"critical","s":"nit""#,
            repair,
            Some("truncation_repair"),
        ),
    ] {
        let rejected = llmserde::parse_with_report::<Value>(raw, config).unwrap_err();
        assert_eq!(rejected.error["code"], "duplicate_key", "{raw}");
        assert_eq!(rejected.error["stage"], "value_policy", "{raw}");
        assert_eq!(
            rejected.report.checks["deserialization"], "not_run",
            "{raw}"
        );
        let operations = rejected.report.transformations["operations"]
            .as_array()
            .unwrap();
        assert_eq!(
            operations
                .iter()
                .any(|op| Some(op["code"].as_str().unwrap()) == operation),
            operation.is_some(),
            "{raw}: {operations:?}"
        );
    }
}

// Opt-in salvage and last-candidate selection can return a value that omits a
// duplicate-bearing object. That is not silent: the report records the
// selected span and the recovery, so a strict caller can refuse it.
#[test]
fn opt_in_selection_that_skips_duplicates_is_reported() {
    let raw = r#"{"done":false,"done":true} {"a":1}"#;
    let last = llmserde::parse_with_report::<Value>(
        raw,
        ParseConfig::new().with_candidate_selection(CandidateSelection::Last),
    )
    .unwrap();
    assert_eq!(last.value, json!({"a": 1}));
    assert_eq!(last.report.selection["input_span"], json!([27, raw.len()]));
    assert_eq!(
        last.report.transformations["operations"][0]["code"],
        "extract_candidate"
    );

    let salvaged = llmserde::parse_with_report::<Value>(
        r#"{"done":false,"done":true,"f":[{"s":1,}"#,
        ParseConfig::new().with_salvage_nested(true),
    )
    .unwrap();
    assert_eq!(salvaged.value, json!({"s": 1}));
    assert_eq!(salvaged.report.disposition, "recovered");
    assert!(salvaged.report.transformations["operations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|op| op["code"] == "nested_salvage"));
}

#[test]
fn rejection_keeps_selected_utf8_range_and_operations() {
    let rejected = llmserde::parse_with_report::<Action>(
        "é {\"workspace\":\"x\",} {}",
        ParseConfig::new().with_candidate_selection(CandidateSelection::First),
    )
    .unwrap_err();
    assert_eq!(rejected.error["stage"], "deserialization");
    assert_eq!(rejected.error["input_span"], json!([3, 21]));
    assert_eq!(rejected.report.selection["candidate_ordinal"], 0);
    assert_eq!(
        rejected.report.transformations["operations"][1]["code"],
        "syntax_normalization"
    );
    assert_eq!(rejected.report.checks["original_syntax"], "failed");
    assert_eq!(rejected.report.checks["effective_syntax"], "passed");
}

#[test]
fn unknown_fields_and_defaults_remain_opaque() {
    #[derive(Debug, Deserialize)]
    struct Defaulted {
        #[serde(default)]
        workspace: u32,
    }
    let result =
        llmserde::parse_with_report::<Defaulted>(r#"{"ignored":true}"#, ParseConfig::new())
            .unwrap();
    assert_eq!(result.value.workspace, 0);
    assert_eq!(result.report.preservation["status"], "unknown");
    assert_eq!(result.report.checks["application_rules"], "not_run");
}

#[test]
fn first_and_last_include_fenced_scalars_in_source_order() {
    for (policy, expected) in [
        (CandidateSelection::First, json!(1)),
        (CandidateSelection::Last, json!({"a":2})),
    ] {
        let parser =
            JsonSanitizer::with_config(ParseConfig::new().with_candidate_selection(policy));
        assert_eq!(
            parser.parse::<Value>("```json\n1\n```\n{\"a\":2}").unwrap(),
            expected
        );
    }
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Value>("```json\n1\n```\n```json\n1\n```")
            .unwrap_err()
            .kind(),
        "ambiguous_candidates"
    );
}

#[test]
fn conversion_policy_runs_on_nested_values_even_for_ignored_fields() {
    for raw in [
        r#"{"workspace":1,"ignored":{"x":1,"x":2}}"#,
        r#"{"workspace":1,"ignored":9007199254740993}"#,
    ] {
        assert!(JsonSanitizer::new().parse::<Action>(raw).is_err());
    }
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Value>("9007199254740991")
            .unwrap(),
        json!(9007199254740991u64)
    );
}

#[cfg(feature = "json5")]
#[test]
fn explicit_json5_cannot_bypass_value_policy() {
    let parser = JsonSanitizer::with_config(ParseConfig::new().with_json5_fallback(true));
    for raw in ["{x:1,x:2}", "{x:9007199254740993}", "{x:NaN}"] {
        assert!(parser.parse::<Value>(raw).is_err(), "{raw}");
    }
    assert_eq!(parser.parse::<Value>("{x:1}").unwrap(), json!({"x":1}));
}

#[test]
fn custom_decoder_runs_once_and_only_after_policy_checks() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    #[derive(Debug)]
    struct Refuse;
    impl<'de> Deserialize<'de> for Refuse {
        fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            CALLS.fetch_add(1, Ordering::SeqCst);
            Err(serde::de::Error::custom("application refusal"))
        }
    }
    let config = ParseConfig::new().with_json5_fallback(true);
    let rejected = llmserde::parse_with_report::<Refuse>("1", config.clone()).unwrap_err();
    assert_eq!(rejected.error["stage"], "deserialization");
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
    assert!(llmserde::parse_with_report::<Refuse>(r#"{"x":1,"x":2}"#, config).is_err());
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn numbered_prose_is_not_a_competing_scalar() {
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Value>("1. Answer: {\"a\":1}")
            .unwrap(),
        json!({"a":1})
    );
}

#[test]
fn safe_boundary_decimal_is_not_changed_by_parser_rounding() {
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Value>("9007199254740991.0")
            .unwrap(),
        json!(9007199254740991.0)
    );
}
