//! Property, metamorphic and adversarial tests for the sanitize pipeline.
//!
//! Example-based tests only cover the inputs someone thought of, which is how
//! the defects an earlier audit found survived. These assert *invariants* over
//! generated input instead, and deliberately include hostile shapes.
//!
//! The generator is a small deterministic PRNG rather than a proptest
//! dependency: the seeds are fixed, so a failure reproduces exactly and the
//! crate takes on no new dev-dependency.

use llmserde::{
    extract_all_candidates, is_json_complete, normalize, parse_llm_json, repair_truncated_json,
    JsonSanitizer, ParseConfig,
};
use serde_json::Value;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Deterministic generator
// ---------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn bool(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

/// Build an arbitrary JSON value of bounded depth.
fn gen_value(rng: &mut Rng, depth: usize) -> Value {
    let leaf = depth == 0 || rng.below(3) == 0;
    if leaf {
        return match rng.below(6) {
            0 => Value::Null,
            1 => Value::Bool(rng.bool()),
            2 => Value::from(rng.below(1000) as i64 - 500),
            3 => Value::from((rng.below(1000) as f64) / 8.0),
            // Strings deliberately include characters that must survive
            // normalization: quotes, escapes, comment-like runs and non-ASCII.
            4 => Value::String(
                [
                    "plain",
                    "with \"quote\"",
                    "a//b",
                    "c/*d*/e",
                    "café ☕",
                    "line\nbreak",
                    "",
                ][rng.below(7)]
                .to_owned(),
            ),
            _ => Value::String(format!("s{}", rng.below(10_000))),
        };
    }

    if rng.bool() {
        let len = rng.below(4);
        Value::Array((0..len).map(|_| gen_value(rng, depth - 1)).collect())
    } else {
        let len = rng.below(4);
        let mut map = serde_json::Map::new();
        for i in 0..len {
            // Keys that collide with JSON Schema keywords and with syntax.
            let key = ["a", "title", "default", "properties", "with space", "\"q\""][rng.below(6)];
            map.insert(format!("{key}{i}"), gen_value(rng, depth - 1));
        }
        Value::Object(map)
    }
}

/// Wrap `json` in the kind of noise a model actually emits.
///
/// Prose wrapping is only applied to structural roots. A bare scalar inside a
/// sentence is deliberately *not* extracted — "The answer is 42" is prose, not
/// a JSON document — so wrapping one that way would assert behaviour the crate
/// documents it does not have.
fn wrap(rng: &mut Rng, json: &str, structural: bool) -> String {
    let choices = if structural { 5 } else { 4 };
    match rng.below(choices) {
        0 => json.to_owned(),
        1 => format!("Sure! Here you go:\n```json\n{json}\n```"),
        2 => format!("```\n{json}\n```"),
        3 => format!("\u{feff}{json}"),
        _ => format!("Some prose before.\n{json}\nAnd after."),
    }
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// Any JSON value, serialized and wrapped in model noise, round-trips.
#[test]
fn property_valid_json_survives_wrapping() {
    for seed in 1..300u64 {
        let mut rng = Rng::new(seed);
        let value = gen_value(&mut rng, 3);
        let text = serde_json::to_string(&value).expect("serializes");
        let structural = value.is_object() || value.is_array();
        let wrapped = wrap(&mut rng, &text, structural);

        match parse_llm_json::<Value>(&wrapped) {
            Ok(parsed) => assert_eq!(
                parsed, value,
                "seed {seed}: round-trip changed the value\ninput: {wrapped}"
            ),
            Err(error) => panic!("seed {seed}: {error} on\n{wrapped}"),
        }
    }
}

/// Normalization is idempotent: normalizing twice equals normalizing once.
#[test]
fn metamorphic_normalization_is_idempotent() {
    for seed in 1..300u64 {
        let mut rng = Rng::new(seed);
        let value = gen_value(&mut rng, 3);
        let text = serde_json::to_string(&value).expect("serializes");

        let once = normalize(&text).into_owned();
        let twice = normalize(&once).into_owned();
        assert_eq!(once, twice, "seed {seed}: normalization is not idempotent");
    }
}

/// Normalization preserves meaning: a normalized document parses to the same
/// value as the original.
#[test]
fn metamorphic_normalization_preserves_value() {
    for seed in 1..300u64 {
        let mut rng = Rng::new(seed);
        let value = gen_value(&mut rng, 3);
        let text = serde_json::to_string(&value).expect("serializes");

        let normalized = normalize(&text);
        let reparsed: Value = serde_json::from_str(&normalized).expect("normalized output parses");
        assert_eq!(
            reparsed, value,
            "seed {seed}: normalization changed meaning"
        );
    }
}

/// Every candidate reported is itself parseable, and they are in order.
#[test]
fn property_reported_candidates_are_valid_and_ordered() {
    for seed in 1..200u64 {
        let mut rng = Rng::new(seed);
        let count = 1 + rng.below(4);
        let mut parts = Vec::new();
        for _ in 0..count {
            parts.push(serde_json::to_string(&gen_value(&mut rng, 2)).expect("serializes"));
        }
        let input = parts.join(" and then ");

        let candidates = extract_all_candidates(&input);
        let mut cursor = 0usize;
        for candidate in &candidates {
            serde_json::from_str::<Value>(candidate)
                .unwrap_or_else(|e| panic!("seed {seed}: candidate {candidate:?} invalid: {e}"));

            let at = input[cursor..]
                .find(candidate)
                .unwrap_or_else(|| panic!("seed {seed}: candidate not found in order"));
            cursor += at + candidate.len();
        }
    }
}

/// Repair either declines or produces something that parses. It must never
/// return output that does not.
#[test]
fn property_repair_output_always_parses() {
    for seed in 1..400u64 {
        let mut rng = Rng::new(seed);
        let value = gen_value(&mut rng, 3);
        let text = serde_json::to_string(&value).expect("serializes");
        if text.len() < 4 {
            continue;
        }
        // Truncate at an arbitrary character boundary.
        let mut cut = 1 + rng.below(text.len() - 1);
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let truncated = &text[..cut];

        if let Some(repaired) = repair_truncated_json(truncated) {
            serde_json::from_str::<Value>(&repaired).unwrap_or_else(|e| {
                panic!(
                    "seed {seed}: repair of {truncated:?} produced unparseable {repaired:?}: {e}"
                )
            });
        }
    }
}

/// `is_json_complete` agrees with `serde_json` on complete documents.
#[test]
fn metamorphic_completeness_agrees_with_serde() {
    for seed in 1..300u64 {
        let mut rng = Rng::new(seed);
        let value = gen_value(&mut rng, 3);
        let text = serde_json::to_string(&value).expect("serializes");
        // Only structural roots are in scope for `is_json_complete`.
        if !text.starts_with('{') && !text.starts_with('[') {
            continue;
        }
        assert!(
            is_json_complete(&text),
            "seed {seed}: complete document reported incomplete: {text}"
        );
    }
}

// ---------------------------------------------------------------------------
// Adversarial input
// ---------------------------------------------------------------------------

/// Hostile shapes must fail cleanly and quickly — never panic, never hang.
#[test]
fn adversarial_inputs_terminate_without_panicking() {
    let hostile: Vec<String> = vec![
        "{".repeat(100_000),
        "[".repeat(100_000),
        "}".repeat(100_000),
        "{}".repeat(50_000),
        format!("{}{}", "[".repeat(50_000), "]".repeat(50_000)),
        "```json\n".repeat(20_000),
        format!("\"{}", "\\".repeat(100_000)),
        format!("{{\"a\":\"{}", "x".repeat(100_000)),
        "/*".repeat(50_000),
        "//".repeat(50_000),
        format!("{}{}", "\u{feff}".repeat(1000), "{}"),
        "\u{0}".repeat(10_000),
        format!("{{{}}}", "\"k\":".repeat(20_000)),
        "é".repeat(100_000),
        format!("{}{}", "{\"a\":".repeat(1000), "1".repeat(1000)),
    ];

    for (index, input) in hostile.iter().enumerate() {
        let started = Instant::now();
        // Every entry point, since they take different paths.
        let _ = parse_llm_json::<Value>(input);
        let _ = extract_all_candidates(input);
        let _ = normalize(input);
        let _ = repair_truncated_json(input);
        let _ = is_json_complete(input);

        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(5),
            "hostile input {index} took {elapsed:?}; a bound is missing"
        );
    }
}

/// Deep nesting must be refused by configuration rather than by exhausting the
/// stack.
#[test]
fn adversarial_deep_nesting_is_bounded_by_config() {
    let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));

    let strict = JsonSanitizer::with_config(ParseConfig::new().with_max_nesting_depth(32));
    assert!(
        strict.extract_json(&deep).is_err(),
        "a 5000-deep document must not pass a 32-deep limit"
    );

    // The default limit is also finite.
    assert!(JsonSanitizer::new().extract_json(&deep).is_err());
}

/// Growth must stay linear. A quadratic path is a denial of service at the
/// default 2 MiB input cap, which is how two separate defects manifested.
#[test]
fn adversarial_growth_is_linear_not_quadratic() {
    fn measure(bytes: usize) -> Duration {
        let unit = "{\"k\":1} ";
        let input = unit.repeat(bytes / unit.len());
        let started = Instant::now();
        let _ = parse_llm_json::<Value>(&input);
        let _ = extract_all_candidates(&input);
        started.elapsed()
    }

    // Warm up so the first measurement is not paying for lazy initialisation.
    let _ = measure(64 * 1024);

    let small = measure(128 * 1024).max(Duration::from_micros(50));
    let large = measure(1024 * 1024);

    // 8x the input. Linear would be ~8x; quadratic would be ~64x. The
    // threshold is deliberately loose: this asserts a complexity class, not a
    // wall-clock budget.
    let ratio = large.as_secs_f64() / small.as_secs_f64();
    assert!(
        ratio < 24.0,
        "8x input took {ratio:.1}x the time ({small:?} -> {large:?}); growth looks super-linear"
    );
}

/// Memory must stay bounded by the configured limits rather than by the input.
#[test]
fn adversarial_oversized_input_is_refused_before_work_begins() {
    let config = ParseConfig::new().with_max_raw_input_bytes(4096);
    let sanitizer = JsonSanitizer::with_config(config);

    let oversized = format!("{{\"a\":\"{}\"}}", "x".repeat(1_000_000));
    let started = Instant::now();
    let error = sanitizer
        .parse::<Value>(&oversized)
        .expect_err("input over the cap must be refused");

    assert!(
        matches!(error, llmserde::SanitizeError::InputTooLarge { .. }),
        "expected InputTooLarge, got {error}"
    );
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "the size check must happen before any scanning"
    );
}
