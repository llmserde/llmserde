use llmserde::normalize;
use llmserde::{is_json_complete, parse_llm_json, JsonSanitizer, ParseConfig, SanitizeError};
use serde::Deserialize;
use std::borrow::Cow;

#[derive(Debug, Deserialize, PartialEq)]
struct Action {
    tool: String,
    args: Vec<String>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Flag {
    ok: bool,
}

#[derive(Debug, Deserialize, PartialEq)]
struct AValue {
    a: i32,
}

#[derive(Debug, Deserialize, PartialEq)]
struct UrlValue {
    url: String,
}

#[derive(Debug, Deserialize, PartialEq)]
struct RegexValue {
    regex: String,
}

#[test]
fn competing_fences_require_selection() {
    let raw = include_str!("fixtures/llama_markdown_wrap.txt");
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Action>(raw)
            .unwrap_err()
            .kind(),
        "ambiguous_candidates"
    );
}

#[test]
fn handles_trailing_commas_and_comments() {
    let raw = include_str!("fixtures/qwen_trailing_comma.txt");
    let sanitizer = JsonSanitizer::new();

    let action: Action = sanitizer.parse(raw).expect("must parse");

    assert_eq!(
        action,
        Action {
            tool: "read_file".to_owned(),
            args: vec!["config.toml".to_owned()],
        }
    );
}

#[test]
fn competing_bare_blocks_require_selection() {
    let raw = include_str!("fixtures/multiple_json_blocks.txt");
    assert_eq!(
        JsonSanitizer::new()
            .parse::<Action>(raw)
            .unwrap_err()
            .kind(),
        "ambiguous_candidates"
    );
}

#[test]
fn handles_prose_before_json() {
    let raw = include_str!("fixtures/prose_before_json.txt");
    let sanitizer = JsonSanitizer::new();

    let action: Action = sanitizer.parse(raw).expect("must parse");

    assert_eq!(
        action,
        Action {
            tool: "search".to_owned(),
            args: vec!["rust".to_owned()],
        }
    );
}

#[test]
fn reports_truncated_json_as_extraction_failure() {
    let raw = include_str!("fixtures/truncated_json.txt");
    let sanitizer = JsonSanitizer::new();

    let err = sanitizer
        .parse::<Action>(raw)
        .expect_err("truncated payload should fail");

    assert!(matches!(err, SanitizeError::ExtractionFailed));
    assert!(err.should_retry());
}

#[test]
fn parses_top_level_array() {
    let raw = include_str!("fixtures/json_array.txt");
    let sanitizer = JsonSanitizer::new();

    let values: Vec<i32> = sanitizer.parse(raw).expect("must parse array");

    assert_eq!(values, vec![1, 2, 3]);
}

#[test]
fn trailing_comma_ignores_comments_and_whitespace() {
    let raw = include_str!("fixtures/comments_and_trailing.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: AValue = sanitizer.parse(raw).expect("must parse cleaned object");

    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn supports_fence_spacing_and_case_variants() {
    let raw = include_str!("fixtures/fence_whitespace.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: Flag = sanitizer.parse(raw).expect("must parse fence variant");

    assert_eq!(parsed, Flag { ok: true });
}

#[test]
fn reports_json_completion_for_balanced_input() {
    assert!(is_json_complete("{\"a\":[1,2,3]}"));
    assert!(!is_json_complete("{\"a\":[1,2,3}"));
    assert!(!is_json_complete("{\"a\":\"hello"));
}

#[test]
fn convenience_parser_works() {
    let parsed: AValue = parse_llm_json("{\"a\":1}").expect("must parse");
    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn preserves_url_comment_markers_inside_string() {
    let raw = include_str!("fixtures/url_in_string.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: UrlValue = sanitizer.parse(raw).expect("must parse");
    assert_eq!(parsed.url, "https://x.com/a//b");
}

#[test]
fn preserves_block_comment_markers_inside_string() {
    let raw = include_str!("fixtures/block_comment_in_string.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: RegexValue = sanitizer.parse(raw).expect("must parse");
    assert_eq!(parsed.regex, "a/* b */c");
}

#[test]
fn parses_bom_prefixed_json() {
    let raw = include_str!("fixtures/bom_prefix.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: AValue = sanitizer.parse(raw).expect("must parse BOM-prefixed JSON");
    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn rejects_input_larger_than_max_raw_input_bytes() {
    let mut config = ParseConfig::default();
    config.max_raw_input_bytes = 5;
    let sanitizer = JsonSanitizer::with_config(config);

    let err = sanitizer
        .parse::<AValue>("{\"a\":1}")
        .expect_err("should fail with raw input limit");

    assert!(matches!(
        err,
        SanitizeError::InputTooLarge { size: _, max: 5 }
    ));
}

#[test]
fn parse_config_builder_methods_customize_configuration() {
    let config = ParseConfig::new()
        .with_json5_fallback(false)
        .with_max_raw_input_bytes(128)
        .with_max_json_bytes(64)
        .with_candidate_selection(llmserde::CandidateSelection::Last)
        .with_max_nesting_depth(32);

    assert!(!config.json5_fallback);
    assert_eq!(config.max_raw_input_bytes, 128);
    assert_eq!(config.max_json_bytes, 64);
    assert_eq!(
        config.candidate_selection,
        llmserde::CandidateSelection::Last
    );
    assert_eq!(config.max_nesting_depth, 32);
}

#[test]
fn strips_trailing_comma_before_block_comment_and_closer() {
    let raw = include_str!("fixtures/comma_before_block_comment_closer.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: AValue = sanitizer.parse(raw).expect("must parse cleaned object");
    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn strips_trailing_comma_before_line_comment_and_closer() {
    let raw = include_str!("fixtures/comma_before_line_comment_closer.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: AValue = sanitizer.parse(raw).expect("must parse cleaned object");
    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn extracts_json_when_fences_are_nested() {
    let raw = include_str!("fixtures/nested_fences.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: AValue = sanitizer.parse(raw).expect("must parse nested fenced json");
    assert_eq!(parsed, AValue { a: 1 });
}

#[test]
fn rejects_deeply_nested_json() {
    // 300-deep array nesting exceeds the custom limit of 64
    let mut nested = String::new();
    for _ in 0..300 {
        nested.push('[');
    }
    nested.push('1');
    for _ in 0..300 {
        nested.push(']');
    }

    let mut config = ParseConfig::default();
    config.max_nesting_depth = 64;
    let sanitizer = JsonSanitizer::with_config(config);
    assert!(
        sanitizer.parse::<serde_json::Value>(&nested).is_err(),
        "expected extraction to fail for deeply nested input"
    );
}

#[test]
fn accepts_nested_json_within_depth_limit() {
    let mut nested = String::new();
    for _ in 0..10 {
        nested.push('[');
    }
    nested.push('1');
    for _ in 0..10 {
        nested.push(']');
    }

    let mut config = ParseConfig::default();
    config.max_nesting_depth = 64;
    let sanitizer = JsonSanitizer::with_config(config);
    assert!(
        sanitizer.parse::<serde_json::Value>(&nested).is_ok(),
        "10-level nesting should be accepted"
    );
}

#[test]
fn preserves_escaped_quotes_and_backslashes_in_strings() {
    let raw = include_str!("fixtures/escaped_quotes_backslashes.txt");
    let sanitizer = JsonSanitizer::new();

    let parsed: serde_json::Value = sanitizer.parse(raw).expect("must parse escaped strings");
    let expected: serde_json::Value =
        serde_json::from_str(raw).expect("fixture itself must be valid json");
    assert_eq!(parsed, expected);
}

// ── Single-pass normalize correctness ────────────────────────────────

#[test]
fn normalize_returns_borrowed_for_clean_json() {
    let clean = r#"{"url":"https://x.com/a//b","data":"hello"}"#;
    let result = normalize(clean);
    assert!(
        matches!(result, Cow::Borrowed(_)),
        "clean JSON with URL should not trigger allocation"
    );
}

#[test]
fn normalize_returns_borrowed_for_json_with_cjk() {
    // U+FF01 (！) encodes as EF BC 81 — shares the 0xEF BOM prefix byte.
    // The old needs_normalization() would false-positive here.
    let clean = "{\"greeting\":\"こんにちは！世界\"}";
    let result = normalize(clean);
    assert!(
        matches!(result, Cow::Borrowed(_)),
        "CJK JSON should not trigger allocation (0xEF is not BOM)"
    );
}

#[test]
fn normalize_returns_borrowed_for_comma_in_string() {
    // ", }" inside a string must not be mistaken for a trailing comma.
    let clean = r#"{"text":"hello, }"}"#;
    let result = normalize(clean);
    assert!(
        matches!(result, Cow::Borrowed(_)),
        "comma-closer pattern inside string should not trigger normalization"
    );
}

#[test]
fn normalize_strips_bom_even_with_cjk() {
    let input = "\u{FEFF}{\"a\":1}";
    let result = normalize(input);
    assert!(matches!(result, Cow::Owned(_)));
    assert_eq!(&*result, "{\"a\":1}");
}

#[test]
fn normalize_handles_line_comment_at_eof_without_newline() {
    let input = "{\"a\":1} // end";
    let result = normalize(input);
    assert_eq!(&*result, "{\"a\":1} ");
}

#[test]
fn normalize_handles_unclosed_block_comment() {
    let input = "{\"a\":1} /* never closed";
    let result = normalize(input);
    // Block comment body is stripped up to EOF
    assert_eq!(&*result, "{\"a\":1} ");
}

// ── O(n) extraction guards ───────────────────────────────────────────

#[test]
fn many_unclosed_openers_refuse_the_depth_limit_even_after_a_candidate() {
    // Large adversarial suffixes must stop at the extraction depth ceiling,
    // even when a complete candidate appeared before the suffix.
    let n = 50_000;
    let mut input = "{\"a\":1}\n".to_string();
    for _ in 0..n {
        input.push('{');
    }
    let mut config = ParseConfig::default();
    config.candidate_selection = llmserde::CandidateSelection::Last;
    let sanitizer = JsonSanitizer::with_config(config);
    let error = sanitizer.parse::<AValue>(&input).unwrap_err();
    assert!(matches!(error, SanitizeError::NestingTooDeep { max: 512 }));
}

// ── ParseFailed sanitized_input truncation ───────────────────────────

#[test]
fn parse_failed_truncates_large_sanitized_input() {
    // Build a syntactically valid JSON string that won't deserialize into AValue
    let large = format!("{{\"wrong_key\":\"{}\"}}", "x".repeat(2000));
    let err = parse_llm_json::<AValue>(&large).expect_err("must fail");
    if let SanitizeError::ParseFailed {
        sanitized_input: Some(sanitized_input),
        ..
    } = &err
    {
        assert!(
            sanitized_input.len() <= 1100,
            "sanitized_input should be truncated, got {} bytes",
            sanitized_input.len()
        );
        assert!(sanitized_input.ends_with("...[truncated]"));
    } else {
        panic!("expected ParseFailed, got {err:?}");
    }
}

#[test]
fn confidential_parse_errors_keep_stage_and_location_without_input() {
    let sanitizer = JsonSanitizer::with_config(ParseConfig::new().with_error_input_capture(false));
    let marker = "PRIVATE_INPUT_FIXTURE";
    for (input, attempted) in [
        (format!(r#"{{"a":"{marker}"}}"#), true),
        (format!(r#"{{"{marker}": !}}"#), false),
    ] {
        let error = sanitizer.parse::<AValue>(&input).unwrap_err();
        let SanitizeError::ParseFailed {
            source,
            deserialization_attempted,
            ..
        } = &error
        else {
            panic!("expected a parse failure");
        };
        assert_eq!(*deserialization_attempted, attempted);
        assert_eq!(source.line(), 1);
        assert!(source.column() > 0);
        assert_eq!(error.sanitized_input(), None);
        assert!(!format!("{error:?} {error} {source}").contains(marker));
    }
}

#[cfg(feature = "json5")]
#[test]
fn confidential_json5_decoder_failure_omits_input() {
    let config = ParseConfig::new()
        .with_json5_fallback(true)
        .with_error_input_capture(false);
    let error = JsonSanitizer::with_config(config)
        .parse::<AValue>("{a:'PRIVATE_JSON5_FIXTURE'}")
        .unwrap_err();
    assert!(matches!(
        error,
        SanitizeError::ParseFailed {
            deserialization_attempted: true,
            ..
        }
    ));
    assert_eq!(error.sanitized_input(), None);
    assert!(!format!("{error:?}").contains("PRIVATE_JSON5_FIXTURE"));
}
