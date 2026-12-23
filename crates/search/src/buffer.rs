//! In-buffer search and replace over the first-party editing engine's
//! document.
//!
//! These functions operate on [`EngineDocument`] — the engine document the
//! application hands over from the editor buffer — without materializing
//! the whole document into a `String`. The document is processed one line
//! at a time through the engine's own line index (LF, CR, and CRLF breaks
//! alike); only the current line is copied out for the matching engine, and
//! matching itself runs through the editing engine's search primitives
//! (literal search with Unicode case folding, regular expressions compiled
//! by the engine's own builder).
//!
//! # Matching semantics
//!
//! * [`SearchMode::Literal`] matches the pattern's characters one for one
//!   through the engine's literal search (case-folded when the query is
//!   case-insensitive); [`SearchMode::Regex`] compiles the pattern with the
//!   engine's regex compiler — the same `fancy-regex` syntax the Find in
//!   Files engine's crate ecosystem uses.
//! * Case handling follows the query's `case_sensitive` flag, and
//!   `whole_word` wraps the pattern in `\b(?:...)\b` exactly like the Find
//!   in Files engine (or selects the engine's whole-word literal flag).
//! * A match may never span a line break: patterns are searched per line, so
//!   `foo\nbar` and `foo\s*bar` can never match across lines, and matches
//!   never include line terminators.
//! * All offsets in [`BufferMatch::char_range`] are document **char**
//!   offsets (one per Unicode scalar value), inclusive start, exclusive
//!   end — never byte offsets, so multi-byte text is handled without
//!   splitting UTF-8 sequences.
//! * [`BufferMatch::byte_range`] carries the same match as absolute
//!   document **byte** offsets, so callers that index the document directly
//!   (decorations, cursor placement) do not have to map lines themselves;
//!   the byte range is independent of the line terminator model the line
//!   numbers use.
//!
//! # Replacement semantics
//!
//! [`replace_in_buffer`] returns a **new** text buffer as a `String` (the
//! editor write-back form); the input document is never mutated. In
//! [`SearchMode::Regex`] the replacement expands capture groups (`$0`,
//! `$1`, ..., `${name}`, with `$$` for a literal `$`); in
//! [`SearchMode::Literal`] the replacement is inserted verbatim. Each line
//! is scanned in its original form, so a replacement that would match its
//! own output cannot loop: the scan always terminates.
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
//! use notepadrust_edit::Document as EngineDocument;
//!
//! fn doc(text: &str) -> EngineDocument {
//!     let mut document = EngineDocument::new();
//!     document.insert_bytes(0, text.as_bytes()).expect("valid UTF-8");
//!     document
//! }
//!
//! let text = doc("name: alice, role: admin\nname: bob\n");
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
//! assert_eq!(result.text, "name=alice, role=admin\nname=bob\n");
//! ```

use std::ops::Range;

use notepadrust_edit::Document as EngineDocument;
use notepadrust_edit::search::{
    EngineRegex, compile_regex, default_word_chars, find_forward, find_option,
};

use crate::error::SearchError;
use crate::model::SearchMode;

/// A search query against an in-memory document.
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

/// One match found in a document by [`find_in_buffer`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BufferMatch {
    /// 1-based line number of the line containing the match.
    pub line_number: u64,
    /// Match offsets in document char coordinates (inclusive start,
    /// exclusive end). The range never spans a line break and never
    /// includes a line terminator.
    pub char_range: Range<usize>,
    /// The same match as absolute document byte offsets (inclusive start,
    /// exclusive end). Unlike the line number this is independent of which
    /// terminator styles the document contains, which makes it the right
    /// form for callers that index the document directly.
    pub byte_range: Range<usize>,
}

/// The result of an in-buffer replacement performed by [`replace_in_buffer`].
#[derive(Debug)]
pub struct ReplaceResult {
    /// The new text, in the editor write-back form. The document passed to
    /// [`replace_in_buffer`] is never modified.
    pub text: String,
    /// Number of replacements performed.
    pub replacements: u64,
}

/// The compiled form of a [`BufferQuery`]: everything the per-line scan
/// needs without re-deriving it.
enum Matcher {
    /// A literal needle searched with the engine's literal search: case
    /// folding and whole-word boundaries come from the flags.
    Literal { needle: Vec<u8>, flags: u32 },
    /// A regular expression compiled by the editing engine's own builder
    /// (the approved first-party regex engine).
    Regex(EngineRegex),
}

/// Compiles the query: literal patterns stay literal (searched through the
/// engine's folded literal search), regex patterns compile through the
/// engine's regex compiler, and whole-word regex queries wrap their
/// pattern in `\b(?:...)\b` exactly like the Find in Files engine.
fn build_matcher(query: &BufferQuery) -> Result<Matcher, SearchError> {
    if query.pattern.is_empty() {
        return Err(SearchError::EmptyPattern);
    }
    let mut flags = find_option::NONE;
    if query.case_sensitive {
        flags |= find_option::MATCH_CASE;
    }
    match query.mode {
        SearchMode::Literal => {
            if query.whole_word {
                flags |= find_option::WHOLE_WORD;
            }
            Ok(Matcher::Literal {
                needle: query.pattern.as_bytes().to_vec(),
                flags,
            })
        }
        SearchMode::Regex => {
            let pattern = if query.whole_word {
                format!("\\b(?:{})\\b", query.pattern)
            } else {
                query.pattern.clone()
            };
            compile_regex(pattern.as_bytes(), flags)
                .map(Matcher::Regex)
                .map_err(|e| SearchError::InvalidPattern(e.0))
        }
    }
}

/// One match on the current line, in line-local byte offsets.
struct LineMatch {
    start: usize,
    end: usize,
}

/// Finds every match of `matcher` in `content`, calling `visit` for each;
/// `visit` returns `false` to stop the scan (the remaining matches are
/// skipped). The literal path drives the engine's `find_forward` from a
/// moving cursor; the regex path drives the compiled expression's own
/// iterator.
fn scan_line(
    matcher: &Matcher,
    content: &str,
    mut visit: impl FnMut(LineMatch) -> bool,
) -> Result<(), SearchError> {
    match matcher {
        Matcher::Literal { needle, flags } => {
            let word_chars = default_word_chars();
            let hay = content.as_bytes();
            let mut from = 0usize;
            while from <= hay.len() {
                let found = find_forward(hay, from, needle, *flags, &word_chars)
                    .map_err(|e| SearchError::InvalidPattern(e.0))?;
                let Some(found) = found else {
                    break;
                };
                if !visit(LineMatch {
                    start: found.start,
                    end: found.end,
                }) {
                    break;
                }
                // An empty match advances one character so the scan always
                // terminates; a non-empty match resumes after the match.
                from = if found.end == found.start {
                    (found.end + 1).min(hay.len() + 1)
                } else {
                    found.end
                };
            }
            Ok(())
        }
        Matcher::Regex(regex) => {
            for found in regex.find_iter(content) {
                let found = found.map_err(|e| SearchError::InvalidPattern(e.to_string()))?;
                if !visit(LineMatch {
                    start: found.start(),
                    end: found.end(),
                }) {
                    break;
                }
            }
            Ok(())
        }
    }
}

/// Builds the replacement text for one regex match: `$0`..`$9` refer to
/// capture groups, `${name}` to named groups, `$$` is a literal dollar,
/// and a `$` followed by anything else is copied verbatim. Groups that did
/// not participate in the match expand to the empty string, the same
/// convention the replace machinery of the search ecosystem uses.
fn expand_replacement(
    template: &str,
    group: &dyn Fn(usize) -> Option<String>,
    named: &dyn Fn(&str) -> Option<String>,
) -> String {
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] != b'$' || at + 1 >= bytes.len() {
            let ch = template[at..].chars().next().expect("in-bounds start");
            out.push(ch);
            at += ch.len_utf8();
            continue;
        }
        let next = bytes[at + 1];
        if next == b'$' {
            out.push('$');
            at += 2;
        } else if next.is_ascii_digit() {
            let mut end = at + 1;
            while end < bytes.len() && bytes[end].is_ascii_digit() {
                end += 1;
            }
            let index: usize = template[at + 1..end]
                .parse()
                .expect("a run of digits parses");
            if let Some(text) = group(index) {
                out.push_str(&text);
            }
            at = end;
        } else if next == b'{' {
            // ${name}: the name runs to the closing brace; without one the
            // `$` and the rest are literal.
            if let Some(close) = template[at + 2..].find('}') {
                let name = &template[at + 2..at + 2 + close];
                if let Some(text) = named(name) {
                    out.push_str(&text);
                }
                at = at + 2 + close + 1;
            } else {
                out.push('$');
                at += 1;
            }
        } else {
            out.push('$');
            at += 1;
        }
    }
    out
}

/// Finds all occurrences of the query pattern in the document.
///
/// Matches are returned in document order (line by line, left to right
/// within a line). `max_matches` limits the result: `None` finds every
/// match, `Some(n)` stops after the first `n`. The document is never
/// materialized as a whole; only the current line is copied out.
pub fn find_in_buffer(
    text: &EngineDocument,
    query: &BufferQuery,
    max_matches: Option<usize>,
) -> Result<Vec<BufferMatch>, SearchError> {
    let matcher = build_matcher(query)?;
    let mut matches = Vec::new();
    let mut line_start_chars = 0usize;

    for (idx, line) in LineScan::new(text).enumerate() {
        let mut found_here = false;
        scan_line(&matcher, &line.content, |m| {
            if max_matches.is_some_and(|cap| matches.len() >= cap) {
                return false;
            }
            let start = line_start_chars + chars_before(&line.content, m.start);
            let end = line_start_chars + chars_before(&line.content, m.end);
            matches.push(BufferMatch {
                line_number: (idx + 1) as u64,
                char_range: start..end,
                byte_range: line.line_start + m.start..line.line_start + m.end,
            });
            found_here = true;
            max_matches.is_none_or(|cap| matches.len() < cap)
        })?;
        let _ = found_here;
        if max_matches.is_some_and(|cap| matches.len() >= cap) {
            break;
        }
        line_start_chars += line.content.chars().count() + line.terminator.chars().count();
    }

    Ok(matches)
}

/// Replaces occurrences of the query pattern in the document, returning the
/// new text (the editor write-back form) and the number of replacements.
///
/// The input document is not modified. In [`SearchMode::Regex`] the
/// replacement expands capture groups (`$0`, `$1`, ..., `${name}`, `$$`
/// yields a literal `$`); in [`SearchMode::Literal`] it is inserted
/// verbatim. `max_matches` limits the number of replacements (`None`
/// replaces every match). Every line is scanned in its original form, so
/// replacements that would match their own output cannot loop.
pub fn replace_in_buffer(
    text: &EngineDocument,
    query: &BufferQuery,
    replacement: &str,
    max_matches: Option<usize>,
) -> Result<ReplaceResult, SearchError> {
    let matcher = build_matcher(query)?;
    let mut replacements: u64 = 0;
    // Set once the replacement cap is reached; remaining lines are copied
    // without searching.
    let mut cap_reached = false;
    let mut out = String::new();

    for line in LineScan::new(text) {
        if cap_reached {
            out.push_str(&line.content);
            out.push_str(&line.terminator);
            continue;
        }
        let content = line.content.as_str();
        let mut spliced = String::with_capacity(content.len() + replacement.len());
        let mut last = 0usize;

        // Splice each accepted match into `spliced` ourselves, so a match
        // refused by the cap stays untouched in the output.
        let mut pending: Vec<LineMatch> = Vec::new();
        match &matcher {
            Matcher::Literal { .. } => {
                scan_line(&matcher, content, |m| {
                    if max_matches.is_some_and(|cap| replacements >= cap as u64) {
                        return false;
                    }
                    pending.push(m);
                    replacements += 1;
                    max_matches.is_none_or(|cap| replacements < cap as u64)
                })?;
                for m in pending {
                    spliced.push_str(&content[last..m.start]);
                    spliced.push_str(replacement);
                    last = m.end;
                }
            }
            Matcher::Regex(regex) => {
                for found in regex.captures_iter(content) {
                    let caps = found.map_err(|e| SearchError::InvalidPattern(e.to_string()))?;
                    let whole = caps
                        .get(0)
                        .expect("capture 0 always participates in a match");
                    if max_matches.is_some_and(|cap| replacements >= cap as u64) {
                        // The cap is reached: this match (already produced
                        // by the iterator) stays untouched.
                        break;
                    }
                    spliced.push_str(&content[last..whole.start()]);
                    let expanded = expand_replacement(
                        replacement,
                        &|index| caps.get(index).map(|m| m.as_str().to_owned()),
                        &|name| caps.name(name).map(|m| m.as_str().to_owned()),
                    );
                    spliced.push_str(&expanded);
                    last = whole.end();
                    replacements += 1;
                }
            }
        }
        spliced.push_str(&content[last..]);

        out.push_str(&spliced);
        out.push_str(&line.terminator);

        cap_reached = max_matches.is_some_and(|cap| replacements >= cap as u64);
    }

    Ok(ReplaceResult {
        text: out,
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
/// `from_offset` is a document char offset; out-of-range values are clamped
/// to the document length. A match starting exactly at `from_offset` counts.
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
    text: &EngineDocument,
    query: &BufferQuery,
    from_offset: usize,
    wrap: bool,
) -> Result<Option<BufferMatch>, SearchError> {
    let matcher = build_matcher(query)?;
    let from = from_offset.min(char_len(text));
    let mut first_in_doc: Option<BufferMatch> = None;
    let mut found: Option<BufferMatch> = None;
    let mut line_start_chars = 0usize;

    for (idx, line) in LineScan::new(text).enumerate() {
        let mut found_here = false;
        scan_line(&matcher, &line.content, |m| {
            let start = line_start_chars + chars_before(&line.content, m.start);
            let end = line_start_chars + chars_before(&line.content, m.end);
            let m = BufferMatch {
                line_number: (idx + 1) as u64,
                char_range: start..end,
                byte_range: line.line_start + m.start..line.line_start + m.end,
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
        })?;

        if found_here {
            break;
        }
        line_start_chars += line.content.chars().count() + line.terminator.chars().count();
    }

    if found.is_none() && wrap {
        found = first_in_doc;
    }
    Ok(found)
}

/// Returns the last match starting strictly before `from_offset`.
///
/// `from_offset` is a document char offset; out-of-range values are clamped
/// to the document length. Because the match start must be **strictly**
/// before `from_offset`, a caret sitting at the start of a match steps
/// back out of it instead of re-finding the same match, while a caret
/// strictly inside a match positions on that match (its start precedes the
/// caret).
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
    text: &EngineDocument,
    query: &BufferQuery,
    from_offset: usize,
    wrap: bool,
) -> Result<Option<BufferMatch>, SearchError> {
    let matcher = build_matcher(query)?;
    let from = from_offset.min(char_len(text));
    let mut last_before: Option<BufferMatch> = None;
    let mut last_in_doc: Option<BufferMatch> = None;
    let mut line_start_chars = 0usize;

    for (idx, line) in LineScan::new(text).enumerate() {
        let line_number = (idx + 1) as u64;

        scan_line(&matcher, &line.content, |m| {
            let start = line_start_chars + chars_before(&line.content, m.start);
            let end = line_start_chars + chars_before(&line.content, m.end);
            let m = BufferMatch {
                line_number,
                char_range: start..end,
                byte_range: line.line_start + m.start..line.line_start + m.end,
            };
            last_in_doc = Some(m.clone());
            if start < from {
                last_before = Some(m);
            }
            true
        })?;

        line_start_chars += line.content.chars().count() + line.terminator.chars().count();
        if !wrap && line_start_chars > from {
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

/// Counts every match of the query in the document.
///
/// Uses exactly the matching semantics of [`find_in_buffer`] with
/// `max_matches: None` — the same matcher, case and whole-word handling,
/// and per-line scanning — but accumulates only a count, never a
/// collection of matches, so memory stays bounded by the longest line. No
/// match cap is applied and any `max_matches` limit used elsewhere is
/// ignored. An empty pattern is rejected with
/// [`SearchError::EmptyPattern`], an invalid regex with
/// [`SearchError::InvalidPattern`]; the function never panics.
pub fn count_matches(text: &EngineDocument, query: &BufferQuery) -> Result<usize, SearchError> {
    let matcher = build_matcher(query)?;
    let mut count = 0usize;

    for line in LineScan::new(text) {
        scan_line(&matcher, &line.content, |_| {
            count += 1;
            true
        })?;
    }

    Ok(count)
}

/// One line of the scan: its content without the terminator, the
/// terminator itself, and the line's absolute byte start in the document.
struct ScanLine {
    content: String,
    terminator: String,
    line_start: usize,
}

/// Iterates a document's lines for the buffer search: content and
/// terminator split apart (the terminator is excluded from matching), with
/// each line's absolute byte start from the engine's line index.
///
/// The engine's final line after a trailing terminator is empty and can
/// never match, so the scan stops before it — the line numbers the matches
/// report agree with the document's real lines.
struct LineScan<'a> {
    document: &'a EngineDocument,
    line: usize,
    lines: usize,
}

impl<'a> LineScan<'a> {
    fn new(document: &'a EngineDocument) -> LineScan<'a> {
        LineScan {
            document,
            line: 0,
            lines: document.line_count(),
        }
    }
}

impl Iterator for LineScan<'_> {
    type Item = ScanLine;

    fn next(&mut self) -> Option<ScanLine> {
        while self.line < self.lines {
            let index = self.line;
            self.line += 1;
            let raw = self.document.line_bytes(index).ok()?;
            let raw = String::from_utf8(raw).expect("the engine stores valid UTF-8");
            // The engine always reports one line; a document ending with
            // a terminator carries a final empty line that is not a line
            // of text and can never hold a match.
            if raw.is_empty() {
                continue;
            }
            let (content, terminator) = split_terminator(&raw);
            let line_start = self.document.position_from_line(index);
            return Some(ScanLine {
                content: content.to_owned(),
                terminator: terminator.to_owned(),
                line_start,
            });
        }
        None
    }
}

/// Splits a raw engine line into its content and terminator.
fn split_terminator(raw: &str) -> (&str, &str) {
    if let Some(stripped) = raw.strip_suffix("\r\n") {
        (stripped, "\r\n")
    } else if let Some(stripped) = raw.strip_suffix('\n') {
        (stripped, "\n")
    } else if let Some(stripped) = raw.strip_suffix('\r') {
        (stripped, "\r")
    } else {
        (raw, "")
    }
}

/// The number of characters in the first `bytes` bytes of `content`.
fn chars_before(content: &str, bytes: usize) -> usize {
    content[..bytes].chars().count()
}

/// The document's char length, for offset clamping.
fn char_len(text: &EngineDocument) -> usize {
    let mut chars = 0usize;
    for line in LineScan::new(text) {
        chars += line.content.chars().count() + line.terminator.chars().count();
    }
    // The engine's phantom line after a trailing terminator carries no
    // characters, so the scan already counted them all.
    chars
}

#[cfg(test)]
mod tests {
    use super::split_terminator;

    #[test]
    fn terminators_split_on_all_breaks() {
        assert_eq!(split_terminator("abc\r\n"), ("abc", "\r\n"));
        assert_eq!(split_terminator("abc\n"), ("abc", "\n"));
        assert_eq!(split_terminator("abc\r"), ("abc", "\r"));
        assert_eq!(split_terminator("abc"), ("abc", ""));
        assert_eq!(split_terminator(""), ("", ""));
    }
}
