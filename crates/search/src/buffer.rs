//! In-buffer search and replace over the editor's rope.
//!
//! These functions operate on [`ropey::Rope`] — the same rope type the
//! editor's GPUI Kit EditorState owns — without ever materializing the whole
//! document into a `String`. The rope is processed one line at a time
//! (ropey's [`LineType::LF_CR`] line iteration, covering LF, CR, and CRLF
//! breaks); only the current line is converted to a `String` for the regex
//! engine, and replacements are assembled into a new rope with a
//! [`RopeBuilder`](ropey::RopeBuilder).
//!
//! # Matching semantics
//!
//! * [`SearchMode::Literal`] escapes every metacharacter (so `a.b` matches
//!   `a.b` literally) and [`SearchMode::Regex`] compiles the pattern with the
//!   Rust `regex` syntax — the same behaviour as the Find in Files engine.
//! * Case handling uses the same regex builder flag as the engine
//!   (`case_insensitive(!case_sensitive)`), and `whole_word` wraps the
//!   pattern in `\b(?:...)\b` exactly like the engine.
//! * A match may never span a line break: patterns are searched per line, so
//!   `foo\nbar` and `foo\s*bar` can never match across lines, and matches
//!   never include line terminators.
//! * All offsets in [`BufferMatch::char_range`] are rope **char** offsets
//!   (one per Unicode scalar value), inclusive start, exclusive end — never
//!   byte offsets, so multi-byte text is handled without splitting UTF-8
//!   sequences.
//! * [`BufferMatch::byte_range`] carries the same match as absolute rope
//!   **byte** offsets, so callers that index the rope directly (decorations,
//!   cursor placement) do not have to map lines themselves; the byte range is
//!   independent of the line terminator model the line numbers use.
//!
//! # Replacement semantics
//!
//! [`replace_in_buffer`] returns a **new** rope; the input rope is never
//! mutated. In [`SearchMode::Regex`] the replacement expands capture groups
//! (`$0`, `$1`, ..., `${name}`, with `$$` for a literal `$`, following the
//! same rules as the ripgrep ecosystem); in [`SearchMode::Literal`] the
//! replacement is inserted verbatim. Each line is scanned in its original
//! form, so a replacement that would match its own output cannot loop: the
//! scan always terminates.
//!
//! # Caps
//!
//! `max_matches: Option<usize>` limits both functions: `None` is unlimited,
//! `Some(n)` stops at `n` matches (or `n` replacements). An empty pattern is
//! always an error ([`SearchError::EmptyPattern`]); an invalid regex is
//! reported as [`SearchError::InvalidPattern`]. Neither function panics on
//! any input.
//!
//! # Navigation and counting
//!
//! [`find_next`] and [`find_previous`] step through matches the way an
//! editor does: the first match at or after an offset, and the last match
//! strictly before one, each with optional wrap-around at the document
//! boundaries. [`count_matches`] totals the matches with the same matching
//! semantics as an unlimited [`find_in_buffer`] run. None of the three
//! applies a match cap — every candidate is considered, ignoring any
//! `max_matches` limit used elsewhere — and out-of-range offsets are
//! clamped instead of panicking. [`SearchDirection`] names the two
//! navigation directions for callers that model next/previous commands.
//!
//! # Example
//!
//! ```
//! use npp_search::{BufferQuery, SearchMode, find_in_buffer, replace_in_buffer};
//! use ropey::Rope;
//!
//! let text = Rope::from_str("name: alice, role: admin\nname: bob\n");
//! let query = BufferQuery {
//!     pattern: r"(\w+): (\w+)".to_owned(),
//!     mode: SearchMode::Regex,
//!     ..BufferQuery::default()
//! };
//!
//! let matches = find_in_buffer(&text, &query, None).expect("valid query");
//! assert_eq!(matches.len(), 3);
//! assert_eq!(matches[0].line_number, 1);
//! assert_eq!(matches[0].char_range, 0..11);
//!
//! let result = replace_in_buffer(&text, &query, "$1=$2", None).expect("valid query");
//! assert_eq!(result.replacements, 3);
//! assert_eq!(result.text.to_string(), "name=alice, role=admin\nname=bob\n");
//!
//! // The input rope is never modified:
//! assert_eq!(text.to_string(), "name: alice, role: admin\nname: bob\n");
//! ```

use std::ops::Range;

use grep_matcher::{Captures, Matcher};
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use ropey::{LineType, Rope, RopeBuilder};

use crate::engine::escape_regex_literal;
use crate::error::SearchError;
use crate::model::SearchMode;

/// A search query against an in-memory rope.
///
/// Defaults: literal mode, case-insensitive, whole-word matching disabled.
/// The pattern must be non-empty — every in-buffer search function
/// ([`find_in_buffer`], [`replace_in_buffer`], [`find_next`],
/// [`find_previous`], [`count_matches`]) rejects empty patterns with
/// [`SearchError::EmptyPattern`].
#[derive(Clone, Debug)]
pub struct BufferQuery {
    /// Pattern to search for, interpreted according to [`BufferQuery::mode`].
    pub pattern: String,
    /// How the pattern is interpreted. Default: [`SearchMode::Literal`].
    pub mode: SearchMode,
    /// Match case exactly when `true`. Default: `false`.
    pub case_sensitive: bool,
    /// Require matches at word boundaries (`\b` on both sides). Default: `false`.
    pub whole_word: bool,
}

impl Default for BufferQuery {
    fn default() -> Self {
        BufferQuery {
            pattern: String::new(),
            mode: SearchMode::Literal,
            case_sensitive: false,
            whole_word: false,
        }
    }
}

/// One match found in a rope by [`find_in_buffer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferMatch {
    /// 1-based line number of the line containing the match.
    pub line_number: u64,
    /// Match offsets in rope char coordinates (inclusive start, exclusive
    /// end). The range never spans a line break and never includes a line
    /// terminator.
    pub char_range: Range<usize>,
    /// The same match as absolute rope byte offsets (inclusive start,
    /// exclusive end). Unlike the line number this is independent of which
    /// terminator styles the rope contains, which makes it the right form
    /// for callers that index the rope directly.
    pub byte_range: Range<usize>,
}

/// The result of an in-buffer replacement performed by [`replace_in_buffer`].
#[derive(Debug)]
pub struct ReplaceResult {
    /// The new rope. The rope passed to [`replace_in_buffer`] is never
    /// modified.
    pub text: Rope,
    /// Number of replacements performed.
    pub replacements: u64,
}

/// Finds all occurrences of the query pattern in the rope.
///
/// Matches are returned in document order (line by line, left to right
/// within a line). `max_matches` limits the result: `None` finds every
/// match, `Some(n)` stops after the first `n`. The rope is never
/// materialized as a whole; only the current line is converted to a
/// `String`.
pub fn find_in_buffer(
    text: &Rope,
    query: &BufferQuery,
    max_matches: Option<usize>,
) -> Result<Vec<BufferMatch>, SearchError> {
    let matcher = build_query_matcher(query)?;
    let mut matches = Vec::new();
    let mut line_start = 0usize;
    let mut line_start_bytes = 0usize;

    for (idx, line) in text.lines(LineType::LF_CR).enumerate() {
        let raw = line.to_string();
        let content = &raw[..raw.len() - terminator_len(&raw)];

        matcher
            .find_iter(content.as_bytes(), |m| {
                if max_matches.is_some_and(|cap| matches.len() >= cap) {
                    return false;
                }
                let start = line_start + line.byte_to_char_idx(m.start());
                let end = line_start + line.byte_to_char_idx(m.end());
                matches.push(BufferMatch {
                    line_number: (idx + 1) as u64,
                    char_range: start..end,
                    byte_range: line_start_bytes + m.start()..line_start_bytes + m.end(),
                });
                max_matches.is_none_or(|cap| matches.len() < cap)
            })
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;

        if max_matches.is_some_and(|cap| matches.len() >= cap) {
            break;
        }
        line_start += line.len_chars();
        line_start_bytes += raw.len();
    }

    Ok(matches)
}

/// Replaces occurrences of the query pattern in the rope, returning a new
/// rope and the number of replacements.
///
/// The input rope is not modified. In [`SearchMode::Regex`] the replacement
/// expands capture groups (`$0`, `$1`, ..., `${name}`; `$$` yields a literal
/// `$`); in [`SearchMode::Literal`] it is inserted verbatim. `max_matches`
/// limits the number of replacements (`None` replaces every match). Every
/// line is scanned in its original form, so replacements that would match
/// their own output cannot loop.
pub fn replace_in_buffer(
    text: &Rope,
    query: &BufferQuery,
    replacement: &str,
    max_matches: Option<usize>,
) -> Result<ReplaceResult, SearchError> {
    let matcher = build_query_matcher(query)?;
    let mut caps = matcher
        .new_captures()
        .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;
    let mut replacements: u64 = 0;
    // Set once the replacement cap is reached; remaining lines are copied
    // without searching.
    let mut cap_reached = false;
    let mut builder = RopeBuilder::new();

    for line in text.lines(LineType::LF_CR) {
        let raw = line.to_string();
        if cap_reached {
            builder.append(&raw);
            continue;
        }

        let term = terminator_len(&raw);
        let (content, terminator) = raw.split_at(raw.len() - term);
        let mut dst: Vec<u8> = Vec::with_capacity(content.len() + replacement.len());
        let bytes = content.as_bytes();
        let mut last = 0usize;

        // Splice each accepted match into `dst` ourselves: the trait's
        // `replace_with_captures` consumes a match's text even when the
        // callback refuses it, which would corrupt the cap semantics (a
        // refused match must stay untouched in the output).
        matcher
            .captures_iter(bytes, &mut caps, |caps| {
                if max_matches.is_some_and(|cap| replacements >= cap as u64) {
                    return false;
                }
                let Some(m0) = caps.get(0) else { return false };
                dst.extend_from_slice(&bytes[last..m0.start()]);
                last = m0.end();
                match query.mode {
                    SearchMode::Literal => {
                        dst.extend_from_slice(replacement.as_bytes());
                    }
                    SearchMode::Regex => caps.interpolate(
                        |name| matcher.capture_index(name),
                        bytes,
                        replacement.as_bytes(),
                        &mut dst,
                    ),
                }
                replacements += 1;
                max_matches.is_none_or(|cap| replacements < cap as u64)
            })
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;
        dst.extend_from_slice(&bytes[last..]);

        let replaced_line = String::from_utf8_lossy(&dst);
        builder.append(&replaced_line);
        builder.append(terminator);

        cap_reached = max_matches.is_some_and(|cap| replacements >= cap as u64);
    }

    Ok(ReplaceResult {
        text: builder.finish(),
        replacements,
    })
}

/// The direction of an in-buffer navigation step.
///
/// A vocabulary type for callers that model next/previous commands:
/// [`SearchDirection::Forward`] corresponds to [`find_next`] and
/// [`SearchDirection::Backward`] to [`find_previous`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDirection {
    /// Search towards the end of the document (the next match).
    Forward,
    /// Search towards the start of the document (the previous match).
    Backward,
}

/// Returns the first match starting at or after `from_offset`.
///
/// `from_offset` is a rope char offset; out-of-range values are clamped to
/// the document length. A match starting exactly at `from_offset` counts.
/// With `wrap: true`, a search that reaches the end of the document without
/// a match retries from offset 0 and can therefore return a match before
/// `from_offset`; with `wrap: false` it returns [`Option::None`].
///
/// No match cap is applied: unlike [`find_in_buffer`] there is no
/// `max_matches` limit, and any cap used elsewhere is ignored — every
/// candidate is considered. Matches never span line breaks and never
/// include line terminators. An empty pattern is rejected with
/// [`SearchError::EmptyPattern`], an invalid regex with
/// [`SearchError::InvalidPattern`]; the function never panics.
pub fn find_next(
    text: &Rope,
    query: &BufferQuery,
    from_offset: usize,
    wrap: bool,
) -> Result<Option<BufferMatch>, SearchError> {
    let matcher = build_query_matcher(query)?;
    let from = from_offset.min(text.len_chars());
    let mut first_in_doc: Option<BufferMatch> = None;
    let mut found: Option<BufferMatch> = None;
    let mut line_start = 0usize;
    let mut line_start_bytes = 0usize;

    for (idx, line) in text.lines(LineType::LF_CR).enumerate() {
        let raw = line.to_string();
        let content = &raw[..raw.len() - terminator_len(&raw)];

        let mut found_here = false;
        matcher
            .find_iter(content.as_bytes(), |m| {
                let start = line_start + line.byte_to_char_idx(m.start());
                let end = line_start + line.byte_to_char_idx(m.end());
                let m = BufferMatch {
                    line_number: (idx + 1) as u64,
                    char_range: start..end,
                    byte_range: line_start_bytes + m.start()..line_start_bytes + m.end(),
                };
                if first_in_doc.is_none() {
                    first_in_doc = Some(m.clone());
                }
                if start >= from {
                    found = Some(m);
                    found_here = true;
                    return false;
                }
                true
            })
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;

        if found_here {
            break;
        }
        line_start += line.len_chars();
        line_start_bytes += raw.len();
    }

    if found.is_none() && wrap {
        found = first_in_doc;
    }
    Ok(found)
}

/// Returns the last match starting strictly before `from_offset`.
///
/// `from_offset` is a rope char offset; out-of-range values are clamped to
/// the document length. Because the match start must be **strictly**
/// before `from_offset`, a caret sitting at the start of a match steps
/// back out of it instead of re-finding the same match, while a caret
/// strictly inside a match positions on that match (its start precedes
/// the caret).
///
/// With `wrap: true`, a search that reaches the start of the document
/// without a match continues from the document end and can therefore
/// return the last match in the document; with `wrap: false` it returns
/// [`Option::None`].
///
/// No match cap is applied: unlike [`find_in_buffer`] there is no
/// `max_matches` limit, and any cap used elsewhere is ignored. Matches
/// never span line breaks and never include line terminators. An empty
/// pattern is rejected with [`SearchError::EmptyPattern`], an invalid
/// regex with [`SearchError::InvalidPattern`]; the function never panics.
pub fn find_previous(
    text: &Rope,
    query: &BufferQuery,
    from_offset: usize,
    wrap: bool,
) -> Result<Option<BufferMatch>, SearchError> {
    let matcher = build_query_matcher(query)?;
    let from = from_offset.min(text.len_chars());
    let mut last_before: Option<BufferMatch> = None;
    let mut last_in_doc: Option<BufferMatch> = None;
    let mut line_start = 0usize;
    let mut line_start_bytes = 0usize;

    for (idx, line) in text.lines(LineType::LF_CR).enumerate() {
        let raw = line.to_string();
        let content = &raw[..raw.len() - terminator_len(&raw)];
        let line_number = (idx + 1) as u64;

        matcher
            .find_iter(content.as_bytes(), |m| {
                let start = line_start + line.byte_to_char_idx(m.start());
                let end = line_start + line.byte_to_char_idx(m.end());
                let m = BufferMatch {
                    line_number,
                    char_range: start..end,
                    byte_range: line_start_bytes + m.start()..line_start_bytes + m.end(),
                };
                last_in_doc = Some(m.clone());
                if start < from {
                    last_before = Some(m);
                }
                true
            })
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;

        line_start += line.len_chars();
        line_start_bytes += raw.len();
        if !wrap && line_start > from {
            // Later lines cannot contain a match starting before `from`.
            break;
        }
    }

    Ok(if wrap {
        last_before.or(last_in_doc)
    } else {
        last_before
    })
}

/// Counts every match of the query in the rope.
///
/// Uses exactly the matching semantics of [`find_in_buffer`] with
/// `max_matches: None` — the same pattern compiler, case and whole-word
/// handling, and per-line scanning — but accumulates only a count, never a
/// collection of matches, so memory stays bounded by the longest line. No
/// match cap is applied and any `max_matches` limit used elsewhere is
/// ignored. An empty pattern is rejected with
/// [`SearchError::EmptyPattern`], an invalid regex with
/// [`SearchError::InvalidPattern`]; the function never panics.
pub fn count_matches(text: &Rope, query: &BufferQuery) -> Result<usize, SearchError> {
    let matcher = build_query_matcher(query)?;
    let mut count = 0usize;

    for line in text.lines(LineType::LF_CR) {
        let raw = line.to_string();
        let content = &raw[..raw.len() - terminator_len(&raw)];
        matcher
            .find_iter(content.as_bytes(), |_| {
                count += 1;
                true
            })
            .map_err(|e| SearchError::InvalidPattern(e.to_string()))?;
    }

    Ok(count)
}

/// Compiles the query pattern with the same conventions as the Find in
/// Files engine: literal patterns are escaped, whole-word queries are
/// wrapped in `\b(?:...)\b`, and case handling uses the regex builder flag.
fn build_query_matcher(query: &BufferQuery) -> Result<RegexMatcher, SearchError> {
    if query.pattern.is_empty() {
        return Err(SearchError::EmptyPattern);
    }
    let pattern = match query.mode {
        SearchMode::Literal => escape_regex_literal(&query.pattern),
        SearchMode::Regex => query.pattern.clone(),
    };
    let pattern = if query.whole_word {
        format!("\\b(?:{pattern})\\b")
    } else {
        pattern
    };
    RegexMatcherBuilder::new()
        .case_insensitive(!query.case_sensitive)
        .build(&pattern)
        .map_err(|e| SearchError::InvalidPattern(e.to_string()))
}

/// Returns the byte length of the line terminator at the end of `raw`
/// (`\r\n`, `\n`, `\r`, or none). Terminators are ASCII, so bytes and chars
/// agree.
fn terminator_len(raw: &str) -> usize {
    if raw.ends_with("\r\n") {
        2
    } else if raw.ends_with('\n') || raw.ends_with('\r') {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::terminator_len;

    #[test]
    fn terminator_len_recognizes_all_breaks() {
        assert_eq!(terminator_len("abc\r\n"), 2);
        assert_eq!(terminator_len("abc\n"), 1);
        assert_eq!(terminator_len("abc\r"), 1);
        assert_eq!(terminator_len("abc"), 0);
        assert_eq!(terminator_len(""), 0);
        assert_eq!(terminator_len("\r\n"), 2);
    }
}
