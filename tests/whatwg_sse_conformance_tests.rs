//! Conformance with the WHATWG Server-Sent Events parsing algorithm.
//!
//! <https://html.spec.whatwg.org/multipage/server-sent-events.html#event-stream-interpretation>
//!
//! The audit noted several deviations — CR-only line endings, a leading BOM,
//! colonless fields and comment-only events — that no test covered. These
//! exercise the spec's rules directly rather than the implementation's
//! assumptions about them.

use llmserde::{SseAssembledEvent, SseEventAssembler, SseField, SseFrameParser};

fn fields(input: &str) -> Vec<String> {
    let mut parser = SseFrameParser::new();
    parser.push(input).expect("within the buffer limit");
    let mut out = Vec::new();
    parser.drain_fields(|field| out.push(format!("{field:?}")));
    out
}

fn events(input: &str) -> Vec<SseAssembledEvent> {
    let mut parser = SseFrameParser::new();
    let mut assembler = SseEventAssembler::new();
    parser.push(input).expect("within the buffer limit");
    // These fixtures are complete streams, so a trailing bare CR is a
    // terminator rather than a possible half-CRLF.
    parser.end_of_stream();
    let mut out = Vec::new();
    parser.drain_assembled(&mut assembler, |event| out.push(event));
    out
}

/// "Lines must be separated by ... CRLF, LF, or CR."
#[test]
fn all_three_line_terminators_are_recognised() {
    for (label, stream) in [
        ("LF", "data: a\n\n"),
        ("CRLF", "data: a\r\n\r\n"),
        ("CR", "data: a\r\r"),
    ] {
        let assembled = events(stream);
        assert_eq!(
            assembled.len(),
            1,
            "{label}: expected exactly one event, got {assembled:?}"
        );
        assert_eq!(assembled[0].data, "a", "{label}: payload");
    }
}

/// "If the field name is 'data' ... append the field value to the data buffer,
/// then append a single U+000A LINE FEED."
#[test]
fn multiple_data_fields_join_with_newlines() {
    let assembled = events("data: one\ndata: two\ndata: three\n\n");
    assert_eq!(assembled.len(), 1);
    assert_eq!(assembled[0].data, "one\ntwo\nthree");
}

/// "If the line starts with a U+003A COLON character, ignore the line."
#[test]
fn comment_only_blocks_dispatch_no_event() {
    // A comment does not populate the data buffer, and the spec says an event
    // with an empty data buffer is not dispatched.
    let assembled = events(": keep-alive\n\n");
    assert!(
        assembled.is_empty(),
        "a comment-only block must not dispatch an event, got {assembled:?}"
    );
}

/// "If the line ... contains no U+003A COLON character ... using the whole line
/// as the field name, and the empty string as the field value."
#[test]
fn a_colonless_line_is_a_field_with_an_empty_value() {
    let parsed = fields("data\n\n");
    assert_eq!(
        parsed[0],
        format!("{:?}", SseField::Data("")),
        "a bare `data` line is the data field with an empty value"
    );
}

/// "If the field value begins with a U+0020 SPACE, remove it." — exactly one.
#[test]
fn exactly_one_leading_space_is_stripped_from_a_value() {
    let assembled = events("data:  two spaces\n\n");
    assert_eq!(
        assembled[0].data, " two spaces",
        "only the first space is part of the framing"
    );
}

/// A UTF-8 BOM at the start of the stream must be stripped.
#[test]
fn a_leading_bom_does_not_corrupt_the_first_field() {
    let assembled = events("\u{feff}data: a\n\n");
    assert_eq!(
        assembled.len(),
        1,
        "the BOM must not prevent the first event from dispatching"
    );
    assert_eq!(assembled[0].data, "a");
}

/// "If the field name is 'retry' ... and consists of only ASCII digits, then
/// interpret it as an integer ... Otherwise, ignore the field."
#[test]
fn a_non_numeric_retry_is_ignored() {
    let assembled = events("retry: soon\ndata: a\n\n");
    assert_eq!(assembled.len(), 1);
    assert_eq!(
        assembled[0].retry, None,
        "a non-numeric retry must be ignored, not parsed as zero"
    );

    let assembled = events("retry: 2500\ndata: a\n\n");
    assert_eq!(assembled[0].retry, Some(2500));
}

/// The `event` field names the event type for dispatch.
#[test]
fn event_type_is_carried_through_assembly() {
    let assembled = events("event: message_start\ndata: {\"a\":1}\n\n");
    assert_eq!(assembled.len(), 1);
    assert_eq!(assembled[0].event_type.as_deref(), Some("message_start"));
    assert_eq!(assembled[0].data, "{\"a\":1}");
}

/// Two blank-line-separated blocks are two events.
#[test]
fn consecutive_events_are_dispatched_separately() {
    let assembled = events("data: one\n\ndata: two\n\n");
    assert_eq!(assembled.len(), 2);
    assert_eq!(assembled[0].data, "one");
    assert_eq!(assembled[1].data, "two");
}

/// While the stream is live a trailing CR is ambiguous, so it must not be
/// treated as a terminator until the transport says the stream ended.
#[test]
fn a_trailing_cr_waits_for_more_data_while_the_stream_is_live() {
    let mut parser = SseFrameParser::new();
    parser.push("data: a\r").expect("within the buffer limit");

    let mut drained = Vec::new();
    parser.drain_lines(|line| drained.push(line.to_owned()));
    assert!(
        drained.is_empty(),
        "a trailing CR may be the first half of a CRLF, so it must wait"
    );

    // The CRLF completes on the next read.
    parser.push("\ndata: b\n").expect("within the buffer limit");
    let mut drained = Vec::new();
    parser.drain_lines(|line| drained.push(line.to_owned()));
    assert_eq!(drained, vec!["data: a".to_owned(), "data: b".to_owned()]);
}

// --- resource bounds (audit finding 2, "buffers are unbounded") ---

/// A server that streams a line without ever terminating it must not be able
/// to grow the buffer without limit.
#[test]
fn an_unterminated_line_is_bounded() {
    use llmserde::SseBufferError;

    let mut parser = SseFrameParser::new().with_max_buffer_bytes(4096);

    // Feed an endless line in realistic network-sized chunks.
    let chunk = "x".repeat(1024);
    let mut pushed = 0usize;
    let error = loop {
        match parser.push(&chunk) {
            Ok(()) => {
                pushed += chunk.len();
                assert!(
                    pushed < 64 * 1024,
                    "the parser accepted {pushed} bytes of a single line without a limit"
                );
            }
            Err(error) => break error,
        }
    };

    match error {
        SseBufferError::Overflow { limit, buffered } => {
            assert_eq!(limit, 4096);
            assert!(buffered > limit);
        }
        other => panic!("expected an overflow, got {other:?}"),
    }

    // The oversized line is not retained — holding it is the failure being
    // prevented.
    assert!(parser.is_empty());
}

/// A long stream of *short* lines is ordinary and must not trip the limit.
#[test]
fn many_short_lines_do_not_trip_the_buffer_limit() {
    let mut parser = SseFrameParser::new().with_max_buffer_bytes(4096);
    let mut seen = 0usize;

    for _ in 0..5_000 {
        parser
            .push("data: hello\n\n")
            .expect("short lines never exceed the limit");
        parser.drain_lines(|_| seen += 1);
    }

    assert!(seen > 5_000, "lines should have been drained, saw {seen}");
}

/// An event whose `data:` accumulation exceeds the ceiling is dropped rather
/// than emitted truncated.
#[test]
fn an_oversized_event_is_dropped_not_truncated() {
    let mut parser = SseFrameParser::new();
    let mut assembler = SseEventAssembler::new().with_max_event_bytes(2048);

    for _ in 0..100 {
        parser
            .push(&format!("data: {}\n", "y".repeat(100)))
            .expect("within the frame buffer limit");
    }
    parser.push("\n").expect("boundary");

    let mut events = Vec::new();
    parser.drain_assembled(&mut assembler, |event| events.push(event));

    assert!(
        events.is_empty(),
        "an event over the ceiling must be dropped, not emitted truncated: {events:?}"
    );

    // The assembler recovers for the next event.
    parser.push("data: ok\n\n").expect("within limits");
    let mut events = Vec::new();
    parser.drain_assembled(&mut assembler, |event| events.push(event));
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].data, "ok");
}

#[test]
fn only_the_initial_bom_is_removed_across_network_partitions() {
    for (input, expected_data) in [
        ("data: x\n\u{feff}\n", None),
        ("\u{feff}\u{feff}data: x\n\n", None),
        ("data: x\n\u{feff}data: y\n\n", Some("x")),
        ("\u{feff}data: x\n\n", Some("x")),
    ] {
        let expected = events(input);
        assert_eq!(
            expected
                .iter()
                .map(|event| event.data.as_str())
                .collect::<Vec<_>>(),
            expected_data.into_iter().collect::<Vec<_>>()
        );
        for width in 1..=input.len() {
            let mut parser = SseFrameParser::new();
            let mut assembler = SseEventAssembler::new();
            let mut actual = Vec::new();
            for part in input.as_bytes().chunks(width) {
                parser.push_bytes(part).unwrap();
                parser.drain_assembled(&mut assembler, |event| actual.push(event));
            }
            parser.end_of_stream();
            parser.drain_assembled(&mut assembler, |event| actual.push(event));
            assert_eq!(actual, expected, "width {width}, {input:?}");
        }
    }
}

#[test]
fn explicit_clear_starts_a_new_stream_for_bom_handling() {
    let mut parser = SseFrameParser::with_capacity(64);
    for _ in 0..2 {
        parser.push("").unwrap();
        parser.push("\u{feff}data: x\n\n").unwrap();
        assert_eq!(parser.next_line().as_deref(), Some("data: x"));
        parser.clear();
    }
}
