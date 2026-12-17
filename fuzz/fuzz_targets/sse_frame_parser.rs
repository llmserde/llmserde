#![no_main]
use libfuzzer_sys::fuzz_target;
use llmserde::{SseEventAssembler, SseFrameParser};

// Metamorphic oracle: equivalent bytes under different network partitions
// must produce the same complete SSE events, including at EOF.
fuzz_target!(|data: &[u8]| {
    if data.len() > 65536 || std::str::from_utf8(data).is_err() {
        return;
    }
    let decode = |width: usize| {
        let mut parser = SseFrameParser::new();
        let mut assembler = SseEventAssembler::new();
        let mut events = Vec::new();
        for part in data.chunks(width) {
            if parser.push_bytes(part).is_err() {
                return None;
            }
            parser.drain_assembled(&mut assembler, |event| events.push(event));
        }
        parser.end_of_stream();
        if parser.push_bytes(&[]).is_err() {
            return None;
        }
        parser.drain_assembled(&mut assembler, |event| events.push(event));
        Some(events)
    };
    assert_eq!(decode(data.len().max(1)), decode(1));
});
