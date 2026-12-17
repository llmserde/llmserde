//! Candidate discovery obeys lexical boundaries and reports recovery before
//! application decoding. Expected spans below refer to the original UTF-8 input.

use llmserde::{
    extract_all_candidates, extract_candidate, extract_last_candidate, parse_with_report,
    AcceptanceReport, CandidateSelection, JsonSanitizer, ParseConfig, SanitizeError,
};
use serde_json::{json, Value};

fn assert_selection(report: &AcceptanceReport, span: [usize; 2], ordinal: usize) {
    assert_eq!(
        report.selection,
        json!({
            "coverage": "observed",
            "input_span": span,
            "candidate_ordinal": ordinal,
            "attempt_ordinal": 0,
            "attempts": null,
        })
    );
}

fn assert_unselected(report: &AcceptanceReport) {
    assert_eq!(
        report.selection,
        json!({
            "coverage": "unknown",
            "input_span": null,
            "candidate_ordinal": null,
            "attempt_ordinal": null,
            "attempts": null,
        })
    );
    assert_eq!(
        report.transformations,
        json!({"coverage":"unknown","operations":null})
    );
    assert_eq!(report.checks["effective_syntax"], "unknown");
    assert_eq!(report.checks["value_policy"], "not_run");
    assert_eq!(report.checks["deserialization"], "not_run");
}

#[test]
fn fenced_values_under_unclosed_delimiters_require_and_report_salvage() {
    for (text, expected) in [
        ("1", json!(1)),
        ("true", json!(true)),
        ("null", Value::Null),
        ("\"text\"", json!("text")),
        ("[1]", json!([1])),
    ] {
        let raw = format!("{{\n```\n{text}\n```");
        let rejection = parse_with_report::<Value>(&raw, ParseConfig::new()).unwrap_err();
        assert_eq!(rejection.status, "rejected");
        assert_eq!(rejection.error["stage"], "extraction");
        assert_unselected(&rejection.report);

        let accepted =
            parse_with_report::<Value>(&raw, ParseConfig::new().with_salvage_nested(true)).unwrap();
        assert_eq!(accepted.value, expected);
        assert_eq!(accepted.report.disposition, "recovered");
        assert_selection(&accepted.report, [6, 6 + text.len()], 0);
        assert_eq!(
            accepted.report.outcome,
            json!({
                "was_repaired": false,
                "was_salvaged": true,
                "was_extracted": true,
                "candidate_index": 0,
                "incomplete_reason": "unclosed_delimiters",
            })
        );
        assert_eq!(
            accepted.report.transformations,
            json!({"coverage":"observed_pipeline", "operations":[
                {"code":"extract_candidate", "input_span":[6, 6 + text.len()]},
                {"code":"nested_salvage", "input_span":[6, 6 + text.len()]},
            ]})
        );
    }
}

#[test]
fn top_level_fenced_scalars_are_complete_with_or_without_a_closing_fence() {
    for raw in ["```\n1\n```", "```\n1"] {
        let accepted = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, json!(1));
        assert_eq!(accepted.report.disposition, "accepted");
        assert_selection(&accepted.report, [4, 5], 0);
        assert_eq!(
            accepted.report.outcome,
            json!({
                "was_repaired": false,
                "was_salvaged": false,
                "was_extracted": true,
                "candidate_index": 0,
                "incomplete_reason": null,
            })
        );
    }
}

#[test]
fn fences_inside_block_comments_do_not_propose_values() {
    for text in ["1", "[1]", "\"text\""] {
        let raw = format!("{{\"a\":/*\n```\n{text}\n```\n*/0}}");
        for salvage in [false, true] {
            let accepted =
                parse_with_report::<Value>(&raw, ParseConfig::new().with_salvage_nested(salvage))
                    .unwrap();
            assert_eq!(accepted.value, json!({"a":0}));
            assert_eq!(accepted.report.disposition, "accepted");
            assert_selection(&accepted.report, [0, raw.len()], 0);
            assert_eq!(accepted.report.outcome["was_extracted"], false);
            assert_eq!(accepted.report.checks["original_syntax"], "failed");
            assert_eq!(accepted.report.checks["effective_syntax"], "passed");
            assert_eq!(
                accepted.report.transformations["operations"],
                json!([{"code":"syntax_normalization", "input_span":[0,raw.len()]}])
            );
        }
    }
}

#[test]
fn fences_inside_multiline_strings_do_not_hide_the_selected_syntax_error() {
    // Literal newlines invalidate a JSON string. They must not create a
    // competing scalar proposal or replace rejection of the containing object.
    let raw = "{\"a\":\"\n```\n1\n```\n\"}";
    let rejection = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap_err();
    assert_eq!(rejection.error["stage"], "syntax");
    assert_selection(&rejection.report, [0, raw.len()], 0);
    assert_eq!(rejection.report.checks["effective_syntax"], "failed");
    assert_eq!(rejection.report.checks["deserialization"], "not_run");

    // Escaped newlines remain string data in valid JSON.
    let accepted =
        parse_with_report::<Value>(r#"{"a":"\n```\n1\n```\n"}"#, ParseConfig::new()).unwrap();
    assert_eq!(accepted.value, json!({"a":"\n```\n1\n```\n"}));
    assert_eq!(accepted.report.outcome["was_extracted"], false);
}

#[cfg(feature = "json5")]
#[test]
fn explicit_json5_string_continuations_keep_fences_inside_the_string() {
    let raw = "{a:'\\\n```\\\n1\\\n```\\\n'}";
    let accepted =
        parse_with_report::<Value>(raw, ParseConfig::new().with_json5_fallback(true)).unwrap();
    assert_eq!(accepted.value, json!({"a":"```1```"}));
    assert_eq!(accepted.report.checks["parser_route"], "json5");
    assert_eq!(accepted.report.outcome["was_extracted"], false);
    assert_selection(&accepted.report, [0, raw.len()], 0);
}

#[test]
fn hidden_fence_markers_do_not_change_later_fence_pairing_or_evidence() {
    for (raw, span) in [
        ("/*\n```\n*/\n```\n1\n```", [14, 15]),
        ("\"start\n```\nend\"\n```\n1\n```", [20, 21]),
    ] {
        let accepted = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, json!(1));
        assert_eq!(accepted.report.disposition, "accepted");
        assert_eq!(accepted.report.outcome["was_extracted"], true);
        assert_eq!(accepted.report.outcome["was_salvaged"], false);
        assert_selection(&accepted.report, span, 0);
    }
}

#[test]
fn a_closed_container_owns_its_fenced_scalar_even_when_syntax_is_invalid() {
    for raw in ["{\n```\n1\n```\n}", "[\n```\n1\n```\n]"] {
        for salvage in [false, true] {
            let rejection =
                parse_with_report::<Value>(raw, ParseConfig::new().with_salvage_nested(salvage))
                    .unwrap_err();
            assert_eq!(rejection.error["stage"], "syntax");
            assert_selection(&rejection.report, [0, raw.len()], 0);
            assert_eq!(rejection.report.transformations["operations"], json!([]));
        }
    }

    let rejection = parse_with_report::<Value>(
        "{\n[\n```\n1\n```\n]",
        ParseConfig::new().with_salvage_nested(true),
    )
    .unwrap_err();
    assert_eq!(rejection.error["stage"], "syntax");
    assert_selection(&rejection.report, [2, 15], 0);
    assert_eq!(
        rejection.report.transformations["operations"],
        json!([
            {"code":"extract_candidate", "input_span":[2,15]},
            {"code":"nested_salvage", "input_span":[2,15]},
        ])
    );
}

#[test]
fn mismatched_outer_delimiters_do_not_promote_nested_scalars_to_top_level() {
    let raw = "{\n```\n1\n```\n]\n[]";
    let accepted = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap();
    assert_eq!(accepted.value, json!([]));
    assert_eq!(accepted.report.disposition, "accepted");
    assert_selection(&accepted.report, [14, 16], 0);

    let config = ParseConfig::new().with_salvage_nested(true);
    let rejection = parse_with_report::<Value>(raw, config.clone()).unwrap_err();
    assert_eq!(rejection.error["code"], "ambiguous_candidates");
    assert_unselected(&rejection.report);
    let first = parse_with_report::<Value>(
        raw,
        config
            .clone()
            .with_candidate_selection(CandidateSelection::First),
    )
    .unwrap();
    assert_eq!(first.value, json!(1));
    assert_eq!(first.report.disposition, "recovered");
    assert_eq!(first.report.outcome["was_salvaged"], true);
    assert_eq!(first.report.outcome["was_extracted"], true);
    assert_selection(&first.report, [6, 7], 0);

    let last = parse_with_report::<Value>(
        raw,
        config.with_candidate_selection(CandidateSelection::Last),
    )
    .unwrap();
    assert_eq!(last.value, json!([]));
    assert_eq!(last.report.disposition, "accepted");
    assert_selection(&last.report, [14, 16], 1);
}

#[test]
fn candidate_identity_and_order_include_fenced_scalars_and_optional_salvage() {
    let raw = "```\n1\n```\n[]\n{\n```\n1\n```";
    for salvage in [false, true] {
        let config = ParseConfig::new().with_salvage_nested(salvage);
        assert!(matches!(
            JsonSanitizer::with_config(config.clone()).parse::<Value>(raw),
            Err(SanitizeError::AmbiguousCandidates { count })
                if count == if salvage { 3 } else { 2 }
        ));
        let first = parse_with_report::<Value>(
            raw,
            config
                .clone()
                .with_candidate_selection(CandidateSelection::First),
        )
        .unwrap();
        assert_eq!(first.value, json!(1));
        assert_eq!(first.report.disposition, "accepted");
        assert_selection(&first.report, [4, 5], 0);

        let last = parse_with_report::<Value>(
            raw,
            config.with_candidate_selection(CandidateSelection::Last),
        )
        .unwrap();
        if salvage {
            assert_eq!(last.value, json!(1));
            assert_eq!(last.report.disposition, "recovered");
            assert_selection(&last.report, [19, 20], 2);
        } else {
            assert_eq!(last.value, json!([]));
            assert_eq!(last.report.disposition, "accepted");
            assert_selection(&last.report, [10, 12], 1);
        }
    }
}

#[test]
fn one_source_range_is_one_candidate_for_both_scalar_and_structural_fences() {
    for (raw, expected, span) in [
        ("```\n1\n```", json!(1), [4, 5]),
        ("```\n[1]\n```", json!([1]), [4, 7]),
    ] {
        let accepted = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, expected);
        assert_selection(&accepted.report, span, 0);
    }
}

#[test]
fn whole_input_scalars_keep_their_original_utf8_spans() {
    for (raw, expected, span) in [
        ("42", json!(42), [0, 2]),
        (" \"é\" ", json!("é"), [1, 5]),
        ("\u{feff}  true \n", json!(true), [5, 9]),
        ("null", Value::Null, [0, 4]),
    ] {
        let accepted = parse_with_report::<Value>(raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, expected);
        assert_eq!(accepted.report.disposition, "accepted");
        assert_eq!(accepted.report.outcome["was_extracted"], false);
        assert_selection(&accepted.report, span, 0);
    }
    for prose in ["The answer is 42", "1. Answer: no JSON", " \u{feff}"] {
        assert!(parse_with_report::<Value>(prose, ParseConfig::new()).is_err());
    }
}

#[test]
fn line_comments_end_at_cr_lf_or_crlf_before_candidate_selection() {
    for ending in ["\r", "\n", "\r\n"] {
        let raw = format!("{{}}//x{ending}[]");
        let rejection = parse_with_report::<Value>(&raw, ParseConfig::new()).unwrap_err();
        assert_eq!(rejection.error["code"], "ambiguous_candidates");
        assert_eq!(rejection.error["stage"], "selection");
        assert_unselected(&rejection.report);
        let last = parse_with_report::<Value>(
            &raw,
            ParseConfig::new().with_candidate_selection(CandidateSelection::Last),
        )
        .unwrap();
        assert_eq!(last.value, json!([]));
        assert_selection(&last.report, [5 + ending.len(), 7 + ending.len()], 1);

        // The comment terminator also establishes the next Markdown line.
        let raw = format!("{{}}//x{ending}```{ending}1{ending}```");
        let rejection = parse_with_report::<Value>(&raw, ParseConfig::new()).unwrap_err();
        assert_eq!(rejection.error["code"], "ambiguous_candidates");
        assert_unselected(&rejection.report);
        let last = parse_with_report::<Value>(
            &raw,
            ParseConfig::new().with_candidate_selection(CandidateSelection::Last),
        )
        .unwrap();
        assert_eq!(last.value, json!(1));
        assert_eq!(last.report.outcome["was_extracted"], true);
        assert_selection(
            &last.report,
            [8 + 2 * ending.len(), 9 + 2 * ending.len()],
            1,
        );

        let fenced = format!("```json{ending}[1]{ending}```");
        assert_eq!(extract_candidate(&fenced).unwrap(), "[1]");
        assert_eq!(extract_last_candidate(&fenced).unwrap(), "[1]");

        let raw = format!("{{\"a\":1//x{ending}}}");
        let accepted = parse_with_report::<Value>(&raw, ParseConfig::new()).unwrap();
        assert_eq!(accepted.value, json!({"a":1}));
        assert_selection(&accepted.report, [0, raw.len()], 0);
        assert_eq!(
            accepted.report.transformations["operations"],
            json!([{"code":"syntax_normalization", "input_span":[0,raw.len()]}])
        );

        let raw = format!("{{}}// []{{[[{ending}");
        let accepted =
            parse_with_report::<Value>(&raw, ParseConfig::new().with_max_nesting_depth(1)).unwrap();
        assert_eq!(accepted.value, json!({}));
        assert_selection(&accepted.report, [0, 2], 0);
    }
}

#[test]
fn scalar_fence_recovery_obeys_raw_candidate_and_depth_limits() {
    let raw = "{\n```\n1\n```";
    let recovery = ParseConfig::new()
        .with_salvage_nested(true)
        .with_repair_truncated(true);
    for (config, code) in [
        (
            recovery.clone().with_max_raw_input_bytes(raw.len() - 1),
            "input_too_large",
        ),
        (recovery.clone().with_max_json_bytes(0), "input_too_large"),
        (
            recovery.clone().with_max_nesting_depth(0),
            "nesting_too_deep",
        ),
    ] {
        let rejection = parse_with_report::<Value>(raw, config).unwrap_err();
        assert_eq!(rejection.error["code"], code);
        assert_eq!(rejection.error["stage"], "limit");
        assert_unselected(&rejection.report);
    }
    let accepted = parse_with_report::<Value>(
        raw,
        recovery
            .with_max_raw_input_bytes(raw.len())
            .with_max_json_bytes(1)
            .with_max_nesting_depth(1),
    )
    .unwrap();
    assert_eq!(accepted.value, json!(1));
    assert_eq!(accepted.report.disposition, "recovered");
    assert_selection(&accepted.report, [6, 7], 0);
}

#[test]
fn heuristic_all_and_last_merge_completed_and_salvaged_regions_in_source_order() {
    for (raw, expected) in [
        ("{[0]] [1]", vec!["[0]", "[1]"]),
        ("[0] {[1]", vec!["[0]", "[1]"]),
        ("{[0]] [1] {[2]", vec!["[0]", "[1]", "[2]"]),
        ("[0] [1]", vec!["[0]", "[1]"]),
    ] {
        assert_eq!(extract_all_candidates(raw), expected);
        assert_eq!(
            extract_last_candidate(raw).unwrap(),
            *expected.last().unwrap()
        );
    }
    let raw = "{[]] [] {[]";
    let offsets: Vec<usize> = extract_all_candidates(raw)
        .iter()
        .map(|candidate| candidate.as_ptr() as usize - raw.as_ptr() as usize)
        .collect();
    assert_eq!(offsets, vec![1, 5, 9]);

    let raw = "[0]\n```json\n[1]\n```\n[2]";
    assert_eq!(extract_candidate(raw).unwrap(), "[1]");
    assert_eq!(extract_all_candidates(raw), vec!["[0]", "[1]", "[2]"]);
    assert_eq!(extract_last_candidate(raw).unwrap(), "[2]");
}
