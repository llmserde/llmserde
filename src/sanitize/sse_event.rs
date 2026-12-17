//! SSE event assembly — combining individual [`SseField`] lines into
//! complete, multi-line SSE events per the
//! [WHATWG SSE specification](https://html.spec.whatwg.org/multipage/server-sent-events.html).
//!
//! The existing [`SseField`] + [`SseFrameParser`] layer operates on
//! individual lines. The SSE spec however defines *events* as groups of
//! fields separated by blank lines. This module bridges that gap.
//!
//! [`SseField`]: crate::sanitize::sse::SseField
//! [`SseFrameParser`]: crate::sanitize::sse::SseFrameParser

use super::sse::SseField;

// ---------------------------------------------------------------------------
// Assembled event
// ---------------------------------------------------------------------------

/// A fully-assembled SSE event built from one or more fields.
///
/// Per the SSE spec, multiple `data:` lines within a single event
/// are concatenated with `\n` separators. Other fields (`event:`,
/// `id:`, `retry:`) take the value of their last occurrence within
/// the event.
///
/// # Example
///
/// ```
/// use llmserde::sanitize::sse_event::{SseEventAssembler, SseAssembledEvent};
/// use llmserde::SseField;
///
/// let mut asm = SseEventAssembler::new();
///
/// asm.feed(SseField::Event("message_start"));
/// asm.feed(SseField::Data(r#"{"type":"message_start"}"#));
/// asm.feed(SseField::EventBoundary);
///
/// let event = asm.take().unwrap();
/// assert_eq!(event.event_type.as_deref(), Some("message_start"));
/// assert_eq!(event.data, r#"{"type":"message_start"}"#);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SseAssembledEvent {
    /// The `event:` field value, if present. Determines the event type
    /// for dispatch (e.g. `"message_start"` in Anthropic streams).
    pub event_type: Option<String>,
    /// Concatenated `data:` field values, joined by `\n`.
    /// Empty string when no `data:` fields were present in the event.
    pub data: String,
    /// The `id:` field value from this event, if present.
    pub id: Option<String>,
    /// Parsed `retry:` value in milliseconds, if present and valid.
    pub retry: Option<u64>,
}

impl SseAssembledEvent {
    /// Returns `true` if the data payload is empty.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

// ---------------------------------------------------------------------------
// Assembler
// ---------------------------------------------------------------------------

/// Stateful assembler that collects [`SseField`] values and produces
/// complete [`SseAssembledEvent`]s on each [`SseField::EventBoundary`].
///
/// The assembler also tracks the **last event ID** across events, as
/// required by the SSE specification for reconnection (`Last-Event-ID`
/// header).
///
/// # Usage
///
/// Feed fields from [`SseFrameParser::drain_fields`] or
/// [`parse_sse_field`] one at a time. After each `EventBoundary`,
/// call [`take`](Self::take) to retrieve the assembled event.
/// Alternatively, use [`SseFrameParser::drain_assembled`] for the
/// fully-integrated hot path.
///
/// [`SseFrameParser::drain_fields`]: super::sse::SseFrameParser::drain_fields
/// [`SseFrameParser::drain_assembled`]: super::sse::SseFrameParser::drain_assembled
/// [`parse_sse_field`]: super::sse::parse_sse_field
#[derive(Debug)]
pub struct SseEventAssembler {
    /// Ceiling on accumulated `data:` bytes for one event.
    ///
    /// A server emitting `data:` lines without ever sending the blank line
    /// that ends the event would otherwise grow this without limit. On
    /// overflow the event in progress is dropped and accumulation restarts at
    /// the next boundary, because retaining it is the failure being prevented.
    max_event_bytes: usize,
    /// Whether the event in progress was discarded for exceeding the ceiling.
    overflowed: bool,
    /// Accumulated `data:` lines for the event in progress.
    data_buf: String,
    /// Whether a `data:` line has been seen (to know when to insert `\n`).
    has_data: bool,
    /// Current event type (from `event:` field).
    event_type: Option<String>,
    /// Current event id (from `id:` field).
    id: Option<String>,
    /// Parsed `retry:` value for the current event.
    retry: Option<u64>,
    /// Persistent last-event-id across events (for SSE reconnection).
    last_event_id: Option<String>,
    /// Persistent reconnection delay from the most recent valid `retry:`.
    ///
    /// Separate from `retry` because a block carrying only `retry:` dispatches
    /// no event, and the value would otherwise be unreachable.
    retry_ms: Option<u64>,
}

/// Default ceiling on accumulated `data:` bytes for one event.
pub const DEFAULT_MAX_EVENT_BYTES: usize = 8 * 1024 * 1024;

impl Default for SseEventAssembler {
    fn default() -> Self {
        Self {
            max_event_bytes: DEFAULT_MAX_EVENT_BYTES,
            overflowed: false,
            data_buf: String::new(),
            has_data: false,
            event_type: None,
            id: None,
            retry: None,
            last_event_id: None,
            retry_ms: None,
        }
    }
}

impl SseEventAssembler {
    /// Create a new assembler with no accumulated state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the ceiling on accumulated `data:` bytes for a single event.
    ///
    /// Defaults to [`DEFAULT_MAX_EVENT_BYTES`].
    #[must_use]
    pub fn with_max_event_bytes(mut self, max_event_bytes: usize) -> Self {
        self.max_event_bytes = max_event_bytes;
        self
    }

    /// Whether data or an event type is waiting for its dispatch boundary.
    #[must_use]
    pub fn has_pending_event(&self) -> bool {
        self.has_data || self.event_type.is_some() || self.overflowed
    }

    /// Whether the event in progress was discarded for exceeding the ceiling.
    ///
    /// Cleared when the next event boundary arrives.
    #[must_use]
    pub fn overflowed(&self) -> bool {
        self.overflowed
    }

    /// Feed a single SSE field into the assembler.
    ///
    /// Call [`take`](Self::take) after feeding an [`SseField::EventBoundary`]
    /// to retrieve the assembled event.
    pub fn feed(&mut self, field: SseField<'_>) {
        match field {
            SseField::Data(payload) => {
                let separator = usize::from(self.has_data);
                let exceeds_limit = self
                    .data_buf
                    .len()
                    .checked_add(separator)
                    .and_then(|len| len.checked_add(payload.len()))
                    .is_none_or(|len| len > self.max_event_bytes);
                if self.overflowed || exceeds_limit {
                    // Drop the event in progress rather than keep growing.
                    // `overflowed` stays set until the next boundary so a
                    // truncated remainder is never emitted as a complete event.
                    self.data_buf.clear();
                    self.data_buf.shrink_to_fit();
                    self.overflowed = true;
                    return;
                }
                if self.has_data {
                    self.data_buf.push('\n');
                }
                self.data_buf.push_str(payload);
                self.has_data = true;
            }
            SseField::Event(name) => {
                self.event_type = Some(name.to_owned());
            }
            SseField::Id(value) => {
                // Per spec: if value contains U+0000, ignore the field.
                if !value.contains('\0') {
                    self.id = Some(value.to_owned());
                }
            }
            SseField::Retry(value) => {
                // WHATWG accepts only one or more ASCII digits. `trim()` made
                // malformed values such as `retry:  0` active controls and let
                // a hostile stream request a reconnect storm.
                if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
                    if let Ok(ms) = value.parse::<u64>() {
                        self.retry = Some(ms);
                        // The spec applies `retry:` when the field is processed,
                        // not when an event is dispatched, so this has to be set
                        // here: a block carrying only `retry:` dispatches nothing.
                        self.retry_ms = Some(ms);
                    }
                }
            }
            SseField::EventBoundary => {
                // Boundary handled by take() — caller should call take()
                // after feeding a boundary.
            }
            SseField::Comment(_) => {
                // Comments are ignored per spec.
            }
        }
    }

    /// Take the assembled event, if the block carried a `data:` field.
    ///
    /// Returns `None` for a block that dispatches nothing: consecutive
    /// boundaries, comment-only blocks, a block that overflowed the ceiling,
    /// and — per the WHATWG *dispatch the event* algorithm — any block with no
    /// `data:` field at all. `id:` and `retry:` on their own are **connection
    /// control**, not messages: emitting them as events with empty payloads
    /// made reconnection metadata indistinguishable from a model sending
    /// nothing. Their effect is still recorded, in
    /// [`last_event_id`](Self::last_event_id) and [`retry_ms`](Self::retry_ms).
    ///
    /// A `data:` field with an empty value *does* dispatch — the spec tests the
    /// data buffer, and `data:\n\n` fills it with a newline it then strips.
    ///
    /// The assembler state is reset for the next block either way.
    pub fn take(&mut self) -> Option<SseAssembledEvent> {
        // The last event ID persists across blocks that dispatch nothing, so
        // it is recorded before the early returns, not after them.
        if let Some(id) = &self.id {
            self.last_event_id = Some(id.clone());
        }

        let overflowed = std::mem::replace(&mut self.overflowed, false);
        let dispatches = self.has_data;

        let event = SseAssembledEvent {
            event_type: self.event_type.take(),
            data: std::mem::take(&mut self.data_buf),
            id: self.id.take(),
            retry: self.retry.take(),
        };
        self.has_data = false;

        // An event that exceeded the ceiling had its data discarded; emitting
        // what survived would present a truncated payload as a complete one.
        if overflowed || !dispatches {
            return None;
        }
        Some(event)
    }

    /// Feed a field and, if it is an [`SseField::EventBoundary`], try to
    /// take the assembled event in one call.
    ///
    /// This is the combined `feed` + `take` convenience for inline use.
    #[inline]
    pub fn feed_and_take(&mut self, field: SseField<'_>) -> Option<SseAssembledEvent> {
        let is_boundary = matches!(field, SseField::EventBoundary);
        self.feed(field);
        if is_boundary {
            self.take()
        } else {
            None
        }
    }

    /// The last event ID seen across all events so far.
    ///
    /// This value persists across events (not reset on `take()`), matching
    /// the SSE specification requirement that the `Last-Event-ID` header
    /// should be sent on reconnection using the most-recently-seen `id:`
    /// field.
    #[must_use]
    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }

    /// The reconnection delay in milliseconds from the most recent valid
    /// `retry:` field, whether or not the block carrying it dispatched an
    /// event.
    ///
    /// Feed it to
    /// [`SseReconnectPolicy::set_retry_ms`](super::sse_reconnect::SseReconnectPolicy::set_retry_ms).
    /// Servers commonly send `retry:` alone, in a block with no `data:`, which
    /// dispatches no event — so reading it off a dispatched
    /// [`SseAssembledEvent`] misses exactly the case it is sent for.
    ///
    /// ```
    /// use llmserde::sanitize::sse_event::SseEventAssembler;
    /// use llmserde::SseField;
    ///
    /// let mut asm = SseEventAssembler::new();
    /// asm.feed(SseField::Retry("2500"));
    /// assert!(asm.feed_and_take(SseField::EventBoundary).is_none());
    /// assert_eq!(asm.retry_ms(), Some(2500));
    /// ```
    #[must_use]
    pub fn retry_ms(&self) -> Option<u64> {
        self.retry_ms
    }

    /// Reset all state and configuration, including the persistent last-event-id,
    /// reconnection delay, and any custom event-size ceiling.
    ///
    /// Call this when establishing a brand-new SSE connection (not a
    /// reconnection). The ceiling returns to [`DEFAULT_MAX_EVENT_BYTES`];
    /// reapply [`with_max_event_bytes`](Self::with_max_event_bytes) if the new
    /// connection needs a different limit. Ordinary event boundaries and
    /// [`take`](Self::take) retain the configured ceiling.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_data_event() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Data(r#"{"key":"val"}"#));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.data, r#"{"key":"val"}"#);
        assert_eq!(ev.event_type, None);
        assert_eq!(ev.id, None);
        assert_eq!(ev.retry, None);
    }

    #[test]
    fn multi_line_data_joined_with_newline() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Data("line1"));
        asm.feed(SseField::Data("line2"));
        asm.feed(SseField::Data("line3"));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.data, "line1\nline2\nline3");
    }

    #[test]
    fn event_type_and_id_captured() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Event("message_start"));
        asm.feed(SseField::Id("42"));
        asm.feed(SseField::Data("payload"));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.event_type.as_deref(), Some("message_start"));
        assert_eq!(ev.id.as_deref(), Some("42"));
        assert_eq!(ev.data, "payload");
    }

    #[test]
    fn retry_parsed() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Retry("3000"));
        asm.feed(SseField::Data("x"));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.retry, Some(3000));
    }

    #[test]
    fn retry_invalid_ignored() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Retry("abc"));
        asm.feed(SseField::EventBoundary);
        // No valid fields — retry was skipped
        assert!(asm.take().is_none());
    }

    #[test]
    fn retry_requires_exact_ascii_digits() {
        for malformed in ["", " 0", "0 ", "+1", "1_000", "١"] {
            let mut asm = SseEventAssembler::new();
            asm.feed(SseField::Retry(malformed));
            assert_eq!(
                asm.retry_ms(),
                None,
                "accepted malformed retry {malformed:?}"
            );
        }
    }

    #[test]
    fn empty_boundary_returns_none() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::EventBoundary);
        assert!(asm.take().is_none());
    }

    #[test]
    fn consecutive_boundaries_return_none() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::EventBoundary);
        assert!(asm.take().is_none());
        asm.feed(SseField::EventBoundary);
        assert!(asm.take().is_none());
    }

    #[test]
    fn comment_only_event_returns_none() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Comment("keep-alive"));
        asm.feed(SseField::EventBoundary);
        assert!(asm.take().is_none());
    }

    #[test]
    fn last_event_id_persists_across_events() {
        let mut asm = SseEventAssembler::new();

        // First event with id
        asm.feed(SseField::Id("100"));
        asm.feed(SseField::Data("a"));
        asm.feed(SseField::EventBoundary);
        asm.take();
        assert_eq!(asm.last_event_id(), Some("100"));

        // Second event without id — last_event_id unchanged
        asm.feed(SseField::Data("b"));
        asm.feed(SseField::EventBoundary);
        asm.take();
        assert_eq!(asm.last_event_id(), Some("100"));

        // Third event with new id
        asm.feed(SseField::Id("200"));
        asm.feed(SseField::Data("c"));
        asm.feed(SseField::EventBoundary);
        asm.take();
        assert_eq!(asm.last_event_id(), Some("200"));
    }

    #[test]
    fn id_with_null_char_ignored() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Id("bad\0id"));
        asm.feed(SseField::Data("x"));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.id, None);
    }

    #[test]
    fn last_field_wins_for_event_type() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Event("first"));
        asm.feed(SseField::Event("second"));
        asm.feed(SseField::Data("x"));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        assert_eq!(ev.event_type.as_deref(), Some("second"));
    }

    #[test]
    fn feed_and_take_convenience() {
        let mut asm = SseEventAssembler::new();
        assert!(asm.feed_and_take(SseField::Data("hello")).is_none());
        let ev = asm.feed_and_take(SseField::EventBoundary).unwrap();
        assert_eq!(ev.data, "hello");
    }

    #[test]
    fn clear_resets_everything() {
        let mut asm = SseEventAssembler::new().with_max_event_bytes(1);
        asm.feed(SseField::Id("42"));
        asm.feed(SseField::Retry("2000"));
        asm.feed(SseField::Data("x"));
        asm.feed(SseField::EventBoundary);
        asm.take();
        assert_eq!(asm.last_event_id(), Some("42"));
        assert_eq!(asm.retry_ms(), Some(2000));

        asm.feed(SseField::Data("xx"));
        assert!(asm.overflowed());

        asm.clear();
        assert_eq!(asm.last_event_id(), None);
        assert_eq!(asm.retry_ms(), None);
        assert!(!asm.has_pending_event());
        assert_eq!(asm.max_event_bytes, DEFAULT_MAX_EVENT_BYTES);
        asm.feed(SseField::Data("xx"));
        assert_eq!(asm.take().unwrap().data, "xx");

        // clear() is a reset to defaults. The next connection can explicitly
        // reapply its own limit rather than inherit it implicitly.
        asm = asm.with_max_event_bytes(1);
        asm.feed(SseField::Data("x"));
        assert_eq!(asm.take().unwrap().data, "x");
        asm.feed(SseField::Data("xx"));
        assert!(asm.overflowed());
        assert!(asm.take().is_none());
    }

    #[test]
    fn event_boundaries_keep_the_configured_ceiling() {
        let mut asm = SseEventAssembler::new().with_max_event_bytes(1);
        for _ in 0..2 {
            asm.feed(SseField::Data("x"));
            let event = asm.feed_and_take(SseField::EventBoundary).unwrap();
            assert_eq!(event.data, "x");
            asm.feed(SseField::Data("xx"));
            assert!(asm.overflowed());
            assert!(asm.feed_and_take(SseField::EventBoundary).is_none());
            assert_eq!(asm.max_event_bytes, 1);
        }
    }

    #[test]
    fn is_empty_check() {
        let ev = SseAssembledEvent {
            event_type: Some("ping".into()),
            data: String::new(),
            id: None,
            retry: None,
        };
        assert!(ev.is_empty());

        let ev2 = SseAssembledEvent {
            event_type: None,
            data: "{}".into(),
            id: None,
            retry: None,
        };
        assert!(!ev2.is_empty());
    }

    #[test]
    fn data_only_event_is_not_empty() {
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Data(""));
        asm.feed(SseField::EventBoundary);
        let ev = asm.take().unwrap();
        // Empty string data is still a valid event (data was present).
        assert!(ev.is_empty());
        assert_eq!(ev.data, "");
    }

    #[test]
    fn sequential_events_are_independent() {
        let mut asm = SseEventAssembler::new();

        asm.feed(SseField::Event("type_a"));
        asm.feed(SseField::Data("data_a"));
        asm.feed(SseField::EventBoundary);
        let ev1 = asm.take().unwrap();

        asm.feed(SseField::Data("data_b"));
        asm.feed(SseField::EventBoundary);
        let ev2 = asm.take().unwrap();

        assert_eq!(ev1.event_type.as_deref(), Some("type_a"));
        assert_eq!(ev1.data, "data_a");

        // Second event should NOT inherit event_type from first.
        assert_eq!(ev2.event_type, None);
        assert_eq!(ev2.data, "data_b");
    }

    #[test]
    fn a_block_without_data_dispatches_nothing() {
        // WHATWG "dispatch the event", step 2: if the data buffer is empty,
        // reset and return. `id:` and `retry:` are connection control. Emitting
        // them as events with empty payloads gave callers phantom messages that
        // were indistinguishable from a model producing no text.
        for control in [
            SseField::Id("42"),
            SseField::Retry("2500"),
            SseField::Event("notice"),
            SseField::Comment("keep-alive"),
        ] {
            let mut asm = SseEventAssembler::new();
            asm.feed(control);
            assert_eq!(asm.feed_and_take(SseField::EventBoundary), None);
        }
    }

    #[test]
    fn control_fields_still_take_effect_without_dispatching() {
        let mut asm = SseEventAssembler::new();

        asm.feed(SseField::Id("42"));
        asm.feed(SseField::Retry("2500"));
        assert_eq!(asm.feed_and_take(SseField::EventBoundary), None);

        // The reconnection state a client needs is reachable even though no
        // event was dispatched -- reading it off the event would have missed
        // exactly the block servers actually send it in.
        assert_eq!(asm.last_event_id(), Some("42"));
        assert_eq!(asm.retry_ms(), Some(2500));

        // And the next real event is unaffected by the control block.
        asm.feed(SseField::Data("hello"));
        let event = asm
            .feed_and_take(SseField::EventBoundary)
            .expect("data dispatches");
        assert_eq!(event.data, "hello");
        assert_eq!(event.id, None);
        assert_eq!(event.event_type, None);
        // ...while the persistent id still reflects the last one seen.
        assert_eq!(asm.last_event_id(), Some("42"));
    }

    #[test]
    fn oversized_data_is_discarded_before_allocation_and_ignored_until_boundary() {
        let mut asm = SseEventAssembler::new().with_max_event_bytes(8);
        let hostile = "x".repeat(1024 * 1024);

        asm.feed(SseField::Data(&hostile));
        assert!(asm.overflowed());
        assert_eq!(asm.data_buf.capacity(), 0);

        // Once poisoned, the remainder of this event must neither allocate nor
        // become a misleading truncated event.
        asm.feed(SseField::Data("small"));
        assert_eq!(asm.data_buf.capacity(), 0);
        assert_eq!(asm.feed_and_take(SseField::EventBoundary), None);
        assert!(!asm.overflowed());
    }

    #[test]
    fn an_event_type_from_a_dataless_block_does_not_leak_forward() {
        // Step 2 resets the event type buffer as well, so `event: notice` with
        // no data must not label the *next* event.
        let mut asm = SseEventAssembler::new();
        asm.feed(SseField::Event("notice"));
        assert_eq!(asm.feed_and_take(SseField::EventBoundary), None);

        asm.feed(SseField::Data("payload"));
        let event = asm
            .feed_and_take(SseField::EventBoundary)
            .expect("data dispatches");
        assert_eq!(event.event_type, None);
    }
}
