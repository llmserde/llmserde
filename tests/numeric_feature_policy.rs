//! Also executed in isolated consumer graphs by scripts/verify-numeric-features.py.
use llmserde::{parse_with_report, ParseConfig};
use serde::Deserialize;
use serde_json::{json, Value};

#[test]
fn number_policy_precedes_application_conversion_in_every_spelling() {
    #[derive(Debug, Deserialize)]
    struct Action {
        ok: bool,
    }
    for spelling in [
        "9007199254740992",
        "9007199254740992.0",
        "9.007199254740992e15",
        "18446744073709551616",
        "-9007199254740992.0",
    ] {
        let input = format!(r#"{{"ok":true,"ignored":{spelling}}}"#);
        let rejection = parse_with_report::<Value>(&input, ParseConfig::new()).unwrap_err();
        assert_eq!(rejection.error["code"], "unsafe_integer", "{spelling}");
        assert_eq!(rejection.report.checks["value_policy"], "failed");
        let result = parse_with_report::<Action>(&input, ParseConfig::new());
        if let Ok(value) = &result {
            assert!(value.value.ok);
        }
        assert_eq!(
            result.unwrap_err().error["code"],
            "unsafe_integer",
            "ignored {spelling}"
        );
    }
}

#[test]
fn numeric_strings_and_serde_private_looking_keys_are_ordinary_data() {
    let input = json!({"$serde_json::private::Number":"18446744073709551616", "quoted":"\"9007199254740992.0\" \\ 😀", "9007199254740992":"string"});
    let accepted = parse_with_report::<std::collections::BTreeMap<String, String>>(
        &input.to_string(),
        ParseConfig::new(),
    )
    .unwrap();
    assert_eq!(serde_json::to_value(accepted.value).unwrap(), input);
    assert_eq!(accepted.report.checks["value_policy"], "passed");
}

#[test]
fn valid_numbers_overflow_and_duplicates_keep_their_policy() {
    for spelling in [
        "9007199254740991",
        "-9007199254740991",
        "0.125",
        "1.25e-2",
        "-0.0",
        "1e-400",
        "9007199254740991.4",
        "9.0071992547409914e15",
    ] {
        assert!(
            parse_with_report::<Value>(&format!("[{spelling}]"), ParseConfig::new()).is_ok(),
            "{spelling}"
        );
    }
    for spelling in ["1e400", "-1e400"] {
        assert_eq!(
            parse_with_report::<Value>(&format!("[{spelling}]"), ParseConfig::new())
                .unwrap_err()
                .error["code"],
            "number_out_of_range"
        );
    }
    assert_eq!(
        parse_with_report::<Value>(r#"{"n":1,"n":2}"#, ParseConfig::new())
            .unwrap_err()
            .error["code"],
        "duplicate_key"
    );
}
