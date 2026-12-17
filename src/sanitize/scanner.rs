use std::borrow::Cow;

use memchr::memchr3;

/// Returns `true` for invisible Unicode characters that should be stripped
/// from JSON *outside* string values. This covers:
///
/// - **Cf (Format)**: zero-width spaces, joiners, directional marks, soft
///   hyphens, etc. These can be used for ASCII smuggling / prompt injection.
/// - **Co (Private Use)**: U+E000–U+F8FF (BMP), U+F0000–U+FFFFD,
///   U+100000–U+10FFFD (supplementary planes).
///
/// BOM (U+FEFF) is handled separately by the existing BOM-stripping logic.
/// Whitespace characters and normal ASCII are excluded.
///
/// Reference: HackerOne #3086545 (ASCII smuggling via invisible Unicode).
#[inline]
fn is_invisible_unicode(ch: char) -> bool {
    // Exclude BOM (handled separately) and ASCII range.
    if ch == '\u{FEFF}' || ch.is_ascii() {
        return false;
    }
    matches!(
        unicode_general_category(ch),
        UnicodeCategory::Cf | UnicodeCategory::Co
    )
}

/// Minimal Unicode General Category classifier for the categories we care about.
/// Uses the ranges defined in Unicode 16.0. We only need Cf and Co.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnicodeCategory {
    Cf,
    Co,
    Other,
}

#[inline]
fn unicode_general_category(ch: char) -> UnicodeCategory {
    let cp = ch as u32;

    // ── Co (Private Use) ──────────────────────────────────────────────
    // BMP PUA: U+E000–U+F8FF
    // Supplementary PUA-A: U+F0000–U+FFFFD
    // Supplementary PUA-B: U+100000–U+10FFFD
    if (0xE000..=0xF8FF).contains(&cp)
        || (0xF0000..=0xFFFFD).contains(&cp)
        || (0x100000..=0x10FFFD).contains(&cp)
    {
        return UnicodeCategory::Co;
    }

    // ── Cf (Format) ───────────────────────────────────────────────────
    // Common Cf characters that appear in adversarial LLM output:
    if matches!(
        cp,
        0x00AD          // SOFT HYPHEN
        | 0x0600..=0x0605 // ARABIC NUMBER SIGN..ARABIC NUMBER MARK ABOVE
        | 0x061C        // ARABIC LETTER MARK
        | 0x06DD        // ARABIC END OF AYAH
        | 0x070F        // SYRIAC ABBREVIATION MARK
        | 0x0890..=0x0891 // ARABIC POUND/PIASTRE MARK
        | 0x08E2        // ARABIC DISPUTED END OF AYAH
        | 0x180E        // MONGOLIAN VOWEL SEPARATOR
        | 0x200B..=0x200F // ZERO-WIDTH SPACE..RIGHT-TO-LEFT MARK
        | 0x202A..=0x202E // LRE, RLE, PDF, LRO, RLO
        | 0x2060..=0x2064 // WORD JOINER..INVISIBLE PLUS
        | 0x2066..=0x2069 // LRI, RLI, FSI, PDI
        | 0x206A..=0x206F // INHIBIT SYMMETRIC SWAPPING..NOMINAL DIGIT SHAPES (deprecated)
        | 0xFFF9..=0xFFFB // INTERLINEAR ANNOTATION ANCHOR..TERMINATOR
        // Note: U+FEFF (BOM/ZWNBSP) is handled by the existing BOM path.
        | 0x110BD | 0x110CD // KAITHI NUMBER SIGN / SIGN ABOVE
        | 0x13430..=0x1343F // EGYPTIAN HIEROGLYPH formatting
        | 0x1BCA0..=0x1BCA3 // SHORTHAND FORMAT controls
        | 0x1D173..=0x1D17A // MUSICAL SYMBOL formatting
        | 0xE0001        // LANGUAGE TAG
        | 0xE0020..=0xE007F // TAG SPACE..CANCEL TAG
    ) {
        return UnicodeCategory::Cf;
    }

    UnicodeCategory::Other
}

/// Returns `true` if the byte starts a multi-byte UTF-8 sequence that
/// could be an invisible Unicode character. Used by the fast-path scanner
/// to detect when to fall through to the full state machine.
#[inline]
fn byte_starts_multibyte(b: u8) -> bool {
    // UTF-8 continuation bytes start with 10xxxxxx (0x80–0xBF).
    // Multi-byte sequence leaders start with 11xxxxxx (0xC0+).
    b >= 0xC0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScanState {
    Normal,
    InString,
    Escape,
    LineComment,
    BlockComment,
}

/// Normalize candidate JSON by removing comments and trailing commas.
/// Preserve valid JSON whitespace, including CR and CRLF, outside comments.
///
/// Returns `Cow::Borrowed` when the input needs no modification (the common
/// case for well-formed JSON), avoiding any heap allocation.
///
/// Uses a single-pass lazy-copy algorithm with two optimizations:
///
/// 1. **`memchr`-accelerated scanning** — outside strings, the fast path
///    jumps to the next potential trigger byte (`/`, `\r`, or `,`) using
///    SIMD-accelerated `memchr3` instead of checking every byte. BOM detection
///    is handled as a prefix check before the main loop. Content inside JSON
///    strings is still scanned byte-by-byte to track escape state, but strings
///    are typically short relative to the overall payload.
///
/// 2. **Pending-comma state machine** — instead of forward-scanning from each
///    `,` to decide if it's trailing (the old `is_trailing_comma` lookahead),
///    commas are held in a `pending_comma` flag. When the next meaningful
///    token is a closer (`}` or `]`), the comma is silently dropped. Otherwise
///    it's flushed to output. This eliminates all double-scanning and makes
///    the entire normalize pass strictly O(n) with no per-comma lookahead.
#[must_use]
pub fn normalize(input: &str) -> Cow<'_, str> {
    let bytes = input.as_bytes();
    let len = bytes.len();

    // ── Phase 1: quick prefix check for BOM ────────────────────────────
    let has_bom = len >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF;

    // ── Phase 2: memchr-accelerated scan outside strings ──────────────
    // Find the first position that requires normalization.
    // Track string/escape context so content inside JSON strings never
    // triggers a false positive.

    // BOM anywhere (start or interior) requires the full state machine.
    if has_bom || input.contains('\u{FEFF}') {
        return normalize_from(input, 0, false);
    }

    let mut i = 0;
    let mut in_str = false;
    // Next `/`, `\r` or `,` at or after the scan cursor, or `None` once none
    // remain. Cached because trigger positions only move forward; recomputing
    // at every position rescanned the tail each time.
    let mut trigger_cache: Option<usize> = None;
    let mut trigger_cache_valid = false;

    let trigger = loop {
        if i >= len {
            return Cow::Borrowed(input);
        }
        let b = bytes[i];
        if in_str {
            // SIMD-accelerated string skip: jump directly to the next
            // quote or backslash instead of scanning byte-by-byte.
            match memchr::memchr2(b'"', b'\\', &bytes[i..]) {
                Some(offset) => match bytes[i + offset] {
                    b'"' => {
                        in_str = false;
                        i += offset + 1;
                    }
                    b'\\' => {
                        // Skip backslash + the escaped character.
                        i += offset + 2;
                    }
                    _ => unreachable!(),
                },
                None => {
                    // No closing quote — string extends to end of input.
                    // No normalization triggers can follow.
                    return Cow::Borrowed(input);
                }
            }
            continue;
        }
        // Outside a string — jump to next possible trigger byte.
        match b {
            b'"' => {
                in_str = true;
                i += 1;
            }
            b'/' => break i,
            b'\r' => i += 1,
            b',' => {
                // Quick peek: if the next non-whitespace byte is NOT a
                // closer, comment-start, or EOF, this comma is
                // definitely not trailing — skip it and continue the fast
                // path. (Whitespace bytes can't start/end a string so the
                // string-tracking state is unaffected.)
                let mut j = i + 1;
                while j < len && matches!(bytes[j], b' ' | b'\t' | b'\n' | b'\r') {
                    j += 1;
                }
                if j < len
                    && !matches!(bytes[j], b'}' | b']' | b'/')
                    && !byte_starts_multibyte(bytes[j])
                {
                    i = j; // continue fast path
                } else {
                    break i; // possibly trailing → full state machine
                }
            }
            _ => {
                // Check for multi-byte UTF-8 sequences that start invisible
                // Unicode characters. If found, fall through to the full
                // state machine which will strip them.
                if byte_starts_multibyte(b) {
                    if let Some(ch) = input[i..].chars().next() {
                        if is_invisible_unicode(ch) {
                            break i;
                        }
                        // Not invisible — skip the whole character.
                        i += ch.len_utf8();
                        continue;
                    }
                }

                // Fast skip: jump to next trigger candidate using memchr.
                // The triggers outside strings are: / \r , "
                // We search for the three rarest ones; " is handled on the
                // next iteration naturally since memchr lands on it.
                //
                // The result is cached because trigger positions only move
                // forward. Calling memchr3 at every position rescanned the
                // whole tail each time — quadratic on input containing no
                // `/`, `\r` or `,` at all, such as `{"k":"k":...}`, where it
                // reached 3.2 s at 20k repetitions.
                if !trigger_cache_valid || trigger_cache.is_some_and(|at| at < i + 1) {
                    trigger_cache =
                        memchr3(b'/', b'\r', b',', &bytes[i + 1..]).map(|offset| i + 1 + offset);
                    trigger_cache_valid = true;
                }

                if let Some(trigger_pos) = trigger_cache {
                    let gap = &bytes[i + 1..trigger_pos];
                    // Look for quotes or multi-byte leaders in the gap
                    let next_interesting = gap.iter().position(|&b| b == b'"' || b >= 0xC0);
                    if let Some(interesting_offset) = next_interesting {
                        i = i + 1 + interesting_offset; // land on quote or multi-byte char
                    } else {
                        i = trigger_pos; // land on the trigger
                    }
                } else {
                    // No triggers remain — but may still have quotes or
                    // invisible Unicode to detect.
                    let rest = &bytes[i + 1..];
                    let next_interesting = rest.iter().position(|&b| b == b'"' || b >= 0xC0);
                    if let Some(offset) = next_interesting {
                        i = i + 1 + offset; // land on quote or multi-byte char
                    } else {
                        return Cow::Borrowed(input); // no triggers, no strings, no non-ASCII
                    }
                }
            }
        }
    };

    // ── Phase 3: full state machine from trigger ──────────────────
    normalize_from(input, trigger, false)
}

// The strict fast path tracks double quotes only. Explicit JSON5 parsing uses
// the same normalization state machine with both quote delimiters, so comment
// markers and structural characters inside single-quoted strings remain data.
pub(crate) fn normalize_with_quotes(input: &str, single_quotes: bool) -> Cow<'_, str> {
    if single_quotes {
        normalize_from(input, 0, true)
    } else {
        normalize(input)
    }
}

/// Removing a format/control character between token bytes must not turn
/// `1<invisible>2` into `12` or `/<invisible>/` into a new comment. Structural
/// delimiters and closed strings already provide a boundary; otherwise leave
/// an ASCII space. Inspecting the final UTF-8 character is constant work.
fn preserve_removed_boundary(output: &mut String) {
    if output.chars().next_back().is_some_and(|previous| {
        !previous.is_whitespace()
            && !matches!(previous, '[' | ']' | '{' | '}' | ':' | ',' | '"' | '\'')
    }) {
        output.push(' ');
    }
}

/// Run the full normalization state machine starting from byte offset `start`,
/// copying `input[..start]` verbatim as the clean prefix.
fn normalize_from(input: &str, start: usize, single_quotes: bool) -> Cow<'_, str> {
    let bytes = input.as_bytes();
    let len = bytes.len();

    let mut output = String::with_capacity(len);
    output.push_str(&input[..start]);

    let mut state = ScanState::Normal;
    let mut string_quote = '"';
    let mut index = start;
    let mut pending_comma = false;
    // Whitespace (and newlines from comment endings) seen after a pending
    // comma. Flushed to output when the comma decision is made.
    let mut ws_buf = String::new();

    while index < len {
        let Some(ch) = input[index..].chars().next() else {
            break;
        };
        let ch_len = ch.len_utf8();

        match state {
            ScanState::Normal => match ch {
                '\u{FEFF}' => {
                    if !pending_comma {
                        preserve_removed_boundary(&mut output);
                    }
                    index += ch_len;
                }
                ' ' | '\t' | '\n' | '\r' => {
                    if pending_comma {
                        ws_buf.push(ch);
                    } else {
                        output.push(ch);
                    }
                    index += ch_len;
                }
                quote if quote == '"' || (single_quotes && quote == '\'') => {
                    string_quote = quote;
                    if pending_comma {
                        output.push(',');
                        output.push_str(&ws_buf);
                        ws_buf.clear();
                        pending_comma = false;
                    }
                    output.push(ch);
                    index += ch_len;
                    state = ScanState::InString;
                }
                '/' if index + 1 < len && bytes[index + 1] == b'/' => {
                    // Line comment — transparent to pending-comma.
                    index += 2;
                    state = ScanState::LineComment;
                }
                '/' if index + 1 < len && bytes[index + 1] == b'*' => {
                    // Block comment — transparent to pending-comma.
                    index += 2;
                    state = ScanState::BlockComment;
                }
                ',' => {
                    // Flush any previous pending comma (it wasn't trailing),
                    // then park this new comma as pending.
                    if pending_comma {
                        output.push(',');
                        output.push_str(&ws_buf);
                        ws_buf.clear();
                    }
                    pending_comma = true;
                    index += ch_len;
                }
                '}' | ']' => {
                    // Drop one valid trailing comma, but preserve consecutive
                    // commas as invalid syntax. Repeated normalization must not
                    // gradually turn a missing array element into valid JSON.
                    if pending_comma {
                        if output.trim_end().ends_with(',') {
                            output.push(',');
                        }
                        output.push_str(&ws_buf);
                        ws_buf.clear();
                        pending_comma = false;
                    }
                    output.push(ch);
                    index += ch_len;
                }
                _ => {
                    // Strip invisible Unicode characters outside strings.
                    // These can be used for ASCII smuggling / prompt injection.
                    if is_invisible_unicode(ch) {
                        if !pending_comma {
                            preserve_removed_boundary(&mut output);
                        }
                        index += ch_len;
                    } else {
                        if pending_comma {
                            output.push(',');
                            output.push_str(&ws_buf);
                            ws_buf.clear();
                            pending_comma = false;
                        }
                        output.push(ch);
                        index += ch_len;
                    }
                }
            },
            ScanState::InString => {
                output.push(ch);
                index += ch_len;
                match ch {
                    '\\' => state = ScanState::Escape,
                    quote if quote == string_quote => state = ScanState::Normal,
                    _ => {}
                }
            }
            ScanState::Escape => {
                output.push(ch);
                index += ch_len;
                state = ScanState::InString;
            }
            ScanState::LineComment => match ch {
                '\n' => {
                    if pending_comma {
                        ws_buf.push('\n');
                    } else {
                        output.push('\n');
                    }
                    index += ch_len;
                    state = ScanState::Normal;
                }
                '\r' => {
                    if pending_comma {
                        ws_buf.push('\n');
                    } else {
                        output.push('\n');
                    }
                    if index + 1 < len && bytes[index + 1] == b'\n' {
                        index += 2;
                    } else {
                        index += 1;
                    }
                    state = ScanState::Normal;
                }
                _ => {
                    index += ch_len;
                }
            },
            ScanState::BlockComment => {
                if ch == '*' && index + 1 < len && bytes[index + 1] == b'/' {
                    // Replace the comment with a space rather than deleting it.
                    // Deleting fused the tokens on either side, so `[1/*x*/2]`
                    // normalized to `[12]` — a different, silently valid value.
                    // A line comment already leaves its newline behind, so only
                    // block comments could fuse.
                    if pending_comma {
                        ws_buf.push(' ');
                    } else {
                        output.push(' ');
                    }
                    index += 2;
                    state = ScanState::Normal;
                } else {
                    index += ch_len;
                }
            }
        }
    }

    // Flush any trailing pending comma at EOF (shouldn't happen in valid JSON,
    // but don't lose data).
    if pending_comma {
        output.push(',');
        output.push_str(&ws_buf);
    }

    // A conservative trigger can enter this path without changing any bytes.
    // Preserve the public borrowing contract in that case as well.
    if output == input {
        Cow::Borrowed(input)
    } else {
        Cow::Owned(output)
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn strips_line_comments_outside_strings() {
        let input = "{\"a\": 1 // comment\n}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1 \n}");
    }

    #[test]
    fn strips_block_comments_outside_strings() {
        let input = "{\"a\": /* val */ 1}";
        let normalized = normalize(input);
        // The comment becomes a space rather than vanishing, so the tokens on
        // either side cannot fuse. Whitespace is insignificant in JSON.
        assert_eq!(normalized, "{\"a\":   1}");
    }

    #[test]
    fn block_comment_removal_does_not_fuse_adjacent_tokens() {
        // Deleting the comment outright turned this into `[12]` — a single
        // different number that parses cleanly, so the corruption was silent.
        assert_eq!(normalize("[1/*x*/2]"), "[1 2]");
        assert!(serde_json::from_str::<serde_json::Value>(&normalize("[1/*x*/2]")).is_err());
    }

    #[test]
    fn preserves_comment_like_sequences_inside_strings() {
        let input = "{\"url\": \"https://x.com/a//b\", \"regex\": \"a/* b */c\"}";
        let normalized = normalize(input);
        assert_eq!(normalized, input);
    }

    #[test]
    fn strips_trailing_commas() {
        let input = "{\"a\": [1,], \"b\": {\"c\": 2,},}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": [1], \"b\": {\"c\": 2}}");
    }

    #[test]
    fn strips_trailing_comma_before_closer_after_comment() {
        let input = "{\n  \"a\": 1,\n  // comment\n}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\n  \"a\": 1\n  \n}");
    }

    #[test]
    fn strips_bom_without_rewriting_crlf() {
        let input = "\u{FEFF}{\"a\":\r\n1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\":\r\n1}");
    }

    #[test]
    fn preserves_comma_like_content_inside_string() {
        let input = "{\"s\": \"items: [a,]\"}";
        let normalized = normalize(input);
        assert_eq!(normalized, input);
    }

    // ── Property-style / edge-case tests ─────────────────

    #[test]
    fn valid_json_roundtrips_through_normalize() {
        // If the input is already valid JSON, normalize + parse should agree
        let cases = [
            r#"{"key": "value"}"#,
            r#"[1, 2, 3]"#,
            r#"{"nested": {"a": [true, false, null]}}"#,
            r#"{"escaped": "a\"b\\c"}"#,
            r#"{"empty_obj": {}, "empty_arr": []}"#,
            r#"{"unicode": "héllo 🌍"}"#,
        ];
        for input in &cases {
            let normalized = normalize(input);
            let orig: serde_json::Value = serde_json::from_str(input).expect("input is valid JSON");
            let after: serde_json::Value =
                serde_json::from_str(&normalized).expect("normalized must still be valid JSON");
            assert_eq!(orig, after, "normalize should preserve valid JSON: {input}");
        }
    }

    #[test]
    fn normalize_produces_parseable_relaxed_json() {
        // Relaxed inputs (comments, trailing commas) should become valid JSON after normalize
        let cases = [
            r#"{"a": 1, // trailing stuff
            }"#,
            "{\n  \"x\": /* inline */ 42\n}",
            "[1, 2, 3,]",
            "{\"a\": [1,],}",
            "// header comment\n{\"ok\": true}",
        ];
        for input in &cases {
            let normalized = normalize(input);
            assert!(
                serde_json::from_str::<serde_json::Value>(&normalized).is_ok(),
                "normalize should produce valid JSON for: {input}"
            );
        }
    }

    #[test]
    fn string_content_never_modified() {
        // Anything inside JSON string values must remain byte-identical
        let tricky_strings = [
            r#"{"s": "//"}"#,
            r#"{"s": "/*  */"}"#,
            r#"{"s": "trailing comma,"}"#,
            r#"{"s": "\r\n"}"#,
            "{\"s\": \"\u{FEFF}\"}",
            r#"{"s": "a\"b"}"#,
            r#"{"s": "\\\"tricky\\\""}"#,
        ];
        for input in &tricky_strings {
            let normalized = normalize(input);
            let orig: serde_json::Value = serde_json::from_str(input).expect("is valid JSON");
            let after: serde_json::Value = serde_json::from_str(&normalized).expect("must parse");
            assert_eq!(
                orig["s"], after["s"],
                "string value must be preserved: {input}"
            );
        }
    }

    #[test]
    fn deeply_nested_trailing_commas() {
        let input = r#"{"a": {"b": {"c": [1, 2,],},},}"#;
        let normalized = normalize(input);
        let parsed: serde_json::Value = serde_json::from_str(&normalized)
            .expect("deeply nested trailing commas should normalize");
        assert_eq!(parsed["a"]["b"]["c"][1], 2);
    }

    #[test]
    fn multiline_block_comment_removal() {
        let input = "{\n  \"key\": /* this is\n  a multiline\n  comment */ \"value\"\n}";
        let normalized = normalize(input);
        let parsed: serde_json::Value =
            serde_json::from_str(&normalized).expect("multiline block comment");
        assert_eq!(parsed["key"], "value");
    }

    #[test]
    fn consecutive_comments() {
        let input = "{\n// first\n// second\n\"a\": 1\n}";
        let normalized = normalize(input);
        let parsed: serde_json::Value =
            serde_json::from_str(&normalized).expect("consecutive line comments");
        assert_eq!(parsed["a"], 1);
    }

    #[test]
    fn empty_string_values_preserved() {
        let input = r#"{"a": "", "b": "//", "c": "/**/"}"#;
        let normalized = normalize(input);
        let parsed: serde_json::Value = serde_json::from_str(&normalized).unwrap();
        assert_eq!(parsed["a"], "");
        assert_eq!(parsed["b"], "//");
        assert_eq!(parsed["c"], "/**/");
    }

    #[test]
    fn lone_carriage_return_preserved() {
        let input = "{\r\"a\": 1\r}";
        let normalized = normalize(input);
        assert!(matches!(normalized, std::borrow::Cow::Borrowed(_)));
        assert_eq!(normalized, input);
        let parsed: serde_json::Value = serde_json::from_str(&normalized).unwrap();
        assert_eq!(parsed["a"], 1);
    }

    #[test]
    fn bom_in_middle_is_stripped() {
        // BOM only at start is common, but we strip it everywhere in Normal state
        let input = "{\u{FEFF}\"a\": 1}";
        let normalized = normalize(input);
        assert!(!normalized.contains('\u{FEFF}'));
    }

    // ── Invisible Unicode stripping (ASCII smuggling defense) ──

    #[test]
    fn strips_zero_width_space_outside_string() {
        let input = "{\u{200B}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_zero_width_joiner_outside_string() {
        let input = "{\"a\"\u{200D}: 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_directional_marks_outside_string() {
        // Right-to-Left Mark + Left-to-Right Mark
        let input = "{\u{200F}\"a\"\u{200E}: 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_directional_overrides_outside_string() {
        // LRE, RLE, PDF, LRO, RLO
        let input = "{\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_directional_isolates_outside_string() {
        // LRI, RLI, FSI, PDI
        let input = "{\u{2066}\u{2067}\u{2068}\u{2069}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_soft_hyphen_outside_string() {
        let input = "{\u{00AD}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_word_joiner_outside_string() {
        let input = "{\u{2060}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_private_use_area_outside_string() {
        // BMP Private Use Area
        let input = "{\u{E000}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn strips_mongolian_vowel_separator_outside_string() {
        let input = "{\u{180E}\"a\": 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn preserves_invisible_unicode_inside_strings() {
        // Zero-width space INSIDE a string value must be preserved
        let input = "{\"a\": \"hello\u{200B}world\"}";
        let normalized = normalize(input);
        let parsed: serde_json::Value =
            serde_json::from_str(&normalized).expect("must still parse");
        assert_eq!(parsed["a"], "hello\u{200B}world");
    }

    #[test]
    fn preserves_directional_marks_inside_strings() {
        let input = "{\"rtl\": \"\u{200F}שלום\u{200E}\"}";
        let normalized = normalize(input);
        let parsed: serde_json::Value =
            serde_json::from_str(&normalized).expect("must still parse");
        let s = parsed["rtl"].as_str().unwrap();
        assert!(s.contains('\u{200F}'));
        assert!(s.contains('\u{200E}'));
    }

    #[test]
    fn strips_multiple_invisible_chars_outside_strings() {
        // Mix of different invisible chars sprinkled around
        let input = "\u{200B}{\u{200C}\u{200D}\"key\"\u{2060}: \u{FEFF}\"val\"\u{200F}}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"key\": \"val\"}");
    }

    #[test]
    fn clean_json_with_normal_unicode_returns_borrowed() {
        // Visible Unicode (emoji, CJK, etc.) should NOT trigger allocation
        let input = "{\"emoji\": \"🌍\", \"cjk\": \"漢字\"}";
        let normalized = normalize(input);
        assert!(
            matches!(normalized, std::borrow::Cow::Borrowed(_)),
            "clean JSON with visible Unicode should be Cow::Borrowed"
        );
    }

    #[test]
    fn tag_space_and_language_tag_stripped() {
        // U+E0001 LANGUAGE TAG, U+E0020 TAG SPACE
        let input = "{\"a\"\u{E0001}\u{E0020}: 1}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }

    #[test]
    fn invisible_chars_with_trailing_comma_interaction() {
        // Ensure invisible char stripping doesn't break the pending-comma state machine
        let input = "{\"a\": 1,\u{200B}}";
        let normalized = normalize(input);
        assert_eq!(normalized, "{\"a\": 1}");
    }
}
