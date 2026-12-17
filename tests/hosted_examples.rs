#![cfg(feature = "openai")]

#[path = "../examples/hosted/mod.rs"]
mod hosted;

use hosted::accepted;
use llmserde_providers::types::ChatResponse;
use serde_json::{json, Value};

fn response(message: Value, finish: &str) -> ChatResponse {
    serde_json::from_value(json!({"model":"fixture","choices":[{
        "index":0,"message":message,"finish_reason":finish
    }]}))
    .unwrap()
}

#[test]
fn gateway_examples_require_the_requested_object_and_completion() {
    for name in [
        "deepseek",
        "cohere",
        "groq",
        "openrouter",
        "together",
        "xai",
    ] {
        let expected = if name == "deepseek" {
            json!({"language":"Rust","status":"ok"})
        } else {
            json!({"gateway":name,"status":"ok"})
        };
        let mut message = json!({"role":"assistant","content":expected.to_string()});
        assert!(accepted(&response(message.clone(), "stop"), name, false).is_ok());
        for reason in ["length", "content_filter", "tool_calls", "error"] {
            assert!(accepted(&response(message.clone(), reason), name, false).is_err());
        }
        message["refusal"] = json!("refused");
        assert!(accepted(&response(message.clone(), "stop"), name, false).is_err());
        message["refusal"] = Value::Null;
        for bad in [
            "   ",
            "{}",
            r#"["Rust","ok"]"#,
            r#"{"language":"Rust","status":"ok","status":"ok"}"#,
            r#"{"gateway":"unexpected","status":"ok"}"#,
        ] {
            message["content"] = json!(bad);
            assert!(accepted(&response(message.clone(), "stop"), name, false).is_err());
        }
    }
}

#[test]
fn never_accept_incomplete_or_unexpected_call_arguments() {
    let mut message = json!({"role":"assistant","content":null,"tool_calls":[
        {"id":"a","type":"function","function":{"name":"search_code","arguments":r#"{"pattern":"TODO","path":"src/"}"#}}
    ]});
    assert!(accepted(&response(message.clone(), "tool_calls"), "deepseek", true).is_ok());
    assert!(accepted(&response(message.clone(), "length"), "deepseek", true).is_err());
    for bad in [
        "{",
        "{}",
        r#"["TODO","src/"]"#,
        r#"{"pattern":"other","path":"src/"}"#,
    ] {
        message["tool_calls"][0]["function"]["arguments"] = json!(bad);
        assert!(accepted(&response(message.clone(), "tool_calls"), "deepseek", true).is_err());
    }
}
