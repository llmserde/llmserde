//! SSE reconnection policy — protocol-level retry logic per the
//! [WHATWG SSE specification](https://html.spec.whatwg.org/multipage/server-sent-events.html#the-eventsource-interface).
//!
//! This module provides bounded exponential backoff with jitter,
//! `retry:` field override, and permanent-failure detection. It does
//! **not** include sleep detection, heartbeat/liveness checks, or
//! environment-specific lifecycle — those are runtime concerns.
//!
//! # Example
//!
//! ```
//! use std::time::{Duration, Instant};
//! use llmserde::sanitize::sse_reconnect::{SseReconnectPolicy, ReconnectDecision};
//!
//! let mut policy = SseReconnectPolicy::builder()
//!     .base_delay(Duration::from_millis(500))
//!     .max_delay(Duration::from_secs(30))
//!     .time_budget(Duration::from_secs(120))
//!     .build();
//!
//! let now = Instant::now();
//! policy.on_connected(now);
//!
//! // Simulate a disconnect
//! match policy.on_disconnect(None, now + Duration::from_secs(5)) {
//!     ReconnectDecision::Retry { delay } => {
//!         assert!(delay >= Duration::from_millis(250)); // with jitter
//!     }
//!     _ => panic!("expected retry"),
//! }
//! ```

use std::{
    collections::hash_map::RandomState,
    hash::BuildHasher,
    time::{Duration, Instant},
};

// ---------------------------------------------------------------------------
// Decision
// ---------------------------------------------------------------------------

/// The reconnection decision returned by [`SseReconnectPolicy::on_disconnect`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReconnectDecision {
    /// Retry after waiting `delay`.
    Retry {
        /// How long to wait before reconnecting.
        delay: Duration,
    },
    /// Time budget exhausted — give up.
    GiveUp {
        /// Total time elapsed across all attempts.
        elapsed: Duration,
    },
    /// The server returned a permanent failure status code.
    PermanentFailure {
        /// The HTTP status code that triggered the permanent failure.
        status: u16,
    },
}

// ---------------------------------------------------------------------------
// Policy
// ---------------------------------------------------------------------------

/// SSE reconnection policy implementing bounded exponential backoff with
/// jitter, `retry:` field override, and permanent status code detection.
///
/// All timing decisions use caller-supplied [`Instant`] values — no hidden
/// clock dependency. Jitter uses a separately seeded, non-cryptographic source
/// for each policy. Cloning a policy preserves its retry and budget state but
/// starts a separately seeded jitter sequence.
#[derive(Debug, Clone)]
pub struct SseReconnectPolicy {
    base_delay: Duration,
    max_delay: Duration,
    time_budget: Duration,
    jitter_fraction: f64,
    permanent_codes: Vec<u16>,
    retry_override: Option<Duration>,
    attempt: u32,
    first_connect: Option<Instant>,
    jitter: JitterSource,
}

impl SseReconnectPolicy {
    /// Create a builder with sensible defaults.
    #[must_use]
    pub fn builder() -> SseReconnectPolicyBuilder {
        SseReconnectPolicyBuilder::default()
    }

    /// Record a successful connection.
    ///
    /// Resets the backoff attempt counter. If this is the first connection,
    /// it also starts the time budget clock.
    pub fn on_connected(&mut self, now: Instant) {
        self.attempt = 0;
        if self.first_connect.is_none() {
            self.first_connect = Some(now);
        }
    }

    /// Evaluate whether to reconnect after a disconnect.
    ///
    /// # Arguments
    ///
    /// - `status`: HTTP status code from the failed connection, if available.
    /// - `now`: Current time (caller-supplied).
    pub fn on_disconnect(&mut self, status: Option<u16>, now: Instant) -> ReconnectDecision {
        self.on_disconnect_with_draw(status, now, JitterSource::next_draw)
    }

    // Keep the draw separate from the timing arithmetic so tests can exercise
    // the real policy path with exact inputs, not probabilistic assertions.
    fn on_disconnect_with_draw(
        &mut self,
        status: Option<u16>,
        now: Instant,
        draw: impl FnOnce(&mut JitterSource) -> u64,
    ) -> ReconnectDecision {
        // Check for permanent failure status codes.
        if let Some(code) = status {
            if self.permanent_codes.contains(&code) {
                return ReconnectDecision::PermanentFailure { status: code };
            }
        }

        // Check time budget and retain the remaining bound so a retry delay
        // cannot itself carry the caller beyond the configured deadline.
        let remaining_budget = if let Some(start) = self.first_connect {
            let elapsed = now.duration_since(start);
            if elapsed >= self.time_budget {
                return ReconnectDecision::GiveUp { elapsed };
            }
            Some(self.time_budget - elapsed)
        } else {
            None
        };

        // Compute delay with exponential backoff.
        let delay = if let Some(override_delay) = self.retry_override {
            override_delay
        } else {
            let multiplier = 2u64.saturating_pow(self.attempt);
            let raw = self
                .base_delay
                .saturating_mul(multiplier.try_into().unwrap_or(u32::MAX));
            raw.min(self.max_delay)
        };

        // Draw independently of the delay: capped backoff and fixed server
        // hints must not turn every retry into the same deterministic delay.
        let mut delay = if self.jitter_fraction > 0.0 {
            apply_jitter(delay, self.jitter_fraction, draw(&mut self.jitter))
        } else {
            delay
        };
        if let Some(remaining) = remaining_budget {
            delay = delay.min(remaining);
        }

        self.attempt = self.attempt.saturating_add(1);

        ReconnectDecision::Retry { delay }
    }

    /// Set the retry delay from an SSE `retry:` field value (milliseconds).
    ///
    /// The untrusted server hint is clamped to the configured base and maximum
    /// delays. This prevents `retry: 0` reconnect storms and effectively
    /// permanent sleeps; callers that intentionally need either extreme can
    /// configure the corresponding bound on the builder.
    ///
    /// This overrides the exponential backoff until cleared by
    /// [`clear_retry_override`](Self::clear_retry_override).
    pub fn set_retry_ms(&mut self, ms: u64) {
        let minimum = self.base_delay.min(self.max_delay);
        self.retry_override = Some(Duration::from_millis(ms).max(minimum).min(self.max_delay));
    }

    /// Clear a previously set `retry:` field override, reverting to
    /// exponential backoff.
    pub fn clear_retry_override(&mut self) {
        self.retry_override = None;
    }
}

/// Per-policy randomized hashing, not a cryptographic random-number API.
///
/// The standard library supplies separately seeded hash state. A separate
/// draw index varies the hash input even when backoff is capped, `retry:` is
/// fixed, or `on_connected` resets the backoff attempt. No timing input is used
/// as entropy, and no particular hash algorithm or output is promised.
#[derive(Debug)]
struct JitterSource {
    state: RandomState,
    draws: u64,
}

impl Default for JitterSource {
    fn default() -> Self {
        Self {
            state: RandomState::new(),
            draws: 0,
        }
    }
}

impl Clone for JitterSource {
    fn clone(&self) -> Self {
        // RandomState::clone copies its keys. A cloned policy can serve a new
        // connection, so do not give it the original's future jitter sequence.
        Self::default()
    }
}

impl JitterSource {
    fn next_draw(&mut self) -> u64 {
        let draw = self.state.hash_one(self.draws);
        self.draws = self.draws.wrapping_add(1);
        draw
    }
}

const JITTER_SCALE: u128 = 1 << 53;

/// Multiply nanoseconds by a bounded 53-bit fraction without overflowing.
fn scale_nanoseconds(value: u128, units: u64) -> u128 {
    let units = u128::from(units);
    // A Duration has fewer than 2^94 nanoseconds. The quotient product stays
    // below 2^94 and the remainder product below 2^106, even at Duration::MAX.
    (value / JITTER_SCALE) * units + ((value % JITTER_SCALE) * units) / JITTER_SCALE
}

fn apply_jitter(delay: Duration, jitter_fraction: f64, draw: u64) -> Duration {
    if jitter_fraction <= 0.0 {
        return delay;
    }

    // The builder normalizes the fraction to finite [0, 1]. Scaling by a
    // power of two and truncating rounds its reduction budget downward. The
    // random draw also uses 53 bits; both integer divisions round downward.
    // Thus rounding can reduce jitter, never increase it past the budget.
    let fraction_units = (jitter_fraction * JITTER_SCALE as f64) as u64;
    let nanos = delay.as_nanos();
    let budget = scale_nanoseconds(nanos, fraction_units);
    let reduction = scale_nanoseconds(budget, draw >> 11);
    let remaining = nanos - reduction;
    Duration::new(
        (remaining / 1_000_000_000) as u64,
        (remaining % 1_000_000_000) as u32,
    )
}

// ---------------------------------------------------------------------------
// Builder
// ---------------------------------------------------------------------------

/// Builder for [`SseReconnectPolicy`].
#[derive(Debug, Clone)]
pub struct SseReconnectPolicyBuilder {
    base_delay: Duration,
    max_delay: Duration,
    time_budget: Duration,
    jitter_fraction: f64,
    permanent_codes: Vec<u16>,
}

impl Default for SseReconnectPolicyBuilder {
    fn default() -> Self {
        Self {
            base_delay: Duration::from_millis(1000),
            max_delay: Duration::from_secs(60),
            time_budget: Duration::from_secs(300),
            jitter_fraction: 0.5,
            permanent_codes: vec![204, 205, 400, 401, 403, 404, 405, 410],
        }
    }
}

impl SseReconnectPolicyBuilder {
    /// Set the base delay for the first retry.
    #[must_use]
    pub fn base_delay(mut self, delay: Duration) -> Self {
        self.base_delay = delay;
        self
    }

    /// Set the maximum delay cap for exponential backoff.
    #[must_use]
    pub fn max_delay(mut self, delay: Duration) -> Self {
        self.max_delay = delay;
        self
    }

    /// Set the total time budget for reconnection attempts.
    ///
    /// After this duration since the first successful connection,
    /// [`on_disconnect`](SseReconnectPolicy::on_disconnect) returns
    /// [`ReconnectDecision::GiveUp`].
    #[must_use]
    pub fn time_budget(mut self, budget: Duration) -> Self {
        self.time_budget = budget;
        self
    }

    /// Set the jitter fraction (0.0 to 1.0).
    ///
    /// A value of 0.5 selects a pseudorandom delay in `[delay * 0.5, delay]`.
    /// This spreads retry schedules without guaranteeing distinct delays or a
    /// particular statistical distribution. Fractions use 53-bit precision;
    /// reductions round downward, so tiny fractions may have no effect.
    /// Set to 0.0 to disable jitter. Out-of-range values are clamped; NaN also
    /// disables jitter rather than producing an immediate retry.
    #[must_use]
    pub fn jitter_fraction(mut self, fraction: f64) -> Self {
        self.jitter_fraction = if fraction.is_nan() {
            0.0
        } else {
            fraction.clamp(0.0, 1.0)
        };
        self
    }

    /// Set the HTTP status codes that are considered permanent failures.
    ///
    /// Defaults to `[204, 205, 400, 401, 403, 404, 405, 410]`.
    #[must_use]
    pub fn permanent_codes(mut self, codes: Vec<u16>) -> Self {
        self.permanent_codes = codes;
        self
    }

    /// Build the policy.
    #[must_use]
    pub fn build(self) -> SseReconnectPolicy {
        SseReconnectPolicy {
            base_delay: self.base_delay,
            max_delay: self.max_delay,
            time_budget: self.time_budget,
            jitter_fraction: self.jitter_fraction,
            permanent_codes: self.permanent_codes,
            retry_override: None,
            attempt: 0,
            first_connect: None,
            jitter: JitterSource::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn no_jitter_policy() -> SseReconnectPolicy {
        SseReconnectPolicy::builder()
            .base_delay(Duration::from_millis(100))
            .max_delay(Duration::from_secs(10))
            .time_budget(Duration::from_secs(60))
            .jitter_fraction(0.0)
            .build()
    }

    #[test]
    fn first_retry_uses_base_delay() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_millis(100));
            }
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn exponential_backoff() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        // attempt 0 → 100ms
        let d0 = match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => delay,
            other => panic!("expected Retry, got {other:?}"),
        };
        assert_eq!(d0, Duration::from_millis(100));

        // attempt 1 → 200ms
        let d1 = match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => delay,
            other => panic!("expected Retry, got {other:?}"),
        };
        assert_eq!(d1, Duration::from_millis(200));

        // attempt 2 → 400ms
        let d2 = match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => delay,
            other => panic!("expected Retry, got {other:?}"),
        };
        assert_eq!(d2, Duration::from_millis(400));
    }

    #[test]
    fn backoff_capped_at_max() {
        let mut policy = SseReconnectPolicy::builder()
            .base_delay(Duration::from_secs(1))
            .max_delay(Duration::from_secs(5))
            .time_budget(Duration::from_secs(600))
            .jitter_fraction(0.0)
            .build();

        let now = Instant::now();
        policy.on_connected(now);

        // Exhaust several attempts to hit cap
        for _ in 0..10 {
            policy.on_disconnect(None, now);
        }

        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_secs(5));
            }
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn permanent_failure_detected() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        match policy.on_disconnect(Some(401), now) {
            ReconnectDecision::PermanentFailure { status } => {
                assert_eq!(status, 401);
            }
            other => panic!("expected PermanentFailure, got {other:?}"),
        }
    }

    #[test]
    fn non_permanent_status_retries() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        match policy.on_disconnect(Some(500), now) {
            ReconnectDecision::Retry { .. } => {} // OK
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn redirects_retry_by_default() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        match policy.on_disconnect(Some(307), now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_millis(100));
            }
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn time_budget_exhausted() {
        let mut policy = SseReconnectPolicy::builder()
            .base_delay(Duration::from_millis(100))
            .time_budget(Duration::from_secs(10))
            .jitter_fraction(0.0)
            .build();

        let start = Instant::now();
        policy.on_connected(start);

        // Still within budget
        match policy.on_disconnect(None, start + Duration::from_secs(5)) {
            ReconnectDecision::Retry { .. } => {} // OK
            other => panic!("expected Retry, got {other:?}"),
        }

        // Budget exhausted
        match policy.on_disconnect(None, start + Duration::from_secs(10)) {
            ReconnectDecision::GiveUp { elapsed } => {
                assert_eq!(elapsed, Duration::from_secs(10));
            }
            other => panic!("expected GiveUp, got {other:?}"),
        }
    }

    #[test]
    fn retry_override_from_sse_field() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        policy.set_retry_ms(3000);

        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_millis(3000));
            }
            other => panic!("expected Retry, got {other:?}"),
        }

        // Override persists
        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_millis(3000));
            }
            other => panic!("expected Retry, got {other:?}"),
        }

        // Clear override
        policy.clear_retry_override();
        // Now back to exponential backoff (attempt 2 from previous calls)
        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                // Should be base * 2^attempt, not 3000
                assert_ne!(delay, Duration::from_millis(3000));
            }
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn untrusted_retry_override_is_clamped_to_configured_bounds() {
        let now = Instant::now();
        let mut policy = SseReconnectPolicy::builder()
            .base_delay(Duration::from_millis(100))
            .max_delay(Duration::from_secs(10))
            .jitter_fraction(0.0)
            .build();

        policy.set_retry_ms(0);
        assert_eq!(
            policy.on_disconnect(None, now),
            ReconnectDecision::Retry {
                delay: Duration::from_millis(100)
            }
        );

        policy.set_retry_ms(u64::MAX);
        assert_eq!(
            policy.on_disconnect(None, now),
            ReconnectDecision::Retry {
                delay: Duration::from_secs(10)
            }
        );
    }

    #[test]
    fn retry_delay_cannot_cross_the_remaining_time_budget() {
        let start = Instant::now();
        let mut policy = SseReconnectPolicy::builder()
            .base_delay(Duration::from_secs(10))
            .max_delay(Duration::from_secs(10))
            .time_budget(Duration::from_secs(12))
            .jitter_fraction(0.0)
            .build();
        policy.on_connected(start);

        assert_eq!(
            policy.on_disconnect(None, start + Duration::from_secs(11)),
            ReconnectDecision::Retry {
                delay: Duration::from_secs(1)
            }
        );
    }

    #[test]
    fn on_connected_resets_attempt_counter() {
        let mut policy = no_jitter_policy();
        let now = Instant::now();
        policy.on_connected(now);

        // Burn through a few attempts
        policy.on_disconnect(None, now); // attempt 0 → 100ms
        policy.on_disconnect(None, now); // attempt 1 → 200ms
        policy.on_disconnect(None, now); // attempt 2 → 400ms

        // Reconnect successfully
        policy.on_connected(now);

        // Next disconnect should start from base delay again
        match policy.on_disconnect(None, now) {
            ReconnectDecision::Retry { delay } => {
                assert_eq!(delay, Duration::from_millis(100));
            }
            other => panic!("expected Retry, got {other:?}"),
        }
    }

    #[test]
    fn independent_draws_control_real_retry_delays() {
        let now = Instant::now();
        for (draw, expected) in [
            (0, Duration::from_secs(1)),
            (1 << 63, Duration::from_millis(750)),
            (u64::MAX, Duration::from_nanos(500_000_001)),
        ] {
            let mut policy = SseReconnectPolicy::builder().build();
            assert_eq!(
                policy.on_disconnect_with_draw(None, now, |_| draw),
                ReconnectDecision::Retry { delay: expected }
            );

            policy.set_retry_ms(1000);
            assert_eq!(
                policy.on_disconnect_with_draw(None, now, |_| draw),
                ReconnectDecision::Retry { delay: expected }
            );
        }
    }

    #[test]
    fn zero_jitter_is_exact() {
        for delay in [Duration::ZERO, Duration::from_nanos(1), Duration::MAX] {
            assert_eq!(apply_jitter(delay, 0.0, u64::MAX), delay);
        }
        let mut policy = SseReconnectPolicy::builder().jitter_fraction(0.0).build();
        assert_eq!(
            policy.on_disconnect_with_draw(None, Instant::now(), |_| {
                panic!("disabled jitter must not draw")
            }),
            ReconnectDecision::Retry {
                delay: Duration::from_secs(1)
            }
        );
    }

    #[test]
    fn jitter_rounding_respects_bounds_even_at_duration_max() {
        for delay in [
            Duration::ZERO,
            Duration::from_nanos(1),
            Duration::from_nanos(3),
            Duration::from_millis(1001),
            Duration::MAX,
        ] {
            // Independent integer lower bounds for exactly representable
            // fractions: subtract no more than the specified reduction.
            for (fraction, numerator, denominator) in
                [(0.0, 0, 1), (0.25, 1, 4), (0.5, 1, 2), (1.0, 1, 1)]
            {
                let minimum = delay.as_nanos() - (delay.as_nanos() / denominator) * numerator;
                for draw in [0, 1 << 63, u64::MAX] {
                    let actual = apply_jitter(delay, fraction, draw);
                    assert!(actual.as_nanos() >= minimum);
                    assert!(actual <= delay);
                }
            }
        }
    }

    #[test]
    fn extreme_fraction_configuration_cannot_panic_or_force_nan_retry() {
        let now = Instant::now();
        for fraction in [f64::NAN, f64::NEG_INFINITY, f64::MIN_POSITIVE] {
            let mut policy = SseReconnectPolicy::builder()
                .base_delay(Duration::MAX)
                .max_delay(Duration::MAX)
                .jitter_fraction(fraction)
                .build();
            assert_eq!(
                policy.on_disconnect_with_draw(None, now, |_| u64::MAX),
                ReconnectDecision::Retry {
                    delay: Duration::MAX
                }
            );
        }
        let mut policy = SseReconnectPolicy::builder()
            .jitter_fraction(f64::INFINITY)
            .build();
        assert_eq!(
            policy.on_disconnect_with_draw(None, now, |_| 1 << 63),
            ReconnectDecision::Retry {
                delay: Duration::from_millis(500)
            }
        );
    }

    #[test]
    fn production_draws_advance_under_caps_overrides_and_reconnection() {
        let now = Instant::now();
        let mut policy = SseReconnectPolicy::builder()
            .base_delay(Duration::from_secs(1))
            .max_delay(Duration::from_secs(1))
            .build();
        // This clone is a test oracle for hash inputs, not a source reused by
        // production policy clones. No assertion depends on hash uniqueness.
        let oracle = policy.jitter.state.clone();
        for index in 0..5u64 {
            if index == 2 {
                policy.set_retry_ms(1000);
            }
            if index == 3 {
                policy.on_connected(now);
            }
            let expected = apply_jitter(Duration::from_secs(1), 0.5, oracle.hash_one(index));
            assert_eq!(
                policy.on_disconnect(None, now),
                ReconnectDecision::Retry { delay: expected }
            );
            assert_eq!(policy.jitter.draws, index + 1);
        }
    }

    #[test]
    fn jitter_draw_counter_wraps_without_panicking() {
        let mut source = JitterSource {
            draws: u64::MAX,
            ..JitterSource::default()
        };
        let oracle = source.state.clone();
        assert_eq!(source.next_draw(), oracle.hash_one(u64::MAX));
        assert_eq!(source.draws, 0);
        assert_eq!(source.next_draw(), oracle.hash_one(0u64));
        assert_eq!(source.draws, 1);
    }

    #[test]
    fn cloned_policy_preserves_policy_state_but_starts_fresh_jitter() {
        let now = Instant::now();
        let mut policy = SseReconnectPolicy::builder().build();
        policy.on_connected(now);
        policy.set_retry_ms(2000);
        policy.on_disconnect(None, now);
        let cloned = policy.clone();
        assert_eq!(policy.jitter.draws, 1);
        assert_eq!(cloned.jitter.draws, 0);
        assert_eq!(cloned.attempt, policy.attempt);
        assert_eq!(cloned.first_connect, policy.first_connect);
        assert_eq!(cloned.retry_override, policy.retry_override);
        assert_eq!(cloned.base_delay, policy.base_delay);
        assert_eq!(cloned.max_delay, policy.max_delay);
        assert_eq!(cloned.time_budget, policy.time_budget);
        assert_eq!(cloned.jitter_fraction, policy.jitter_fraction);
        assert_eq!(cloned.permanent_codes, policy.permanent_codes);
    }

    #[test]
    fn jittered_delay_still_obeys_remaining_budget() {
        let start = Instant::now();
        let mut policy = SseReconnectPolicy::builder()
            .time_budget(Duration::from_secs(2))
            .build();
        policy.on_connected(start);
        assert_eq!(
            policy.on_disconnect_with_draw(None, start + Duration::from_millis(1900), |_| {
                1 << 63
            }),
            ReconnectDecision::Retry {
                delay: Duration::from_millis(100)
            }
        );
    }

    #[test]
    fn terminal_decisions_do_not_draw_jitter() {
        let start = Instant::now();
        let mut policy = SseReconnectPolicy::builder().build();
        policy.on_connected(start);
        assert_eq!(
            policy.on_disconnect_with_draw(Some(401), start, |_| {
                panic!("permanent failure must not draw")
            }),
            ReconnectDecision::PermanentFailure { status: 401 }
        );
        assert_eq!(
            policy.on_disconnect_with_draw(None, start + Duration::from_secs(300), |_| {
                panic!("exhausted budget must not draw")
            }),
            ReconnectDecision::GiveUp {
                elapsed: Duration::from_secs(300)
            }
        );
    }

    #[test]
    fn custom_permanent_codes() {
        let mut policy = SseReconnectPolicy::builder()
            .permanent_codes(vec![418, 451])
            .jitter_fraction(0.0)
            .build();

        let now = Instant::now();
        policy.on_connected(now);

        // 401 is NOT permanent in this config
        match policy.on_disconnect(Some(401), now) {
            ReconnectDecision::Retry { .. } => {}
            other => panic!("expected Retry, got {other:?}"),
        }

        // 418 IS permanent
        match policy.on_disconnect(Some(418), now) {
            ReconnectDecision::PermanentFailure { status } => {
                assert_eq!(status, 418);
            }
            other => panic!("expected PermanentFailure, got {other:?}"),
        }
    }

    #[test]
    fn no_budget_tracking_before_first_connect() {
        let mut policy = SseReconnectPolicy::builder()
            .time_budget(Duration::from_secs(1))
            .jitter_fraction(0.0)
            .build();

        // No on_connected call — budget hasn't started.
        let now = Instant::now();
        match policy.on_disconnect(None, now + Duration::from_secs(100)) {
            ReconnectDecision::Retry { .. } => {} // OK — no budget clock started
            other => panic!("expected Retry, got {other:?}"),
        }
    }
}
