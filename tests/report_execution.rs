//! Execution evidence must follow the parser that performed the policy preflight.
use llmserde::{parse_with_report, AcceptanceReport, JsonSanitizer, ParseConfig};
use serde::{de::IgnoredAny, Deserialize};
use serde_json::{json, Value};

fn checks(
    original: &str,
    effective: &str,
    policy: &str,
    deserialization: &str,
    route: &str,
) -> Value {
    json!({
        "original_syntax": original,
        "effective_syntax": effective,
        "value_policy": policy,
        "deserialization": deserialization,
        "parser_route": route,
        "schema": "not_run",
        "application_type": "not_run",
        "application_rules": "not_run",
    })
}

fn assert_selection(report: &AcceptanceReport, start: usize, end: usize) {
    assert_eq!(
        report.selection,
        json!({
            "coverage": "observed",
            "input_span": [start, end],
            "candidate_ordinal": 0,
            "attempt_ordinal": 0,
            "attempts": null,
        })
    );
}

fn nested_array(depth: usize) -> String {
    format!("{}0{}", "[".repeat(depth), "]".repeat(depth))
}

#[test]
fn strict_json_whitespace_does_not_count_as_normalization() {
    for ws in [" ", "\t", "\n", "\r", "\r\n"] {
        let raw = format!("{{{ws}\"a\":{ws}1,{ws}\"b\":{ws}2{ws}}}");
        let accepted = parse_with_report::<Value>(&raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, json!({"a":1,"b":2}));
        assert_eq!(accepted.report.checks["original_syntax"], "passed");
        assert_eq!(
            accepted.report.transformations["operations"],
            json!([]),
            "{ws:?}"
        );
        assert_selection(&accepted.report, 0, raw.len());
    }
}

#[test]
fn depth_127_uses_strict_preflight_with_either_fallback_setting() {
    let raw = nested_array(127);
    for fallback in [false, true] {
        let accepted =
            parse_with_report::<IgnoredAny>(&raw, ParseConfig::new().with_json5_fallback(fallback))
                .unwrap();
        assert_eq!(accepted.report.disposition, "accepted");
        assert_eq!(
            accepted.report.checks,
            checks("passed", "passed", "passed", "passed", "serde_json")
        );
        assert_selection(&accepted.report, 0, 255);
        assert_eq!(
            accepted.report.transformations,
            json!({"coverage": "observed_pipeline", "operations": []})
        );
    }
}

#[test]
fn depth_128_keeps_strict_parser_refusal_visible() {
    let raw = nested_array(128);
    // The extraction budget admits this candidate; serde_json's independent
    // recursive preflight budget does not. IgnoredAny alone would accept it.
    for max_depth in [128, 512] {
        let rejection = parse_with_report::<IgnoredAny>(
            &raw,
            ParseConfig::new().with_max_nesting_depth(max_depth),
        )
        .unwrap_err();
        assert_eq!(
            rejection.error,
            json!({"code": "parse_failed", "stage": "syntax",
                "input_span": [0, 257], "path": null})
        );
        assert_eq!(
            rejection.report.checks,
            checks("passed", "failed", "not_run", "not_run", "unknown")
        );
        assert_eq!(rejection.report.disposition, "rejected");
        assert_eq!(rejection.report.outcome, Value::Null);
        assert_selection(&rejection.report, 0, 257);
    }
}

#[cfg(feature = "json5")]
#[test]
fn depth_128_records_the_explicit_json5_fallback_that_ran() {
    let raw = nested_array(128);
    let accepted =
        parse_with_report::<IgnoredAny>(&raw, ParseConfig::new().with_json5_fallback(true))
            .unwrap();
    assert_eq!(accepted.report.disposition, "accepted");
    assert_eq!(
        accepted.report.checks,
        checks("passed", "passed", "passed", "passed", "json5")
    );
    assert_eq!(accepted.report.policy["json5_fallback"], true);
    assert_selection(&accepted.report, 0, 257);
    assert_eq!(
        accepted.report.outcome,
        json!({"was_repaired": false, "was_salvaged": false,
            "was_extracted": false, "candidate_index": 0, "incomplete_reason": null})
    );
}

#[cfg(not(feature = "json5"))]
#[test]
fn unavailable_json5_cannot_change_the_depth_128_result() {
    let raw = nested_array(128);
    let rejection =
        parse_with_report::<IgnoredAny>(&raw, ParseConfig::new().with_json5_fallback(true))
            .unwrap_err();
    assert_eq!(rejection.report.policy["json5_fallback"], false);
    assert_eq!(
        rejection.report.checks,
        checks("passed", "failed", "not_run", "not_run", "unknown")
    );
    assert_eq!(
        rejection.error,
        json!({"code": "parse_failed", "stage": "syntax",
            "input_span": [0, 257], "path": null})
    );
    assert_selection(&rejection.report, 0, 257);
}

#[test]
fn extraction_depth_limit_precedes_fallback_and_repair() {
    let raw = nested_array(128);
    for fallback in [false, true] {
        let rejection = parse_with_report::<IgnoredAny>(
            &raw,
            ParseConfig::new()
                .with_max_nesting_depth(127)
                .with_json5_fallback(fallback)
                .with_repair_truncated(true),
        )
        .unwrap_err();
        assert_eq!(
            rejection.error,
            json!({"code": "nesting_too_deep", "stage": "limit",
                "input_span": null, "path": null})
        );
        assert_eq!(
            rejection.report.checks,
            checks("unknown", "unknown", "not_run", "not_run", "unknown")
        );
        assert_eq!(
            rejection.report.selection,
            json!({"coverage": "unknown", "input_span": null,
                "candidate_ordinal": null, "attempt_ordinal": null, "attempts": null})
        );
        assert_eq!(
            rejection.report.transformations,
            json!({"coverage": "unknown", "operations": null})
        );
    }
}

#[derive(Debug, Deserialize)]
struct Action {
    ok: bool,
}

#[test]
fn strict_numeric_policy_keeps_its_route_with_fallback_enabled() {
    for number in [
        "9007199254740992",
        "9007199254740992.0",
        "9.007199254740992e15",
        "18446744073709551616",
        "-9223372036854775809",
    ] {
        let raw = format!(r#"{{"ok":true,"ignored":{number}}}"#);
        let rejection =
            parse_with_report::<Action>(&raw, ParseConfig::new().with_json5_fallback(true))
                .unwrap_err();
        assert_eq!(
            rejection.error,
            json!({"code": "unsafe_integer", "stage": "value_policy",
                "input_span": [0, raw.len()], "path": null}),
            "{number}"
        );
        assert_eq!(
            rejection.report.checks,
            checks("passed", "passed", "failed", "not_run", "serde_json"),
            "{number}"
        );
        assert_selection(&rejection.report, 0, raw.len());
    }
    let accepted = parse_with_report::<Action>(
        r#"{"ok":true,"ignored":9007199254740991}"#,
        ParseConfig::new().with_json5_fallback(true),
    )
    .unwrap();
    assert!(accepted.value.ok);
    assert_eq!(
        accepted.report.checks,
        checks("passed", "passed", "passed", "passed", "serde_json")
    );
}

#[cfg(feature = "json5")]
#[test]
fn json5_integer_widths_and_hex_obey_policy_before_ignored_fields() {
    for number in [
        "9007199254740992",
        "-9007199254740992",
        "18446744073709551615",
        "-9223372036854775808",
        "18446744073709551616",
        "-9223372036854775809",
        "340282366920938463463374607431768211455",
        "-170141183460469231731687303715884105728",
        "0x20000000000000",
        "-0x20000000000000",
        "0x10000000000000000",
        "-0x8000000000000001",
        "0xffffffffffffffffffffffffffffffff",
        "-0x80000000000000000000000000000000",
    ] {
        let candidate = format!("{{ok:true,ignored:{{x:{number}}}}}");
        let raw = format!("é {candidate} end");
        let config = ParseConfig::new().with_json5_fallback(true);
        let rejection = parse_with_report::<Action>(&raw, config.clone()).unwrap_err();
        assert_eq!(
            rejection.error,
            json!({"code": "unsafe_integer", "stage": "value_policy",
                "input_span": [3, 3 + candidate.len()], "path": null}),
            "{number}"
        );
        assert_eq!(
            rejection.report.checks,
            checks("failed", "passed", "failed", "not_run", "json5"),
            "{number}"
        );
        assert_selection(&rejection.report, 3, 3 + candidate.len());
        assert_eq!(
            rejection.report.transformations,
            json!({"coverage": "observed_pipeline", "operations": [
                {"code": "extract_candidate", "input_span": [3, 3 + candidate.len()]}
            ]})
        );
        let legacy = JsonSanitizer::with_config(config)
            .parse::<IgnoredAny>(&raw)
            .unwrap_err();
        assert_eq!(legacy.kind(), "unsafe_integer", "{number}");
        assert!(!legacy.should_retry(), "{number}");
        assert!(!legacy.counts_against_budget(), "{number}");
        assert_eq!(legacy.sanitized_input(), None);
    }
}

#[cfg(feature = "json5")]
#[test]
fn json5_safe_integer_controls_still_decode_their_values() {
    for (number, expected) in [
        ("0", 0_i64),
        ("-0", 0),
        ("+1", 1),
        ("9007199254740991", 9_007_199_254_740_991),
        ("-9007199254740991", -9_007_199_254_740_991),
        ("0x1fffffffffffff", 9_007_199_254_740_991),
        ("-0x1fffffffffffff", -9_007_199_254_740_991),
    ] {
        let raw = format!("{{x:{number}}}");
        let accepted = parse_with_report::<std::collections::BTreeMap<String, i64>>(
            &raw,
            ParseConfig::new().with_json5_fallback(true),
        )
        .unwrap();
        assert_eq!(accepted.value["x"], expected, "{number}");
        assert_eq!(
            accepted.report.checks,
            checks("failed", "passed", "passed", "passed", "json5")
        );
        assert_selection(&accepted.report, 0, raw.len());
    }
}

#[test]
fn early_policy_error_does_not_certify_the_remaining_syntax_or_change_route() {
    for raw in [
        r#"{"x":1,"x":2,"broken":tru}"#,
        r#"{"x":1,"x":2,"broken":}"#,
        // This tail is valid JSON5, but strict JSON already refused a duplicate.
        r#"{"x":1,"x":2,extension:true}"#,
    ] {
        let rejection =
            parse_with_report::<IgnoredAny>(raw, ParseConfig::new().with_json5_fallback(true))
                .unwrap_err();
        assert_eq!(
            rejection.error,
            json!({"code": "duplicate_key", "stage": "value_policy",
                "input_span": [0, raw.len()], "path": null})
        );
        assert_eq!(
            rejection.report.checks,
            checks("failed", "failed", "failed", "not_run", "serde_json")
        );
        assert_selection(&rejection.report, 0, raw.len());
    }
}

#[cfg(feature = "json5")]
#[test]
fn json5_early_policy_error_does_not_certify_the_remaining_syntax() {
    let raw = "{x:1,x:2,broken:}";
    let rejection =
        parse_with_report::<IgnoredAny>(raw, ParseConfig::new().with_json5_fallback(true))
            .unwrap_err();
    assert_eq!(
        rejection.error,
        json!({"code": "duplicate_key", "stage": "value_policy",
            "input_span": [0, raw.len()], "path": null})
    );
    assert_eq!(
        rejection.report.checks,
        checks("failed", "failed", "failed", "not_run", "json5")
    );
    assert_selection(&rejection.report, 0, raw.len());
}

#[cfg(feature = "json5")]
#[test]
fn decoder_rejection_records_the_observed_route_without_retrying() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static CALLS: AtomicUsize = AtomicUsize::new(0);
    #[derive(Debug)]
    struct Refuse;
    impl<'de> Deserialize<'de> for Refuse {
        fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            CALLS.fetch_add(1, Ordering::SeqCst);
            Err(serde::de::Error::custom("private application refusal"))
        }
    }
    for (raw, route, original) in [
        (r#"{"x":1}"#, "serde_json", "passed"),
        ("{x:1}", "json5", "failed"),
    ] {
        let before = CALLS.load(Ordering::SeqCst);
        let rejection =
            parse_with_report::<Refuse>(raw, ParseConfig::new().with_json5_fallback(true))
                .unwrap_err();
        assert_eq!(CALLS.load(Ordering::SeqCst), before + 1);
        assert_eq!(
            rejection.error,
            json!({"code": "parse_failed", "stage": "deserialization",
                "input_span": [0, raw.len()], "path": null})
        );
        assert_eq!(
            rejection.report.checks,
            checks(original, "passed", "passed", "failed", route)
        );
        assert_selection(&rejection.report, 0, raw.len());
        assert!(!serde_json::to_string(&rejection)
            .unwrap()
            .contains("private application refusal"));
    }
    for raw in [r#"{"x":1,"x":2}"#, "{x:18446744073709551616}"] {
        let before = CALLS.load(Ordering::SeqCst);
        let rejection =
            parse_with_report::<Refuse>(raw, ParseConfig::new().with_json5_fallback(true))
                .unwrap_err();
        assert_eq!(rejection.error["stage"], "value_policy");
        assert_eq!(rejection.report.checks["deserialization"], "not_run");
        assert_eq!(CALLS.load(Ordering::SeqCst), before);
    }
}

#[test]
fn disabled_json5_retains_syntax_failure_before_numeric_policy() {
    let raw = "{x:18446744073709551616}";
    let rejection = parse_with_report::<IgnoredAny>(raw, ParseConfig::new()).unwrap_err();
    assert_eq!(
        rejection.error,
        json!({"code": "parse_failed", "stage": "syntax",
            "input_span": [0, raw.len()], "path": null})
    );
    assert_eq!(
        rejection.report.checks,
        checks("failed", "failed", "not_run", "not_run", "unknown")
    );
    assert_selection(&rejection.report, 0, raw.len());
    let legacy = JsonSanitizer::new().parse::<IgnoredAny>(raw).unwrap_err();
    assert!(legacy.should_retry());
    assert!(legacy.counts_against_budget());
}
