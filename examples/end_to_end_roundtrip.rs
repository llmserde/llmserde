//! End-to-end llmserde demo.
//!
//! This example is fully self-contained. It shows:
//!
//! 1. messy JSON in
//! 2. canonical request out
//! 3. structured result back
//!
//! # Run
//!
//! ```sh
//! cargo run --example end_to_end_roundtrip
//! ```

use llmserde::parse_llm_json;
use llmserde_providers::convert::{FromProviderResponse, IntoProviderRequest};
use llmserde_providers::providers::openai::OpenAi;
use llmserde_providers::types::{
    ChatRequest, ChatResponse, Choice, Content, JsonSchemaSpec, Message, ResponseFormat, Role,
    TokenUsage,
};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize)]
struct IncomingTask {
    language: String,
    target_file: String,
    objective: String,
}

#[derive(Debug, Deserialize)]
struct StructuredResult {
    summary: String,
    risks: Vec<String>,
}

fn main() {
    let messy_input = r#"
The previous agent left this behind:

```json
{
  "language": "Rust",
  "target_file": "src/lib.rs",
  "objective": "Summarize the public API surface",
}
```
"#;

    let task: IncomingTask = parse_llm_json(messy_input).expect("valid input JSON");
    println!("messy JSON in -> {task:?}\n");

    let canonical = ChatRequest {
        model: "gpt-4o-mini".to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(format!(
                "Summarize {} with a focus on {} and return JSON only.",
                task.target_file, task.objective
            )),
            ..Message::default()
        }],
        temperature: Some(0.0),
        max_tokens: Some(256),
        response_format: Some(ResponseFormat::JsonSchema {
            json_schema: JsonSchemaSpec {
                name: "api_summary".to_owned(),
                description: Some("Structured API summary".to_owned()),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string" },
                        "risks": {
                            "type": "array",
                            "items": { "type": "string" }
                        }
                    },
                    "required": ["summary", "risks"]
                }),
                strict: true,
            },
        }),
        ..ChatRequest::default()
    };

    let native = OpenAi::into_provider_request(&canonical).unwrap();
    println!("canonical request out:");
    println!("{}\n", serde_json::to_string_pretty(&native).unwrap());

    // Response types are `#[non_exhaustive]` so that providers adding fields is
    // not a breaking change. Build them with `new` and assign what you need.
    let mut native_response = ChatResponse::new(
        "gpt-4o-mini",
        vec![Choice::new(
            0,
            Message {
                role: Role::Assistant,
                content: Content::Text(
                    "```json\n{\n  \"summary\": \"The crate exposes provider-agnostic request and response types plus provider conversion helpers.\",\n  \"risks\": [\"Live compatibility still depends on the exact backend model\", \"Structured output should still be validated after the response returns\"]\n}\n```"
                        .to_owned(),
                ),
                ..Message::default()
            },
        )],
    );
    native_response.id = Some("chatcmpl_demo_1".to_owned());
    native_response.usage = Some(TokenUsage::new(42, 32, 74));

    // A provider's response type is its own newtype, distinct from the canonical
    // one; `.into()` is the declared crossing point between the two.
    let canonical_response =
        OpenAi::from_provider_response(native_response.into()).expect("convert");
    let structured: StructuredResult =
        parse_llm_json(first_text(&canonical_response)).expect("valid structured response");

    println!("structured result back:");
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "input_language": task.language,
            "summary": structured.summary,
            "risks": structured.risks,
        }))
        .unwrap()
    );
}

fn first_text(response: &ChatResponse) -> &str {
    match &response.choices[0].message.content {
        Content::Text(text) => text,
        other => panic!("expected text content, got: {other:?}"),
    }
}
