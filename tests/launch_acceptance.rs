use llmserde::{parse_with_report, ParseConfig};
use serde_json::Value;

#[test]
fn truncation_repair_cannot_bypass_depth_budget() {
    for raw in ["[[1]", "{} [[1]"] {
        let result = parse_with_report::<Value>(
            raw,
            ParseConfig::new()
                .with_max_nesting_depth(1)
                .with_repair_truncated(true),
        );
        let rejection = result.expect_err("depth limits cannot become repairable incompleteness");
        assert_eq!(rejection.error["stage"], "limit");
        assert_eq!(rejection.report.checks["deserialization"], "not_run");
    }
}

#[test]
fn downstream_rejection_can_keep_upstream_recovered_disposition() {
    let accepted =
        parse_with_report::<Value>("{\"a\":1", ParseConfig::new().with_repair_truncated(true))
            .unwrap();
    assert_eq!(accepted.report.disposition, "recovered");
    let evidence = serde_json::json!({"consumer_decision":"rejected", "upstream":accepted});
    assert_eq!(evidence["upstream"]["report"]["disposition"], "recovered");
}
