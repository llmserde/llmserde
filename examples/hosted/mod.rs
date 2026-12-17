//! Acceptance checks shared by the six compatible Chat examples.
//! A successful transport and a parseable prefix are insufficient evidence.
use llmserde_providers::types::{ChatResponse, Content, FinishReason, Role};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gateway {
    gateway: String,
    status: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Language {
    language: String,
    status: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    pattern: String,
    path: String,
}

// Serde also accepts positional arrays for structs. These demos ask for objects.
fn object<T: serde::de::DeserializeOwned>(input: &str) -> Option<T> {
    if !input.trim_start().starts_with('{') {
        return None;
    }
    serde_json::from_str(input).ok()
}

pub fn accepted<'a>(
    response: &'a ChatResponse,
    gateway: &str,
    tool: bool,
) -> Result<&'a str, &'static str> {
    let [choice] = response.choices.as_slice() else {
        return Err("expected exactly one choice");
    };
    let message = &choice.message;
    if choice.index != 0
        || message.role != Role::Assistant
        || response.extra.get("error").is_some_and(|v| !v.is_null())
        || choice.extra.get("error").is_some_and(|v| !v.is_null())
        || message.extra.get("refusal").is_some_and(|v| !v.is_null())
    {
        return Err("unexpected choice, provider error or refusal");
    }
    if tool {
        let [call] = message.tool_calls.as_slice() else {
            return Err("expected exactly one tool call");
        };
        if choice.finish_reason != Some(FinishReason::ToolCalls)
            || call.id.trim().is_empty()
            || call.function.name != "search_code"
            || !object::<Search>(&call.function.arguments)
                .is_some_and(|s| s.pattern == "TODO" && matches!(s.path.as_str(), "src" | "src/"))
        {
            return Err("expected a completed search_code call for TODO under src/");
        }
        // Display the validated arguments. Never execute a model-proposed action.
        return Ok(&call.function.arguments);
    }

    let Content::Text(text) = &message.content else {
        return Err("expected an assistant text response");
    };
    if choice.finish_reason != Some(FinishReason::Stop) || !message.tool_calls.is_empty() {
        return Err("expected a completed text response");
    }
    let matches = if gateway == "deepseek" {
        object::<Language>(text).is_some_and(|v| v.language == "Rust" && v.status == "ok")
    } else {
        object::<Gateway>(text).is_some_and(|v| v.gateway == gateway && v.status == "ok")
    };
    matches
        .then_some(text.as_str())
        .ok_or("expected the requested JSON object")
}
