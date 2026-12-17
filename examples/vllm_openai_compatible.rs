//! Offline vLLM Chat conversion followed by typed parsing. No HTTP or model call.
//!
//! Run: `cargo run --locked --features openai --example vllm_openai_compatible`
//!
//! vLLM belongs to the `openai` wire-feature group, but uses its own codec to
//! map native reasoning fields. For explicitly configured HTTP transport, see
//! `llmserde-client/examples/vllm_chat.rs`. These payloads are synthetic, not
//! evidence for a particular server, model or chat template.

use llmserde::{parse_with_report, ParseConfig};
use llmserde_providers::convert::{FromProviderResponse, IntoProviderRequest};
use llmserde_providers::providers::vllm::Vllm;
use llmserde_providers::types::{ChatRequest, Content, FinishReason, Message, Role};
use serde::Deserialize;
use serde_json::json;

#[derive(Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Triage {
    kind: IssueKind,
    urgent: bool,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum IssueKind {
    Bug,
    Feature,
    Question,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let request = ChatRequest {
        model: "your-served-model-id".into(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(
                "Classify this issue as bug, feature or question, with a boolean urgent: \
                 a deploy broke sign-in for every user. Return a JSON object."
                    .into(),
            ),
            ..Message::default()
        }],
        ..ChatRequest::default()
    };
    let native = Vllm::into_provider_request(&request)?;
    println!(
        "Request body (not sent): {}",
        serde_json::to_string(&native)?
    );

    let fixture = json!({
        "model": "your-served-model-id",
        "choices": [{
            "index": 0,
            "message": {
                "role": "assistant",
                "reasoning": "Synthetic reasoning kept separate from answer text.",
                "content": "Suggested triage:\n{\"kind\":\"bug\",\"urgent\":true,}"
            },
            "finish_reason": "stop"
        }]
    });
    let response = Vllm::from_provider_response(serde_json::from_value(fixture)?)?;
    let choice = &response.choices[0];
    assert_eq!(choice.finish_reason, Some(FinishReason::Stop));
    assert!(choice.message.reasoning_content.is_some());
    let Content::Text(text) = &choice.message.content else {
        return Err("fixture must contain answer text".into());
    };
    let accepted = parse_with_report::<Triage>(text, ParseConfig::new())?;
    assert_eq!(
        accepted.value,
        Triage {
            kind: IssueKind::Bug,
            urgent: true
        }
    );
    assert_eq!(accepted.report.checks["schema"], "not_run");
    println!("Application object: {:?}", accepted.value);
    println!(
        "Parser report: {}",
        serde_json::to_string_pretty(&accepted.report)?
    );
    // This example does not validate a JSON Schema or authorize an action.
    // Completion/refusal admission and application rules belong to the caller.
    Ok(())
}
