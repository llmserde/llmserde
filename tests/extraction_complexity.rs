//! Security regressions for repeated nested candidates within the input budget.
use llmserde::{parse_with_report, CandidateSelection, ParseConfig};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[test]
fn nested_siblings_do_not_have_quadratic_rejection_cost() {
    fn measure(n: usize) -> Duration {
        let raw = "[[]] ".repeat(n);
        assert!(raw.len() < ParseConfig::default().max_raw_input_bytes);
        let start = Instant::now();
        let rejection = parse_with_report::<Value>(&raw, ParseConfig::default()).unwrap_err();
        let elapsed = start.elapsed();
        assert_eq!(rejection.error["code"], "ambiguous_candidates");
        elapsed
    }
    // Eight times the input must not require the old 64-fold containment work.
    // A generous fixed allowance tolerates timer granularity and scheduler noise.
    let small = measure(20_000);
    let large = measure(160_000);
    assert!(
        large <= small.saturating_mul(12) + Duration::from_millis(500),
        "nested candidate rejection grew quadratically: small={small:?}, large={large:?}"
    );
}

#[test]
fn ordered_selection_and_salvage_preserve_candidate_identity() {
    let raw = "[[0]] [[1]] {\"unfinished\": [[2]]";
    for salvage in [false, true] {
        let config = ParseConfig::new().with_salvage_nested(salvage);
        assert_eq!(
            parse_with_report::<Value>(raw, config.clone())
                .unwrap_err()
                .error["code"],
            "ambiguous_candidates"
        );
        let first = parse_with_report::<Value>(
            raw,
            config
                .clone()
                .with_candidate_selection(CandidateSelection::First),
        )
        .unwrap();
        assert_eq!(first.value, json!([[0]]));
        assert_eq!(first.report.disposition, "accepted");
        let last = parse_with_report::<Value>(
            raw,
            config.with_candidate_selection(CandidateSelection::Last),
        )
        .unwrap();
        assert_eq!(
            last.value,
            if salvage { json!([[2]]) } else { json!([[1]]) }
        );
        assert_eq!(
            last.report.disposition,
            if salvage { "recovered" } else { "accepted" }
        );
        assert_eq!(
            last.report.selection["candidate_ordinal"],
            if salvage { 2 } else { 1 }
        );
    }
}

#[test]
fn broken_outer_region_keeps_salvage_before_and_after_complete_candidates() {
    // Mismatched delimiters abandon an outer region, but its complete children
    // remain opt-in salvage. They must not be confused with later closed roots.
    let raw = "{[[0]]] [[1]] {[[2]]";
    let config = ParseConfig::new().with_salvage_nested(true);
    let first = parse_with_report::<Value>(
        raw,
        config
            .clone()
            .with_candidate_selection(CandidateSelection::First),
    )
    .unwrap();
    let last = parse_with_report::<Value>(
        raw,
        config.with_candidate_selection(CandidateSelection::Last),
    )
    .unwrap();
    assert_eq!(first.value, json!([[0]]));
    assert_eq!(last.value, json!([[2]]));
    assert_eq!(first.report.disposition, "recovered");
    assert_eq!(last.report.disposition, "recovered");
}
