#![cfg(feature = "json5")]
// Contract-derived cases: JSON5 1.0.0 §5 Strings.
// https://spec.json5.org/#strings
use llmserde::{parse_with_report, ParseConfig};
use serde_json::{json, Value};

#[test]
fn json5_strings_keep_delimiters_comments_and_unicode_as_content() {
    for (raw, expected) in [
        ("{a:'[[['}", "[[["),
        ("{a:'x/*keep*/y'}", "x/*keep*/y"),
        ("{a:'https://example.test'}", "https://example.test"),
        ("{a:'x,}'}", "x,}"),
        ("{a:'\\'[[['}", "'[[["),
        ("{a:'é\u{200b}/*keep*/'}", "é\u{200b}/*keep*/"),
    ] {
        for prefix in ["", "/* normalize outside */ "] {
            let input = format!("{{{prefix}a:{}}}", &raw[3..raw.len() - 1]);
            let accepted = parse_with_report::<Value>(
                &input,
                ParseConfig::new()
                    .with_json5_fallback(true)
                    .with_max_nesting_depth(1),
            )
            .unwrap();
            assert_eq!(accepted.value, json!({"a":expected}), "{input}");
            assert_eq!(accepted.report.checks["parser_route"], "json5");
            assert_eq!(accepted.report.preservation["status"], "unknown");
        }
        assert!(parse_with_report::<Value>(raw, ParseConfig::new()).is_err());
    }
}

#[test]
fn json5_string_handling_does_not_hide_real_depth_or_duplicate_names() {
    for repair in [false, true] {
        let config = ParseConfig::new()
            .with_json5_fallback(true)
            .with_max_nesting_depth(1)
            .with_repair_truncated(repair);
        let error = parse_with_report::<Value>("{a:['[']}", config).unwrap_err();
        assert_eq!(error.error["code"], "nesting_too_deep");
    }
    let error = parse_with_report::<Value>(
        "{'x':1,'\\u0078':2}",
        ParseConfig::new().with_json5_fallback(true),
    )
    .unwrap_err();
    assert_eq!(error.error["code"], "duplicate_key");
}
