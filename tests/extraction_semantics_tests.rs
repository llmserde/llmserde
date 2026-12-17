//! Regressions for the extraction and repair defects in the external audit.

use llmserde::{
    extract_all_candidates, extract_last_candidate, normalize, parse_llm_json,
    repair_truncated_json, JsonSanitizer, ParseConfig, SanitizeError,
};
use std::time::{Duration, Instant};

/// Unclosed fences must cost linear time. `n` of them previously triggered an
/// O(n^2) rescan: 127 KiB took 592 ms, and the 2 MiB input cap allowed minutes.
#[test]
fn unclosed_fences_scale_linearly() {
    let unit = "```json\n{\"a\":1\n";
    let build = |kib: usize| unit.repeat(kib * 1024 / unit.len());

    let started = Instant::now();
    let _: Result<serde_json::Value, _> = parse_llm_json(&build(512));
    let elapsed = started.elapsed();

    assert!(
        elapsed < Duration::from_secs(2),
        "512 KiB of unclosed fences took {elapsed:?}; the fence pass is likely quadratic again"
    );
}

/// A stray `{` in prose used to abort extraction, hiding a valid object.
#[test]
fn a_stray_opener_does_not_hide_a_later_object() {
    let raw = r#"I was going to write { but changed my mind. Here: {"ok":1}"#;

    // The object is nested inside the stray opener, so by default this fails
    // closed rather than guessing.
    assert!(matches!(
        parse_llm_json::<serde_json::Value>(raw),
        Err(SanitizeError::ExtractionFailed)
    ));

    // Opting into salvage recovers it, and says so.
    let sanitizer = JsonSanitizer::with_config(ParseConfig::new().with_salvage_nested(true));
    let outcome = sanitizer
        .parse_with_outcome::<serde_json::Value>(raw)
        .expect("salvage must recover the object");
    assert_eq!(outcome.value, serde_json::json!({"ok": 1}));
    assert!(outcome.was_salvaged, "an approximation must be reported");
}

/// A truncated object must not silently yield one of its inner values.
#[test]
fn a_truncated_object_is_not_reported_as_its_inner_array() {
    let raw = r#"{"tool": "read_file", "args": ["a", "b"]"#;

    // `serde_json::Value` accepts anything, so this is exactly the case where a
    // fragment would slip through unnoticed.
    assert!(matches!(
        parse_llm_json::<serde_json::Value>(raw),
        Err(SanitizeError::ExtractionFailed)
    ));
}

/// Extraction must skip comments, as normalization already does.
#[test]
fn a_brace_inside_a_comment_does_not_terminate_the_candidate() {
    let value: serde_json::Value =
        parse_llm_json("{\"a\": 1 /* } not real */, \"b\": 2}").expect("must parse");
    assert_eq!(value, serde_json::json!({"a": 1, "b": 2}));
}

/// Deleting a block comment fused the tokens either side, silently producing a
/// different value.
#[test]
fn block_comments_do_not_fuse_adjacent_tokens() {
    assert_eq!(normalize("[1/*x*/2]"), "[1 2]");
    // The input is genuinely malformed, so failing is the honest outcome.
    assert!(parse_llm_json::<serde_json::Value>("[1/*x*/2]").is_err());
}

/// Repair is an approximation, so it is opt-in and always flagged.
#[test]
fn truncation_repair_is_opt_in_and_reported() {
    let raw = r#"{"key": "val"#;

    assert!(
        parse_llm_json::<serde_json::Value>(raw).is_err(),
        "repair must not happen invisibly"
    );

    let sanitizer = JsonSanitizer::with_config(ParseConfig::new().with_repair_truncated(true));
    let outcome = sanitizer
        .parse_with_outcome::<serde_json::Value>(raw)
        .expect("repair must be reachable when enabled");
    assert_eq!(outcome.value, serde_json::json!({"key": "val"}));
    assert!(outcome.was_repaired);
    assert!(outcome.incomplete_reason.is_some());
}

/// Repair documents that its output is valid JSON, so malformed input — which
/// is not merely truncated — must be refused.
#[test]
fn repair_refuses_malformed_input() {
    for malformed in ["{]", "{\"a\":[}", "[{]"] {
        assert_eq!(
            repair_truncated_json(malformed),
            None,
            "{malformed:?} is malformed, not truncated"
        );
    }

    // Genuinely truncated input still repairs, and the result parses.
    let repaired = repair_truncated_json(r#"{"a": [1, 2"#).expect("truncated input repairs");
    serde_json::from_str::<serde_json::Value>(&repaired).expect("repaired output must parse");
}

/// Candidates are ordered by position; fences no longer jump the queue.
#[test]
fn candidates_follow_appearance_order() {
    let raw = "first {\"unfenced\":1} then\n```json\n{\"fenced\":2}\n```";
    assert_eq!(
        extract_all_candidates(raw),
        vec!["{\"unfenced\":1}", "{\"fenced\":2}"]
    );

    // `Last` means last by position, not "the last fence".
    assert_eq!(extract_last_candidate(raw).unwrap(), "{\"fenced\":2}");

    let reversed = "```json\n{\"fenced\":1}\n```\nthen {\"unfenced\":2}";
    assert_eq!(
        extract_last_candidate(reversed).unwrap(),
        "{\"unfenced\":2}",
        "later unfenced JSON must win over an earlier fence"
    );
}

/// RFC 8259 allows any JSON value at the top level, and `parse_llm_json` is
/// generic over `DeserializeOwned`, so refusing scalars contradicted the
/// signature.
#[test]
fn scalar_json_roots_are_valid_documents() {
    assert_eq!(parse_llm_json::<i32>("42").unwrap(), 42);
    assert!(parse_llm_json::<bool>("true").unwrap());
    assert_eq!(parse_llm_json::<String>("\"text\"").unwrap(), "text");
    assert_eq!(
        parse_llm_json::<serde_json::Value>("null").unwrap(),
        serde_json::Value::Null
    );
    assert_eq!(parse_llm_json::<f64>("  2.5  ").unwrap(), 2.5);
    assert_eq!(parse_llm_json::<i32>("```json\n42\n```").unwrap(), 42);
}

/// Prose must not be handed to the parser just because scalars are allowed.
#[test]
fn prose_is_still_not_json() {
    for raw in ["not json at all", "The answer is 42", "", "   "] {
        assert!(
            parse_llm_json::<serde_json::Value>(raw).is_err(),
            "{raw:?} must not parse"
        );
    }
}
