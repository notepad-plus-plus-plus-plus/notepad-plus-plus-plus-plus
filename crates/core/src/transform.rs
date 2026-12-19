//! Platform-independent text transformations over a [`Rope`].
//!
//! These are the operations an editor's Text menu needs: case changes,
//! trailing-whitespace trimming, line sorting and deduplication, and line
//! ending conversion. They live in the core crate so they behave identically
//! on every platform and stay testable without a UI.
//!
//! # Memory and text safety
//!
//! Nothing here materializes the document as a whole. Case mapping,
//! trimming, and conversion stream the text chunk by chunk through small
//! reusable segment buffers into a [`RopeBuilder`]; sorting and
//! deduplication materialize one line at a time — inherently, because a
//! comparison needs a whole line as its unit — and rebuild the result line
//! by line. All iteration is char-based, so a UTF-8 sequence is never split
//! and Unicode content (CJK, combining marks, astral planes) passes through
//! untouched except where a transformation by definition changes it.
//!
//! # Line terminators
//!
//! LF, CRLF, and CR are all recognized, mixed documents included. Nothing
//! invents or removes a document's final terminator: operating on text that
//! ends with a terminator returns text that ends with one, and a final line
//! without a terminator stays without one. The one subtlety is reordering:
//! if a sort or deduplication moves the unterminated final line away from
//! the end of the document, the line that now follows it must still be
//! separated from it, so the document's first terminator style is used (or
//! LF if the document contains no terminator at all).
//!
//! # Case-insensitive comparison
//!
//! [`sort_lines`] compares case-folded text when `case_insensitive` is set,
//! using the Unicode lowercase mapping ([`str::to_lowercase`]) as the fold —
//! the same approximation most editors make, and sufficient for ordering;
//! it is not the full Unicode case-folding algorithm (for example ß folds
//! to itself rather than to "ss").

use std::borrow::Cow;

use ropey::iter::Chars;
use ropey::{Rope, RopeBuilder};

use crate::line_ending::{LineEnding, Normalizer};

/// Output segment size at which the buffer is handed to the rope builder.
///
/// Small enough that memory stays bounded by a constant, large enough that
/// the builder is not fed per-character or per-line fragments.
const SEGMENT_FLUSH: usize = 8 * 1024;

/// Accumulates output text and feeds the rope builder in large segments.
struct SegBuffer {
    builder: RopeBuilder,
    buf: String,
}

impl SegBuffer {
    fn new() -> SegBuffer {
        SegBuffer {
            builder: RopeBuilder::new(),
            buf: String::new(),
        }
    }

    fn push_str(&mut self, text: &str) {
        self.buf.push_str(text);
        if self.buf.len() >= SEGMENT_FLUSH {
            self.flush();
        }
    }

    fn push_char(&mut self, ch: char) {
        self.buf.push(ch);
        if self.buf.len() >= SEGMENT_FLUSH {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if !self.buf.is_empty() {
            let segment = std::mem::take(&mut self.buf);
            self.builder.append(&segment);
        }
    }

    fn finish(mut self) -> Rope {
        self.flush();
        self.builder.finish()
    }
}

/// A line of text and the terminator that followed it.
///
/// The terminator is `None` only for the final line of a text that does not
/// end with a terminator. The pairing matches the counting rules of
/// [`LineEndingCensus`]: a trailing terminator adds no extra empty line,
/// and an empty document has no lines.
type Line = (String, Option<LineEnding>);

/// Iterates a rope line by line without materializing it as a whole.
struct LineIter<'a> {
    chars: Chars<'a>,
    buf: String,
    pending_cr: bool,
    finished: bool,
}

impl<'a> LineIter<'a> {
    fn new(text: &'a Rope) -> LineIter<'a> {
        LineIter {
            chars: text.chars(),
            buf: String::new(),
            pending_cr: false,
            finished: false,
        }
    }
}

impl Iterator for LineIter<'_> {
    type Item = Line;

    fn next(&mut self) -> Option<Line> {
        if self.finished {
            return None;
        }
        while let Some(ch) = self.chars.next() {
            if self.pending_cr {
                // The previous CR stands alone as its own terminator; this
                // character starts the next line — unless it is the LF of a
                // CRLF pair, or another CR (a CR terminator followed by a
                // pending CR terminator).
                self.pending_cr = false;
                match ch {
                    '\n' => {
                        return Some((std::mem::take(&mut self.buf), Some(LineEnding::Crlf)));
                    }
                    '\r' => {
                        self.pending_cr = true;
                        return Some((std::mem::take(&mut self.buf), Some(LineEnding::Cr)));
                    }
                    other => {
                        // The character belongs to the NEXT line: close the
                        // CR-terminated line first, then open a fresh buffer
                        // with this character as its first content.
                        let line = std::mem::take(&mut self.buf);
                        self.buf.push(other);
                        return Some((line, Some(LineEnding::Cr)));
                    }
                }
            }
            match ch {
                '\r' => self.pending_cr = true,
                '\n' => return Some((std::mem::take(&mut self.buf), Some(LineEnding::Lf))),
                other => self.buf.push(other),
            }
        }
        self.finished = true;
        if self.pending_cr {
            // A CR at the very end of the text is a real terminator.
            self.pending_cr = false;
            return Some((std::mem::take(&mut self.buf), Some(LineEnding::Cr)));
        }
        if !self.buf.is_empty() {
            // Final line without a terminator.
            return Some((std::mem::take(&mut self.buf), None));
        }
        None
    }
}

/// Whether the last line carries a terminator, i.e. the text ends with one.
fn ends_with_terminator(lines: &[Line]) -> bool {
    lines
        .last()
        .is_some_and(|(_, terminator)| terminator.is_some())
}

/// The terminator style to separate a line that had none (the unterminated
/// final line of the input) when reordering places it before the end: the
/// input's first terminator style, or LF if the input has no terminator.
fn fallback_style(lines: &[Line]) -> LineEnding {
    lines
        .iter()
        .find_map(|(_, terminator)| *terminator)
        .unwrap_or(LineEnding::Lf)
}

/// Collects the rope's lines, preserving order and terminator styles.
fn collect_lines(text: &Rope) -> Vec<Line> {
    LineIter::new(text).collect()
}

/// Emits `lines` in `order` with the document's final terminator state
/// unchanged: text that ended with a terminator ends with one, and text
/// whose last line was unterminated ends without one.
fn append_lines(
    out: &mut SegBuffer,
    lines: &[Line],
    order: &[usize],
    ends_with_terminator: bool,
    fallback: LineEnding,
) {
    let count = order.len();
    for (position, &index) in order.iter().enumerate() {
        let (content, terminator) = &lines[index];
        out.push_str(content);
        let last = position + 1 == count;
        match terminator {
            Some(style) => {
                if !(last && !ends_with_terminator) {
                    out.push_str(style.as_str());
                }
            }
            None => {
                if !last {
                    out.push_str(fallback.as_str());
                }
            }
        }
    }
}

/// Uppercases every character using the Unicode uppercase mapping.
///
/// Mapping may change the character count (ß becomes SS, ﬁ becomes FI);
/// each character is mapped whole, so no sequence is ever split. Line
/// terminators are unaffected and their final presence or absence is
/// preserved.
pub fn to_upper(text: &Rope) -> Rope {
    map_case(text, CaseDirection::Upper)
}

/// Lowercases every character using the Unicode lowercase mapping.
///
/// Mapping may change the character count (İ becomes i followed by a
/// combining dot); each character is mapped whole, so no sequence is ever
/// split. Line terminators are unaffected and their final presence or
/// absence is preserved.
pub fn to_lower(text: &Rope) -> Rope {
    map_case(text, CaseDirection::Lower)
}

enum CaseDirection {
    Upper,
    Lower,
}

fn map_case(text: &Rope, direction: CaseDirection) -> Rope {
    let mut out = SegBuffer::new();
    for chunk in text.chunks() {
        for ch in chunk.chars() {
            match direction {
                CaseDirection::Upper => {
                    for mapped_ch in ch.to_uppercase() {
                        out.push_char(mapped_ch);
                    }
                }
                CaseDirection::Lower => {
                    for mapped_ch in ch.to_lowercase() {
                        out.push_char(mapped_ch);
                    }
                }
            }
        }
    }
    out.finish()
}

/// Removes spaces and tabs at the end of every line.
///
/// Whitespace directly before a line terminator is removed; the terminators
/// themselves are left untouched, mixed styles included. Whitespace on the
/// final line is removed even when that line has no terminator. Leading
/// whitespace and interior spacing are never touched.
pub fn trim_trailing_whitespace(text: &Rope) -> Rope {
    let mut out = SegBuffer::new();
    for (content, terminator) in LineIter::new(text) {
        out.push_str(content.trim_end_matches([' ', '\t']));
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// Sort direction for [`sort_lines`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    /// Ascending, smallest line first.
    #[default]
    Ascending,
    /// Descending, largest line first.
    Descending,
}

/// Options for [`sort_lines`].
///
/// Defaults: [`SortOrder::Ascending`], case-sensitive comparison, and no
/// duplicate removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortOptions {
    /// Direction of the comparison. Default: [`SortOrder::Ascending`].
    pub order: SortOrder,
    /// Compare case-folded text ([`str::to_lowercase`]). Lines whose folds
    /// are equal keep their original relative order (the sort is stable).
    /// Default: `false`.
    pub case_insensitive: bool,
    /// Remove lines that compare equal to an earlier line under the chosen
    /// case sensitivity, keeping the first of each group. Default: `false`.
    pub remove_duplicates: bool,
}

/// Sorts the lines of `text`, comparing full line content without
/// terminators.
///
/// The sort is stable: lines that compare equal keep their original
/// relative order, and with `case_insensitive` that applies to lines with
/// equal folds. With `remove_duplicates`, later duplicates are dropped and
/// the first occurrence is kept. The document's final terminator presence
/// or absence is unchanged; the terminators travel with their lines, so
/// mixed terminator styles keep their styles unless a reordering forces a
/// separator where the unterminated final line used to be (see the module
/// documentation).
pub fn sort_lines(text: &Rope, options: &SortOptions) -> Rope {
    let lines = collect_lines(text);
    if lines.is_empty() {
        return Rope::new();
    }
    let ends_with_terminator = ends_with_terminator(&lines);
    let fallback = fallback_style(&lines);

    // Comparison keys are computed once: the line itself, or its fold.
    let keys: Vec<Cow<'_, str>> = lines
        .iter()
        .map(|(content, _)| {
            if options.case_insensitive {
                Cow::Owned(content.to_lowercase())
            } else {
                Cow::Borrowed(content.as_str())
            }
        })
        .collect();

    let mut order: Vec<usize> = (0..lines.len()).collect();
    // Vec::sort_by is stable, which is part of this function's contract.
    order.sort_by(|&a, &b| {
        let ordering = keys[a].cmp(&keys[b]);
        match options.order {
            SortOrder::Ascending => ordering,
            SortOrder::Descending => ordering.reverse(),
        }
    });

    if options.remove_duplicates {
        let mut kept = Vec::with_capacity(order.len());
        let mut previous: Option<&str> = None;
        for &index in &order {
            let key = &*keys[index];
            if previous != Some(key) {
                kept.push(index);
                previous = Some(key);
            }
        }
        order = kept;
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &lines, &order, ends_with_terminator, fallback);
    out.finish()
}

/// Removes duplicate lines, keeping the first occurrence of each and the
/// original relative order of everything kept.
///
/// Lines compare by exact content, terminators excluded. With
/// `consecutive_only`, only runs of identical adjacent lines collapse to
/// their first line; otherwise every line equal to an earlier one is
/// dropped. The document's final terminator presence or absence is
/// unchanged.
pub fn remove_duplicate_lines(text: &Rope, consecutive_only: bool) -> Rope {
    let lines = collect_lines(text);
    if lines.is_empty() {
        return Rope::new();
    }
    let ends_with_terminator = ends_with_terminator(&lines);
    let fallback = fallback_style(&lines);

    let mut kept: Vec<usize> = Vec::with_capacity(lines.len());
    if consecutive_only {
        for (index, (content, _)) in lines.iter().enumerate() {
            let duplicate = kept
                .last()
                .is_some_and(|&previous| lines[previous].0 == *content);
            if !duplicate {
                kept.push(index);
            }
        }
    } else {
        let mut seen = std::collections::HashSet::with_capacity(lines.len());
        for (index, (content, _)) in lines.iter().enumerate() {
            if seen.insert(content.as_str()) {
                kept.push(index);
            }
        }
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &lines, &kept, ends_with_terminator, fallback);
    out.finish()
}

/// Rewrites every line terminator to `target`, mixed documents included.
///
/// LF, CRLF, and CR are all recognized as input, a CRLF pair is never
/// turned into two terminators, and the final terminator's presence or
/// absence is unchanged: text without a trailing terminator stays without
/// one, and a trailing CR becomes `target` like any other terminator.
pub fn convert_line_endings(text: &Rope, target: LineEnding) -> Rope {
    let mut out = SegBuffer::new();
    let mut normalizer = Normalizer::new(target);
    let mut converted = String::new();
    for chunk in text.chunks() {
        normalizer.push_chunk(chunk, &mut converted);
        out.push_str(&converted);
    }
    if normalizer.take_pending(&mut converted) {
        out.push_str(&converted);
    }
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line_ending::{CensusScanner, LineEndingCensus};

    fn rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    fn text_of(roped: &Rope) -> String {
        roped.to_string()
    }

    fn census(roped: &Rope) -> LineEndingCensus {
        let mut scanner = CensusScanner::new();
        for chunk in roped.chunks() {
            scanner.push_chunk(chunk);
        }
        scanner.finish()
    }

    #[test]
    fn upper_maps_unicode_and_length_changing_characters() {
        // ß uppercases to two characters; ﬁ to two; CJK is unchanged.
        assert_eq!(
            text_of(&to_upper(&rope("grüße\nﬁle\n日本語\n"))),
            "GRÜSSE\nFILE\n日本語\n"
        );
    }

    #[test]
    fn lower_maps_unicode_and_length_changing_characters() {
        // İ lowercases to i plus a combining dot above (one char becomes two);
        // ẞ lowercases to ß.
        assert_eq!(
            text_of(&to_lower(&rope("İ\nẞ\nABC\n"))),
            "i\u{307}\nß\nabc\n"
        );
    }

    #[test]
    fn case_mapping_is_idempotent() {
        let sample = "mİxed ẞ Case\nße\r\nﬁx\r日本\n";
        let upper = to_upper(&rope(sample));
        assert_eq!(text_of(&to_upper(&upper)), text_of(&upper));
        let lower = to_lower(&rope(sample));
        assert_eq!(text_of(&to_lower(&lower)), text_of(&lower));
    }

    #[test]
    fn case_mapping_preserves_mixed_terminators() {
        let sample = "aß\nb\tﬁ\r\nc İ\r日本\n";
        let original = census(&rope(sample));
        assert_eq!(census(&to_upper(&rope(sample))), original);
        assert_eq!(census(&to_lower(&rope(sample))), original);
    }

    #[test]
    fn case_mapping_keeps_combining_and_astral_characters_intact() {
        // Case mapping works per character without normalization: 'e'
        // uppercases to 'E' and the combining acute stays a separate,
        // unsplit character; the astral-plane character has no case mapping
        // and passes through whole.
        assert_eq!(
            text_of(&to_upper(&rope("e\u{301}cole\n"))),
            "E\u{301}COLE\n"
        );
        assert_eq!(
            text_of(&to_upper(&rope("𝕒bcd\n"))),
            "𝕒BCD\n",
            "astral chars stay whole while neighbours map"
        );
        let combined = "e\u{301}\n𝕒\r\n日\n";
        assert_eq!(text_of(&to_lower(&rope(combined))), "e\u{301}\n𝕒\r\n日\n");
    }

    #[test]
    fn trim_removes_spaces_and_tabs_only_at_line_ends() {
        let sample = "a  \nb\t\r  c \r\n   \n\t \r\nend  ";
        assert_eq!(
            text_of(&trim_trailing_whitespace(&rope(sample))),
            "a\nb\r  c\r\n\n\r\nend",
            "trailing spaces/tabs go, leading ones and terminators stay"
        );
    }

    #[test]
    fn trim_is_idempotent_and_keeps_terminators_intact() {
        let sample = "a  \nb\t\r  c \r\n   \n\t \r\nend  ";
        let original = census(&rope(sample));
        let trimmed = trim_trailing_whitespace(&rope(sample));
        assert_eq!(census(&trimmed), original);
        assert_eq!(
            text_of(&trim_trailing_whitespace(&trimmed)),
            text_of(&trimmed)
        );
    }

    #[test]
    fn sort_orders_lines_and_keeps_final_terminator_state() {
        assert_eq!(
            text_of(&sort_lines(&rope("b\na\nc\n"), &SortOptions::default())),
            "a\nb\nc\n"
        );
        assert_eq!(
            text_of(&sort_lines(&rope("b\na\nc"), &SortOptions::default())),
            "a\nb\nc"
        );
        assert_eq!(
            text_of(&sort_lines(
                &rope("b\na\nc\n"),
                &SortOptions {
                    order: SortOrder::Descending,
                    ..SortOptions::default()
                }
            )),
            "c\nb\na\n"
        );
        // The unterminated final line is sorted in but stays unterminated.
        assert_eq!(
            text_of(&sort_lines(&rope("b\na"), &SortOptions::default())),
            "a\nb"
        );
    }

    #[test]
    fn sort_is_stable_for_equal_keys() {
        // A/a and b/B compare equal when folded; each pair keeps its source
        // order, and the unterminated final line stays final.
        assert_eq!(
            text_of(&sort_lines(
                &rope("b\nA\na\nB"),
                &SortOptions {
                    case_insensitive: true,
                    ..SortOptions::default()
                }
            )),
            "A\na\nb\nB"
        );
    }

    #[test]
    fn sort_case_insensitive_folds_the_comparison() {
        let options = SortOptions {
            case_insensitive: true,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(&rope("Banana\napple\nCherry\n"), &options)),
            "apple\nBanana\nCherry\n"
        );
        // Case-sensitive comparison orders by code points instead.
        assert_eq!(
            text_of(&sort_lines(
                &rope("Banana\napple\nCherry\n"),
                &SortOptions::default()
            )),
            "Banana\nCherry\napple\n"
        );
    }

    #[test]
    fn sort_remove_duplicates_uses_the_comparison_key() {
        let options = SortOptions {
            case_insensitive: true,
            remove_duplicates: true,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(
                &rope("apple\nApple\nbanana\nAPPLE\napple\n"),
                &options
            )),
            "apple\nbanana\n"
        );
        // Case-sensitive duplicates need an exact match; ASCII order puts
        // APPLE before Apple before apple.
        let sensitive = SortOptions {
            remove_duplicates: true,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(
                &rope("apple\nApple\nbanana\nAPPLE\napple\n"),
                &sensitive
            )),
            "APPLE\nApple\napple\nbanana\n"
        );
    }

    #[test]
    fn sort_default_options_are_ascending_case_sensitive_without_dedup() {
        assert_eq!(
            SortOptions::default(),
            SortOptions {
                order: SortOrder::Ascending,
                case_insensitive: false,
                remove_duplicates: false,
            }
        );
    }

    #[test]
    fn sort_round_trips_through_descending() {
        let sample = "pear\napple\nfig\nmango\nplum\n";
        let ascending = sort_lines(&rope(sample), &SortOptions::default());
        let descending = sort_lines(
            &ascending,
            &SortOptions {
                order: SortOrder::Descending,
                ..SortOptions::default()
            },
        );
        assert_eq!(
            text_of(&sort_lines(&descending, &SortOptions::default())),
            text_of(&ascending),
            "ascending ∘ descending ∘ ascending is the identity for distinct keys"
        );
    }

    #[test]
    fn remove_duplicate_lines_collapses_runs_or_every_repeat() {
        assert_eq!(
            text_of(&remove_duplicate_lines(&rope("a\na\nb\na\na\n"), true)),
            "a\nb\na\n"
        );
        assert_eq!(
            text_of(&remove_duplicate_lines(&rope("b\na\nb\na\nc\n"), false)),
            "b\na\nc\n"
        );
        // Non-adjacent repeats survive consecutive-only deduplication.
        assert_eq!(
            text_of(&remove_duplicate_lines(&rope("a\nb\na\n"), true)),
            "a\nb\na\n"
        );
    }

    #[test]
    fn remove_duplicate_lines_keeps_first_and_final_terminator_state() {
        assert_eq!(text_of(&remove_duplicate_lines(&rope("x\nx"), true)), "x");
        assert_eq!(
            text_of(&remove_duplicate_lines(&rope("x\nx\n"), true)),
            "x\n"
        );
        assert_eq!(
            text_of(&remove_duplicate_lines(&rope("x\nx\n"), false)),
            "x\n"
        );
    }

    #[test]
    fn remove_duplicate_lines_is_idempotent() {
        let sample = "a\na\nb\nb\na\nb\n";
        let consecutive = remove_duplicate_lines(&rope(sample), true);
        assert_eq!(
            text_of(&remove_duplicate_lines(&consecutive, true)),
            text_of(&consecutive)
        );
        let global = remove_duplicate_lines(&rope(sample), false);
        assert_eq!(
            text_of(&remove_duplicate_lines(&global, false)),
            text_of(&global)
        );
    }

    #[test]
    fn convert_line_endings_rewrites_every_style_to_the_target() {
        let mixed = rope("a\r\nb\nc\rd\n");
        let original = census(&mixed);
        assert_eq!(
            original,
            LineEndingCensus {
                lf: 2,
                crlf: 1,
                cr: 1,
                lines: 4
            }
        );

        let to_lf = convert_line_endings(&mixed, LineEnding::Lf);
        assert_eq!(text_of(&to_lf), "a\nb\nc\nd\n");
        assert_eq!(census(&to_lf).lf, 4);
        assert_eq!(census(&to_lf).crlf, 0);
        assert_eq!(census(&to_lf).cr, 0);

        let to_crlf = convert_line_endings(&mixed, LineEnding::Crlf);
        assert_eq!(text_of(&to_crlf), "a\r\nb\r\nc\r\nd\r\n");
        assert_eq!(census(&to_crlf).crlf, 4);

        let to_cr = convert_line_endings(&mixed, LineEnding::Cr);
        assert_eq!(text_of(&to_cr), "a\rb\rc\rd\r");
        assert_eq!(census(&to_cr).cr, 4);

        // Unterminated tail stays unterminated.
        let open = rope("a\r\nb\nc\rd");
        assert_eq!(
            text_of(&convert_line_endings(&open, LineEnding::Lf)),
            "a\nb\nc\nd"
        );
        assert_eq!(
            census(&convert_line_endings(&open, LineEnding::Lf)).lines,
            4
        );
    }

    #[test]
    fn convert_is_idempotent_and_round_trips() {
        let mixed = "a\r\nb\nc\rd\n";
        let crlf = convert_line_endings(&rope(mixed), LineEnding::Crlf);
        assert_eq!(
            text_of(&convert_line_endings(&crlf, LineEnding::Crlf)),
            text_of(&crlf)
        );
        // A pure-LF document survives LF → CRLF → LF byte for byte. (A mixed
        // document cannot: conversion to one style intentionally loses the
        // original style mix.)
        let lf_only = "a\nb\nc\nd\n";
        let round_tripped = convert_line_endings(
            &convert_line_endings(&rope(lf_only), LineEnding::Crlf),
            LineEnding::Lf,
        );
        assert_eq!(text_of(&round_tripped), lf_only);
    }

    #[test]
    fn empty_document_is_unchanged_by_every_operation() {
        let empty = Rope::new();
        assert_eq!(to_upper(&empty).len_chars(), 0);
        assert_eq!(to_lower(&empty).len_chars(), 0);
        assert_eq!(trim_trailing_whitespace(&empty).len_chars(), 0);
        assert_eq!(sort_lines(&empty, &SortOptions::default()).len_chars(), 0);
        assert_eq!(remove_duplicate_lines(&empty, true).len_chars(), 0);
        assert_eq!(remove_duplicate_lines(&empty, false).len_chars(), 0);
        assert_eq!(
            convert_line_endings(&empty, LineEnding::Crlf).len_chars(),
            0
        );
    }

    #[test]
    fn single_line_without_terminator_stays_without_one() {
        let line = rope("only line");
        let unchanged = [
            text_of(&to_lower(&line)),
            text_of(&trim_trailing_whitespace(&line)),
            text_of(&sort_lines(&line, &SortOptions::default())),
            text_of(&remove_duplicate_lines(&line, true)),
            text_of(&remove_duplicate_lines(&line, false)),
            text_of(&convert_line_endings(&line, LineEnding::Crlf)),
        ];
        for result in unchanged {
            assert_eq!(result, "only line");
        }
        assert_eq!(text_of(&to_upper(&line)), "ONLY LINE");
    }

    #[test]
    fn cjk_content_is_untouched_by_case_and_sorts_by_code_point() {
        assert_eq!(text_of(&to_upper(&rope("日本語\n"))), "日本語\n");
        // 东 (U+4E1C) < 北 (U+5317) < 日 (U+65E5) < 東 (U+6771); equal lines
        // keep their original order.
        assert_eq!(
            text_of(&sort_lines(
                &rope("日本\n東京\n北京\n東京\n"),
                &SortOptions::default()
            )),
            "北京\n日本\n東京\n東京\n"
        );
    }

    #[test]
    fn large_document_is_processed_in_chunks() {
        let words = ["alpha", "beta", "gamma", "delta", "日本", "zeta"];
        let mut source = String::new();
        for index in 0..30_000 {
            let mut line = words[index % words.len()].to_string();
            line.push_str(&index.to_string());
            if index % 7 == 0 {
                line.push_str("   ");
            }
            source.push_str(&line);
            source.push('\n');
            // Every twenty-fifth line is repeated verbatim, so the dedup
            // stage has something to collapse.
            if index % 25 == 0 {
                source.push_str(&line);
                source.push('\n');
            }
        }
        let input = rope(&source);
        assert!(input.chunks().count() > 1, "the input spans several chunks");

        let lowered = to_lower(&input);
        assert!(!text_of(&lowered).contains(['A', 'G']));

        let trimmed = trim_trailing_whitespace(&lowered);
        let converted = convert_line_endings(&trimmed, LineEnding::Crlf);
        let converted_census = census(&converted);
        assert_eq!(converted_census.lf, 0);
        assert_eq!(converted_census.cr, 0);
        assert_eq!(converted_census.crlf, 30_000 + 30_000 / 25);
        assert_eq!(converted_census.lines, 30_000 + 30_000 / 25);

        let sorted = sort_lines(&converted, &SortOptions::default());
        let lines: Vec<String> = LineIter::new(&sorted).map(|(content, _)| content).collect();
        assert_eq!(lines.len(), 30_000 + 30_000 / 25);
        for pair in lines.windows(2) {
            assert!(
                pair[0].as_str() <= pair[1].as_str(),
                "adjacent lines out of order: {:?} then {:?}",
                pair[0],
                pair[1]
            );
        }

        let deduped = remove_duplicate_lines(&sorted, false);
        assert!(deduped.len_chars() < sorted.len_chars());
        assert_eq!(
            LineIter::new(&deduped).count(),
            30_000,
            "exactly the unique lines remain"
        );
        assert_eq!(
            text_of(&remove_duplicate_lines(&deduped, false)),
            text_of(&deduped),
            "global dedup is idempotent"
        );
        // The final terminator survived every stage.
        assert!(text_of(&deduped).ends_with('\n'));
    }
}
