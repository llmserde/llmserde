use llmserde::{parse_with_report, ParseConfig};
use serde_json::Value;
#[test]
fn portable_partial_reports() {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../contract/acceptance-cases.json")).unwrap();
    let expected: Value =
        serde_json::from_str(include_str!("../contract/expected-envelopes.json")).unwrap();
    for c in cases {
        let result = parse_with_report::<Value>(
            c["raw"].as_str().unwrap(),
            ParseConfig::new()
                .with_candidate_selection(match c["selection"].as_str() {
                    Some("first") => llmserde::CandidateSelection::First,
                    Some("last") => llmserde::CandidateSelection::Last,
                    _ => llmserde::CandidateSelection::RejectAmbiguous,
                })
                .with_json5_fallback(false)
                .with_repair_truncated(c["repair"].as_bool().unwrap_or(false))
                .with_salvage_nested(c["salvage"].as_bool().unwrap_or(false)),
        );
        let envelope = match result {
            Ok(v) => serde_json::to_value(v).unwrap(),
            Err(e) => serde_json::to_value(e).unwrap(),
        };
        assert_eq!(
            envelope,
            expected[c["id"].as_str().unwrap()],
            "complete envelope: {}",
            c["id"]
        );
        assert_eq!(envelope["status"], c["status"], "{}", c["id"]);
        if c["status"] == "accepted" {
            assert_eq!(envelope["value"], c["value"]);
            for (field, expected) in [
                ("was_repaired", "repaired"),
                ("was_salvaged", "salvaged"),
                ("was_extracted", "extracted"),
            ] {
                assert_eq!(
                    envelope["report"]["outcome"][field], c[expected],
                    "{}",
                    c["id"]
                );
            }
        } else {
            assert_eq!(envelope["error"]["code"], c["code"]);
        }
        assert_eq!(envelope["report"]["preservation"]["status"], "unknown");
        assert_eq!(envelope["report"]["checks"]["schema"], "not_run");
    }
}
