//! End-to-end Anthropic streaming pipeline.
//!
//! # Run
//!
//! ```sh
//! cargo run --example stream_anthropic --features anthropic
//! ```

#[cfg(feature = "anthropic")]
use llmserde::providers::anthropic::Anthropic;
#[cfg(feature = "anthropic")]
use llmserde::stream::{GenericStreamDecoder, StreamAccumulator, StreamDecoder};
#[cfg(feature = "anthropic")]
use llmserde::{SseEventAssembler, SseFrameParser};

#[cfg(feature = "anthropic")]
fn main() {
    let raw = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_demo\",\"model\":\"claude-sonnet\",\"content\":[],\"usage\":{\"input_tokens\":7,\"output_tokens\":0}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"thinking_delta\",\"thinking\":\"drafting\"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Done\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"input_tokens\":0,\"output_tokens\":5}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );

    let mut parser = SseFrameParser::with_capacity(raw.len());
    let mut assembler = SseEventAssembler::new();
    let mut decoder = GenericStreamDecoder::<Anthropic>::new();
    let mut accumulator = StreamAccumulator::new();

    parser.push(raw).expect("within the buffer limit");
    parser.drain_assembled(&mut assembler, |event| {
        let chunk = decoder
            .decode_data(&event.data, event.event_type.as_deref())
            .expect("valid anthropic event");
        if let Some(chunk) = chunk {
            accumulator.push(&chunk);
        }
    });

    let response = accumulator.finish();
    assert_eq!(response.choices[0].message.content.to_string(), "Done");
    assert_eq!(
        response.choices[0].message.reasoning_content.as_deref(),
        Some("drafting")
    );
    println!("{}", serde_json::to_string_pretty(&response).unwrap());
}

#[cfg(not(feature = "anthropic"))]
fn main() {
    eprintln!("Run with `cargo run --example stream_anthropic --features anthropic`.");
}
