//! DeepSeek example using the canonical OpenAI-compatible provider types.
//!
//! Prints a JSON-mode example and a separate required-tool example.
//! Forced tool choice requires non-thinking mode. Both requests opt out.
//! For two live requests, choose a model supporting both requests at
//! `https://api.deepseek.com/v1` and configure `DEEPSEEK_API_KEY`.
//! A key alone never triggers requests. Provider charges may apply.
//!
//! ```sh
//! cargo run --example deepseek_openai_compatible --features openai
//! DEEPSEEK_MODEL=your-model cargo run --example deepseek_openai_compatible --features openai -- --live
//! ```

use std::error::Error;

mod hosted;
use llmserde_providers::convert::{FromProviderResponse, IntoProviderRequest, ProviderMeta};
use llmserde_providers::providers::openai::OpenAi;
use llmserde_providers::types::{
    ChatRequest, ChatResponse, Content, FunctionDef, Message, ResponseFormat, Role, ToolChoice,
    ToolChoiceMode, ToolDefinition, ToolType,
};
use serde::Serialize;
use serde_json::{json, Value};

fn main() {
    let live = std::env::args().nth(1).as_deref() == Some("--live");
    let model = std::env::var("DEEPSEEK_MODEL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if live {
                eprintln!("Select a current model with DEEPSEEK_MODEL before using --live.");
                std::process::exit(2);
            }
            "your-model".to_owned()
        });
    let base_url = "https://api.deepseek.com/v1";

    let structured = structured_request(&model);
    let tools = tool_request(&model);

    print_request(
        "DeepSeek structured-output request",
        &OpenAi::into_provider_request(&structured).unwrap(),
    );
    print_request(
        "DeepSeek tool-calling request",
        &OpenAi::into_provider_request(&tools).unwrap(),
    );

    if !live {
        return;
    }
    match std::env::var("DEEPSEEK_API_KEY") {
        Ok(api_key) if !api_key.trim().is_empty() => {
            println!("\nLive DeepSeek demo against {base_url}");
            run_live_demo("structured output", base_url, Some(&api_key), &structured);
            run_live_demo("tool calling", base_url, Some(&api_key), &tools);
        }
        _ => {
            eprintln!("Set DEEPSEEK_API_KEY before using --live.");
            std::process::exit(2);
        }
    }
}

fn structured_request(model: &str) -> ChatRequest {
    ChatRequest {
        model: model.to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(
                "Return a JSON object with exactly two fields: language=\"Rust\" and status=\"ok\".".to_owned(),
            ),
            ..Message::default()
        }],
        temperature: Some(0.0),
        max_tokens: Some(256),
        extra: [("thinking".into(), json!({"type":"disabled"}))].into_iter().collect(),
        response_format: Some(ResponseFormat::JsonObject),
        ..ChatRequest::default()
    }
}

fn tool_request(model: &str) -> ChatRequest {
    ChatRequest {
        model: model.to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(
                "Use the search_code tool to look for TODO comments under src/. Return only the tool call.".to_owned(),
            ),
            ..Message::default()
        }],
        max_tokens: Some(256),
        extra: [("thinking".into(), json!({"type":"disabled"}))].into_iter().collect(),
        tools: vec![search_code_tool()],
        tool_choice: Some(ToolChoice::Mode(ToolChoiceMode::Required)),
        ..ChatRequest::default()
    }
}

fn search_code_tool() -> ToolDefinition {
    ToolDefinition {
        r#type: ToolType::Function,
        function: FunctionDef {
            name: "search_code".to_owned(),
            description: Some("Search a source tree for a pattern".to_owned()),
            parameters: json!({
                "type": "object",
                "properties": {
                    "pattern": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["pattern", "path"]
            }),
            strict: false,
        },
    }
}

fn run_live_demo(label: &str, base_url: &str, api_key: Option<&str>, request: &ChatRequest) {
    println!("\n{label}:");
    match send_openai(base_url, api_key, request) {
        Ok(response) => match hosted::accepted(&response, "deepseek", !request.tools.is_empty()) {
            Ok(value) => println!("  {value}"),
            Err(reason) => {
                eprintln!("  rejected response: {reason}");
                std::process::exit(1);
            }
        },
        Err(error) => {
            eprintln!("  live request failed: {error}");
            std::process::exit(1);
        }
    }
}

fn send_openai(
    base_url: &str,
    api_key: Option<&str>,
    request: &ChatRequest,
) -> Result<ChatResponse, Box<dyn Error>> {
    let native = OpenAi::into_provider_request(request).unwrap();
    let url = format!("{base_url}{}", OpenAi::chat_completions_path());
    let mut call = ureq::post(&url).set("Content-Type", OpenAi::content_type());

    if let Some(api_key) = api_key {
        call = call.set("Authorization", &format!("Bearer {api_key}"));
    }

    let raw: Value = call.send_json(&native)?.into_json()?;
    let typed: <OpenAi as FromProviderResponse>::Native = serde_json::from_value(raw)?;
    Ok(OpenAi::from_provider_response(typed)?)
}

fn print_request<T>(label: &str, request: &T)
where
    T: Serialize,
{
    println!("\n{label}:");
    println!("{}", serde_json::to_string_pretty(request).unwrap());
}
