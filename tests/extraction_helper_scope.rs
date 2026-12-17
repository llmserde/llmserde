#[test]
fn heuristic_fragment_discovery_is_not_policy_acceptance() {
    let input = r#"{"tool":"x","args":["a","b"]"#;
    assert!(
        llmserde::parse_with_report::<serde_json::Value>(input, llmserde::ParseConfig::new())
            .is_err()
    );
    assert_eq!(llmserde::extract_candidate(input).unwrap(), r#"["a","b"]"#);
    assert_eq!(
        llmserde::extract_last_candidate(input).unwrap(),
        r#"["a","b"]"#
    );
    assert_eq!(
        llmserde::extract_all_candidates(input),
        vec![r#"["a","b"]"#]
    );
}
