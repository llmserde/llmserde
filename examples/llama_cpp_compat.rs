//! llama.cpp example using the typed compatibility module.
//!
//! The example prints typed request bodies for structured output and tool
//! calling. If a local llama.cpp server is reachable, it also performs live
//! requests and prints typed timing metadata before converting back to the
//! canonical `ChatResponse`.
//!
//! # Run
//!
//! ```sh
//! cargo run --example llama_cpp_compat
//! LLAMA_CPP_BASE_URL=http://localhost:8080/v1 cargo run --example llama_cpp_compat
//! ```

use std::error::Error;

use llmserde::parse_llm_json;
use llmserde_providers::convert::{FromProviderResponse, IntoProviderRequest, ProviderMeta};
use llmserde_providers::providers::llama_cpp::{LlamaCpp, LlamaCppChatResponse, LlamaCppRequest};
use llmserde_providers::types::{
    ChatRequest, ChatResponse, Content, FunctionDef, JsonSchemaSpec, Message, ResponseFormat, Role,
    ToolChoice, ToolChoiceMode, ToolDefinition, ToolType,
};
use serde::Serialize;
use serde_json::{json, Value};

fn main() {
    let model = std::env::var("LLAMA_CPP_MODEL").unwrap_or_else(|_| "Qwen3-Coder-30B".to_owned());
    let base_url = std::env::var("LLAMA_CPP_BASE_URL")
        .unwrap_or_else(|_| "http://localhost:8080/v1".to_owned());

    let structured = structured_request(&model);
    let tools = tool_request(&model);

    print_request("llama.cpp structured-output request", &structured);
    print_request("llama.cpp tool-calling request", &tools);

    if !endpoint_available(&base_url) {
        println!(
            "\nNo llama.cpp server detected at {base_url}. The typed request bodies above are ready to send once the endpoint is available."
        );
        return;
    }

    println!("\nLive llama.cpp demo against {base_url}");
    run_live_demo("structured output", &base_url, &structured);
    run_live_demo("tool calling", &base_url, &tools);
}

fn structured_request(model: &str) -> LlamaCppRequest {
    let mut canonical = ChatRequest {
        model: model.to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(
                "Return a JSON object with exactly two fields: backend=\"llama.cpp\" and status=\"ok\".".to_owned(),
            ),
            ..Message::default()
        }],
        temperature: Some(0.0),
        max_tokens: Some(256),
        response_format: Some(ResponseFormat::JsonSchema {
            json_schema: JsonSchemaSpec {
                name: "llama_cpp_status".to_owned(),
                description: Some("Structured status payload".to_owned()),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "backend": { "type": "string" },
                        "status": { "type": "string" }
                    },
                    "required": ["backend", "status"]
                }),
                strict: true,
            },
        }),
        ..ChatRequest::default()
    };

    canonical.extra.insert(
        "chat_template_kwargs".to_owned(),
        json!({"enable_thinking": false}),
    );
    canonical
        .extra
        .insert("reasoning_format".to_owned(), json!("deepseek"));
    canonical
        .extra
        .insert("timings_per_token".to_owned(), json!(true));

    LlamaCpp::into_provider_request(&canonical).unwrap()
}

fn tool_request(model: &str) -> LlamaCppRequest {
    let mut canonical = ChatRequest {
        model: model.to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(
                "Use the search_code tool to look for TODO comments under src/. Return only the tool call.".to_owned(),
            ),
            ..Message::default()
        }],
        max_tokens: Some(256),
        tools: vec![search_code_tool()],
        tool_choice: Some(ToolChoice::Mode(ToolChoiceMode::Required)),
        ..ChatRequest::default()
    };

    canonical.extra.insert(
        "chat_template_kwargs".to_owned(),
        json!({"enable_thinking": false}),
    );
    canonical
        .extra
        .insert("parse_tool_calls".to_owned(), json!(true));
    canonical
        .extra
        .insert("parallel_tool_calls".to_owned(), json!(false));

    LlamaCpp::into_provider_request(&canonical).unwrap()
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

fn endpoint_available(base_url: &str) -> bool {
    let url = format!("{base_url}/models");
    ureq::get(&url).call().is_ok()
}

fn run_live_demo(label: &str, base_url: &str, request: &LlamaCppRequest) {
    println!("\n{label}:");
    match send_llama_cpp(base_url, request) {
        Ok(typed) => {
            if let Some(timings) = &typed.timings {
                println!(
                    "  timings: {}",
                    serde_json::to_string_pretty(timings).unwrap()
                );
            }
            match LlamaCpp::from_provider_response(typed) {
                Ok(response) => print_response(&response),
                Err(error) => eprintln!("  conversion failed: {error}"),
            }
        }
        Err(error) => eprintln!("  live request failed: {error}"),
    }
}

fn send_llama_cpp(
    base_url: &str,
    request: &LlamaCppRequest,
) -> Result<LlamaCppChatResponse, Box<dyn Error>> {
    let url = format!("{base_url}{}", LlamaCpp::chat_completions_path());
    let raw: Value = ureq::post(&url)
        .set("Content-Type", LlamaCpp::content_type())
        .send_json(request)?
        .into_json()?;
    Ok(serde_json::from_value(raw)?)
}

fn print_request<T>(label: &str, request: &T)
where
    T: Serialize,
{
    println!("\n{label}:");
    println!("{}", serde_json::to_string_pretty(request).unwrap());
}

fn print_response(response: &ChatResponse) {
    if let Some(text) = first_text(response) {
        match parse_llm_json::<Value>(text) {
            Ok(parsed) => {
                println!("  structured response:");
                println!("{}", serde_json::to_string_pretty(&parsed).unwrap());
            }
            Err(_) => println!("  assistant text: {text}"),
        }
    }

    if let Some(tool_call) = response
        .choices
        .first()
        .and_then(|choice| choice.message.tool_calls.first())
    {
        println!(
            "  tool call: {}({})",
            tool_call.function.name, tool_call.function.arguments
        );
    }
}

fn first_text(response: &ChatResponse) -> Option<&str> {
    response
        .choices
        .first()
        .and_then(|choice| match &choice.message.content {
            Content::Text(text) => Some(text.as_str()),
            // Assistant messages carrying only tool calls send `content: null`.
            // `Content` is `#[non_exhaustive]`, so a shape added later lands
            // here rather than failing to compile.
            _ => None,
        })
}
