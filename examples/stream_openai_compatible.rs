//! End-to-end OpenAI-compatible streaming pipeline.
//!
//! This example shows the intended composition:
//!
//! 1. `SseFrameParser`
//! 2. `SseEventAssembler`
//! 3. `GenericStreamDecoder<OpenAi>`
//! 4. `StreamAccumulator`
//!
//! # Run
//!
//! ```sh
//! cargo run --example stream_openai_compatible
//! ```

use llmserde::providers::openai::OpenAi;
use llmserde::stream::{GenericStreamDecoder, StreamAccumulator, StreamDecoder};
use llmserde::{SseEventAssembler, SseFrameParser};

fn main() {
    let raw = concat!(
        "data: {\"id\":\"chatcmpl_demo\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hello\"},\"finish_reason\":null}],\"usage\":null}\n\n",
        "data: {\"id\":\"chatcmpl_demo\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\" world\"},\"finish_reason\":null}],\"usage\":null}\n\n",
        "data: {\"id\":\"chatcmpl_demo\",\"model\":\"gpt-4o-mini\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
        "data: [DONE]\n\n",
    );

    let mut parser = SseFrameParser::with_capacity(raw.len());
    let mut assembler = SseEventAssembler::new();
    let mut decoder = GenericStreamDecoder::<OpenAi>::new();
    let mut accumulator = StreamAccumulator::new();

    parser.push(raw).expect("within the buffer limit");
    parser.drain_assembled(&mut assembler, |event| {
        let chunk = decoder
            .decode_data(&event.data, event.event_type.as_deref())
            .expect("valid openai-compatible event");
        if let Some(chunk) = chunk {
            accumulator.push(&chunk);
        }
    });

    let response = accumulator.finish();
    assert_eq!(
        response.choices[0].message.content.to_string(),
        "Hello world"
    );
    println!("{}", serde_json::to_string_pretty(&response).unwrap());
}
