use crate::sanitize::error::SanitizeError;
use std::fmt;
use std::ops::Range;

use memchr::{memchr, memchr2};

const DEFAULT_MAX_NESTING_DEPTH: usize = 512;

#[derive(Debug, Clone, Copy)]
struct FencedBlock<'a> {
    language: &'a str,
    content: &'a str,
}

#[derive(Debug, Clone, Copy)]
struct FenceLine<'a> {
    line_start: usize,
    marker_start: usize,
    after_line: usize,
    tick_count: usize,
    language: &'a str,
}

/// Fence-line discovery advances independently of the lexical cursor. A line
/// skipped by a string or comment is consumed without changing fence state.
struct FenceLines<'a> {
    raw: &'a str,
    cursor: usize,
}

impl<'a> Iterator for FenceLines<'a> {
    type Item = FenceLine<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.cursor < self.raw.len() {
            let (line_start, line_end, after_line) = line_bounds(self.raw, self.cursor);
            self.cursor = after_line;
            let line = &self.raw[line_start..line_end];
            if let Some((tick_count, language)) = parse_opening_fence_line(line) {
                return Some(FenceLine {
                    line_start,
                    marker_start: line_start + line.len()
                        - line.trim_start_matches([' ', '\t']).len(),
                    after_line,
                    tick_count,
                    language,
                });
            }
        }
        None
    }
}

#[derive(Debug, Clone, Copy)]
struct OpenFence {
    tick_count: usize,
    content_start: usize,
    /// Set only if the lexical scan reaches the start of the body outside a
    /// string or comment. Header text cannot lend its context to the body.
    top_level: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BalanceScan {
    NotFound,
    Complete { start: usize, end: usize },
    Mismatched,
    Incomplete(IncompleteJsonReason),
}

/// Reason why JSON detection concluded the input is incomplete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum IncompleteJsonReason {
    /// The scan ended while still inside a string literal.
    UnclosedString,
    /// The scan ended with unmatched `{`/`[` delimiters.
    UnclosedDelimiters,
}

impl fmt::Display for IncompleteJsonReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnclosedString => f.write_str("unclosed string"),
            Self::UnclosedDelimiters => f.write_str("unclosed delimiters"),
        }
    }
}

/// Error returned when JSON appears syntactically incomplete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("incomplete JSON: {reason}")]
#[non_exhaustive]
pub struct IncompleteJsonError {
    /// Specific incompleteness reason.
    pub reason: IncompleteJsonReason,
}

// ---------------------------------------------------------------------------
// Shared linear lexical engine
// ---------------------------------------------------------------------------

/// A balanced `{...}` or `[...]` region located in the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Region {
    start: usize,
    /// Exclusive end offset.
    end: usize,
    /// Whether nothing was still open when this region closed.
    top_level: bool,
}

/// Result of one lexical pass over the input.
#[derive(Debug, Default)]
struct ScanOutcome {
    /// Maximal balanced regions that closed at top level, in appearance order.
    ///
    /// These are complete JSON values in their own right.
    regions: Vec<Region>,
    /// Complete regions that were nested inside a delimiter which never closed.
    ///
    /// Structurally these are valid JSON, but they are fragments of something
    /// truncated rather than values the model meant to emit, so they are only
    /// included when the caller opts into salvage, before type validation.
    /// Keeping them separate is what lets a stray `{` in prose be
    /// recovered from without silently returning the `args` array of a
    /// truncated object.
    salvage: Vec<Region>,
    /// Scalar proposals in source order, including a whole-input scalar.
    scalars: Vec<Region>,
    /// Fence bodies whose markers were outside strings and comments.
    fences: Vec<Range<usize>>,
    /// Why the pass ended without closing everything, if that happened.
    incomplete: Option<IncompleteJsonReason>,
    /// Whether a delimiter closed against the wrong opener.
    mismatched: bool,
    depth_exceeded: bool,
    #[cfg(test)]
    fence_visits: usize,
    #[cfg(test)]
    containment_visits: usize,
}

/// Scan `text` once, recording every balanced region.
///
/// This replaces the previous restart-based approach, which rescanned from each
/// successive opener and aborted at the first opener that never closed. That
/// abort meant a stray `{` in prose hid a perfectly good object appearing later
/// in the same input.
///
/// Regions are recorded whenever a delimiter closes, at any depth, so an object
/// nested inside a never-closed opener is still found. Only maximal regions —
/// those not contained in another region — are returned.
///
/// The scan is comment-aware: `//` and `/* */` are skipped, so a brace inside a
/// comment cannot terminate a candidate. Normalization already stripped
/// comments, so extraction ignoring them was an inconsistency between the two
/// stages of the same pipeline.
fn scan_regions(text: &str, max_depth: usize, single_quotes: bool) -> ScanOutcome {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut outcome = ScanOutcome::default();
    // Open delimiters as (byte, start offset).
    let mut stack: Vec<(u8, usize)> = Vec::with_capacity(16);
    let mut fence_lines = FenceLines {
        raw: text,
        cursor: 0,
    }
    .peekable();
    let mut open_fence: Option<OpenFence> = None;
    let mut i = 0usize;

    // RFC 8259 permits a scalar occupying the whole trimmed input. This does
    // not tokenize prose, and precedes any fenced proposals in source order.
    let trimmed = text.trim_start_matches('\u{feff}').trim();
    if looks_like_json_scalar(trimmed) {
        let start = trimmed.as_ptr() as usize - text.as_ptr() as usize;
        outcome.scalars.push(Region {
            start,
            end: start + trimmed.len(),
            top_level: true,
        });
    }

    while i < len {
        if let Some(fence) = &mut open_fence {
            if fence.top_level.is_none() && i == fence.content_start {
                fence.top_level = Some(stack.is_empty());
            }
        }
        // Each marker is visited at most once, including markers skipped by
        // lexical jumps. No fence rescans its prefix or walks the open stack.
        while fence_lines.peek().is_some_and(|line| line.marker_start < i) {
            fence_lines.next();
            #[cfg(test)]
            {
                outcome.fence_visits += 1;
            }
        }
        if let Some(line) = fence_lines.next_if(|line| line.marker_start == i) {
            #[cfg(test)]
            {
                outcome.fence_visits += 1;
            }
            match open_fence {
                Some(fence) if line.tick_count >= fence.tick_count && line.language.is_empty() => {
                    record_fence(text, fence, line.line_start, &mut outcome);
                    open_fence = None;
                }
                None => {
                    open_fence = Some(OpenFence {
                        tick_count: line.tick_count,
                        content_start: line.after_line,
                        top_level: None,
                    });
                }
                Some(_) => {}
            }
        }
        match bytes[i] {
            quote if quote == b'"' || (single_quotes && quote == b'\'' && !stack.is_empty()) => {
                match skip_string(bytes, i) {
                    Some(next) => i = next,
                    None => {
                        outcome.incomplete = Some(IncompleteJsonReason::UnclosedString);
                        break;
                    }
                }
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'/' => {
                i = match memchr2(b'\r', b'\n', &bytes[i..]) {
                    Some(offset) => i + offset + 1,
                    None => len,
                };
            }
            b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                i = match find_block_comment_end(bytes, i + 2) {
                    Some(next) => next,
                    None => len,
                };
            }
            open @ (b'{' | b'[') => {
                if stack.len() >= max_depth {
                    outcome.depth_exceeded = true;
                    outcome.incomplete = Some(IncompleteJsonReason::UnclosedDelimiters);
                    break;
                }
                stack.push((open, i));
                i += 1;
            }
            close @ (b'}' | b']') => {
                let expected = if close == b'}' { b'{' } else { b'[' };
                match stack.last() {
                    Some((open, start)) if *open == expected => {
                        let start = *start;
                        stack.pop();
                        outcome.regions.push(Region {
                            start,
                            end: i + 1,
                            top_level: stack.is_empty(),
                        });
                    }
                    Some(_) => {
                        // Closed against the wrong opener: this nesting is
                        // broken, so abandon it and keep scanning for a later
                        // well-formed value rather than giving up entirely.
                        outcome.mismatched = true;
                        stack.clear();
                    }
                    None => {
                        // A stray closer with nothing open; ignore it.
                        outcome.mismatched = true;
                    }
                }
                i += 1;
            }
            _ => i += 1,
        }
    }

    if outcome.incomplete.is_none() && !stack.is_empty() {
        outcome.incomplete = Some(IncompleteJsonReason::UnclosedDelimiters);
    }
    if let Some(fence) = open_fence {
        record_fence(text, fence, len, &mut outcome);
    }

    let (top_level, nested): (Vec<Region>, Vec<Region>) = outcome
        .regions
        .into_iter()
        .partition(|region| region.top_level);

    outcome.regions = maximal_regions(top_level);
    // A nested region contained in a top-level one is not salvage; it is just
    // an inner value the caller already has.
    let nested = maximal_regions(nested);
    // Both lists are disjoint and ordered by start. Advance through the roots
    // once; restarting a search for every nested region makes repeated `[[]]`
    // inputs quadratic before even the ambiguity rejection can run.
    let mut roots = outcome.regions.iter().peekable();
    outcome.salvage = nested
        .into_iter()
        .filter(|region| {
            while roots.peek().is_some_and(|top| top.end <= region.start) {
                roots.next();
            }
            !roots
                .peek()
                .is_some_and(|top| top.start <= region.start && region.end <= top.end)
        })
        .collect();

    // A fenced scalar inside a completed container belongs to that proposal,
    // even when the container itself is nested salvage. The two structural
    // classes and the scalar list are already ordered, so containment is one
    // forward merge, not a search through every container for every fence.
    #[cfg(test)]
    let mut containment_visits = 0;
    {
        let mut containers = regions_in_source_order(&outcome.regions, &outcome.salvage).peekable();
        outcome.scalars.retain(|scalar| loop {
            #[cfg(test)]
            {
                containment_visits += 1;
            }
            let Some(outer) = containers.peek() else {
                return true;
            };
            if outer.end > scalar.start {
                return !(outer.start <= scalar.start && scalar.end <= outer.end);
            }
            containers.next();
        });
    }
    #[cfg(test)]
    {
        outcome.containment_visits = containment_visits;
    }
    outcome
}

fn record_fence(text: &str, fence: OpenFence, end: usize, outcome: &mut ScanOutcome) {
    outcome.fences.push(fence.content_start..end);
    let Some(top_level) = fence.top_level else {
        return;
    };
    let trimmed = text[fence.content_start..end].trim();
    if looks_like_json_scalar(trimmed) {
        let start = trimmed.as_ptr() as usize - text.as_ptr() as usize;
        outcome.scalars.push(Region {
            start,
            end: start + trimmed.len(),
            top_level,
        });
    }
}

/// Merge two source-ordered region lists without sorting or copying regions.
fn regions_in_source_order<'a>(
    left: &'a [Region],
    right: &'a [Region],
) -> impl Iterator<Item = &'a Region> {
    let mut left = left.iter().peekable();
    let mut right = right.iter().peekable();
    std::iter::from_fn(move || match (left.peek(), right.peek()) {
        (Some(a), Some(b)) if a.start <= b.start => left.next(),
        (Some(_), Some(_)) => right.next(),
        (Some(_), None) => left.next(),
        (None, _) => right.next(),
    })
}

/// Advance past a string literal beginning at the quote at `start`.
///
/// Returns the offset just past the closing quote, or `None` if the string is
/// unterminated.
fn skip_string(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start + 1;
    while i < bytes.len() {
        let offset = memchr2(bytes[start], b'\\', &bytes[i..])?;
        match bytes[i + offset] {
            quote if quote == bytes[start] => return Some(i + offset + 1),
            // Skip the backslash and whatever it escapes.
            _ => i += offset + 2,
        }
    }
    None
}

/// Offset just past the `*/` closing a block comment opened before `start`.
fn find_block_comment_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    while i + 1 < bytes.len() {
        let star = i + memchr(b'*', &bytes[i..])?;
        if star + 1 < bytes.len() && bytes[star + 1] == b'/' {
            return Some(star + 2);
        }
        i = star + 1;
    }
    None
}

/// Reduce recorded regions to those not contained in another region.
///
/// Regions are recorded as delimiters close, so an inner region is recorded
/// before its parent. Walking that order backwards visits each parent before
/// its children. Because balanced delimiter ranges are either nested or
/// disjoint, one source boundary is enough to discard children in linear time.
///
/// Sorting these ranges used to make inputs containing hundreds of thousands
/// of tiny candidates super-linear despite being below the raw-input ceiling.
fn maximal_regions(regions: Vec<Region>) -> Vec<Region> {
    if regions.len() <= 1 {
        return regions;
    }
    let mut kept_reversed: Vec<Region> = Vec::with_capacity(regions.len());
    let mut next_outer_start = usize::MAX;
    for region in regions.into_iter().rev() {
        if region.end <= next_outer_start {
            next_outer_start = region.start;
            kept_reversed.push(region);
        }
    }
    kept_reversed.reverse();
    kept_reversed
}

/// Whether `text` could be a JSON scalar literal.
fn looks_like_json_scalar(text: &str) -> bool {
    let Some(first) = text.as_bytes().first() else {
        return false;
    };
    match first {
        b'"' => text.len() >= 2 && text.ends_with('"'),
        // A numeric-looking prose prefix is not a whole-input scalar. Keep
        // malformed numeric tokens eligible for a syntax rejection, but do not
        // let a heading such as `1. Answer: {}` overlap a structural candidate.
        b'-' | b'0'..=b'9' => text.bytes().all(|b| {
            matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' | b'x' | b'X' | b'+' | b'-' | b'.')
        }),
        b't' => text == "true",
        b'f' => text == "false",
        b'n' => text == "null",
        _ => false,
    }
}

/// Extract a heuristic JSON fragment from raw LLM output.
///
/// This low-level discovery helper can return a balanced nested fragment from
/// an incomplete outer value, without recovery opt-in or an acceptance report.
/// It does not validate syntax, resolve ambiguity under ParseConfig, or establish
/// a completed model value. Use [`crate::parse_with_report`] for policy-bearing
/// acceptance with explicit recovery controls.
pub fn extract_candidate(raw: &str) -> Result<&str, SanitizeError> {
    extract_candidate_inner(raw, DEFAULT_MAX_NESTING_DEPTH)
}

pub(crate) fn extract_candidate_inner(raw: &str, max_depth: usize) -> Result<&str, SanitizeError> {
    // A json-tagged fence is an explicit signal of intent, so it still wins
    // over an earlier bare object. This is a documented preference, unlike the
    // ordering of `extract_all_candidates`, which must follow appearance.
    if let Some(candidate) = extract_from_fenced_blocks(raw, max_depth) {
        return Ok(candidate);
    }

    let outcome = scan_regions(raw, max_depth, false);
    match outcome.regions.first().or(outcome.salvage.first()) {
        Some(region) => Ok(&raw[region.start..region.end]),
        None if outcome.incomplete.is_some() || outcome.mismatched => {
            Err(SanitizeError::ExtractionFailed)
        }
        None => Err(SanitizeError::NoJsonFound),
    }
}

/// Extract the last heuristic JSON fragment from raw LLM output.
///
/// Like [`extract_candidate`], this may return nested salvage from incomplete
/// input without opt-in or evidence. A fragment is not an accepted final value;
/// use [`crate::parse_with_report`] for candidate selection and recovery policy.
pub fn extract_last_candidate(raw: &str) -> Result<&str, SanitizeError> {
    extract_last_candidate_inner(raw, DEFAULT_MAX_NESTING_DEPTH)
}

pub(crate) fn extract_last_candidate_inner(
    raw: &str,
    max_depth: usize,
) -> Result<&str, SanitizeError> {
    // Strictly the last candidate by position. Previously fenced blocks were
    // considered first, so `Last` could return an earlier fence in preference
    // to later unfenced JSON.
    let outcome = scan_regions(raw, max_depth, false);
    match outcome
        .regions
        .last()
        .into_iter()
        .chain(outcome.salvage.last())
        .max_by_key(|region| region.start)
    {
        Some(region) => Ok(&raw[region.start..region.end]),
        None if outcome.incomplete.is_some() || outcome.mismatched => {
            Err(SanitizeError::ExtractionFailed)
        }
        None => Err(SanitizeError::NoJsonFound),
    }
}

/// Extract all heuristic JSON fragments from raw LLM output.
///
/// Includes nested salvage from incomplete input without opt-in or a report.
/// These fragments are not syntax-validated or accepted under ParseConfig.
/// Use [`crate::parse_with_report`] for the policy-bearing acceptance boundary.
///
/// Returns structural candidates in order of appearance, whether fenced,
/// unfenced, or nested salvage. Scalar discovery belongs to the parsing API.
///
/// A candidate already reported from inside a fence is not reported a second
/// time by the unfenced scan. Two candidates that happen to have identical
/// text but sit at different positions are both returned.
pub fn extract_all_candidates(raw: &str) -> Vec<&str> {
    extract_all_candidates_inner(raw, DEFAULT_MAX_NESTING_DEPTH)
}

/// Candidates grouped by recovery policy, each group in source order.
/// The caller applies recovery policy before selection and type validation.
pub(crate) fn candidates_in_preference_order(
    raw: &str,
    max_depth: usize,
    single_quotes: bool,
) -> CandidateSet<'_> {
    let outcome = scan_regions(raw, max_depth, single_quotes);
    let (top_level_scalars, nested_scalars): (Vec<Region>, Vec<Region>) = outcome
        .scalars
        .into_iter()
        .partition(|region| region.top_level);
    let slice = |region: &Region| &raw[region.start..region.end];
    CandidateSet {
        top_level: regions_in_source_order(&outcome.regions, &top_level_scalars)
            .map(slice)
            .collect(),
        salvage: regions_in_source_order(&outcome.salvage, &nested_scalars)
            .map(slice)
            .collect(),
        fenced: outcome
            .fences
            .into_iter()
            .map(|range| &raw[range])
            .collect(),
        incomplete: outcome.incomplete,
        mismatched: outcome.mismatched,
        depth_exceeded: outcome.depth_exceeded,
    }
}

/// Candidates found in one pass, split by how trustworthy they are.
pub(crate) struct CandidateSet<'a> {
    /// Complete JSON values at top level.
    pub(crate) top_level: Vec<&'a str>,
    /// Complete values nested inside a delimiter that never closed.
    pub(crate) salvage: Vec<&'a str>,
    /// Contextual fence bodies, retained for selected-source evidence.
    fenced: Vec<&'a str>,
    /// Why the scan ended with something still open, if it did.
    pub(crate) incomplete: Option<IncompleteJsonReason>,
    /// Whether a delimiter closed against the wrong opener.
    pub(crate) mismatched: bool,
    /// A resource limit, never repairable incompleteness.
    pub(crate) depth_exceeded: bool,
}

impl CandidateSet<'_> {
    pub(crate) fn is_from_fence(&self, candidate: &str) -> bool {
        let start = candidate.as_ptr() as usize;
        let end = start + candidate.len();
        self.fenced.iter().any(|body| {
            let body_start = body.as_ptr() as usize;
            body_start <= start && end <= body_start + body.len()
        })
    }
}

pub(crate) fn extract_all_candidates_inner(raw: &str, max_depth: usize) -> Vec<&str> {
    let outcome = scan_regions(raw, max_depth, false);
    regions_in_source_order(&outcome.regions, &outcome.salvage)
        .map(|region| &raw[region.start..region.end])
        .collect()
}

/// Best-effort repair of truncated JSON by closing open delimiters and strings.
///
/// This is useful for partially-streamed tool-call arguments. The repaired
/// output is syntactically valid JSON but **may be semantically incomplete** —
/// for example, `{"key": "truncated` becomes `{"key": "truncated"}`, which
/// parses successfully but has lost the original value.
///
/// **Do not treat repaired output as a final value.** Use this function for
/// streaming buffering only; discard or re-validate repaired results once the
/// stream is complete.
///
/// Returns `None` if the input doesn't start with a JSON delimiter or if
/// there is nothing to repair (i.e., it's already complete).
///
/// Repair handles:
/// - Open strings closed with `"`
/// - Truncated `\uXX` escape sequences padded to `\uXX00` (4 hex digits)
/// - Truncated `\` at end of string completed as `\\` (escaped backslash)
/// - Mid-number truncation (`1.5e+`, `1.`, `1e`) truncated back to last
///   valid number position
/// - Unclosed `{`/`[` delimiters closed in LIFO order
#[must_use]
pub fn repair_truncated_json(input: &str) -> Option<String> {
    let trimmed = input.trim();

    // Only *truncated* input can be repaired. Input that is malformed — a
    // delimiter closed against the wrong opener, as in `{]` — is not missing a
    // suffix, and closing the outstanding openers produced output such as
    // `{]}` that does not parse, contradicting this function's contract.
    let outcome = scan_regions(trimmed, DEFAULT_MAX_NESTING_DEPTH, false);
    if outcome.mismatched {
        return None;
    }
    if !starts_with_json_delimiter(trimmed) {
        return None;
    }

    // Check whether it's already complete
    if is_json_complete(trimmed) {
        return None;
    }

    let mut output = String::with_capacity(trimmed.len() + 16);
    let mut stack: Vec<char> = Vec::with_capacity(16);
    let mut in_string = false;
    let mut escape = false;
    // Count hex digits seen after \u while inside a string escape.
    let mut unicode_hex_count: u8 = 0;
    let mut in_unicode_escape = false;

    for ch in trimmed.chars() {
        if escape {
            output.push(ch);
            if ch == 'u' {
                in_unicode_escape = true;
                unicode_hex_count = 0;
            }
            escape = false;
            continue;
        }

        if in_unicode_escape {
            if ch.is_ascii_hexdigit() && unicode_hex_count < 4 {
                output.push(ch);
                unicode_hex_count += 1;
                if unicode_hex_count == 4 {
                    in_unicode_escape = false;
                }
                continue;
            }
            // Non-hex or already 4 digits — end unicode escape tracking.
            in_unicode_escape = false;
            // Fall through to normal in_string handling.
        }

        if in_string {
            match ch {
                '\\' => {
                    output.push(ch);
                    escape = true;
                }
                '"' => {
                    output.push(ch);
                    in_string = false;
                }
                _ => output.push(ch),
            }
            continue;
        }

        match ch {
            '"' => {
                output.push(ch);
                in_string = true;
            }
            '{' | '[' => {
                output.push(ch);
                stack.push(ch);
            }
            '}' if stack.last() == Some(&'{') => {
                output.push(ch);
                stack.pop();
            }
            ']' if stack.last() == Some(&'[') => {
                output.push(ch);
                stack.pop();
            }
            _ => output.push(ch),
        }
    }

    // ── Fix truncated string content ──────────────────────────────────

    if in_string {
        if escape {
            // Ended with a lone `\` — complete as escaped backslash.
            output.push('\\');
        }
        if in_unicode_escape && unicode_hex_count < 4 {
            // Pad truncated \uXX with zeroes → \uXX00
            for _ in 0..(4 - unicode_hex_count) {
                output.push('0');
            }
        }
        output.push('"');
    }

    // ── Fix truncated number at end of output ─────────────────────────
    // If the output ends with a truncated number literal outside a string,
    // trim it back to a valid position.
    // Examples: "1.5e+" → "1.5", "1." → "1", "1e" → "1", "-" → ""
    if !in_string {
        trim_truncated_number(&mut output);
    }

    // Close open delimiters in reverse order
    while let Some(opener) = stack.pop() {
        match opener {
            '{' => output.push('}'),
            '[' => output.push(']'),
            _ => {}
        }
    }

    // This function documents that its output is syntactically valid JSON, so
    // verify that rather than trust the repair walk to have covered every case.
    // It previously returned values such as `{]}` and `{"a":[}]}`, neither of
    // which parses.
    if serde_json::from_str::<serde_json::Value>(&output).is_err() {
        return None;
    }

    Some(output)
}

/// Trim a truncated JSON number literal at the end of `output`.
///
/// Scans backwards from the end to find the extent of the number literal,
/// then checks if it's valid. If truncated (ends with `.`, `e`, `E`, `+`,
/// `-`, or is just `-`), truncates back to the last valid position.
fn trim_truncated_number(output: &mut String) {
    let bytes = output.as_bytes();
    if bytes.is_empty() {
        return;
    }

    // Walk backwards to find where the number starts.
    let mut num_start = bytes.len();
    while num_start > 0 {
        let b = bytes[num_start - 1];
        if b.is_ascii_digit() || b == b'.' || b == b'e' || b == b'E' || b == b'+' || b == b'-' {
            num_start -= 1;
        } else {
            break;
        }
    }

    // Nothing that looks like a number suffix at the end
    if num_start == bytes.len() {
        return;
    }

    let num_slice = &bytes[num_start..];
    // Must start with a digit or minus to be a JSON number
    if !matches!(num_slice.first(), Some(b'0'..=b'9') | Some(b'-')) {
        return;
    }

    // Check if the number literal as-is would be valid JSON.
    // We use a quick structural check rather than a full parse:
    // A number is truncated if it ends with '.', 'e', 'E', '+', or '-'.
    let last = bytes[bytes.len() - 1];
    if !matches!(last, b'.' | b'e' | b'E' | b'+' | b'-') {
        return; // Ends with a digit — valid number.
    }

    // Truncate backwards until we hit a digit or the number disappears.
    let mut trim_to = bytes.len() - 1;
    while trim_to > num_start {
        let b = bytes[trim_to - 1];
        if b.is_ascii_digit() {
            break;
        }
        trim_to -= 1;
    }

    if trim_to <= num_start {
        // The entire "number" was a sign and an incomplete exponent
        // (e.g. "-e+"). Remove it entirely.
        output.truncate(num_start);
    } else {
        output.truncate(trim_to);
    }
}

/// Return `true` when a JSON object/array in the candidate has balanced delimiters.
#[must_use]
pub fn is_json_complete(candidate: &str) -> bool {
    matches!(
        find_balanced_json(candidate, DEFAULT_MAX_NESTING_DEPTH),
        BalanceScan::Complete { .. }
    )
}

/// Return the incompleteness reason for a candidate JSON payload, if any.
#[must_use]
pub fn find_incomplete_reason(candidate: &str) -> Option<IncompleteJsonReason> {
    match find_balanced_json(candidate, DEFAULT_MAX_NESTING_DEPTH) {
        BalanceScan::Incomplete(reason) => Some(reason),
        _ => None,
    }
}

/// Returns `true` if `candidate` (a slice of `raw`) came from inside a
/// markdown fenced code block.
///
/// This is a cheap pointer-range check when `candidate` is a sub-slice of
/// `raw`; otherwise falls back to checking whether any fenced block contains
/// the candidate text.
#[must_use]
pub fn candidate_is_from_fence(raw: &str, candidate: &str) -> bool {
    let blocks = collect_fenced_blocks(raw);
    let cand_start = candidate.as_ptr() as usize;
    let cand_end = cand_start + candidate.len();
    let raw_start = raw.as_ptr() as usize;
    let raw_end = raw_start + raw.len();

    // If candidate is a sub-slice of raw, use pointer arithmetic.
    if cand_start >= raw_start && cand_end <= raw_end {
        for block in &blocks {
            let blk_start = block.content.as_ptr() as usize;
            let blk_end = blk_start + block.content.len();
            if cand_start >= blk_start && cand_end <= blk_end {
                return true;
            }
        }
        return false;
    }

    // Fallback: content comparison (e.g. if candidate was copied).
    for block in &blocks {
        if block.content.contains(candidate) {
            return true;
        }
    }
    false
}

pub(crate) fn extract_from_fenced_blocks(raw: &str, max_depth: usize) -> Option<&str> {
    let blocks = collect_fenced_blocks(raw);

    for prefer_json in [true, false] {
        for block in &blocks {
            if contains_json_language(block.language) != prefer_json {
                continue;
            }

            let trimmed = block.content.trim();
            if !starts_with_json_delimiter(trimmed) {
                continue;
            }

            if let BalanceScan::Complete { start: 0, end } =
                scan_balanced_from(trimmed, 0, max_depth)
            {
                return Some(&trimmed[..=end]);
            }
        }
    }

    None
}

#[inline]
fn contains_json_language(language: &str) -> bool {
    // Match "json" as a whole token to avoid false-positives from tags like
    // "jsonpath" or "jsonlines". Split on any non-alphanumeric char so that
    // "json,shell" and "json-schema" still match on the "json" token.
    language
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token == "json")
}

#[inline]
fn starts_with_json_delimiter(text: &str) -> bool {
    matches!(text.as_bytes().first(), Some(b'{') | Some(b'['))
}

#[inline]
fn find_balanced_json(text: &str, max_depth: usize) -> BalanceScan {
    let bytes = text.as_bytes();
    let start = match memchr2(b'{', b'[', bytes) {
        Some(pos) => pos,
        None => return BalanceScan::NotFound,
    };

    scan_balanced_from(text, start, max_depth)
}

fn scan_balanced_from(text: &str, start: usize, max_depth: usize) -> BalanceScan {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut stack: Vec<u8> = Vec::with_capacity(16);
    let mut in_string = false;
    let mut i = start;

    while i < len {
        if in_string {
            // SIMD-accelerated string skip: jump to next quote or backslash.
            match memchr2(b'"', b'\\', &bytes[i..]) {
                Some(offset) => match bytes[i + offset] {
                    b'"' => {
                        in_string = false;
                        i += offset + 1;
                    }
                    b'\\' => {
                        // Skip backslash + escaped character.
                        i += offset + 2;
                    }
                    _ => unreachable!(),
                },
                None => {
                    return BalanceScan::Incomplete(IncompleteJsonReason::UnclosedString);
                }
            }
            continue;
        }

        match bytes[i] {
            b'"' => {
                in_string = true;
                i += 1;
            }
            b'{' | b'[' => {
                stack.push(bytes[i]);
                if stack.len() > max_depth {
                    return BalanceScan::Incomplete(IncompleteJsonReason::UnclosedDelimiters);
                }
                i += 1;
            }
            b'}' if stack.last() == Some(&b'{') => {
                stack.pop();
                if stack.is_empty() {
                    return BalanceScan::Complete { start, end: i };
                }
                i += 1;
            }
            b']' if stack.last() == Some(&b'[') => {
                stack.pop();
                if stack.is_empty() {
                    return BalanceScan::Complete { start, end: i };
                }
                i += 1;
            }
            b'}' | b']' => return BalanceScan::Mismatched,
            _ => i += 1,
        }
    }

    if in_string {
        BalanceScan::Incomplete(IncompleteJsonReason::UnclosedString)
    } else if !stack.is_empty() {
        BalanceScan::Incomplete(IncompleteJsonReason::UnclosedDelimiters)
    } else {
        // Scanned entire input with no delimiters found.
        BalanceScan::NotFound
    }
}

/// Collect fenced code blocks in a single forward pass.
///
/// Each line is examined exactly once. The previous implementation restarted an
/// inner scan to end-of-input for every opening fence and then advanced the
/// outer cursor by a single line, so `n` unclosed fences cost O(n^2): 127 KiB
/// of them took 592 ms, and the 2 MiB default input cap allowed minutes of CPU.
///
/// An unclosed fence yields a block running to end of input, matching
/// CommonMark and making truncated model output usable rather than invisible.
fn collect_fenced_blocks(raw: &str) -> Vec<FencedBlock<'_>> {
    let mut blocks = Vec::new();
    let mut cursor = 0;
    // The fence currently open, as (tick count, language, content start).
    let mut open: Option<(usize, &str, usize)> = None;

    while cursor < raw.len() {
        let (line_start, line_end, after_line) = line_bounds(raw, cursor);
        let line = &raw[line_start..line_end];

        match open {
            None => {
                if let Some((tick_count, language)) = parse_opening_fence_line(line) {
                    open = Some((tick_count, language, after_line));
                }
            }
            Some((tick_count, language, content_start)) => {
                if is_closing_fence_line(line, tick_count) {
                    blocks.push(FencedBlock {
                        language,
                        content: &raw[content_start..line_start],
                    });
                    open = None;
                }
            }
        }

        cursor = after_line;
    }

    if let Some((_, language, content_start)) = open {
        if content_start <= raw.len() {
            blocks.push(FencedBlock {
                language,
                content: &raw[content_start..],
            });
        }
    }

    blocks
}

#[inline]
fn parse_opening_fence_line(line: &str) -> Option<(usize, &str)> {
    let trimmed = line.trim_start_matches([' ', '\t']);
    let tick_count = trimmed.bytes().take_while(|byte| *byte == b'`').count();
    if tick_count < 3 {
        return None;
    }

    let language = trimmed[tick_count..].trim_matches([' ', '\t', '\r']);
    Some((tick_count, language))
}

#[inline]
fn is_closing_fence_line(line: &str, opening_tick_count: usize) -> bool {
    let trimmed = line.trim_start_matches([' ', '\t']);
    let tick_count = trimmed.bytes().take_while(|byte| *byte == b'`').count();
    if tick_count < opening_tick_count {
        return false;
    }

    trimmed[tick_count..]
        .trim_matches([' ', '\t', '\r'])
        .is_empty()
}

#[inline]
fn line_bounds(raw: &str, start: usize) -> (usize, usize, usize) {
    let bytes = raw.as_bytes();
    let end = memchr2(b'\r', b'\n', &bytes[start..]).map_or(bytes.len(), |offset| start + offset);
    let after_line = if bytes.get(end) == Some(&b'\r') && bytes.get(end + 1) == Some(&b'\n') {
        end + 2
    } else if end < bytes.len() {
        end + 1
    } else {
        end
    };
    (start, end, after_line)
}

#[cfg(test)]
mod tests {
    use super::{
        extract_all_candidates, extract_candidate, extract_last_candidate, find_incomplete_reason,
        is_json_complete, repair_truncated_json, scan_regions, IncompleteJsonReason,
    };

    #[test]
    fn contextual_fence_and_containment_visits_are_linear_in_source_events() {
        // Each unit has five markers (one hidden in a comment), two scalar
        // bodies and one completed container. Work must not multiply by the
        // number of fences, earlier containers, or outstanding delimiters.
        let unit = "/*\n```\n*/\n[\n```\n1\n```\n]\n```\n2\n```\n";
        for ending in ["\n", "\r", "\r\n"] {
            let unit = unit.replace('\n', ending);
            for repeats in [1, 16, 256] {
                for depth in [0, 8, 64] {
                    let raw = format!("{}{}{}", "[".repeat(depth), ending, unit.repeat(repeats));
                    let found = scan_regions(&raw, depth + 1, false);
                    assert!(!found.depth_exceeded);
                    assert_eq!(found.fence_visits, 5 * repeats);
                    assert!(found.containment_visits <= 3 * repeats + 1);
                    assert_eq!(found.scalars.len(), repeats);
                    assert!(found
                        .scalars
                        .iter()
                        .all(|scalar| scalar.top_level == (depth == 0)));
                }
            }
        }
    }

    #[test]
    fn prefers_json_fence() {
        let raw = "```python\nexample = {\"a\": 1}\n```\n\n```json\n{\"real\": true}\n```";
        let candidate = extract_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"real\": true}");
    }

    #[test]
    fn extracts_first_balanced_json_without_fences() {
        let raw = "{\"tool\":\"analyze\"}\n\nHere\n{\"tool\":\"example\"}";
        let candidate = extract_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"tool\":\"analyze\"}");
    }

    #[test]
    fn complete_helper_detects_balance() {
        assert!(is_json_complete("{\"a\": [1, 2, 3]}"));
        assert!(!is_json_complete("{\"a\": [1, 2, 3}"));
    }

    #[test]
    fn reports_unclosed_string_reason() {
        let reason = find_incomplete_reason("{\"a\":\"hello");
        assert_eq!(reason, Some(IncompleteJsonReason::UnclosedString));
    }

    #[test]
    fn reports_unclosed_delimiter_reason() {
        let reason = find_incomplete_reason("{\"a\": [1, 2, 3]");
        assert_eq!(reason, Some(IncompleteJsonReason::UnclosedDelimiters));
    }

    #[test]
    fn handles_fence_tag_whitespace_and_case() {
        let raw = "```  JSON\r\n{\"a\":1}\r\n```";
        let candidate = extract_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"a\":1}");
    }

    #[test]
    fn handles_four_backtick_fences() {
        let raw = "````json\n```json\n{\"a\":1}\n```\n````";
        let candidate = extract_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"a\":1}");
    }

    // --- extract_last_candidate ---

    #[test]
    fn last_candidate_picks_final_json() {
        let raw = "{\"step\":1}\nThinking...\n{\"answer\":42}";
        let candidate = extract_last_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"answer\":42}");
    }

    #[test]
    fn last_candidate_prefers_last_json_fence() {
        let raw = "```json\n{\"first\":true}\n```\n\n```json\n{\"last\":true}\n```";
        let candidate = extract_last_candidate(raw).expect("candidate");
        assert_eq!(candidate, "{\"last\":true}");
    }

    // --- extract_all_candidates ---

    #[test]
    fn all_candidates_finds_multiple() {
        let raw = "{\"a\":1}\ntext\n{\"b\":2}\nmore\n[3]";
        let all = extract_all_candidates(raw);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0], "{\"a\":1}");
        assert_eq!(all[1], "{\"b\":2}");
        assert_eq!(all[2], "[3]");
    }

    #[test]
    fn all_candidates_keeps_repeated_text_at_distinct_positions() {
        // Deduplication is by position, not by text: two separate objects that
        // happen to serialize identically are two candidates.
        let raw = "{\"a\":1} and {\"a\":1}";
        let all = extract_all_candidates(raw);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], "{\"a\":1}");
        assert_eq!(all[1], "{\"a\":1}");
    }

    #[test]
    fn all_candidates_does_not_report_fenced_candidate_twice() {
        let raw = "before\n```json\n{\"a\":1}\n```\nafter\n{\"b\":2}";
        let all = extract_all_candidates(raw);
        assert_eq!(all, vec!["{\"a\":1}", "{\"b\":2}"]);
    }

    #[test]
    fn all_candidates_scales_linearly_on_many_siblings() {
        // Guards the O(n^2) dedup regression: a 2 MiB input of small objects
        // previously took tens of seconds. Deliberately generous so the test is
        // about complexity class, not wall-clock tuning.
        let raw: String = (0..20_000).map(|i| format!("{{\"k{i}\":{i}}} ")).collect();
        let start = std::time::Instant::now();
        let all = extract_all_candidates(&raw);
        assert_eq!(all.len(), 20_000);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "extraction of 20k candidates took {:?}; dedup is likely quadratic again",
            start.elapsed()
        );
    }

    // --- repair_truncated_json ---

    #[test]
    fn repairs_unclosed_object() {
        let repaired = repair_truncated_json("{\"a\": 1, \"b\": [2, 3").unwrap();
        assert_eq!(repaired, "{\"a\": 1, \"b\": [2, 3]}");
        // Verify it parses
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_unclosed_string_and_object() {
        let repaired = repair_truncated_json("{\"key\": \"val").unwrap();
        assert_eq!(repaired, "{\"key\": \"val\"}");
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn returns_none_for_complete_json() {
        assert!(repair_truncated_json("{\"a\":1}").is_none());
    }

    #[test]
    fn returns_none_for_non_json() {
        assert!(repair_truncated_json("hello world").is_none());
    }

    #[test]
    fn repairs_nested_truncation() {
        let repaired = repair_truncated_json("{\"a\":{\"b\":[{\"c\":\"d").unwrap();
        assert_eq!(repaired, "{\"a\":{\"b\":[{\"c\":\"d\"}]}}");
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_truncated_unicode_escape_0_hex() {
        // \u with zero hex digits → pad to \u0000
        let repaired = repair_truncated_json(r#"{"k":"\u"#).unwrap();
        assert_eq!(repaired, r#"{"k":"\u0000"}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_truncated_unicode_escape_2_hex() {
        // \u00 → \u0000
        let repaired = repair_truncated_json(r#"{"k":"\u00"#).unwrap();
        assert_eq!(repaired, r#"{"k":"\u0000"}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_truncated_unicode_escape_3_hex() {
        // \u00A → \u00A0
        let repaired = repair_truncated_json(r#"{"k":"\u00A"#).unwrap();
        assert_eq!(repaired, r#"{"k":"\u00A0"}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_truncated_backslash_at_end() {
        // String ends with bare \ → complete as \\
        let repaired = repair_truncated_json(r#"{"k":"abc\"#).unwrap();
        assert_eq!(repaired, r#"{"k":"abc\\"}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_mid_exponent_number() {
        // 1.5e+ is incomplete → truncate to 1.5
        let repaired = repair_truncated_json(r#"{"v":1.5e+"#).unwrap();
        assert_eq!(repaired, r#"{"v":1.5}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_mid_decimal_number() {
        // 1. is incomplete → truncate to 1
        let repaired = repair_truncated_json(r#"{"v":1."#).unwrap();
        assert_eq!(repaired, r#"{"v":1}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_bare_exponent() {
        // 1e is incomplete → truncate to 1
        let repaired = repair_truncated_json(r#"{"v":1e"#).unwrap();
        assert_eq!(repaired, r#"{"v":1}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn repairs_exponent_with_minus() {
        // 1.5e- is incomplete → truncate to 1.5
        let repaired = repair_truncated_json(r#"{"v":1.5e-"#).unwrap();
        assert_eq!(repaired, r#"{"v":1.5}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }

    #[test]
    fn complete_unicode_escape_not_padded() {
        // Full \u0041 should not be altered
        let repaired = repair_truncated_json(r#"{"k":"\u0041"#).unwrap();
        assert_eq!(repaired, r#"{"k":"\u0041"}"#);
        let _: serde_json::Value =
            serde_json::from_str(&repaired).expect("must parse after repair");
    }
}
