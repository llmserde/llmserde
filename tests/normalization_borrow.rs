use std::borrow::Cow;

#[test]
fn unchanged_slow_path_preserves_borrowing_contract() {
    let raw = ",:*,";
    let normalized = llmserde::normalize(raw);
    assert_eq!(normalized, raw);
    assert!(matches!(normalized, Cow::Borrowed(_)));
}

#[test]
fn repeated_commas_remain_invalid_and_normalization_is_idempotent() {
    for raw in [",,]/]/", "[1,,]", "[1, /*comment*/ ,]"] {
        let once = llmserde::normalize(raw);
        assert_eq!(once, llmserde::normalize(&once), "{raw}");
        assert!(serde_json::from_str::<serde_json::Value>(&once).is_err());
    }
}

#[test]
fn removed_invisible_characters_cannot_fuse_tokens_or_create_comments() {
    for separator in ['\u{feff}', '\u{200b}', '\u{200d}', '\u{e000}'] {
        let raw = format!("/{separator}/?\n////");
        let once = llmserde::normalize(&raw);
        assert_eq!(once, llmserde::normalize(&once), "{raw:?}");
        assert_eq!(once, "/ /?\n");
        for input in [
            format!("[1{separator}2]"),
            format!("[tr{separator}ue]"),
            format!("[1e{separator}2]"),
        ] {
            let normalized = llmserde::normalize(&input);
            assert!(
                serde_json::from_str::<serde_json::Value>(&normalized).is_err(),
                "{input:?} became {normalized:?}"
            );
            assert!(
                llmserde::parse_with_report::<serde_json::Value>(&input, Default::default())
                    .is_err()
            );
        }
    }
}
