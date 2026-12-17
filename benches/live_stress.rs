use std::env;
use std::time::Instant;

use llmserde_providers::convert::{FromProviderResponse, IntoProviderRequest, ProviderMeta};
use llmserde_providers::providers::llama_cpp::{LlamaCpp, LlamaCppChatResponse, LlamaCppRequest};
use llmserde_providers::providers::ollama::{OllamaChatRequest, OllamaOpenAi, OllamaOptions};
use llmserde_providers::providers::openai::OpenAi;
use llmserde_providers::types::{ChatRequest, ChatResponse, Content, Message, Role};
use serde::Serialize;

const DEFAULT_ITERATIONS: usize = 6;

const DEFAULT_OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";
const DEFAULT_GROQ_BASE_URL: &str = "https://api.groq.com/openai/v1";
const DEFAULT_VLLM_BASE_URL: &str = "http://localhost:8000/v1";
const DEFAULT_VLLM_MODEL: &str = "Qwen/Qwen3-Coder-30B-A3B-Instruct";
const DEFAULT_LLAMA_CPP_BASE_URL: &str = "http://localhost:8080/v1";
const DEFAULT_LLAMA_CPP_MODEL: &str = "Qwen3-Coder-30B";
const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434";
const DEFAULT_OLLAMA_QWEN_MODEL: &str = "qwen3-coder:latest";
const DEFAULT_OLLAMA_MISTRAL_MODEL: &str = "mistral:latest";
const DEFAULT_OLLAMA_DEVSTRAL_MODEL: &str = "devstral:latest";
const DEFAULT_OLLAMA_DEEPSEEK_CODER_MODEL: &str = "deepseek-coder-v2:latest";

#[derive(Clone, Default)]
struct PerfRecord {
    total_ms: u128,
    http_ms: u128,
    serialize_us: u128,
    deserialize_us: u128,
    prompt_tokens: u32,
    completion_tokens: u32,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|arg| arg == "--list") {
        print_usage();
        return;
    }

    let mut had_error = false;
    let mut expanded_cases = Vec::new();
    for case in &args {
        match expand_case(case) {
            Ok(cases) => {
                for expanded in cases {
                    if !expanded_cases.contains(&expanded) {
                        expanded_cases.push(expanded);
                    }
                }
            }
            Err(error) => {
                eprintln!("{case}: {error}");
                had_error = true;
            }
        }
    }

    for case in expanded_cases {
        if let Err(error) = run_case(case) {
            eprintln!("{case}: {error}");
            had_error = true;
        }
    }

    if had_error {
        std::process::exit(1);
    }
}

fn print_usage() {
    println!("live stress cases:");
    println!("  openrouter");
    println!("  groq");
    println!("  vllm");
    println!("  llama-cpp");
    println!("  ollama:qwen3");
    println!("  ollama:mistral");
    println!("  ollama:devstral");
    println!("  ollama:deepseek-coder");
    println!();
    println!("aliases:");
    if let Ok(cases) = expand_case("hosted") {
        println!("  hosted -> {}", cases.join(" "));
    }
    if let Ok(cases) = expand_case("local") {
        println!("  local -> {}", cases.join(" "));
    }
    println!();
    println!("run with: cargo bench --bench live_stress --all-features -- <case|alias> [<case|alias> ...]");
    println!("override request count with STRESS_ITERATIONS=<n>");
}

fn expand_case(case: &str) -> Result<Vec<&'static str>, String> {
    match case {
        "openrouter" => Ok(vec!["openrouter"]),
        "groq" => Ok(vec!["groq"]),
        "vllm" => Ok(vec!["vllm"]),
        "llama-cpp" => Ok(vec!["llama-cpp"]),
        "ollama:qwen3" => Ok(vec!["ollama:qwen3"]),
        "ollama:mistral" => Ok(vec!["ollama:mistral"]),
        "ollama:devstral" => Ok(vec!["ollama:devstral"]),
        "ollama:deepseek-coder" => Ok(vec!["ollama:deepseek-coder"]),
        "hosted" => {
            let mut cases = Vec::new();
            cases.extend(["openrouter", "groq"]);
            if cases.is_empty() {
                return Err("alias `hosted` is unavailable in this build".to_owned());
            }
            Ok(cases)
        }
        "local" => {
            let mut cases = Vec::new();
            cases.extend(["vllm", "llama-cpp"]);
            cases.extend([
                "ollama:qwen3",
                "ollama:mistral",
                "ollama:devstral",
                "ollama:deepseek-coder",
            ]);
            if cases.is_empty() {
                return Err("alias `local` is unavailable in this build".to_owned());
            }
            Ok(cases)
        }
        _ => Err(format!("unknown stress case or alias `{case}`")),
    }
}

fn run_case(case: &str) -> Result<(), String> {
    match case {
        "openrouter" => run_openrouter_case(),
        "groq" => run_groq_case(),
        "vllm" => run_vllm_case(),
        "llama-cpp" => run_llama_cpp_case(),
        "ollama:qwen3" => run_ollama_case(
            "ollama:qwen3",
            &ollama_model("OLLAMA_QWEN_MODEL", DEFAULT_OLLAMA_QWEN_MODEL),
        ),
        "ollama:mistral" => run_ollama_case(
            "ollama:mistral",
            &ollama_model("OLLAMA_MISTRAL_MODEL", DEFAULT_OLLAMA_MISTRAL_MODEL),
        ),
        "ollama:devstral" => run_ollama_case(
            "ollama:devstral",
            &ollama_model("OLLAMA_DEVSTRAL_MODEL", DEFAULT_OLLAMA_DEVSTRAL_MODEL),
        ),
        "ollama:deepseek-coder" => run_ollama_case(
            "ollama:deepseek-coder",
            &ollama_model(
                "OLLAMA_DEEPSEEK_CODER_MODEL",
                DEFAULT_OLLAMA_DEEPSEEK_CODER_MODEL,
            ),
        ),
        _ => Err(format!("unknown stress case `{case}`")),
    }
}

fn iterations() -> usize {
    env::var("STRESS_ITERATIONS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(DEFAULT_ITERATIONS)
}

fn percentile(sorted: &[u128], p: f64) -> u128 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((p / 100.0) * (sorted.len().saturating_sub(1)) as f64).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn print_report(label: &str, model: &str, records: &[PerfRecord], wall_ms: u128) {
    if records.is_empty() {
        println!("{label}: no records collected");
        return;
    }

    let mut latencies: Vec<u128> = records.iter().map(|record| record.total_ms).collect();
    latencies.sort_unstable();

    let avg_ms = latencies.iter().sum::<u128>() / records.len() as u128;
    let p95 = percentile(&latencies, 95.0);
    let avg_http =
        records.iter().map(|record| record.http_ms).sum::<u128>() / records.len() as u128;
    let avg_ser = records
        .iter()
        .map(|record| record.serialize_us)
        .sum::<u128>()
        / records.len() as u128;
    let avg_deser = records
        .iter()
        .map(|record| record.deserialize_us)
        .sum::<u128>()
        / records.len() as u128;
    let total_prompt_tokens: u32 = records.iter().map(|record| record.prompt_tokens).sum();
    let total_completion_tokens: u32 = records.iter().map(|record| record.completion_tokens).sum();
    let throughput = if wall_ms > 0 {
        records.len() as f64 / (wall_ms as f64 / 1000.0)
    } else {
        0.0
    };

    println!(
        "{label}: model={model} n={} wall={}ms avg={}ms p95={}ms http={}ms serialize={}us deserialize={}us req/s={throughput:.2} prompt_tokens={} completion_tokens={}",
        records.len(),
        wall_ms,
        avg_ms,
        p95,
        avg_http,
        avg_ser,
        avg_deser,
        total_prompt_tokens,
        total_completion_tokens,
    );
}

fn base_request(model: &str, prompt: &str, max_tokens: u32) -> ChatRequest {
    ChatRequest {
        model: model.to_owned(),
        messages: vec![Message {
            role: Role::User,
            content: Content::Text(prompt.to_owned()),
            ..Message::default()
        }],
        temperature: Some(0.0),
        max_tokens: Some(max_tokens),
        ..ChatRequest::default()
    }
}

fn prompt() -> &'static str {
    "Summarize why Rust ownership improves memory safety in exactly three short bullet points."
}

fn openai_chat_url(base_url: &str) -> String {
    format!("{base_url}{}", OpenAi::chat_completions_path())
}

fn llama_cpp_chat_url(base_url: &str) -> String {
    format!("{base_url}{}", LlamaCpp::chat_completions_path())
}

fn ollama_chat_url(base_url: &str) -> String {
    format!("{base_url}/v1/chat/completions")
}

fn ollama_tags_url(base_url: &str) -> String {
    format!("{base_url}/api/tags")
}

fn endpoint_available(url: &str) -> bool {
    ureq::get(url).call().is_ok()
}

fn ollama_model(env_key: &str, default_model: &str) -> String {
    env::var(env_key).unwrap_or_else(|_| default_model.to_owned())
}

fn ollama_base_url() -> String {
    env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| DEFAULT_OLLAMA_BASE_URL.to_owned())
}

fn ollama_model_available(base_url: &str, model: &str) -> bool {
    let Ok(response) = ureq::get(&ollama_tags_url(base_url)).call() else {
        return false;
    };
    let Ok(body) = response.into_json::<serde_json::Value>() else {
        return false;
    };
    body["models"]
        .as_array()
        .map(|models| {
            models
                .iter()
                .filter_map(|entry| entry["name"].as_str())
                .any(|name| name == model)
        })
        .unwrap_or(false)
}

fn set_headers(mut request: ureq::Request, headers: &[(String, String)]) -> ureq::Request {
    for (name, value) in headers {
        request = request.set(name, value);
    }
    request
}

fn usage_fields(response: &ChatResponse) -> (u32, u32) {
    response
        .usage
        .as_ref()
        .map(|usage| (usage.prompt_tokens, usage.completion_tokens))
        .unwrap_or((0, 0))
}

fn assert_text_response(label: &str, response: &ChatResponse) -> Result<(), String> {
    let Some(choice) = response.choices.first() else {
        return Err(format!("{label}: provider returned no choices"));
    };
    match &choice.message.content {
        Content::Text(text) if !text.trim().is_empty() => Ok(()),
        other => Err(format!(
            "{label}: expected non-empty text content, got {other:?}"
        )),
    }
}

fn time_request<T>(
    endpoint: &str,
    content_type: &str,
    headers: &[(String, String)],
    native: &T,
    deserialize: impl FnOnce(&str) -> Result<ChatResponse, String>,
) -> Result<PerfRecord, String>
where
    T: Serialize,
{
    let t_total = Instant::now();

    let t_ser = Instant::now();
    let body = serde_json::to_string(native).map_err(|error| error.to_string())?;
    let serialize_us = t_ser.elapsed().as_micros();

    let t_http = Instant::now();
    let request = ureq::post(endpoint).set("Content-Type", content_type);
    let raw = set_headers(request, headers)
        .send_string(&body)
        .map_err(|error| error.to_string())?
        .into_string()
        .map_err(|error| error.to_string())?;
    let http_ms = t_http.elapsed().as_millis();

    let t_deser = Instant::now();
    let response = deserialize(&raw)?;
    let deserialize_us = t_deser.elapsed().as_micros();
    let (prompt_tokens, completion_tokens) = usage_fields(&response);

    Ok(PerfRecord {
        total_ms: t_total.elapsed().as_millis(),
        http_ms,
        serialize_us,
        deserialize_us,
        prompt_tokens,
        completion_tokens,
    })
}

fn run_records(
    label: &str,
    model: &str,
    send_once: impl Fn() -> Result<PerfRecord, String>,
) -> Result<(), String> {
    let n = iterations();
    let t = Instant::now();
    let records: Result<Vec<_>, _> = (0..n).map(|_| send_once()).collect();
    let records = records?;
    let wall_ms = t.elapsed().as_millis();

    if !records.iter().all(|record| record.completion_tokens > 0) {
        return Err(format!(
            "{label}: expected completion tokens in every response"
        ));
    }

    print_report(label, model, &records, wall_ms);
    Ok(())
}

fn openai_request(model: &str, prompt: &str, max_tokens: u32) -> ChatRequest {
    let mut request = base_request(model, prompt, max_tokens);
    request
        .extra
        .insert("top_p".to_owned(), serde_json::json!(0.95));
    request
}

fn timed_openai_request(
    base_url: &str,
    headers: &[(String, String)],
    request: &ChatRequest,
) -> Result<PerfRecord, String> {
    let native = OpenAi::into_provider_request(request).unwrap();
    time_request(
        &openai_chat_url(base_url),
        OpenAi::content_type(),
        headers,
        &native,
        |raw| {
            let typed: ChatResponse =
                serde_json::from_str(raw).map_err(|error| error.to_string())?;
            let canonical =
                OpenAi::from_provider_response(typed.into()).map_err(|error| error.to_string())?;
            assert_text_response("openai-compatible stress", &canonical)?;
            Ok(canonical)
        },
    )
}

fn openrouter_headers(api_key: &str) -> Vec<(String, String)> {
    let mut headers = vec![("Authorization".to_owned(), format!("Bearer {api_key}"))];
    if let Ok(value) = env::var("OPENROUTER_HTTP_REFERER") {
        if !value.trim().is_empty() {
            headers.push(("HTTP-Referer".to_owned(), value));
        }
    }
    if let Ok(value) = env::var("OPENROUTER_X_TITLE") {
        if !value.trim().is_empty() {
            headers.push(("X-OpenRouter-Title".to_owned(), value));
        }
    }
    headers
}

fn groq_headers(api_key: &str) -> Vec<(String, String)> {
    vec![("Authorization".to_owned(), format!("Bearer {api_key}"))]
}

fn run_openrouter_case() -> Result<(), String> {
    let Ok(api_key) = env::var("OPENROUTER_API_KEY") else {
        println!("openrouter: skipping, OPENROUTER_API_KEY is not set");
        return Ok(());
    };
    let base_url =
        env::var("OPENROUTER_BASE_URL").unwrap_or_else(|_| DEFAULT_OPENROUTER_BASE_URL.to_owned());
    let model = env::var("OPENROUTER_MODEL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or("Select a current model with OPENROUTER_MODEL")?;
    let headers = openrouter_headers(&api_key);
    let request = openai_request(&model, prompt(), 160);

    run_records("openrouter", &model, || {
        timed_openai_request(&base_url, &headers, &request)
    })
}

fn run_groq_case() -> Result<(), String> {
    let Ok(api_key) = env::var("GROQ_API_KEY") else {
        println!("groq: skipping, GROQ_API_KEY is not set");
        return Ok(());
    };
    let base_url = env::var("GROQ_BASE_URL").unwrap_or_else(|_| DEFAULT_GROQ_BASE_URL.to_owned());
    let model = env::var("GROQ_MODEL")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .ok_or("Select a current model with GROQ_MODEL")?;
    let headers = groq_headers(&api_key);
    let mut request = openai_request(&model, prompt(), 160);
    request.temperature = None;
    request.max_tokens = None;
    request
        .extra
        .insert("max_completion_tokens".into(), serde_json::json!(160));

    run_records("groq", &model, || {
        timed_openai_request(&base_url, &headers, &request)
    })
}

fn run_vllm_case() -> Result<(), String> {
    let base_url = env::var("VLLM_BASE_URL").unwrap_or_else(|_| DEFAULT_VLLM_BASE_URL.to_owned());
    if !endpoint_available(&format!("{base_url}/models")) {
        println!("vllm: skipping, no server detected at {base_url}");
        return Ok(());
    }
    let model = env::var("VLLM_MODEL").unwrap_or_else(|_| DEFAULT_VLLM_MODEL.to_owned());
    let mut request = openai_request(&model, prompt(), 160);
    request
        .extra
        .insert("top_k".to_owned(), serde_json::json!(40));

    run_records("vllm", &model, || {
        timed_openai_request(&base_url, &[], &request)
    })
}

fn llama_cpp_request(model: &str) -> LlamaCppRequest {
    let mut request = base_request(model, prompt(), 160);
    request.extra.insert(
        "chat_template_kwargs".to_owned(),
        serde_json::json!({"enable_thinking": false}),
    );
    request
        .extra
        .insert("timings_per_token".to_owned(), serde_json::json!(true));
    LlamaCpp::into_provider_request(&request).unwrap()
}

fn timed_llama_cpp_request(
    base_url: &str,
    request: &LlamaCppRequest,
) -> Result<PerfRecord, String> {
    time_request(
        &llama_cpp_chat_url(base_url),
        LlamaCpp::content_type(),
        &[],
        request,
        |raw| {
            let typed: LlamaCppChatResponse =
                serde_json::from_str(raw).map_err(|error| error.to_string())?;
            let canonical =
                LlamaCpp::from_provider_response(typed).map_err(|error| error.to_string())?;
            assert_text_response("llama.cpp stress", &canonical)?;
            Ok(canonical)
        },
    )
}

fn run_llama_cpp_case() -> Result<(), String> {
    let base_url =
        env::var("LLAMA_CPP_BASE_URL").unwrap_or_else(|_| DEFAULT_LLAMA_CPP_BASE_URL.to_owned());
    if !endpoint_available(&format!("{base_url}/models")) {
        println!("llama-cpp: skipping, no server detected at {base_url}");
        return Ok(());
    }
    let model = env::var("LLAMA_CPP_MODEL").unwrap_or_else(|_| DEFAULT_LLAMA_CPP_MODEL.to_owned());
    let request = llama_cpp_request(&model);

    run_records("llama-cpp", &model, || {
        timed_llama_cpp_request(&base_url, &request)
    })
}

fn ollama_request(model: &str) -> OllamaChatRequest {
    OllamaChatRequest {
        base: base_request(model, prompt(), 160),
        think: Some(false),
        options: Some(OllamaOptions {
            temperature: Some(0.1),
            num_ctx: Some(4096),
            ..OllamaOptions::default()
        }),
        ..Default::default()
    }
}

fn timed_ollama_request(base_url: &str, request: &OllamaChatRequest) -> Result<PerfRecord, String> {
    time_request(
        &ollama_chat_url(base_url),
        "application/json",
        &[],
        request,
        |raw| {
            let typed: ChatResponse =
                serde_json::from_str(raw).map_err(|error| error.to_string())?;
            let canonical = OllamaOpenAi::from_provider_response(typed.into())
                .map_err(|error| error.to_string())?;
            assert_text_response("ollama stress", &canonical)?;
            Ok(canonical)
        },
    )
}

fn run_ollama_case(label: &str, model: &str) -> Result<(), String> {
    let base_url = ollama_base_url();
    if !endpoint_available(&ollama_tags_url(&base_url)) {
        println!("{label}: skipping, no OllamaChat server detected at {base_url}");
        return Ok(());
    }
    if !ollama_model_available(&base_url, model) {
        println!("{label}: skipping, model `{model}` is not installed in OllamaChat");
        return Ok(());
    }

    let request = ollama_request(model);
    run_records(label, model, || timed_ollama_request(&base_url, &request))
}
