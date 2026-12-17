use std::fmt;

use memchr::{memchr, memchr2};
use serde::de::DeserializeOwned;

/// Default ceiling on bytes buffered but not yet drained.
///
/// A server that streams without ever emitting a terminator would otherwise
/// grow the buffer until the process died. 1 MiB is far above any real SSE
/// line while still bounding a hostile one. It also bounds a caller that keeps
/// pushing without draining — see [`SseFrameParser::push`].
pub const DEFAULT_MAX_BUFFER_BYTES: usize = 1024 * 1024;

/// Why bytes could not be accepted into the frame parser.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SseBufferError {
    /// Buffered-but-undrained input exceeded the configured ceiling.
    ///
    /// Usually an unterminated line from a hostile or broken server; also
    /// reachable by pushing more than the ceiling without draining complete
    /// frames in between.
    ///
    /// The parser retains no partial data after this: continuing to buffer is
    /// exactly the failure being prevented.
    Overflow {
        /// The configured ceiling, in bytes.
        limit: usize,
        /// How many undrained bytes had accumulated.
        buffered: usize,
    },
    /// The bytes were not valid UTF-8.
    ///
    /// A code point split across reads is *not* this error; it is retained
    /// until the remainder arrives.
    InvalidUtf8,
}

impl fmt::Display for SseBufferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Overflow { limit, buffered } => write!(
                f,
                "SSE buffer exceeded its {limit}-byte limit at {buffered} undrained bytes \
                 (an unterminated line, or frames pushed without being drained)"
            ),
            Self::InvalidUtf8 => f.write_str("SSE stream contained invalid UTF-8"),
        }
    }
}

impl std::error::Error for SseBufferError {}

impl From<std::str::Utf8Error> for SseBufferError {
    fn from(_: std::str::Utf8Error) -> Self {
        Self::InvalidUtf8
    }
}

/// A parsed SSE field from a single line.
///
/// This preserves protocol-level SSE structure without imposing provider-
/// specific semantics such as `data: [DONE]` termination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SseField<'a> {
    /// `data: <payload>` — the primary content field.
    Data(&'a str),
    /// `event: <event_type>` — names the event type for dispatch.
    Event(&'a str),
    /// `id: <value>` — sets the last event ID.
    Id(&'a str),
    /// `retry: <milliseconds>` — reconnection time hint.
    Retry(&'a str),
    /// Empty line — marks the end of an SSE event.
    EventBoundary,
    /// Comment line (`: ...`) or ignored/unknown field.
    Comment(&'a str),
}

/// A parsed single-line Server-Sent Event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SseEvent {
    /// `data: ...` payload line.
    Data(String),
    /// Provider stream terminator (`data: [DONE]`).
    Done,
    /// Other SSE field (`event:`, `id:`, etc.).
    Other(String),
}

impl fmt::Display for SseEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Data(payload) => write!(f, "data: {payload}"),
            Self::Done => f.write_str("data: [DONE]"),
            Self::Other(line) => f.write_str(line),
        }
    }
}

// ---------------------------------------------------------------------------
// Zero-copy SSE line result
// ---------------------------------------------------------------------------

/// Zero-copy result of parsing a single SSE line.
///
/// Unlike [`SseEvent`], the `Data` variant borrows from the input rather
/// than allocating a new `String`. Use this when the payload will be
/// immediately deserialized (see [`parse_sse_data`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SseData<'a> {
    /// JSON payload borrowed from the input line.
    Data(&'a str),
    /// Provider stream terminator (`data: [DONE]`).
    Done,
    /// Non-data SSE field (comment, event, id, etc.) — skippable.
    Skip,
}

// ---------------------------------------------------------------------------
// Core parsing functions
// ---------------------------------------------------------------------------

/// Parse a single SSE line into a protocol-level field.
///
/// This is the provider-neutral SSE parser. It recognizes the standard
/// `data`, `event`, `id`, and `retry` fields plus comments and event
/// boundaries without interpreting payload contents.
#[inline]
#[must_use]
pub fn parse_sse_field(line: &str) -> SseField<'_> {
    let trimmed = line.trim_end_matches(['\r', '\n']);

    if trimmed.is_empty() {
        return SseField::EventBoundary;
    }

    if let Some(comment) = trimmed.strip_prefix(':') {
        let comment = comment.strip_prefix(' ').unwrap_or(comment);
        return SseField::Comment(comment);
    }

    if let Some(colon_pos) = memchr(b':', trimmed.as_bytes()) {
        let field_name = &trimmed[..colon_pos];
        let raw_value = &trimmed[colon_pos + 1..];
        let value = raw_value.strip_prefix(' ').unwrap_or(raw_value);

        return match field_name {
            "data" => SseField::Data(value),
            "event" => SseField::Event(value),
            "id" => SseField::Id(value),
            "retry" => SseField::Retry(value),
            _ => SseField::Comment(trimmed),
        };
    }

    // WHATWG: a line with no colon uses the whole line as the field name and
    // the empty string as the value. Treating it as a comment discarded a
    // legitimate, if unusual, field.
    match trimmed {
        "data" => SseField::Data(""),
        "event" => SseField::Event(""),
        "id" => SseField::Id(""),
        "retry" => SseField::Retry(""),
        _ => SseField::Comment(trimmed),
    }
}

/// Parse a single SSE line.
///
/// Returns `None` for empty/comment/keep-alive lines.
#[must_use]
pub fn parse_sse_line(line: &str) -> Option<SseEvent> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.is_empty() || line.starts_with(':') {
        return None;
    }

    if let Some(raw) = line.strip_prefix("data:") {
        let payload = raw.strip_prefix(' ').unwrap_or(raw);
        if payload == "[DONE]" {
            return Some(SseEvent::Done);
        }
        return Some(SseEvent::Data(payload.to_owned()));
    }

    Some(SseEvent::Other(line.to_owned()))
}

/// Zero-copy SSE line parse — borrows the data payload from the input.
///
/// Returns [`SseData::Data`] with a `&str` slice into `line` for `data:` payloads,
/// [`SseData::Done`] for `data: [DONE]`, or [`SseData::Skip`] for anything else
/// (empty lines, comments, non-data fields).
///
/// ```rust
/// use llmserde::SseData;
/// use llmserde::parse_sse_data;
///
/// assert!(matches!(parse_sse_data("data: {\"id\":\"x\"}"), SseData::Data(_)));
/// assert!(matches!(parse_sse_data("data: [DONE]"), SseData::Done));
/// assert!(matches!(parse_sse_data(": keep-alive"), SseData::Skip));
/// ```
#[inline]
#[must_use]
pub fn parse_sse_data(line: &str) -> SseData<'_> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    parse_sse_data_trimmed(trimmed)
}

/// Byte-level SSE data extraction from a pre-trimmed line.
///
/// This is the inner hot-path used by both [`parse_sse_data`] and
/// [`SseFrameParser::drain_chunks`]. It assumes trailing `\r\n` has
/// already been stripped (as is the case inside `drain_lines`).
#[inline(always)]
fn parse_sse_data_trimmed(line: &str) -> SseData<'_> {
    let bytes = line.as_bytes();
    if bytes.is_empty() || bytes[0] == b':' {
        return SseData::Skip;
    }
    // Fast 5-byte prefix check: "data:"
    if bytes.len() >= 5 && bytes[..5] == *b"data:" {
        let start = if bytes.len() > 5 && bytes[5] == b' ' {
            6
        } else {
            5
        };
        let payload = &line[start..];
        // Length guard short-circuits the strcmp for non-DONE payloads
        if payload.len() == 6 && payload == "[DONE]" {
            return SseData::Done;
        }
        return SseData::Data(payload);
    }
    SseData::Skip
}

// ---------------------------------------------------------------------------
// Fused SSE → typed T (zero intermediate allocation)
// ---------------------------------------------------------------------------

/// Result of a fused SSE parse + JSON deserialize.
#[derive(Debug)]
pub enum SseChunk<T> {
    /// Successfully deserialized a typed chunk from the `data:` payload.
    Chunk(T),
    /// Provider stream terminator (`data: [DONE]`).
    Done,
    /// Line was empty, a comment, or a non-data field — skip it.
    Skip,
}

/// Parse a single SSE line and deserialize the `data:` payload in one step.
///
/// This avoids the intermediate `String` allocation that
/// [`parse_sse_line`] + `serde_json::from_str` would create. The JSON
/// payload is borrowed from `line` and passed directly to serde.
///
/// Returns:
/// - `Ok(SseChunk::Chunk(T))` for a successful `data:` JSON parse
/// - `Ok(SseChunk::Done)` for `data: [DONE]`
/// - `Ok(SseChunk::Skip)` for lines that are not data payloads
/// - `Err(serde_json::Error)` if the `data:` payload is not valid JSON for `T`
///
/// ```rust
/// use llmserde::{parse_sse_chunk, SseChunk};
///
/// let line = r#"data: {"key":"value"}"#;
/// match parse_sse_chunk::<serde_json::Value>(line) {
///     Ok(SseChunk::Chunk(v)) => assert_eq!(v["key"], "value"),
///     _ => panic!("expected chunk"),
/// }
/// ```
#[inline]
pub fn parse_sse_chunk<T: DeserializeOwned>(line: &str) -> Result<SseChunk<T>, serde_json::Error> {
    match parse_sse_data(line) {
        SseData::Data(payload) => serde_json::from_str(payload).map(SseChunk::Chunk),
        SseData::Done => Ok(SseChunk::Done),
        SseData::Skip => Ok(SseChunk::Skip),
    }
}

// ---------------------------------------------------------------------------
// Buffered frame parser for chunked network reads
// ---------------------------------------------------------------------------

/// Buffered SSE frame parser that handles arbitrary network chunk boundaries.
///
/// Network reads deliver arbitrary byte slices that may split mid-line.
/// `SseFrameParser` buffers incomplete trailing lines across `push` calls
/// and yields complete frames.
///
/// ```rust
/// use llmserde::SseFrameParser;
///
/// let mut parser = SseFrameParser::new();
///
/// // Simulate two network reads that split a line
/// parser.push("data: {\"id\":").expect("within the buffer limit");
/// assert!(parser.next_line().is_none()); // incomplete line
///
/// parser.push("\"c1\",\"model\":\"m\",\"choices\":[],\"usage\":null}\n").expect("within the buffer limit");
/// let line = parser.next_line().unwrap();
/// assert!(line.starts_with("data: "));
/// ```
#[derive(Debug)]
pub struct SseFrameParser {
    buf: String,
    /// Byte offset of the start of the next **unconsumed** line.
    ///
    /// This is a consumption cursor, not a scan hint. Everything from here to
    /// the end of `buf` is data the caller has not yet been given.
    scan_from: usize,
    /// Byte offset up to which `buf` is known to contain no `\n`.
    ///
    /// Always in `scan_from..=buf.len()`. This exists purely so that a line
    /// arriving in many small network reads is not rescanned from the start
    /// each time. It must never be confused with `scan_from`: doing so drops
    /// the buffered prefix of a line that spans reads.
    searched_to: usize,
    /// Trailing bytes of an incomplete UTF-8 code point from a previous
    /// [`push_bytes`](Self::push_bytes) call, held until the rest arrives.
    pending: Vec<u8>,
    /// Ceiling on bytes retained but not yet handed back to the caller.
    max_buffer_bytes: usize,
    /// Whether the transport has signalled that no more data is coming.
    ///
    /// A bare CR at the end of the buffer is ambiguous while the stream is
    /// live: it may be the first half of a CRLF split across reads. Once the
    /// stream has ended it is unambiguously a terminator.
    stream_ended: bool,
    /// BOM handling is tied to stream origin, never buffer compaction.
    at_stream_start: bool,
}

impl Default for SseFrameParser {
    /// A derived `Default` would leave `max_buffer_bytes` at zero, which would
    /// reject every push. The ceiling has to be spelled out.
    fn default() -> Self {
        Self {
            buf: String::new(),
            scan_from: 0,
            searched_to: 0,
            pending: Vec::new(),
            max_buffer_bytes: DEFAULT_MAX_BUFFER_BYTES,
            stream_ended: false,
            at_stream_start: true,
        }
    }
}

impl SseFrameParser {
    /// Create a new, empty frame parser.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a parser with a pre-allocated buffer of `capacity` bytes.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: String::with_capacity(capacity),
            scan_from: 0,
            searched_to: 0,
            pending: Vec::new(),
            max_buffer_bytes: DEFAULT_MAX_BUFFER_BYTES,
            stream_ended: false,
            at_stream_start: true,
        }
    }

    /// Set the ceiling on bytes buffered but not yet drained.
    ///
    /// Defaults to [`DEFAULT_MAX_BUFFER_BYTES`]. See [`push`](Self::push) for
    /// exactly what the ceiling bounds.
    #[must_use]
    pub fn with_max_buffer_bytes(mut self, max_buffer_bytes: usize) -> Self {
        self.max_buffer_bytes = max_buffer_bytes;
        self
    }

    /// Append raw data from a network read.
    ///
    /// # The buffer ceiling
    ///
    /// Returns [`SseBufferError::Overflow`] when **everything pushed and not
    /// yet drained** exceeds [`max_buffer_bytes`](Self::max_buffer_bytes), and
    /// resets the parser — retaining the oversized buffer is the failure being
    /// prevented.
    ///
    /// The bound is on unconsumed input, not on one line. That is what gives
    /// the parser a memory ceiling worth stating: it stops a server that never
    /// terminates a line *and* a caller that pushes without draining. A stream
    /// of any length stays far below the ceiling as long as complete frames are
    /// drained as they arrive, which is the normal read loop:
    ///
    /// ```
    /// # use llmserde::sanitize::sse::SseFrameParser;
    /// # let chunks: Vec<&str> = vec!["data: a\n", "data: b\n"];
    /// let mut parser = SseFrameParser::new();
    /// for chunk in chunks {
    ///     parser.push(chunk)?;
    ///     parser.drain_lines(|_line| { /* handle */ });
    /// }
    /// # Ok::<_, llmserde::sanitize::sse::SseBufferError>(())
    /// ```
    ///
    /// Pushing more than the ceiling in one call, or across calls without
    /// draining, overflows even when every line in it is short. Raise the
    /// ceiling with [`with_max_buffer_bytes`](Self::with_max_buffer_bytes) if
    /// batching that much is deliberate.
    pub fn push(&mut self, data: &str) -> Result<(), SseBufferError> {
        // A valid `str` cannot complete bytes from a split UTF-8 code point.
        // Accepting it here would append later bytes before the pending prefix,
        // silently reordering the stream when `push_bytes` was used again.
        if !self.pending.is_empty() {
            return Err(SseBufferError::InvalidUtf8);
        }
        self.ensure_incoming_fits(data.len())?;
        self.buf.push_str(data);
        self.strip_leading_bom();
        Ok(())
    }

    /// Fail before copying input that would outgrow the buffer ceiling.
    ///
    /// Only the *unconsumed* tail counts, so a long stream that is drained as
    /// it arrives never approaches the limit however many lines it carries.
    fn ensure_incoming_fits(&mut self, incoming: usize) -> Result<(), SseBufferError> {
        let buffered = self
            .buf
            .len()
            .saturating_sub(self.scan_from)
            .saturating_add(self.pending.len())
            .saturating_add(incoming);
        if buffered <= self.max_buffer_bytes {
            return Ok(());
        }
        let limit = self.max_buffer_bytes;
        // Retaining the oversized line is the failure being prevented, so the
        // parser is reset rather than left holding it.
        self.clear();
        Err(SseBufferError::Overflow { limit, buffered })
    }

    /// Remove a U+FEFF byte-order mark from the start of the stream.
    ///
    /// WHATWG requires it be stripped. Left in place it became part of the
    /// first field name, so `\u{feff}data: a` parsed as an unknown field and
    /// the first event was silently dropped.
    fn strip_leading_bom(&mut self) {
        if !self.at_stream_start || self.buf.is_empty() {
            return;
        }
        self.at_stream_start = false;
        if self.buf.starts_with('\u{feff}') {
            self.buf.drain(..'\u{feff}'.len_utf8());
            self.searched_to = 0;
        }
    }

    /// Append raw bytes from a network read.
    ///
    /// A multi-byte UTF-8 code point split across two reads is **not** an
    /// error: the incomplete trailing bytes are held until the remainder
    /// arrives. Returns `Err` only for genuinely invalid UTF-8, which SSE
    /// streams must never contain per the specification.
    pub fn push_bytes(&mut self, data: &[u8]) -> Result<(), SseBufferError> {
        // Preflight before concatenating or copying. The prior append-then-check
        // path briefly allocated an attacker-sized chunk even when the limit
        // was only a few KiB, so the documented ceiling was not a memory bound.
        self.ensure_incoming_fits(data.len())?;
        if self.pending.is_empty() {
            self.push_utf8_chunk(data)?;
        } else {
            // Concatenating rather than `mem::take`-ing means a rejected chunk
            // leaves the held bytes in place, so the push is a no-op instead of
            // silently discarding a code point the caller already handed over.
            let combined = [self.pending.as_slice(), data].concat();
            self.push_utf8_chunk(&combined)?;
        }
        Ok(())
    }

    /// Append `bytes`, retaining a truncated final code point for the next read.
    ///
    /// Rejecting is **atomic**: on `Err` nothing has been appended and nothing
    /// held has been dropped. Appending the valid prefix before returning `Err`
    /// let a caller that logged the error and kept reading — the obvious thing
    /// to do — grow `buf` by that prefix on every rejected chunk, straight past
    /// `max_buffer_bytes`, because the early return skipped the limit check.
    fn push_utf8_chunk(&mut self, bytes: &[u8]) -> Result<(), SseBufferError> {
        let (text, rest) = match std::str::from_utf8(bytes) {
            Ok(text) => (text, &bytes[bytes.len()..]),
            // Truncated final code point: keep the valid prefix, hold the rest
            // for the next read. This is a normal network read boundary, not a
            // malformed stream.
            Err(error) if error.error_len().is_none() => {
                let (valid, rest) = bytes.split_at(error.valid_up_to());
                // `valid_up_to()` is a code-point boundary by definition, so
                // this cannot fail; propagating rather than unwrapping keeps
                // the invariant checked at runtime.
                (
                    std::str::from_utf8(valid).map_err(SseBufferError::from)?,
                    rest,
                )
            }
            // Genuinely invalid UTF-8. SSE streams must never contain it.
            Err(error) => return Err(error.into()),
        };

        self.buf.push_str(text);
        self.strip_leading_bom();
        self.pending.clear();
        self.pending.extend_from_slice(rest);
        Ok(())
    }

    /// Try to extract the next complete line (terminated by `\n`).
    ///
    /// Returns `Some(line)` with the trailing newline(s) stripped, or
    /// `None` if no complete line is available yet.
    ///
    /// Each call allocates a new `String`. For batch processing, prefer
    /// [`drain_lines`](Self::drain_lines) or
    /// [`drain_fields`](Self::drain_fields) which scan and compact the
    /// buffer once instead of per-line.
    ///
    /// SSE uses blank lines (`\n\n`) as event separators. A blank line is
    /// returned as an empty string, which [`parse_sse_field`] maps to
    /// [`SseField::EventBoundary`].
    pub fn next_line(&mut self) -> Option<String> {
        // The line starts at the consumption cursor; only the *search* may
        // skip bytes already known to hold no newline.
        let start = self.scan_from;
        let search_start = self.searched_to.max(start);
        let Some(end) = memchr2(b'\n', b'\r', &self.buf.as_bytes()[search_start..])
            .map(|offset| offset + search_start)
        else {
            self.searched_to = self.buf.len();
            return None;
        };
        let next = if self.buf.as_bytes()[end] == b'\r' {
            match self.buf.as_bytes().get(end + 1) {
                Some(b'\n') => end + 2,
                None if !self.stream_ended => {
                    self.searched_to = end;
                    return None;
                }
                _ => end + 1,
            }
        } else {
            end + 1
        };
        let line = self.buf[start..end].to_owned();
        self.scan_from = next;
        self.searched_to = self.scan_from;

        // Compact when the consumed prefix exceeds half the buffer and is
        // larger than 1 KiB, to bound wasted memory without draining on
        // every single line.
        if self.scan_from > 1024 && self.scan_from >= self.buf.len() / 2 {
            self.buf.drain(..self.scan_from);
            self.scan_from = 0;
            self.searched_to = 0;
        }

        Some(line)
    }

    /// Walk every complete line from the consumption cursor, hand each body
    /// to `f` with any trailing `\r` stripped, then compact the buffer.
    ///
    /// All the public `drain_*` methods route through this so the cursor
    /// bookkeeping exists in exactly one place.
    fn for_each_complete_line<F>(&mut self, mut f: F)
    where
        F: FnMut(&str),
    {
        let buf = self.buf.as_str();
        let bytes = buf.as_bytes();
        let mut start = self.scan_from;
        let mut search = self.searched_to.max(start);
        let mut consumed = None;
        let mut deferred_cr = None;

        // WHATWG allows CRLF, LF *and* a bare CR as terminators. Scanning only
        // for LF meant a CR-only stream never produced a line at all.
        while let Some(offset) = memchr2(b'\n', b'\r', &bytes[search..]) {
            let end = search + offset;
            let (line_end, next) = if bytes[end] == b'\r' {
                match bytes.get(end + 1) {
                    // CRLF.
                    Some(b'\n') => (end, end + 2),
                    // A trailing CR may be the first half of a CRLF split
                    // across reads, so wait for the next push rather than
                    // guessing — unless the stream has ended, in which case it
                    // is unambiguously a terminator.
                    None if !self.stream_ended => {
                        deferred_cr = Some(end);
                        break;
                    }
                    None => (end, end + 1),
                    // Bare CR.
                    Some(_) => (end, end + 1),
                }
            } else {
                // An LF may be the second half of a CRLF whose CR was scanned
                // on an earlier drain, so the CR still has to be trimmed here.
                let mut line_end = end;
                if line_end > start && bytes[line_end - 1] == b'\r' {
                    line_end -= 1;
                }
                (line_end, end + 1)
            };

            f(&buf[start..line_end]);
            start = next;
            search = start;
            consumed = Some(start);
        }

        if let Some(consumed) = consumed {
            self.buf.drain(..consumed);
            self.scan_from = 0;
        }
        // An unresolved CR still needs scanning after the next push or EOF.
        self.searched_to = deferred_cr
            .map(|position| position - consumed.unwrap_or(0))
            .unwrap_or(self.buf.len());
    }

    /// Drain all complete lines from the buffer, calling `f` for each one.
    ///
    /// More efficient than calling `next_line()` in a loop because it
    /// avoids repeated drain + shift operations on the internal buffer:
    /// all lines are located first, then the buffer is compacted once.
    pub fn drain_lines<F>(&mut self, mut f: F)
    where
        F: FnMut(&str),
    {
        self.for_each_complete_line(|line| f(line));
    }

    /// Drain complete lines as protocol-level [`SseField`] values.
    ///
    /// This preserves all standard SSE fields, including `event:` and `id:`,
    /// without imposing provider-specific semantics such as `data: [DONE]`.
    pub fn drain_fields<F>(&mut self, mut f: F)
    where
        F: FnMut(SseField<'_>),
    {
        self.for_each_complete_line(|line| f(parse_sse_field(line)));
    }

    /// Drain complete lines, parse each as SSE, and deserialize `data:` payloads
    /// into `T` — the fully-fused hot path.
    ///
    /// Non-data lines (comments, empty, `event:`) are silently skipped.
    /// `data: [DONE]` is delivered as `Ok(SseChunk::Done)`.
    /// Invalid JSON in a `data:` payload is delivered as `Err`.
    ///
    /// This is the fastest way to go from raw network bytes to typed chunks:
    /// it scans newlines once, compacts the buffer once, and deserializes
    /// directly from the buffer slice (no intermediate `String`).
    ///
    /// ```rust
    /// use llmserde::{SseFrameParser, SseChunk};
    ///
    /// let mut parser = SseFrameParser::new();
    /// parser.push("data: {\"key\":\"val\"}\ndata: [DONE]\n").expect("within the buffer limit");
    ///
    /// let mut got_chunk = false;
    /// let mut got_done = false;
    /// parser.drain_chunks(|result: Result<SseChunk<serde_json::Value>, _>| {
    ///     match result {
    ///         Ok(SseChunk::Chunk(_)) => got_chunk = true,
    ///         Ok(SseChunk::Done) => got_done = true,
    ///         _ => {}
    ///     }
    /// });
    /// assert!(got_chunk && got_done);
    /// ```
    pub fn drain_chunks<T, F>(&mut self, mut f: F)
    where
        T: DeserializeOwned,
        F: FnMut(Result<SseChunk<T>, serde_json::Error>),
    {
        self.for_each_complete_line(|line| {
            // `\r\n` is already stripped, so use the pre-trimmed fast path.
            match parse_sse_data_trimmed(line) {
                SseData::Data(payload) => f(serde_json::from_str(payload).map(SseChunk::Chunk)),
                SseData::Done => f(Ok(SseChunk::Done)),
                SseData::Skip => {}
            }
        });
    }

    /// Drain fully-assembled SSE events from the buffer.
    ///
    /// This is the fused hot path: parse lines → fields → assemble multi-line
    /// events → invoke callback. The [`SseEventAssembler`] state is passed by
    /// mutable reference so it persists across calls (buffering partial events
    /// that span network chunks).
    ///
    /// [`SseEventAssembler`]: super::sse_event::SseEventAssembler
    pub fn drain_assembled<F>(&mut self, asm: &mut super::sse_event::SseEventAssembler, mut f: F)
    where
        F: FnMut(super::sse_event::SseAssembledEvent),
    {
        self.drain_fields(|field| {
            if let Some(event) = asm.feed_and_take(field) {
                f(event);
            }
        });
    }

    /// Drain complete lines as zero-copy [`SseData`] references.
    ///
    /// Like [`drain_lines`](Self::drain_lines) but pre-parses each line via
    /// the byte-level fast path. Non-data lines are silently skipped.
    pub fn drain_events<F>(&mut self, mut f: F)
    where
        F: FnMut(SseData<'_>),
    {
        self.for_each_complete_line(|line| {
            let data = parse_sse_data_trimmed(line);
            if !matches!(data, SseData::Skip) {
                f(data);
            }
        });
    }

    /// Signal that the transport will deliver no more bytes.
    ///
    /// Call this when the connection closes. It resolves the one genuinely
    /// ambiguous case in the WHATWG line-splitting rules: a bare CR at the end
    /// of the buffer, which is a terminator at end of stream and the first half
    /// of a possible CRLF while data may still arrive.
    pub fn end_of_stream(&mut self) {
        self.stream_ended = true;
    }

    /// Reset the parser, discarding any buffered data.
    ///
    /// Keeps the allocated buffer for reuse. Call this when starting a
    /// new SSE connection on the same parser instance.
    pub fn clear(&mut self) {
        self.buf.clear();
        self.scan_from = 0;
        self.searched_to = 0;
        self.pending.clear();
        self.stream_ended = false;
        self.at_stream_start = true;
    }

    /// The configured buffer ceiling.
    #[must_use]
    pub fn max_buffer_bytes(&self) -> usize {
        self.max_buffer_bytes
    }

    /// Consume the parser and return any remaining buffered data.
    ///
    /// Useful for inspecting a partial trailing line after the stream ends.
    #[must_use]
    pub fn into_remainder(mut self) -> String {
        if self.scan_from > 0 {
            self.buf.drain(..self.scan_from);
        }
        self.buf
    }

    /// Returns `true` if the internal buffer is empty (no partial data).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.len() <= self.scan_from && self.pending.is_empty()
    }

    /// Whether a UTF-8 code point is incomplete at the current byte boundary.
    #[must_use]
    pub fn has_pending_utf8(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Number of buffered bytes, including an incomplete UTF-8 code point.
    #[must_use]
    pub fn buffered_len(&self) -> usize {
        self.buf.len() - self.scan_from + self.pending.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- partial-line retention across network reads (audit stop-ship #2) ---

    #[test]
    fn drain_lines_retains_a_line_split_across_reads() {
        let mut parser = SseFrameParser::new();
        parser.push("data: hel").expect("within the buffer limit");

        let mut drained = Vec::new();
        parser.drain_lines(|line| drained.push(line.to_owned()));
        assert!(drained.is_empty(), "no complete line yet");
        assert!(!parser.is_empty(), "the partial line is still buffered");
        assert_eq!(parser.buffered_len(), "data: hel".len());

        parser.push("lo\n").expect("within the buffer limit");
        let mut drained = Vec::new();
        parser.drain_lines(|line| drained.push(line.to_owned()));
        assert_eq!(drained, vec!["data: hello".to_owned()]);
    }

    #[test]
    fn drain_fields_retains_a_line_split_across_reads() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: {\"a\":")
            .expect("within the buffer limit");
        parser.drain_fields(|_| panic!("no complete line yet"));

        parser.push("1}\n").expect("within the buffer limit");
        let mut fields = Vec::new();
        parser.drain_fields(|field| fields.push(format!("{field:?}")));
        assert_eq!(fields, vec![format!("{:?}", SseField::Data("{\"a\":1}"))]);
    }

    #[test]
    fn drain_chunks_retains_a_payload_split_across_reads() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: {\"n\":")
            .expect("within the buffer limit");
        parser.drain_chunks(|_: Result<SseChunk<serde_json::Value>, _>| {
            panic!("no complete line yet")
        });

        parser.push("42}\n").expect("within the buffer limit");
        let mut values = Vec::new();
        parser.drain_chunks(|result: Result<SseChunk<serde_json::Value>, _>| {
            if let Ok(SseChunk::Chunk(v)) = result {
                values.push(v);
            }
        });
        assert_eq!(values, vec![serde_json::json!({"n": 42})]);
    }

    #[test]
    fn into_remainder_keeps_the_partial_line_after_a_drain() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: partial")
            .expect("within the buffer limit");
        parser.drain_lines(|_| {});
        assert_eq!(parser.into_remainder(), "data: partial");
    }

    #[test]
    fn mixed_next_line_and_drain_do_not_lose_the_tail() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: one\ndata: tw")
            .expect("within the buffer limit");
        assert_eq!(parser.next_line().as_deref(), Some("data: one"));
        assert_eq!(parser.next_line(), None);

        parser.push("o\n").expect("within the buffer limit");
        let mut drained = Vec::new();
        parser.drain_lines(|line| drained.push(line.to_owned()));
        assert_eq!(drained, vec!["data: two".to_owned()]);
    }

    #[test]
    fn push_bytes_accepts_a_code_point_split_across_reads() {
        let mut parser = SseFrameParser::new();
        let bytes = "data: h\u{e9}llo\n".as_bytes();
        // "data: h" is 7 bytes, so 'é' (0xC3 0xA9) occupies bytes 7 and 8 and
        // the split has to be at 8 to land *inside* it. Splitting at 7 leaves
        // two individually-valid halves and tests nothing.
        assert_eq!(&bytes[7..9], &[0xc3, 0xa9]);
        assert!(parser.push_bytes(&bytes[..8]).is_ok());
        assert!(parser.push_bytes(&bytes[8..]).is_ok());

        let mut drained = Vec::new();
        parser.drain_lines(|line| drained.push(line.to_owned()));
        assert_eq!(drained, vec!["data: h\u{e9}llo".to_owned()]);
    }

    #[test]
    fn push_bytes_still_rejects_genuinely_invalid_utf8() {
        let mut parser = SseFrameParser::new();
        assert!(parser.push_bytes(&[0xff, 0xfe]).is_err());
    }

    #[test]
    fn oversized_push_is_rejected_before_allocating_the_chunk() {
        let mut parser = SseFrameParser::new().with_max_buffer_bytes(16);
        let hostile = "x".repeat(1024 * 1024);

        assert!(matches!(
            parser.push(&hostile),
            Err(SseBufferError::Overflow {
                limit: 16,
                buffered: 1_048_576
            })
        ));
        assert_eq!(parser.buf.capacity(), 0);
        assert!(parser.is_empty());

        assert!(matches!(
            parser.push_bytes(hostile.as_bytes()),
            Err(SseBufferError::Overflow { limit: 16, .. })
        ));
        assert_eq!(parser.buf.capacity(), 0);
    }

    #[test]
    fn pending_utf8_counts_toward_the_ceiling_and_str_push_cannot_reorder_it() {
        let bytes = "€".as_bytes();
        let mut parser = SseFrameParser::new().with_max_buffer_bytes(3);

        parser.push_bytes(&bytes[..2]).expect("split code point");
        assert_eq!(parser.buffered_len(), 2);
        assert!(!parser.is_empty());
        assert!(parser.push("x").is_err());
        assert_eq!(parser.buffered_len(), 2, "rejection must be atomic");

        parser.push_bytes(&bytes[2..]).expect("complete code point");
        assert_eq!(parser.buffered_len(), 3);
        assert_eq!(parser.into_remainder(), "€");
    }

    #[test]
    fn a_rejected_push_leaves_the_buffer_untouched() {
        // The ceiling was bypassable: `push_bytes` appended the valid prefix of
        // a chunk and *then* returned `Err`, skipping the limit check. A caller
        // that logs the error and keeps reading -- the obvious thing to do --
        // grew the buffer by the prefix on every rejected chunk, without bound.
        let mut parser = SseFrameParser::new().with_max_buffer_bytes(10);
        let mut chunk = b"data: abc".to_vec();
        chunk.push(0xff);

        for _ in 0..100 {
            assert!(matches!(
                parser.push_bytes(&chunk),
                Err(SseBufferError::InvalidUtf8)
            ));
            assert_eq!(
                parser.buffered_len(),
                0,
                "a rejected push must not retain any of its input"
            );
        }
    }

    #[test]
    fn a_rejected_push_does_not_consume_a_held_partial_code_point() {
        // The other half of atomicity: the bytes held back from an earlier
        // read must survive a later chunk being rejected.
        let mut parser = SseFrameParser::new();
        let bytes = "data: h\u{e9}llo\n".as_bytes();
        parser.push_bytes(&bytes[..8]).expect("partial code point");
        assert!(parser.push_bytes(&[0xff]).is_err());
        // The held 0xC3 is still there, so the completing byte still works.
        parser.push_bytes(&bytes[8..]).expect("remainder");

        let mut drained = Vec::new();
        parser.drain_lines(|line| drained.push(line.to_owned()));
        assert_eq!(drained, vec!["data: h\u{e9}llo".to_owned()]);
    }

    #[test]
    fn the_ceiling_bounds_unconsumed_input_not_a_single_line() {
        // Documented contract, made executable: the ceiling is on everything
        // the caller has pushed and not yet drained, which is the only bound
        // that actually caps this parser's memory. Complete short lines that
        // are never drained count towards it.
        let mut parser = SseFrameParser::new().with_max_buffer_bytes(64);
        let line = "data: x\n"; // 8 bytes

        for _ in 0..8 {
            parser.push(line).expect("still within the ceiling");
        }
        let error = parser.push(line).expect_err("72 > 64");
        assert!(matches!(
            error,
            SseBufferError::Overflow {
                limit: 64,
                buffered: 72
            }
        ));

        // Draining as you go is what keeps a long stream under the ceiling.
        let mut parser = SseFrameParser::new().with_max_buffer_bytes(64);
        for _ in 0..1000 {
            parser.push(line).expect("drained every time");
            parser.drain_lines(|_| {});
        }
        assert_eq!(parser.buffered_len(), 0);
    }

    #[test]
    fn field_data_line() {
        assert_eq!(
            parse_sse_field("data: {\"id\":\"x\"}"),
            SseField::Data("{\"id\":\"x\"}")
        );
    }

    #[test]
    fn field_data_no_space() {
        assert_eq!(
            parse_sse_field("data:{\"id\":\"x\"}"),
            SseField::Data("{\"id\":\"x\"}")
        );
    }

    #[test]
    fn field_event_line() {
        assert_eq!(
            parse_sse_field("event: message_start"),
            SseField::Event("message_start")
        );
    }

    #[test]
    fn field_id_line() {
        assert_eq!(parse_sse_field("id: 42"), SseField::Id("42"));
    }

    #[test]
    fn field_retry_line() {
        assert_eq!(parse_sse_field("retry: 3000"), SseField::Retry("3000"));
    }

    #[test]
    fn field_empty_line_is_boundary() {
        assert_eq!(parse_sse_field(""), SseField::EventBoundary);
        assert_eq!(parse_sse_field("\r\n"), SseField::EventBoundary);
    }

    #[test]
    fn field_comment() {
        assert_eq!(
            parse_sse_field(": keep-alive"),
            SseField::Comment("keep-alive")
        );
    }

    #[test]
    fn field_done_is_just_data() {
        assert_eq!(parse_sse_field("data: [DONE]"), SseField::Data("[DONE]"));
    }

    #[test]
    fn field_crlf_trimmed() {
        assert_eq!(parse_sse_field("data: test\r\n"), SseField::Data("test"));
    }

    #[test]
    fn parses_data_line() {
        let event = parse_sse_line("data: {\"id\":\"x\"}");
        assert_eq!(event, Some(SseEvent::Data("{\"id\":\"x\"}".to_owned())));
    }

    #[test]
    fn parses_done_line() {
        assert_eq!(parse_sse_line("data: [DONE]"), Some(SseEvent::Done));
        assert_eq!(parse_sse_line("data:[DONE]"), Some(SseEvent::Done));
    }

    #[test]
    fn ignores_comments_and_empty_lines() {
        assert_eq!(parse_sse_line(":"), None);
        assert_eq!(parse_sse_line(": ping"), None);
        assert_eq!(parse_sse_line(""), None);
        assert_eq!(parse_sse_line("\r\n"), None);
    }

    #[test]
    fn parses_other_fields() {
        let event = parse_sse_line("event: message");
        assert_eq!(event, Some(SseEvent::Other("event: message".to_owned())));
    }

    // --- Zero-copy parse_sse_data ---

    #[test]
    fn zero_copy_data_line() {
        let line = "data: {\"key\":\"val\"}";
        match parse_sse_data(line) {
            SseData::Data(payload) => assert_eq!(payload, "{\"key\":\"val\"}"),
            other => panic!("expected Data, got {other:?}"),
        }
    }

    #[test]
    fn zero_copy_done() {
        assert!(matches!(parse_sse_data("data: [DONE]"), SseData::Done));
        assert!(matches!(parse_sse_data("data:[DONE]"), SseData::Done));
    }

    #[test]
    fn zero_copy_skips() {
        assert!(matches!(parse_sse_data(""), SseData::Skip));
        assert!(matches!(parse_sse_data(": ping"), SseData::Skip));
        assert!(matches!(parse_sse_data("event: message"), SseData::Skip));
    }

    // --- Fused parse_sse_chunk ---

    #[test]
    fn fused_chunk_deserializes() {
        let line = r#"data: {"id":"c1","model":"m"}"#;
        match parse_sse_chunk::<serde_json::Value>(line) {
            Ok(SseChunk::Chunk(v)) => assert_eq!(v["id"], "c1"),
            other => panic!("expected Chunk, got {other:?}"),
        }
    }

    #[test]
    fn fused_done_returns_done() {
        let result = parse_sse_chunk::<serde_json::Value>("data: [DONE]");
        assert!(matches!(result, Ok(SseChunk::Done)));
    }

    #[test]
    fn fused_skip_returns_skip() {
        let result = parse_sse_chunk::<serde_json::Value>(": keep-alive");
        assert!(matches!(result, Ok(SseChunk::Skip)));
    }

    #[test]
    fn fused_bad_json_returns_err() {
        let result = parse_sse_chunk::<serde_json::Value>("data: {not json}");
        assert!(result.is_err());
    }

    // --- SseFrameParser ---

    #[test]
    fn frame_parser_splits_complete_lines() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: hello\ndata: world\n")
            .expect("within the buffer limit");
        assert_eq!(parser.next_line(), Some("data: hello".to_owned()));
        assert_eq!(parser.next_line(), Some("data: world".to_owned()));
        assert_eq!(parser.next_line(), None);
    }

    #[test]
    fn frame_parser_buffers_incomplete_line() {
        let mut parser = SseFrameParser::new();
        parser.push("data: hel").expect("within the buffer limit");
        assert_eq!(parser.next_line(), None);
        parser.push("lo\n").expect("within the buffer limit");
        assert_eq!(parser.next_line(), Some("data: hello".to_owned()));
    }

    #[test]
    fn frame_parser_handles_crlf() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: test\r\n")
            .expect("within the buffer limit");
        assert_eq!(parser.next_line(), Some("data: test".to_owned()));
    }

    #[test]
    fn frame_parser_drain_lines() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: a\ndata: b\ndata: c\npartial")
            .expect("within the buffer limit");

        let mut lines = Vec::new();
        parser.drain_lines(|line| lines.push(line.to_owned()));

        assert_eq!(lines, vec!["data: a", "data: b", "data: c"]);
        assert_eq!(parser.buffered_len(), 7); // "partial" still buffered
    }

    #[test]
    fn frame_parser_drain_lines_with_crlf() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: a\r\ndata: b\r\n")
            .expect("within the buffer limit");

        let mut lines = Vec::new();
        parser.drain_lines(|line| lines.push(line.to_owned()));
        assert_eq!(lines, vec!["data: a", "data: b"]);
    }

    #[test]
    fn frame_parser_empty_line_is_event_separator() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: chunk\n\n")
            .expect("within the buffer limit");

        let mut lines = Vec::new();
        parser.drain_lines(|line| lines.push(line.to_owned()));
        assert_eq!(lines, vec!["data: chunk", ""]);
    }

    #[test]
    fn drain_fields_preserves_all_field_types() {
        let mut parser = SseFrameParser::new();
        parser
            .push("event: message_start\ndata: {\"type\":\"message\"}\n\n")
            .expect("within the buffer limit");

        let mut fields = Vec::new();
        parser.drain_fields(|field| fields.push(format!("{field:?}")));

        assert_eq!(fields.len(), 3);
        assert!(fields[0].contains("Event"));
        assert!(fields[1].contains("Data"));
        assert!(fields[2].contains("EventBoundary"));
    }

    #[test]
    fn drain_fields_done_payload_is_data_not_special() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: [DONE]\n")
            .expect("within the buffer limit");

        let mut field_count = 0;
        let mut saw_done_payload = false;
        parser.drain_fields(|field| {
            field_count += 1;
            saw_done_payload = matches!(field, SseField::Data("[DONE]"));
        });

        assert_eq!(field_count, 1);
        assert!(saw_done_payload);
    }

    #[test]
    fn drain_fields_handles_multiline_data() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: line1\ndata: line2\n\n")
            .expect("within the buffer limit");

        let mut data_lines = Vec::new();
        parser.drain_fields(|field| {
            if let SseField::Data(data) = field {
                data_lines.push(data.to_owned());
            }
        });

        assert_eq!(data_lines, vec!["line1", "line2"]);
    }

    #[test]
    fn frame_parser_push_bytes() {
        let mut parser = SseFrameParser::new();
        parser.push_bytes(b"data: ok\n").unwrap();
        assert_eq!(parser.next_line(), Some("data: ok".to_owned()));
    }

    #[test]
    fn frame_parser_push_bytes_rejects_invalid_utf8() {
        let mut parser = SseFrameParser::new();
        assert!(parser.push_bytes(&[0xFF, 0xFE]).is_err());
    }

    // --- drain_chunks ---

    #[test]
    fn drain_chunks_deserializes_and_signals_done() {
        let mut parser = SseFrameParser::new();
        parser
            .push(
                "data: {\"id\":\"c1\",\"model\":\"m\"}\n\
             data: [DONE]\n\
             \n",
            )
            .expect("within the buffer limit");

        let mut chunks = Vec::new();
        let mut done = false;
        parser.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| match r {
            Ok(SseChunk::Chunk(c)) => chunks.push(c),
            Ok(SseChunk::Done) => done = true,
            _ => {}
        });
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0]["id"], "c1");
        assert!(done);
    }

    #[test]
    fn drain_chunks_reports_json_errors() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: {bad json}\n")
            .expect("within the buffer limit");
        let mut errors = 0;
        parser.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| {
            if r.is_err() {
                errors += 1;
            }
        });
        assert_eq!(errors, 1);
    }

    #[test]
    fn drain_chunks_skips_non_data_lines() {
        let mut parser = SseFrameParser::new();
        parser
            .push(": comment\nevent: update\n\ndata: 42\n")
            .expect("within the buffer limit");
        let mut vals = Vec::new();
        parser.drain_chunks(|r: Result<SseChunk<serde_json::Value>, _>| {
            if let Ok(SseChunk::Chunk(v)) = r {
                vals.push(v);
            }
        });
        assert_eq!(vals, vec![serde_json::json!(42)]);
    }

    // --- drain_events ---

    #[test]
    fn drain_events_yields_data_and_done() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: hello\n: comment\ndata: [DONE]\n")
            .expect("within the buffer limit");
        let mut events = Vec::new();
        parser.drain_events(|ev| events.push(format!("{ev:?}")));
        assert_eq!(events.len(), 2);
        assert!(events[0].contains("Data"));
        assert!(events[1].contains("Done"));
    }

    // --- clear / into_remainder ---

    #[test]
    fn clear_resets_parser() {
        let mut parser = SseFrameParser::new();
        parser
            .push("partial data")
            .expect("within the buffer limit");
        assert!(!parser.is_empty());
        parser.clear();
        assert!(parser.is_empty());
        assert_eq!(parser.buffered_len(), 0);
    }

    #[test]
    fn into_remainder_returns_trailing_data() {
        let mut parser = SseFrameParser::new();
        parser
            .push("data: complete\npartial")
            .expect("within the buffer limit");
        let _ = parser.next_line(); // consume the complete line
        let remainder = parser.into_remainder();
        assert_eq!(remainder, "partial");
    }

    // --- byte-level fast path ---

    #[test]
    fn trimmed_fast_path_matches_public_api() {
        let cases = vec![
            "data: {\"k\":1}",
            "data:{\"k\":1}",
            "data: [DONE]",
            "data:[DONE]",
            ": comment",
            "",
            "event: msg",
            "data: ",
        ];
        for case in cases {
            assert_eq!(
                parse_sse_data(case),
                parse_sse_data_trimmed(case),
                "mismatch for input: {case:?}"
            );
        }
    }

    #[test]
    fn trimmed_handles_data_colon_only() {
        // "data:" with no payload → Data("")
        match parse_sse_data_trimmed("data:") {
            SseData::Data(p) => assert_eq!(p, ""),
            other => panic!("expected Data(''), got {other:?}"),
        }
    }
}
