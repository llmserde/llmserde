#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };

    let _ = llmserde::parse_llm_json::<serde_json::Value>(input);
    let _ = llmserde::parse_with_report::<serde_json::Value>(input, llmserde::ParseConfig::new());
});
