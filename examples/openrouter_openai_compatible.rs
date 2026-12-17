//! OpenRouter example using the canonical OpenAI-compatible provider types.
//!
//! Prints a JSON-mode example and a separate required-tool example.
//! For two live requests, choose a model supporting both requests at
//! `https://openrouter.ai/api/v1` and configure `OPENROUTER_API_KEY`.
//! A key alone never triggers requests. Provider charges may apply.
//!
//! ```sh
//! cargo run --example openrouter_openai_compatible --features openai
//! OPENROUTER_MODEL=your-model cargo run --example openrouter_openai_compatible --features openai -- --live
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
    let model = std::env::var("OPENROUTER_MODEL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| {
            if live {
                eprintln!("Select a current model with OPENROUTER_MODEL before using --live.");
                std::process::exit(2);
            }
            "your-model".to_owned()
        });
    let base_url = std::env::var("OPENROUTER_BASE_URL")
        .unwrap_or_else(|_| "https://openrouter.ai/api/v1".to_owned());

    let structured = structured_request(&model);
    let tools = tool_request(&model);

    print_request(
        "OpenRouter structured-output request",
        &OpenAi::into_provider_request(&structured).unwrap(),
    );
    print_request(
        "OpenRouter tool-calling request",
        &OpenAi::into_provider_request(&tools).unwrap(),
    );

    if !live {
        return;
    }
    match std::env::var("OPENROUTER_API_KEY") {
        Ok(api_key) if !api_key.trim().is_empty() => {
            let headers = openrouter_headers(&api_key);
            println!("\nLive OpenRouter demo against {base_url}");
            run_live_demo("structured output", &base_url, &headers, &structured);
            run_live_demo("tool calling", &base_url, &headers, &tools);
        }
        _ => {
            eprintln!("Set OPENROUTER_API_KEY before using --live.");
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
                "Return a JSON object with exactly two fields: gateway=\"openrouter\" and status=\"ok\"."
                    .to_owned(),
            ),
            ..Message::default()
        }],
        temperature: Some(0.0),
        max_tokens: Some(256),
        extra: [("provider".into(), json!({"require_parameters":true}))].into_iter().collect(),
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
                "Use the search_code tool to look for TODO comments under src/. Return only the tool call."
                    .to_owned(),
            ),
            ..Message::default()
        }],
        max_tokens: Some(256),
        extra: [("provider".into(), json!({"require_parameters":true}))].into_iter().collect(),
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

fn openrouter_headers(api_key: &str) -> Vec<(String, String)> {
    let mut headers = vec![("Authorization".to_owned(), format!("Bearer {api_key}"))];
    if let Ok(value) = std::env::var("OPENROUTER_HTTP_REFERER") {
        if !value.trim().is_empty() {
            headers.push(("HTTP-Referer".to_owned(), value));
        }
    }
    if let Ok(value) = std::env::var("OPENROUTER_X_TITLE") {
        if !value.trim().is_empty() {
            headers.push(("X-OpenRouter-Title".to_owned(), value));
        }
    }
    headers
}

fn set_headers(mut request: ureq::Request, headers: &[(String, String)]) -> ureq::Request {
    for (name, value) in headers {
        request = request.set(name, value);
    }
    request
}

fn run_live_demo(label: &str, base_url: &str, headers: &[(String, String)], request: &ChatRequest) {
    println!("\n{label}:");
    match send_openai(base_url, headers, request) {
        Ok(response) => {
            match hosted::accepted(&response, "openrouter", !request.tools.is_empty()) {
                Ok(value) => println!("  {value}"),
                Err(reason) => {
                    eprintln!("  rejected response: {reason}");
                    std::process::exit(1);
                }
            }
        }
        Err(error) => {
            eprintln!("  live request failed: {error}");
            std::process::exit(1);
        }
    }
}

fn send_openai(
    base_url: &str,
    headers: &[(String, String)],
    request: &ChatRequest,
) -> Result<ChatResponse, Box<dyn Error>> {
    let native = OpenAi::into_provider_request(request).unwrap();
    let url = format!("{base_url}{}", OpenAi::chat_completions_path());
    let response = ureq::post(&url).set("Content-Type", OpenAi::content_type());
    let raw: Value = set_headers(response, headers)
        .send_json(&native)?
        .into_json()?;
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
