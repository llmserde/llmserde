#![no_main]

use libfuzzer_sys::fuzz_target;
use llmserde::normalize;

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };

    let output = normalize(input);

    // Normalization must never increase length (it only strips).
    assert!(
        output.len() <= input.len(),
        "normalize must not increase length"
    );

    // If nothing changed, output must borrow the input.
    if output == input {
        assert!(
            matches!(output, std::borrow::Cow::Borrowed(_)),
            "unchanged input must be borrowed"
        );
    }

    // Normalizing an already-normalized value must be idempotent.
    let double = normalize(&output);
    assert_eq!(
        *output, *double,
        "normalize must be idempotent"
    );
});
