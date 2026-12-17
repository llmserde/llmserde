#![no_main]

use libfuzzer_sys::fuzz_target;
use llmserde::sanitize::extract::{
    extract_all_candidates, extract_candidate, extract_last_candidate, is_json_complete,
    repair_truncated_json,
};

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };

    // Exercise all extraction paths.
    let _ = extract_candidate(input);
    let _ = extract_last_candidate(input);
    let candidates = extract_all_candidates(input);

    // Every candidate returned must be a substring of the input.
    for c in &candidates {
        assert!(
            input.contains(c),
            "candidate must be a substring of input"
        );
    }

    // Completeness detection must not panic on any input.
    let _ = is_json_complete(input);

    // Truncation repair must not panic; if it succeeds, output must be complete.
    if let Some(repaired) = repair_truncated_json(input) {
        assert!(
            is_json_complete(&repaired),
            "repaired JSON must be complete"
        );
    }
});
