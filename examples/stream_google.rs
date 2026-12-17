//! End-to-end Google Gemini streaming pipeline.
//!
//! # Run
//!
//! ```sh
//! cargo run --example stream_google --features google
//! ```

#[cfg(feature = "google")]
use llmserde::providers::google::Google;
#[cfg(feature = "google")]
use llmserde::stream::{GenericStreamDecoder, StreamAccumulator, StreamDecoder};
#[cfg(feature = "google")]
use llmserde::{SseEventAssembler, SseFrameParser};

#[cfg(feature = "google")]
fn main() {
    let raw = concat!(
        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"Hello\"}]},\"finishReason\":null}],\"modelVersion\":\"gemini-2.5-pro\"}\n\n",
        "data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\" world\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":3,\"candidatesTokenCount\":2,\"totalTokenCount\":5},\"modelVersion\":\"gemini-2.5-pro\"}\n\n",
    );

    let mut parser = SseFrameParser::with_capacity(raw.len());
    let mut assembler = SseEventAssembler::new();
    let mut decoder = GenericStreamDecoder::<Google>::new();
    let mut accumulator = StreamAccumulator::new();

    parser.push(raw).expect("within the buffer limit");
    parser.drain_assembled(&mut assembler, |event| {
        let chunk = decoder
            .decode_data(&event.data, event.event_type.as_deref())
            .expect("valid google event");
        if let Some(chunk) = chunk {
            accumulator.push(&chunk);
        }
    });

    let response = accumulator.finish();
    assert_eq!(
        response.choices[0].message.content.to_string(),
        "Hello world"
    );
    assert_eq!(response.model, "gemini-2.5-pro");
    assert_eq!(
        response.choices[0].finish_reason,
        Some(llmserde::types::FinishReason::Stop)
    );
    assert_eq!(response.usage.as_ref().unwrap().total_tokens, 5);
    println!("{}", serde_json::to_string_pretty(&response).unwrap());
}

#[cfg(not(feature = "google"))]
fn main() {
    eprintln!("Run with `cargo run --example stream_google --features google`.");
}
