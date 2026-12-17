use llmserde::{
    parse_sse_chunk, parse_sse_data, parse_sse_line, SseChunk, SseData, SseEvent,
    SseEventAssembler, SseFrameParser,
};
use llmserde_providers::types::ChatStreamChunk;

// ---------------------------------------------------------------------------
// parse_sse_line (original allocating API)
// ---------------------------------------------------------------------------

#[test]
fn parses_sse_data_and_done() {
    assert_eq!(
        parse_sse_line("data: {\"id\":\"chunk1\"}"),
        Some(SseEvent::Data("{\"id\":\"chunk1\"}".to_owned()))
    );
    assert_eq!(parse_sse_line("data: [DONE]"), Some(SseEvent::Done));
}

#[test]
fn ignores_empty_and_comment_lines() {
    assert_eq!(parse_sse_line(""), None);
    assert_eq!(parse_sse_line(": keep-alive"), None);
}

#[test]
fn stream_chunk_type_deserializes() {
    let chunk: ChatStreamChunk = serde_json::from_value(serde_json::json!({
        "id": "chunk_1",
        "model": "gpt-4o-mini",
        "choices": [{
            "index": 0,
            "delta": {
                "role": "assistant",
                "content": "Hello",
                "tool_calls": []
            },
            "finish_reason": null
        }],
        "usage": null
    }))
    .expect("valid stream chunk");

    assert_eq!(chunk.id.as_deref(), Some("chunk_1"));
    assert_eq!(chunk.choices.len(), 1);
}

// ---------------------------------------------------------------------------
// parse_sse_data (zero-copy)
// ---------------------------------------------------------------------------

#[test]
fn zero_copy_data() {
    let line = "data: {\"id\":\"x\"}";
    match parse_sse_data(line) {
        SseData::Data(p) => assert_eq!(p, "{\"id\":\"x\"}"),
        other => panic!("expected Data, got {other:?}"),
    }
}

#[test]
fn zero_copy_done() {
    assert!(matches!(parse_sse_data("data: [DONE]"), SseData::Done));
    assert!(matches!(parse_sse_data("data:[DONE]"), SseData::Done));
}

#[test]
fn zero_copy_skip_on_non_data() {
    assert!(matches!(parse_sse_data(""), SseData::Skip));
    assert!(matches!(parse_sse_data(": comment"), SseData::Skip));
    assert!(matches!(parse_sse_data("event: msg"), SseData::Skip));
    assert!(matches!(parse_sse_data("id: 42"), SseData::Skip));
}

#[test]
fn zero_copy_strips_trailing_crlf() {
    match parse_sse_data("data: ok\r\n") {
        SseData::Data(p) => assert_eq!(p, "ok"),
        other => panic!("expected Data, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// parse_sse_chunk (fused parse + deserialize)
// ---------------------------------------------------------------------------

#[test]
fn fused_chunk_roundtrip() {
    let line = r#"data: {"id":"c1","model":"m","choices":[],"usage":null}"#;
    match parse_sse_chunk::<ChatStreamChunk>(line) {
        Ok(SseChunk::Chunk(c)) => {
            assert_eq!(c.id.as_deref(), Some("c1"));
            assert_eq!(c.model, "m");
        }
        other => panic!("expected Chunk, got {other:?}"),
    }
}

#[test]
fn fused_done() {
    assert!(matches!(
        parse_sse_chunk::<serde_json::Value>("data: [DONE]"),
        Ok(SseChunk::Done)
    ));
}

#[test]
fn fused_skip() {
    assert!(matches!(
        parse_sse_chunk::<serde_json::Value>(": ping"),
        Ok(SseChunk::Skip)
    ));
    assert!(matches!(
        parse_sse_chunk::<serde_json::Value>(""),
        Ok(SseChunk::Skip)
    ));
}

#[test]
fn fused_bad_json_is_err() {
    assert!(parse_sse_chunk::<serde_json::Value>("data: {bad}").is_err());
}

// ---------------------------------------------------------------------------
// SseFrameParser — basic line extraction
// ---------------------------------------------------------------------------

#[test]
fn frame_parser_next_line_basic() {
    let mut p = SseFrameParser::new();
    p.push("data: a\ndata: b\n")
        .expect("within the buffer limit");
    assert_eq!(p.next_line().unwrap(), "data: a");
    assert_eq!(p.next_line().unwrap(), "data: b");
    assert!(p.next_line().is_none());
}

#[test]
fn frame_parser_buffers_partial() {
    let mut p = SseFrameParser::new();
    p.push("data: hel").expect("within the buffer limit");
    assert!(p.next_line().is_none());
    p.push("lo\n").expect("within the buffer limit");
    assert_eq!(p.next_line().unwrap(), "data: hello");
}

#[test]
fn frame_parser_handles_crlf() {
    let mut p = SseFrameParser::new();
    p.push("data: x\r\n").expect("within the buffer limit");
    assert_eq!(p.next_line().unwrap(), "data: x");
}

#[test]
fn frame_parser_empty_line_event_separator() {
    let mut p = SseFrameParser::new();
    p.push("data: chunk\n\n").expect("within the buffer limit");
    assert_eq!(p.next_line().unwrap(), "data: chunk");
    assert_eq!(p.next_line().unwrap(), ""); // blank = event boundary
}

// ---------------------------------------------------------------------------
// SseFrameParser — drain_lines
// ---------------------------------------------------------------------------

#[test]
fn drain_lines_yields_all_complete() {
    let mut p = SseFrameParser::new();
    p.push("data: a\ndata: b\npartial")
        .expect("within the buffer limit");
    let mut lines = Vec::new();
    p.drain_lines(|l| lines.push(l.to_owned()));
    assert_eq!(lines, vec!["data: a", "data: b"]);
    assert_eq!(p.buffered_len(), 7); // "partial"
}

// ---------------------------------------------------------------------------
// SseFrameParser — drain_chunks (fully fused hot path)
// ---------------------------------------------------------------------------

#[test]
fn drain_chunks_full_stream() {
    let mut p = SseFrameParser::new();
    p.push(
        "data: {\"id\":\"c1\",\"model\":\"m\",\"choices\":[],\"usage\":null}\n\
         data: {\"id\":\"c2\",\"model\":\"m\",\"choices\":[],\"usage\":null}\n\
         : keep-alive\n\
         data: [DONE]\n\
         \n",
    )
    .expect("within the buffer limit");

    let mut ids = Vec::new();
    let mut done = false;
    p.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| match r {
        Ok(SseChunk::Chunk(c)) => ids.push(c["id"].as_str().unwrap().to_owned()),
        Ok(SseChunk::Done) => done = true,
        _ => {}
    });
    assert_eq!(ids, vec!["c1", "c2"]);
    assert!(done);
    assert!(p.is_empty());
}

#[test]
fn drain_chunks_propagates_json_errors() {
    let mut p = SseFrameParser::new();
    p.push("data: not-json\n").expect("within the buffer limit");
    let mut errs = 0;
    p.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| {
        if r.is_err() {
            errs += 1;
        }
    });
    assert_eq!(errs, 1);
}

#[test]
fn drain_chunks_across_two_pushes() {
    let mut p = SseFrameParser::with_capacity(256);
    // First network read: one complete line + partial
    p.push("data: {\"id\":\"c1\",\"model\":\"m\",\"choices\":[],\"usage\":null}\ndata: {\"id\":")
        .expect("within the buffer limit");

    let mut ids = Vec::new();
    p.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| {
        if let Ok(SseChunk::Chunk(c)) = r {
            ids.push(c["id"].as_str().unwrap().to_owned());
        }
    });
    assert_eq!(ids, vec!["c1"]);
    assert!(p.buffered_len() > 0); // partial line buffered

    // Second network read completes the line
    p.push("\"c2\",\"model\":\"m\",\"choices\":[],\"usage\":null}\ndata: [DONE]\n")
        .expect("within the buffer limit");
    p.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| {
        if let Ok(SseChunk::Chunk(c)) = r {
            ids.push(c["id"].as_str().unwrap().to_owned());
        }
    });
    assert_eq!(ids, vec!["c1", "c2"]);
}

// ---------------------------------------------------------------------------
// SseFrameParser — drain_events
// ---------------------------------------------------------------------------

#[test]
fn drain_events_filters_skips() {
    let mut p = SseFrameParser::new();
    p.push(": comment\ndata: hello\nevent: update\ndata: [DONE]\n")
        .expect("within the buffer limit");
    let mut events = Vec::new();
    p.drain_events(|ev| events.push(format!("{ev:?}")));
    // Only Data and Done should come through — comments and event: are Skip
    assert_eq!(events.len(), 2);
    assert!(events[0].contains("hello"));
    assert!(events[1].contains("Done"));
}

#[test]
fn drain_assembled_yields_spec_events() {
    let mut parser = SseFrameParser::new();
    let mut assembler = SseEventAssembler::new();
    parser
        .push("id: evt-1\nevent: update\ndata: hello\ndata: world\nretry: 1500\n\n")
        .expect("within the buffer limit");

    let mut events = Vec::new();
    parser.drain_assembled(&mut assembler, |event| events.push(event));

    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_type.as_deref(), Some("update"));
    assert_eq!(events[0].data, "hello\nworld");
    assert_eq!(events[0].id.as_deref(), Some("evt-1"));
    assert_eq!(events[0].retry, Some(1500));
    assert_eq!(assembler.last_event_id(), Some("evt-1"));
}

// ---------------------------------------------------------------------------
// SseFrameParser — clear / into_remainder
// ---------------------------------------------------------------------------

#[test]
fn clear_and_reuse() {
    let mut p = SseFrameParser::new();
    p.push("data: leftover").expect("within the buffer limit");
    p.clear();
    assert!(p.is_empty());
    // Reuse for a new connection
    p.push("data: fresh\n").expect("within the buffer limit");
    assert_eq!(p.next_line().unwrap(), "data: fresh");
}

#[test]
fn into_remainder_captures_partial() {
    let mut p = SseFrameParser::new();
    p.push("data: full\npartial...")
        .expect("within the buffer limit");
    let _ = p.next_line();
    assert_eq!(p.into_remainder(), "partial...");
}

// ---------------------------------------------------------------------------
// SseFrameParser — push_bytes
// ---------------------------------------------------------------------------

#[test]
fn push_bytes_valid_utf8() {
    let mut p = SseFrameParser::new();
    p.push_bytes(b"data: ok\n").unwrap();
    assert_eq!(p.next_line().unwrap(), "data: ok");
}

#[test]
fn push_bytes_rejects_invalid_utf8() {
    let mut p = SseFrameParser::new();
    assert!(p.push_bytes(&[0xFF, 0xFE]).is_err());
}
