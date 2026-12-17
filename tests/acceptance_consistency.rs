use llmserde::validate_acceptance_envelope_consistency;
use serde_json::{json, Value};

fn clean() -> Value {
    let envelopes: Value =
        serde_json::from_str(include_str!("../contract/expected-envelopes.json")).unwrap();
    envelopes["clean"].clone()
}

fn set(document: &mut Value, path: &[&str], value: Value) {
    let mut current = document;
    for key in &path[..path.len() - 1] {
        current = &mut current[*key];
    }
    current[path[path.len() - 1]] = value;
}

#[test]
fn every_reference_envelope_is_structurally_and_semantically_consistent() {
    let schema: Value =
        serde_json::from_str(include_str!("../contract/acceptance-report.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let envelopes: Value =
        serde_json::from_str(include_str!("../contract/expected-envelopes.json")).unwrap();
    for (name, envelope) in envelopes.as_object().unwrap() {
        assert_eq!(
            envelope["report"]["contract_version"], "acceptance-report/0.1",
            "{name}"
        );
        assert!(
            validator.is_valid(envelope),
            "{name} is structurally invalid"
        );
        validate_acceptance_envelope_consistency(envelope, None)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn schema_rejects_cross_field_contradictions_it_can_express() {
    let schema: Value =
        serde_json::from_str(include_str!("../contract/acceptance-report.schema.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let mutations = [
        (
            &["report", "contract_version"][..],
            json!("acceptance-report/0.2"),
        ),
        (&["report", "policy", "profile"][..], json!("legacy")),
        (
            &["report", "checks", "deserialization"][..],
            json!("failed"),
        ),
        (&["report", "checks", "value_policy"][..], json!("failed")),
        (
            &["report", "checks", "effective_syntax"][..],
            json!("failed"),
        ),
        (
            &["report", "checks", "application_type"][..],
            json!("failed"),
        ),
        (&["report", "checks", "schema"][..], json!("failed")),
        (
            &["report", "checks", "application_rules"][..],
            json!("failed"),
        ),
        (&["report", "checks", "parser_route"][..], json!("json5")),
        (&["report", "selection", "attempt_ordinal"][..], json!(2)),
    ];
    for (path, value) in mutations {
        let mut envelope = clean();
        set(&mut envelope, path, value);
        assert!(
            !validator.is_valid(&envelope),
            "accepted mutation at {path:?}"
        );
    }

    let mut repaired_without_policy = clean();
    set(
        &mut repaired_without_policy,
        &["report", "outcome", "was_repaired"],
        json!(true),
    );
    set(
        &mut repaired_without_policy,
        &["report", "disposition"],
        json!("recovered"),
    );
    assert!(!validator.is_valid(&repaired_without_policy));

    let mut recovered_without_recovery = clean();
    set(
        &mut recovered_without_recovery,
        &["report", "disposition"],
        json!("recovered"),
    );
    assert!(!validator.is_valid(&recovered_without_recovery));
}

#[test]
fn semantic_checker_rejects_reversed_and_out_of_input_spans() {
    let mut reversed = clean();
    set(
        &mut reversed,
        &["report", "selection", "input_span"],
        json!([7, 0]),
    );
    let error = validate_acceptance_envelope_consistency(&reversed, Some(7)).unwrap_err();
    assert_eq!(error.path, "/report/selection/input_span");
    assert!(error.reason.contains("reversed"));

    let error = validate_acceptance_envelope_consistency(&clean(), Some(6)).unwrap_err();
    assert_eq!(error.path, "/report/selection/input_span");
    assert!(error.reason.contains("exceeds"));
}

#[test]
fn semantic_checker_preserves_legitimate_partial_rejections() {
    let envelopes: Value =
        serde_json::from_str(include_str!("../contract/expected-envelopes.json")).unwrap();
    for name in [
        "incomplete",
        "competing_actions",
        "duplicate_identity",
        "depth_limit",
    ] {
        validate_acceptance_envelope_consistency(&envelopes[name], None)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

#[test]
fn recovery_operations_must_agree_with_policy_and_available_outcome() {
    // Independent contradictions of RFC 0004, not snapshots of parser output.
    for (code, flag, policy) in [
        ("truncation_repair", "was_repaired", "repair_truncated"),
        ("nested_salvage", "was_salvaged", "salvage_nested"),
    ] {
        let mut envelope = clean();
        envelope["report"]["transformations"]["operations"] =
            json!([{"code":code,"input_span":[0,7]}]);
        assert!(validate_acceptance_envelope_consistency(&envelope, Some(7)).is_err());
        envelope["report"]["policy"][policy] = json!(true);
        assert!(validate_acceptance_envelope_consistency(&envelope, Some(7)).is_err());
        envelope["report"]["outcome"][flag] = json!(true);
        envelope["report"]["disposition"] = json!("recovered");
        validate_acceptance_envelope_consistency(&envelope, Some(7)).unwrap();
        envelope["report"]["transformations"]["operations"] = json!([]);
        assert!(validate_acceptance_envelope_consistency(&envelope, Some(7)).is_err());
    }
}

#[test]
fn rejected_recovery_can_have_operations_without_a_successful_outcome() {
    // A repaired candidate can still fail application deserialization.
    let rejection = llmserde::parse_with_report::<Vec<String>>(
        "{\"a\":1",
        llmserde::ParseConfig::new().with_repair_truncated(true),
    )
    .unwrap_err();
    let envelope = serde_json::to_value(rejection).unwrap();
    assert!(envelope["report"]["outcome"].is_null());
    assert!(envelope["report"]["transformations"]["operations"]
        .as_array()
        .unwrap()
        .iter()
        .any(|op| op["code"] == "truncation_repair"));
    validate_acceptance_envelope_consistency(&envelope, Some(6)).unwrap();
}
