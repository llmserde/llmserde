//! Runs the Chaos Corpus.
//!
//! Every vector is an input that broke a parser, together with what a correct
//! parser must do with it. Vectors carry a tier recording their provenance, and
//! regression vectors record the version that fixed them — so the corpus is a
//! visible history of the crate getting more correct, not just a pile of files.

use llmserde::{JsonSanitizer, ParseConfig};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, serde::Deserialize)]
struct Vector {
    name: String,
    tier: String,
    input: String,
    #[serde(default)]
    expected_output: Option<String>,
    #[serde(default)]
    expect_error: bool,
    #[serde(default)]
    repair_truncation: bool,
    #[serde(default)]
    salvage_nested: bool,
    #[serde(default)]
    fixed_in: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

fn corpus_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/chaos_corpus/vectors.json")
}

fn load() -> Vec<Vector> {
    let path = corpus_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("corpus missing at {}: {error}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("{} is not a valid corpus: {error}", path.display()))
}

#[test]
fn every_vector_behaves_as_recorded() {
    let vectors = load();
    assert!(!vectors.is_empty(), "the corpus must not be empty");

    let mut failures = Vec::new();

    for vector in &vectors {
        let config = ParseConfig::new()
            .with_repair_truncated(vector.repair_truncation)
            .with_salvage_nested(vector.salvage_nested);
        let sanitizer = JsonSanitizer::with_config(config);
        let result = sanitizer.parse::<Value>(&vector.input);

        let context = vector
            .note
            .as_deref()
            .map_or_else(String::new, |note| format!(" — {note}"));

        match (&vector.expected_output, vector.expect_error, result) {
            (Some(expected), false, Ok(actual)) => {
                let want: Value = serde_json::from_str(expected).unwrap_or_else(|error| {
                    panic!("{}: expected_output is not JSON: {error}", vector.name)
                });
                // Compared as parsed JSON, so key order and spacing are
                // irrelevant — only the value matters.
                if actual != want {
                    failures.push(format!(
                        "{}{}: produced {actual}, expected {want}",
                        vector.name, context
                    ));
                }
            }
            (_, true, Err(_)) => {}
            (_, true, Ok(actual)) => failures.push(format!(
                "{}{}: expected failure, produced {actual}",
                vector.name, context
            )),
            (Some(_), false, Err(error)) => failures.push(format!(
                "{}{}: expected a value, failed with {error}",
                vector.name, context
            )),
            (None, false, _) => failures.push(format!(
                "{}: sets neither `expected_output` nor `expect_error`",
                vector.name
            )),
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} corpus vectors failed:\n  {}",
        failures.len(),
        vectors.len(),
        failures.join("\n  ")
    );
}

/// Provenance is what makes the corpus evidence. A vector with an unknown tier,
/// or a regression vector with no recorded fix version, is not traceable.
#[test]
fn every_vector_records_its_provenance() {
    for vector in load() {
        assert!(
            matches!(
                vector.tier.as_str(),
                "production" | "regression" | "fuzz" | "synthetic"
            ),
            "{}: unknown tier `{}`",
            vector.name,
            vector.tier
        );

        if vector.tier == "regression" {
            assert!(
                vector.fixed_in.is_some(),
                "{}: a regression vector must record `fixed_in`",
                vector.name
            );
        }

        assert!(
            !vector.input.is_empty(),
            "{}: a vector needs an input",
            vector.name
        );
    }
}

/// Names are how a failure is reported, so they must be unique.
#[test]
fn vector_names_are_unique() {
    let vectors = load();
    let mut names: Vec<&str> = vectors.iter().map(|v| v.name.as_str()).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "duplicate vector names in the corpus");
}

/// The corpus is only meaningful if it actually carries the audit regressions.
#[test]
fn the_corpus_retains_the_audit_regressions() {
    let vectors = load();
    let regressions: Vec<&str> = vectors
        .iter()
        .filter(|v| v.tier == "regression")
        .map(|v| v.name.as_str())
        .collect();

    assert!(
        regressions.len() >= 10,
        "expected the audit regressions to be retained, found {}",
        regressions.len()
    );

    for required in [
        "non_ascii_over_snapshot_boundary",
        "brace_inside_block_comment",
        "block_comment_between_numbers",
        "truncated_object_is_not_its_inner_array",
        "malformed_not_truncated",
    ] {
        assert!(
            regressions.contains(&required),
            "regression vector `{required}` is missing; it must not be droppable"
        );
    }
}
