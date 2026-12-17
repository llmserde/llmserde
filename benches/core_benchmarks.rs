use criterion::{criterion_group, criterion_main, Criterion};
use llmserde::{
    normalize, parse_llm_json, parse_sse_chunk, parse_sse_data, parse_sse_line, parse_with_report,
    ParseConfig, SseChunk, SseData, SseEvent, SseEventAssembler, SseFrameParser,
};
use llmserde_providers::convert::{
    FromProviderResponse, FromProviderStreamEvent, IntoProviderRequest,
};
use llmserde_providers::providers::anthropic::{Anthropic, AnthropicResponse};
use llmserde_providers::providers::google::{Google, GoogleResponse};
use llmserde_providers::providers::llama_cpp::{LlamaCpp, LlamaCppChatResponse, LlamaCppRequest};
use llmserde_providers::providers::mistral::Mistral;
use llmserde_providers::providers::ollama::{OllamaChat, OllamaOpenAi};
use llmserde_providers::providers::openai::OpenAi;
use llmserde_providers::stream::{GenericStreamDecoder, StreamAccumulator, StreamDecoder};
use llmserde_providers::types::ChatStreamChunk;
use llmserde_providers::types::{
    ChatRequest, ChatResponse, Choice, Content, FunctionDef, JsonSchemaSpec, Message,
    ResponseFormat, Role, TokenUsage, ToolChoice, ToolChoiceMode, ToolDefinition, ToolType,
};
use serde_json::json;
use serde_json::Value;
use std::hint::black_box;

fn sample_tool() -> ToolDefinition {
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

fn sample_request() -> ChatRequest {
    let mut request = ChatRequest {
        model: "Qwen3-Coder-30B".to_owned(),
        messages: vec![
            Message {
                role: Role::System,
                content: Content::Text("You are a concise coding assistant".to_owned()),
                ..Message::default()
            },
            Message {
                role: Role::User,
                content: Content::Text(
                    "Return a JSON object with a summary field and call search_code when needed"
                        .to_owned(),
                ),
                ..Message::default()
            },
        ],
        temperature: Some(0.0),
        max_tokens: Some(256),
        response_format: Some(ResponseFormat::JsonSchema {
            json_schema: JsonSchemaSpec {
                name: "summary".to_owned(),
                description: Some("A short coding summary".to_owned()),
                schema: json!({
                    "type": "object",
                    "properties": {
                        "summary": { "type": "string" }
                    },
                    "required": ["summary"]
                }),
                strict: true,
            },
        }),
        tools: vec![sample_tool()],
        tool_choice: Some(ToolChoice::Mode(ToolChoiceMode::Auto)),
        ..ChatRequest::default()
    };

    request.extra.insert(
        "chat_template_kwargs".to_owned(),
        json!({"enable_thinking": false}),
    );
    request
        .extra
        .insert("reasoning_format".to_owned(), json!("deepseek"));
    request
        .extra
        .insert("parse_tool_calls".to_owned(), json!(true));
    request.extra.insert("think".to_owned(), json!(false));
    request.extra.insert("top_k".to_owned(), json!(40));
    request
}

fn sample_request_with_model(model: &str) -> ChatRequest {
    let mut request = sample_request();
    request.model = model.to_owned();
    request
}

fn sample_chat_response(model: &str, text: &str) -> ChatResponse {
    let mut choice = Choice::new(
        0,
        Message {
            role: Role::Assistant,
            content: Content::Text(text.to_owned()),
            ..Message::default()
        },
    );
    choice.reasoning_content = Some("brief reasoning".to_owned());

    let mut response = ChatResponse::new(model, vec![choice]);
    response.id = Some(format!("chatcmpl_{model}"));
    response.usage = Some(TokenUsage::new(12, 6, 18));
    response
}

fn sample_llama_response() -> LlamaCppChatResponse {
    LlamaCppChatResponse::new(sample_chat_response(
        "Qwen3-Coder-30B",
        "{\"summary\":\"ok\"}",
    ))
}

fn sample_anthropic_response() -> AnthropicResponse {
    serde_json::from_value(json!({
        "id": "msg_bench",
        "model": "claude-sonnet",
        "content": [{"type": "text", "text": "Hi there"}],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 10, "output_tokens": 4}
    }))
    .expect("valid anthropic response")
}

fn sample_google_response() -> GoogleResponse {
    serde_json::from_value(json!({
        "modelVersion": "gemini-1.5-pro",
        "candidates": [{
            "content": {"role": "model", "parts": [{"text": "Hi"}]},
            "finishReason": "STOP"
        }],
        "usageMetadata": {
            "promptTokenCount": 3,
            "candidatesTokenCount": 2,
            "totalTokenCount": 5
        }
    }))
    .expect("valid google response")
}

fn bench_parse_clean_json(c: &mut Criterion) {
    let raw = r#"{"tool":"read_file","args":["Cargo.toml"]}"#;
    c.bench_function("sanitize/parse_clean_json", |b| {
        b.iter(|| -> Value { parse_llm_json(black_box(raw)).unwrap() })
    });
}

fn bench_normalize_clean_json(c: &mut Criterion) {
    // Clean JSON with URL — exercises the Cow::Borrowed fast path.
    // The URL's "//" must NOT trigger false-positive normalization.
    let clean = r#"{"id":"chatcmpl-abc","model":"gpt-4o","url":"https://api.openai.com//v1","choices":[{"index":0,"message":{"role":"assistant","content":"Hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#;
    c.bench_function("sanitize/normalize_clean_json", |b| {
        b.iter(|| {
            let cow = normalize(black_box(clean));
            debug_assert!(matches!(cow, std::borrow::Cow::Borrowed(_)));
            black_box(cow);
        })
    });
}

fn bench_normalize_messy_json(c: &mut Criterion) {
    // JSON with comments + trailing commas — exercises the slow path
    let messy = r#"{
    "tool": "read_file", // target file
    "args": ["Cargo.toml",],
}"#;
    c.bench_function("sanitize/normalize_messy_json", |b| {
        b.iter(|| black_box(normalize(black_box(messy))))
    });
}

fn bench_parse_messy_json(c: &mut Criterion) {
    let raw = r#"
Sure, here is the JSON:

```json
{
    "tool": "read_file", // target file
    "args": ["Cargo.toml",],
}
```
"#;
    c.bench_function("sanitize/parse_messy_json", |b| {
        b.iter(|| -> Value { parse_llm_json(black_box(raw)).unwrap() })
    });
}

fn bench_openai_request(c: &mut Criterion) {
    let request = sample_request_with_model("gpt-4o-mini");
    c.bench_function("convert/openai_request", |b| {
        b.iter(|| black_box(OpenAi::into_provider_request(black_box(&request)).unwrap()))
    });
}

fn bench_openai_request_owned(c: &mut Criterion) {
    let request = sample_request_with_model("gpt-4o-mini");
    c.bench_function("convert/openai_request_owned", |b| {
        b.iter(|| {
            black_box(OpenAi::into_provider_request_owned(black_box(request.clone())).unwrap())
        })
    });
}

fn bench_llama_cpp_request(c: &mut Criterion) {
    let request = sample_request_with_model("Qwen3-Coder-30B");
    c.bench_function("convert/llama_cpp_request", |b| {
        b.iter(|| {
            let native: LlamaCppRequest =
                LlamaCpp::into_provider_request(black_box(&request)).unwrap();
            black_box(native)
        })
    });
}

fn bench_llama_cpp_request_owned(c: &mut Criterion) {
    let request = sample_request_with_model("Qwen3-Coder-30B");
    c.bench_function("convert/llama_cpp_request_owned", |b| {
        b.iter(|| {
            let native: LlamaCppRequest =
                LlamaCpp::into_provider_request_owned(black_box(request.clone())).unwrap();
            black_box(native)
        })
    });
}

fn bench_llama_cpp_response(c: &mut Criterion) {
    let response = sample_llama_response();
    c.bench_function("convert/llama_cpp_response", |b| {
        b.iter(|| black_box(LlamaCpp::from_provider_response(black_box(response.clone())).unwrap()))
    });
}

fn bench_anthropic_request(c: &mut Criterion) {
    let request = sample_request_with_model("claude-sonnet");
    c.bench_function("convert/anthropic_request", |b| {
        b.iter(|| black_box(Anthropic::into_provider_request(black_box(&request)).unwrap()))
    });
}

fn bench_anthropic_request_owned(c: &mut Criterion) {
    let request = sample_request_with_model("claude-sonnet");
    c.bench_function("convert/anthropic_request_owned", |b| {
        b.iter(|| {
            black_box(Anthropic::into_provider_request_owned(black_box(request.clone())).unwrap())
        })
    });
}

fn bench_anthropic_response(c: &mut Criterion) {
    let response = sample_anthropic_response();
    c.bench_function("convert/anthropic_response", |b| {
        b.iter(|| {
            black_box(Anthropic::from_provider_response(black_box(response.clone())).unwrap())
        })
    });
}

fn bench_google_request(c: &mut Criterion) {
    let request = sample_request_with_model("gemini-1.5-pro");
    c.bench_function("convert/google_request", |b| {
        b.iter(|| black_box(Google::into_provider_request(black_box(&request)).unwrap()))
    });
}

fn bench_google_request_owned(c: &mut Criterion) {
    let request = sample_request_with_model("gemini-1.5-pro");
    c.bench_function("convert/google_request_owned", |b| {
        b.iter(|| {
            black_box(Google::into_provider_request_owned(black_box(request.clone())).unwrap())
        })
    });
}

fn bench_google_response(c: &mut Criterion) {
    let response = sample_google_response();
    c.bench_function("convert/google_response", |b| {
        b.iter(|| black_box(Google::from_provider_response(black_box(response.clone())).unwrap()))
    });
}

fn bench_mistral_request(c: &mut Criterion) {
    let request = sample_request_with_model("mistral-large");
    c.bench_function("convert/mistral_request", |b| {
        b.iter(|| black_box(Mistral::into_provider_request(black_box(&request)).unwrap()))
    });
}

fn bench_mistral_response(c: &mut Criterion) {
    let response = sample_chat_response("mistral-large", "{\"summary\":\"ok\"}");
    c.bench_function("convert/mistral_response", |b| {
        b.iter(|| {
            black_box(Mistral::from_provider_response(black_box(response.clone().into())).unwrap())
        })
    });
}

fn bench_ollama_request(c: &mut Criterion) {
    let mut request = sample_request_with_model("qwen3-coder:latest");
    // Native Ollama has no tool-choice enforcement field. Keep the benchmark
    // representative of a supported request so `cargo test --all-targets`
    // remains a real release gate instead of panicking before later benches.
    request.tool_choice = None;
    c.bench_function("convert/ollama_request", |b| {
        b.iter(|| black_box(OllamaChat::into_provider_request(black_box(&request)).unwrap()))
    });
}

fn bench_ollama_response(c: &mut Criterion) {
    let response = sample_chat_response("qwen3-coder:latest", "{\"summary\":\"ok\"}");
    c.bench_function("convert/ollama_response", |b| {
        b.iter(|| {
            black_box(
                OllamaOpenAi::from_provider_response(black_box(response.clone().into())).unwrap(),
            )
        })
    });
}

fn bench_provider_conversions(c: &mut Criterion) {
    {
        bench_openai_request(c);
        bench_openai_request_owned(c);
        bench_llama_cpp_request(c);
        bench_llama_cpp_request_owned(c);
        bench_llama_cpp_response(c);
    }

    {
        bench_anthropic_request(c);
        bench_anthropic_request_owned(c);
        bench_anthropic_response(c);
    }

    {
        bench_google_request(c);
        bench_google_request_owned(c);
        bench_google_response(c);
    }

    {
        bench_mistral_request(c);
        bench_mistral_response(c);
    }

    {
        bench_ollama_request(c);
        bench_ollama_response(c);
    }
}

// ---------------------------------------------------------------------------
// SSE streaming benchmarks
// ---------------------------------------------------------------------------

const SSE_DATA_LINE: &str = r#"data: {"id":"chatcmpl-abc","model":"gpt-4o","choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}],"usage":null}"#;
const OPENAI_STREAM_BURST: &str = concat!(
    "data: {\"id\":\"chatcmpl-bench\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello\"},\"finish_reason\":null}],\"usage\":null}\n\n",
    "data: {\"id\":\"chatcmpl-bench\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\" world\"},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":2,\"total_tokens\":6}}\n\n",
    "data: [DONE]\n\n",
);
const GOOGLE_STREAM_BURST: &str = concat!(
    "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"Hello\"}]},\"finish_reason\":\"STOP\"}],\"usage_metadata\":{\"prompt_token_count\":4,\"candidates_token_count\":1,\"total_token_count\":5}}\n\n",
    "data: {\"candidates\":[{\"index\":0,\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\" world\"}]},\"finish_reason\":\"STOP\"}],\"usage_metadata\":{\"prompt_token_count\":4,\"candidates_token_count\":2,\"total_token_count\":6}}\n\n",
);

fn run_stream_pipeline<P>(sse_burst: &str) -> ChatResponse
where
    P: FromProviderStreamEvent,
{
    let mut parser = SseFrameParser::with_capacity(sse_burst.len());
    let mut assembler = SseEventAssembler::new();
    let mut decoder = GenericStreamDecoder::<P>::new();
    let mut accumulator = StreamAccumulator::new();

    parser.push(sse_burst).expect("within the buffer limit");
    parser.drain_assembled(&mut assembler, |event| {
        if let Some(chunk) = decoder
            .decode_data(&event.data, event.event_type.as_deref())
            .expect("stream decode")
        {
            accumulator.push(&chunk);
        }
    });

    accumulator.finish()
}

fn bench_sse_parse_then_deser(c: &mut Criterion) {
    c.bench_function("sse_parse_then_deser", |b| {
        b.iter(|| {
            let event = parse_sse_line(black_box(SSE_DATA_LINE));
            match event {
                Some(SseEvent::Data(ref payload)) => {
                    let _: ChatStreamChunk = serde_json::from_str(payload).unwrap();
                }
                _ => panic!("expected data"),
            }
        });
    });
}

fn bench_sse_zero_copy_parse(c: &mut Criterion) {
    c.bench_function("sse_zero_copy_parse", |b| {
        b.iter(|| {
            let data = parse_sse_data(black_box(SSE_DATA_LINE));
            match data {
                SseData::Data(payload) => {
                    let _: ChatStreamChunk = serde_json::from_str(payload).unwrap();
                }
                _ => panic!("expected data"),
            }
        });
    });
}

fn bench_sse_fused_chunk(c: &mut Criterion) {
    c.bench_function("sse_fused_chunk", |b| {
        b.iter(
            || match parse_sse_chunk::<ChatStreamChunk>(black_box(SSE_DATA_LINE)) {
                Ok(SseChunk::Chunk(_)) => {}
                _ => panic!("expected chunk"),
            },
        );
    });
}

fn bench_sse_frame_parser_drain(c: &mut Criterion) {
    // Simulate a typical network chunk with several SSE lines
    let chunk = format!("{SSE_DATA_LINE}\n{SSE_DATA_LINE}\n{SSE_DATA_LINE}\ndata: [DONE]\n\n");

    c.bench_function("sse_frame_parser_drain_4lines", |b| {
        b.iter(|| {
            let mut parser = SseFrameParser::with_capacity(chunk.len());
            parser
                .push(black_box(&chunk))
                .expect("within the buffer limit");
            parser.drain_lines(|line| {
                let _ = parse_sse_chunk::<ChatStreamChunk>(line);
            });
        });
    });
}

fn bench_sse_drain_chunks_fused(c: &mut Criterion) {
    // Same payload as drain_4lines — measures the fully-fused path
    let chunk = format!("{SSE_DATA_LINE}\n{SSE_DATA_LINE}\n{SSE_DATA_LINE}\ndata: [DONE]\n\n");

    c.bench_function("sse_drain_chunks_fused_4lines", |b| {
        b.iter(|| {
            let mut parser = SseFrameParser::with_capacity(chunk.len());
            parser
                .push(black_box(&chunk))
                .expect("within the buffer limit");
            parser.drain_chunks(|r: Result<SseChunk<ChatStreamChunk>, _>| {
                let _ = black_box(r);
            });
        });
    });
}

fn bench_sse_large_burst(c: &mut Criterion) {
    // 50-line burst simulating a fast token stream
    let mut burst = String::with_capacity(50 * SSE_DATA_LINE.len() + 100);
    for _ in 0..50 {
        burst.push_str(SSE_DATA_LINE);
        burst.push('\n');
    }
    burst.push_str("data: [DONE]\n\n");

    c.bench_function("sse_drain_chunks_fused_50lines", |b| {
        b.iter(|| {
            let mut parser = SseFrameParser::with_capacity(burst.len());
            parser
                .push(black_box(&burst))
                .expect("within the buffer limit");
            parser.drain_chunks(|r: Result<SseChunk<ChatStreamChunk>, _>| {
                let _ = black_box(r);
            });
        });
    });
}

fn bench_openai_stream_decode_accumulate(c: &mut Criterion) {
    c.bench_function("stream/openai_decode_accumulate", |b| {
        b.iter(|| {
            let response = run_stream_pipeline::<OpenAi>(black_box(OPENAI_STREAM_BURST));
            black_box(response);
        });
    });
}

fn bench_google_stream_decode_accumulate(c: &mut Criterion) {
    c.bench_function("stream/google_delta_decode_accumulate", |b| {
        b.iter(|| {
            let response = run_stream_pipeline::<Google>(black_box(GOOGLE_STREAM_BURST));
            black_box(response);
        });
    });
}

// ---------------------------------------------------------------------------
// Scoped cost record (docs/BENCHMARKS.md "Scoped cost record" section)
//
// Compares, on the same inputs: the strict `serde_json::from_str::<Value>`
// baseline, `parse_llm_json` (value only), `parse_with_report::<Value>` (the
// recommended evidence-carrying path), and, separately, original-schema
// validation with the `jsonschema` crate over the resulting value. See
// docs/BENCHMARKS.md for the recorded numbers, machine identity and the
// explicit claim limits (one machine, one run, no binding-overhead numbers).
// ---------------------------------------------------------------------------

fn cost_small_valid_json() -> String {
    r#"{"id":"abc123","name":"Weekly Report Draft","count":42,"active":true,"tags":["alpha","beta","gamma"]}"#.to_owned()
}

fn cost_medium_valid_json() -> String {
    // A large `description` field is a realistic way for a small object to
    // grow to ~10 KB without changing the shape the schema below checks.
    let filler = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(160);
    format!(
        r#"{{"id":"abc123","name":"Weekly Report Draft","count":42,"active":true,"tags":["alpha","beta","gamma"],"description":"{filler}"}}"#
    )
}

/// Wrap a valid `{...}` object in prose and a markdown fence, and add a
/// trailing comma just inside the closing brace. Forces extraction and
/// normalization on the sanitizer path; the strict baseline fails to parse
/// the whole string.
fn cost_wrap_in_prose_with_trailing_comma(valid_json: &str) -> String {
    let trimmed = valid_json.trim_end();
    assert!(trimmed.ends_with('}'));
    let body = &trimmed[..trimmed.len() - 1];
    format!(
        "Sure, here is the JSON you asked for:\n```json\n{body},}}\n```\nLet me know if you need anything else."
    )
}

/// Two syntactically valid top-level candidates: rejected as
/// `ambiguous_candidates` before any deserialization is attempted.
fn cost_ambiguous_json() -> String {
    r#"{"workspace":"draft-report"} {"workspace":"final-report"}"#.to_owned()
}

/// The original schema the accepted values above satisfy (`id`, `name`,
/// `count`) — deliberately not a projection, per
/// docs/INTEGRATION-REFERENCE.md's "Validating your original schema".
fn cost_original_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "count": {"type": "integer"}
        },
        "required": ["id", "name"]
    })
}

fn bench_cost_record(c: &mut Criterion) {
    let small_valid = cost_small_valid_json();
    let medium_valid = cost_medium_valid_json();
    let small_messy = cost_wrap_in_prose_with_trailing_comma(&small_valid);
    let medium_messy = cost_wrap_in_prose_with_trailing_comma(&medium_valid);
    let ambiguous = cost_ambiguous_json();

    eprintln!(
        "cost record input sizes (bytes): small_valid={}, medium_valid={}, \
         small_messy={}, medium_messy={}, ambiguous={}",
        small_valid.len(),
        medium_valid.len(),
        small_messy.len(),
        medium_messy.len(),
        ambiguous.len(),
    );

    let inputs: [(&str, &str); 4] = [
        ("small_valid", small_valid.as_str()),
        ("medium_valid", medium_valid.as_str()),
        ("small_messy", small_messy.as_str()),
        ("medium_messy", medium_messy.as_str()),
    ];

    for (label, input) in inputs {
        c.bench_function(&format!("cost/{label}/baseline_serde_json_value"), |b| {
            b.iter(|| {
                let _: Result<Value, _> = serde_json::from_str(black_box(input));
            })
        });
        c.bench_function(&format!("cost/{label}/parse_llm_json_value"), |b| {
            b.iter(|| {
                let _: Result<Value, _> = parse_llm_json(black_box(input));
            })
        });
        c.bench_function(&format!("cost/{label}/parse_with_report_value"), |b| {
            b.iter(|| {
                let _ = parse_with_report::<Value>(black_box(input), ParseConfig::new());
            })
        });
    }

    // Ambiguous input: every path above observes a rejection, never a value.
    c.bench_function("cost/ambiguous/baseline_serde_json_value", |b| {
        b.iter(|| {
            let _: Result<Value, _> = serde_json::from_str(black_box(ambiguous.as_str()));
        })
    });
    c.bench_function("cost/ambiguous/parse_llm_json_value", |b| {
        b.iter(|| {
            let _: Result<Value, _> = parse_llm_json(black_box(ambiguous.as_str()));
        })
    });
    c.bench_function("cost/ambiguous/parse_with_report_value", |b| {
        b.iter(|| {
            let _ = parse_with_report::<Value>(black_box(ambiguous.as_str()), ParseConfig::new());
        })
    });

    // Original-schema validation, measured separately from parsing: schema
    // compilation is its own line item, then cached validation runs against
    // the actual accepted value from each non-ambiguous input's own
    // `parse_with_report` outcome.
    let schema = cost_original_schema();
    c.bench_function("cost/schema/jsonschema_compile", |b| {
        b.iter(|| {
            black_box(
                jsonschema::options()
                    .with_draft(jsonschema::Draft::Draft202012)
                    .should_validate_formats(false)
                    .build(black_box(&schema))
                    .unwrap(),
            )
        })
    });
    let validator = jsonschema::options()
        .with_draft(jsonschema::Draft::Draft202012)
        .should_validate_formats(false)
        .build(&schema)
        .expect("schema compiles");

    for (label, input) in inputs {
        let accepted = parse_with_report::<Value>(input, ParseConfig::new())
            .expect("clean/messy inputs are accepted by the default profile");
        c.bench_function(&format!("cost/{label}/jsonschema_validate_cached"), |b| {
            b.iter(|| black_box(validator.is_valid(black_box(&accepted.value))))
        });
    }
}

criterion_group!(
    core_benchmarks,
    bench_parse_clean_json,
    bench_normalize_clean_json,
    bench_normalize_messy_json,
    bench_parse_messy_json,
    bench_provider_conversions,
    bench_sse_parse_then_deser,
    bench_sse_zero_copy_parse,
    bench_sse_fused_chunk,
    bench_sse_frame_parser_drain,
    bench_sse_drain_chunks_fused,
    bench_sse_large_burst,
    bench_openai_stream_decode_accumulate,
    bench_google_stream_decode_accumulate,
    bench_cost_record,
);
criterion_main!(core_benchmarks);
