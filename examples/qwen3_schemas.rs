//! Qwen3-coder schema proposals for llmserde structured output.
//!
//! This example defines 6 coding-focused Rust types that implement
//! `schemars::JsonSchema`, generates their JSON Schemas, and demonstrates how
//! to wire each one into the canonical provider-owned structured-output helper for
//! `qwen3-coder:latest` via the Ollama provider.
//!
//! # Run (schema generation + live OllamaChat demo)
//!
//! ```sh
//! cargo run --example qwen3_schemas --features "ollama,schema"
//! ```
//!
//! OllamaChat is optional — the example prints the generated schemas and example
//! request bodies regardless, and only makes live inference calls when a
//! running OllamaChat instance is detected at `http://localhost:11434`.

// ── Schema definitions ────────────────────────────────────────────────────────

mod schemas {
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};

    // ── 1. CodeReview ─────────────────────────────────────────────────────────

    /// A structured code review with a list of annotated issues.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct CodeReview {
        /// Overall assessment of the code: "good", "needs_work", or "critical".
        pub overall: OverallAssessment,
        /// List of individual issues found in the code.
        pub issues: Vec<CodeIssue>,
        /// Brief summary of strengths (what the code does well).
        pub strengths: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    pub enum OverallAssessment {
        Good,
        NeedsWork,
        Critical,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct CodeIssue {
        /// Severity: "error", "warning", or "info".
        pub severity: IssueSeverity,
        /// Short description of the issue (one sentence).
        pub description: String,
        /// The line or code snippet where the issue was found, if applicable.
        pub location: Option<String>,
        /// Concrete suggestion to fix the issue.
        pub suggestion: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    pub enum IssueSeverity {
        Error,
        Warning,
        Info,
    }

    // ── 2. CommitMessage ──────────────────────────────────────────────────────

    /// A conventional commit message (https://www.conventionalcommits.org).
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct CommitMessage {
        /// Conventional commit type: feat, fix, docs, refactor, test, chore, etc.
        pub r#type: String,
        /// Scope of the change (e.g. "provider", "schema", "sanitize").
        pub scope: Option<String>,
        /// Short imperative description (≤72 chars, no trailing period).
        pub subject: String,
        /// Optional longer body explaining the motivation and contrast with previous behavior.
        pub body: Option<String>,
        /// Whether this commit introduces a breaking change.
        pub breaking_change: bool,
        /// Footer notes such as "Closes #123" or "BREAKING CHANGE: ...".
        pub footers: Vec<String>,
    }

    // ── 3. BugAnalysis ────────────────────────────────────────────────────────

    /// Root-cause analysis with reproduction steps and a proposed fix.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct BugAnalysis {
        /// Concise description of the root cause.
        pub root_cause: String,
        /// Component or module most affected.
        pub affected_area: String,
        /// Estimated severity of the bug.
        pub severity: BugSeverity,
        /// Ordered minimal steps to reproduce the bug.
        pub repro_steps: Vec<String>,
        /// Proposed fix, as a description or code snippet.
        pub fix_suggestion: String,
        /// Whether a regression test should be added.
        pub needs_regression_test: bool,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    pub enum BugSeverity {
        Low,
        Medium,
        High,
        Critical,
    }

    // ── 4. FunctionDoc ────────────────────────────────────────────────────────

    /// Structured docstring for a function.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct FunctionDoc {
        /// Function name.
        pub name: String,
        /// One-paragraph description of what the function does.
        pub description: String,
        /// Each parameter with name, type, and description.
        pub parameters: Vec<ParamDoc>,
        /// Return type and description.
        pub returns: ReturnDoc,
        /// Panics conditions (empty if the function never panics).
        pub panics: Vec<String>,
        /// Errors returned (empty if the function is infallible).
        pub errors: Vec<String>,
        /// Usage examples as code snippets.
        pub examples: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct ParamDoc {
        pub name: String,
        pub r#type: String,
        pub description: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct ReturnDoc {
        pub r#type: String,
        pub description: String,
    }

    // ── 5. MigrationPlan ──────────────────────────────────────────────────────

    /// An ordered migration plan from one technology stack to another.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct MigrationPlan {
        /// Source technology (framework, language, or library).
        pub source: String,
        /// Target technology.
        pub target: String,
        /// Estimated overall effort: "low", "medium", "high".
        pub estimated_effort: EffortLevel,
        /// Ordered list of migration steps.
        pub steps: Vec<MigrationStep>,
        /// Known risks or blockers.
        pub risks: Vec<String>,
        /// Recommended prerequisites before starting.
        pub prerequisites: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "snake_case")]
    pub enum EffortLevel {
        Low,
        Medium,
        High,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct MigrationStep {
        pub title: String,
        pub description: String,
        /// Relative effort for this step: "low", "medium", or "high".
        pub effort: EffortLevel,
        /// Files or modules primarily affected.
        pub affected_files: Vec<String>,
    }

    // ── 6. TestPlan ───────────────────────────────────────────────────────────

    /// A structured test plan for a function or module.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct TestPlan {
        /// Name of the function or component under test.
        pub subject: String,
        /// List of test cases.
        pub test_cases: Vec<TestCase>,
        /// Properties that a property-based test should verify.
        pub invariants: Vec<String>,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct TestCase {
        /// Short test name, usable as a Rust function name suffix (snake_case).
        pub name: String,
        /// Human-readable input description.
        pub input: String,
        /// Expected output or behavior.
        pub expected: String,
        /// Whether this tests an edge case or boundary condition.
        pub is_edge_case: bool,
        /// Optional reason for the edge case classification.
        pub edge_case_reason: Option<String>,
    }
}

// ── Main entry point ──────────────────────────────────────────────────────────

fn main() {
    use llmserde_providers::convert::IntoProviderRequest;
    use llmserde_providers::providers::ollama::{OllamaChat, OllamaChatRequest, OllamaOptions};
    use llmserde_providers::schema::{json_schema_for, structured_output_for};
    use llmserde_providers::types::{ChatRequest, Content, Message, Role};
    use schemas::*;

    const MODEL: &str = "qwen3-coder:latest";
    const OLLAMA_URL: &str = "http://localhost:11434/v1/chat/completions";

    // ── Print all generated JSON schemas ─────────────────────────────────────────

    let schema_entries: Vec<(&str, serde_json::Value)> = vec![
        ("CodeReview", json_schema_for::<CodeReview>()),
        ("CommitMessage", json_schema_for::<CommitMessage>()),
        ("BugAnalysis", json_schema_for::<BugAnalysis>()),
        ("FunctionDoc", json_schema_for::<FunctionDoc>()),
        ("MigrationPlan", json_schema_for::<MigrationPlan>()),
        ("TestPlan", json_schema_for::<TestPlan>()),
    ];

    println!("╔══════════════════════════════════════════════════════════╗");
    println!("║   llmserde × qwen3-coder  —  Coding Schema Proposals     ║");
    println!("╚══════════════════════════════════════════════════════════╝\n");

    for (name, schema) in &schema_entries {
        println!("── {name} ──");
        println!("{}", serde_json::to_string_pretty(schema).unwrap());
        println!();
    }

    // ── Detect OllamaChat ──────────────────────────────────────────────────────────

    let ollama_running = ureq::get("http://localhost:11434/api/tags").call().is_ok();

    if !ollama_running {
        println!("  OllamaChat not detected — skipping live demo.");
        println!("  Start OllamaChat with `ollama serve` and re-run for live inference.\n");
        return;
    }

    println!("  OllamaChat detected — running live structured-output demos…\n");

    // Helper: build a native OllamaChatRequest for a schema name and prompt.
    let make_request = |schema_name: &str, prompt: &str, max_tokens: u32| -> OllamaChatRequest {
        let normalized_name = schema_name.to_lowercase().replace(' ', "_");
        let response_format = match schema_name {
            "CodeReview" => structured_output_for::<CodeReview>(&normalized_name, None, false),
            "CommitMessage" => {
                structured_output_for::<CommitMessage>(&normalized_name, None, false)
            }
            "BugAnalysis" => structured_output_for::<BugAnalysis>(&normalized_name, None, false),
            "FunctionDoc" => structured_output_for::<FunctionDoc>(&normalized_name, None, false),
            "MigrationPlan" => {
                structured_output_for::<MigrationPlan>(&normalized_name, None, false)
            }
            "TestPlan" => structured_output_for::<TestPlan>(&normalized_name, None, false),
            _ => panic!("unknown schema: {schema_name}"),
        }
        .expect("schema normalizes");

        let base = ChatRequest {
            model: MODEL.into(),
            messages: vec![Message {
                role: Role::User,
                content: Content::Text(prompt.into()),
                ..Message::default()
            }],
            max_tokens: Some(max_tokens),
            response_format: Some(response_format),
            ..Default::default()
        };

        let mut native = OllamaChat::into_provider_request(&base).unwrap();
        native.think = Some(false);
        native.options = Some(OllamaOptions {
            temperature: Some(0.2),
            ..Default::default()
        });
        native
    };

    let demos: Vec<(&str, &str, u32)> = vec![
        (
            "CodeReview",
            "Review this Rust function and identify issues:\n\
             ```rust\n\
             fn divide(a: i32, b: i32) -> i32 { a / b }\n\
             ```",
            512,
        ),
        (
            "CommitMessage",
            "Generate a conventional commit message for this change:\n\
             Added an Ollama provider to llmserde with typed OllamaChatRequest + OllamaOptions, \
             FromProviderStreamEvent passthrough, and 9 live integration tests for qwen3-coder.",
            256,
        ),
        (
            "BugAnalysis",
            "Analyze this bug:\n\
             A Rust program panics with 'attempt to subtract with overflow' when the user \
             inputs a very large u32 value and the code does `value - 1` without checking.",
            512,
        ),
        (
            "FunctionDoc",
            "Generate structured documentation for this Rust function:\n\
             ```rust\n\
             pub fn parse_llm_json<T: serde::de::DeserializeOwned>(\n\
                 input: &str,\n\
             ) -> Result<T, SanitizeError>\n\
             ```\n\
             It sanitizes messy LLM-generated JSON (strips fences, trailing commas, \
             comments) then deserializes into T.",
            512,
        ),
        (
            "MigrationPlan",
            "Create a migration plan for moving a Flask REST API to Axum (Rust). \
             The Flask app has 12 endpoints, SQLAlchemy ORM, JWT auth, and Redis caching.",
            768,
        ),
        (
            "TestPlan",
            "Generate test cases for this function:\n\
             ```rust\n\
             pub fn parse_llm_json<T: DeserializeOwned>(input: &str) -> Result<T, SanitizeError>\n\
             ```\n\
             Include edge cases for empty input, fenced JSON, trailing commas, and truncated JSON.",
            1024,
        ),
    ];

    for (schema_name, prompt, max_tokens) in &demos {
        println!("━━ Live demo: {schema_name} ━━");
        let req = make_request(schema_name, prompt, *max_tokens);

        print!("  Sending request… ");
        match ureq::post(OLLAMA_URL)
            .set("Content-Type", "application/json")
            .send_json(&req)
        {
            Ok(response) => match response.into_json::<serde_json::Value>() {
                Ok(body) => {
                    let content = body["choices"][0]["message"]["content"]
                        .as_str()
                        .unwrap_or("");
                    match serde_json::from_str::<serde_json::Value>(content) {
                        Ok(parsed) => {
                            println!("ok ✓");
                            println!("{}", serde_json::to_string_pretty(&parsed).unwrap());
                        }
                        Err(e) => {
                            println!("JSON parse error: {e}");
                            println!("  raw content: {content}");
                        }
                    }
                }
                Err(e) => println!("response read error: {e}"),
            },
            Err(e) => println!("request error: {e}"),
        }
        println!();
    }
}
