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
pub(crate) struct SegBuffer {
    builder: RopeBuilder,
    buf: String,
}

impl SegBuffer {
    pub(crate) fn new() -> SegBuffer {
        SegBuffer {
            builder: RopeBuilder::new(),
            buf: String::new(),
        }
    }

    pub(crate) fn push_str(&mut self, text: &str) {
        self.buf.push_str(text);
        if self.buf.len() >= SEGMENT_FLUSH {
            self.flush();
        }
    }

    pub(crate) fn push_char(&mut self, ch: char) {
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

    pub(crate) fn finish(mut self) -> Rope {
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
pub(crate) type Line = (String, Option<LineEnding>);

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
pub(crate) fn ends_with_terminator(lines: &[Line]) -> bool {
    lines
        .last()
        .is_some_and(|(_, terminator)| terminator.is_some())
}

/// The terminator style to separate a line that had none (the unterminated
/// final line of the input) when reordering places it before the end: the
/// input's first terminator style, or LF if the input has no terminator.
pub(crate) fn fallback_style(lines: &[Line]) -> LineEnding {
    lines
        .iter()
        .find_map(|(_, terminator)| *terminator)
        .unwrap_or(LineEnding::Lf)
}

/// Collects the rope's lines, preserving order and terminator styles.
pub(crate) fn collect_lines(text: &Rope) -> Vec<Line> {
    LineIter::new(text).collect()
}

/// Emits `lines` in `order` with the document's final terminator state
/// unchanged: text that ended with a terminator ends with one, and text
/// whose last line was unterminated ends without one.
pub(crate) fn append_lines(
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

/// Sort direction for [`sort_lines`] and [`sort_lines_decimal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    /// Ascending, smallest line first.
    #[default]
    Ascending,
    /// Descending, largest line first.
    Descending,
}

/// What the lines compare by, matching the Notepad++ sort commands.
///
/// [`SortMode::Lexicographic`] is the classic text sort. [`SortMode::Integer`]
/// compares embedded runs of digits by numeric value (Notepad++'s "Sort Lines
/// As Integers"), so `item2` sorts before `item10`. [`SortMode::ByLength`]
/// compares character counts. [`SortMode::Reverse`] and [`SortMode::Random`]
/// reorder without comparing at all. Decimal sorting by value lives in
/// [`sort_lines_decimal`], because a line a number cannot parse cancels the
/// whole operation instead of ordering it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortMode {
    /// Text comparison of the full line content.
    #[default]
    Lexicographic,
    /// Natural numeric comparison of digit runs inside the line.
    Integer,
    /// Comparison of line lengths in characters.
    ByLength,
    /// Reverse of the original order.
    Reverse,
    /// Seeded shuffle of the original order.
    Random,
}

/// Options for [`sort_lines`].
///
/// Defaults: [`SortOrder::Ascending`], [`SortMode::Lexicographic`],
/// case-sensitive comparison, and no duplicate removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SortOptions {
    /// Direction of the comparison. Default: [`SortOrder::Ascending`].
    pub order: SortOrder,
    /// What the lines compare by. Default: [`SortMode::Lexicographic`].
    pub mode: SortMode,
    /// Compare case-folded text ([`str::to_lowercase`]) in the lexicographic
    /// mode. Lines whose folds are equal keep their original relative order
    /// (the sort is stable). Other modes ignore this. Default: `false`.
    pub case_insensitive: bool,
    /// Remove lines that compare equal to an earlier line under the chosen
    /// case sensitivity, keeping the first of each group. Applies to the
    /// lexicographic mode only. Default: `false`.
    pub remove_duplicates: bool,
    /// Seed for [`SortMode::Random`]; the same seed reproduces the same
    /// shuffle. Default: `0`.
    pub seed: u64,
}

/// Sorts the lines of `text` under `options`, comparing full line content
/// without terminators.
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
    match options.mode {
        SortMode::Lexicographic => {
            // Vec::sort_by is stable, which is part of this function's
            // contract.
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
        }
        SortMode::Integer => {
            order.sort_by(|&a, &b| {
                let ordering = compare_integer_lines(&keys[a], &keys[b]);
                match options.order {
                    SortOrder::Ascending => ordering,
                    SortOrder::Descending => ordering.reverse(),
                }
            });
        }
        SortMode::ByLength => {
            order.sort_by(|&a, &b| {
                let ordering = lines[a].0.chars().count().cmp(&lines[b].0.chars().count());
                match options.order {
                    SortOrder::Ascending => ordering,
                    SortOrder::Descending => ordering.reverse(),
                }
            });
        }
        SortMode::Reverse => {
            // The reference reverse command ignores the direction flag.
            order.reverse();
        }
        SortMode::Random => {
            shuffle(&mut order, options.seed);
        }
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &lines, &order, ends_with_terminator, fallback);
    out.finish()
}

/// Shuffles `order` with a xorshift generator, so a seed reproduces the
/// shuffle exactly (the reference shuffles with a time-based seed).
fn shuffle(order: &mut [usize], seed: u64) {
    if order.len() < 2 {
        return;
    }
    let mut state = seed | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    // Fisher-Yates from the end, the same direction the standard library's
    // shuffle uses, so equal seeds over equal slices produce equal results.
    for index in (1..order.len()).rev() {
        let pick = (next() % (index as u64 + 1)) as usize;
        order.swap(index, pick);
    }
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

/// Compares two lines the way Notepad++'s "Sort Lines As Integers" does:
/// digit runs compare by numeric value, everything else by text.
///
/// This ports the reference comparator from `MISC/Common/Sorters.h` with
/// its edge cases: a run of digits may carry a sign, runs compare by length
/// first (so arbitrarily large numbers work without ever being parsed),
/// leading zeros order smaller when values tie, and the text between digit
/// runs compares as ordinary characters.
fn compare_integer_lines(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let is_digit = |c: char| c.is_ascii_digit();

    // Lexicographic comparison of the remaining suffixes, matching the
    // reference's substring `compare` when one line runs out first.
    fn cmp_chars(a: &[char], b: &[char]) -> Ordering {
        a.cmp(b)
    }

    let mut ai = 0usize;
    let mut bi = 0usize;
    let mut result: i64 = 0;
    while result == 0 {
        if ai >= a.len() || bi >= b.len() {
            result = match cmp_chars(&a[ai.min(a.len())..], &b[bi.min(b.len())..]) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            };
            break;
        }

        let mut a_is_number = is_digit(a[ai]);
        let mut b_is_number = is_digit(b[bi]);

        let mut a_sign = 1i64;
        if !a_is_number && ai + 1 < a.len() {
            a_is_number = a[ai] == '-' && is_digit(a[ai + 1]);
            a_sign = -1;
        }

        let mut b_sign = 1i64;
        if !b_is_number && bi + 1 < b.len() {
            b_is_number = b[bi] == '-' && is_digit(b[bi + 1]);
            b_sign = -1;
        }

        if a_is_number != b_is_number {
            // One side starts a number and the other starts text: compare
            // the two current characters and advance both. Equal characters
            // (two dashes, for example) keep the loop going.
            result = a[ai] as i64 - b[bi] as i64;
            ai += 1;
            bi += 1;
        } else if a_is_number {
            if a_sign != b_sign {
                result = if a_sign == 1 { 1 } else { -1 };
            } else {
                if a_sign == -1 {
                    ai += 1;
                    bi += 1;
                }

                let a_run_end = a[ai..]
                    .iter()
                    .position(|c| !is_digit(*c))
                    .map_or(a.len(), |offset| ai + offset);
                let b_run_end = b[bi..]
                    .iter()
                    .position(|c| !is_digit(*c))
                    .map_or(b.len(), |offset| bi + offset);

                let mut a_zeros = 0i64;
                while ai < a.len() && a[ai] == '0' {
                    a_zeros += 1;
                    ai += 1;
                }
                let mut b_zeros = 0i64;
                while bi < b.len() && b[bi] == '0' {
                    b_zeros += 1;
                    bi += 1;
                }

                // The run ends were measured before stripping zeros, so the
                // remaining lengths are the significant-digit counts.
                let a_digits = a_run_end - ai;
                let b_digits = b_run_end - bi;
                if a_digits > b_digits {
                    result = a_sign;
                } else if a_digits < b_digits {
                    result = -a_sign;
                } else {
                    while result == 0
                        && ai < a.len()
                        && is_digit(a[ai])
                        && bi < b.len()
                        && is_digit(b[bi])
                    {
                        result = (a[ai] as i64 - b[bi] as i64) * a_sign;
                        ai += 1;
                        bi += 1;
                    }
                    // Equal values: more leading zeros orders first.
                    if result == 0 {
                        result = b_zeros - a_zeros;
                    }
                }
            }
        } else {
            // Both text: a leading dash belongs to neither chunk; a chunk
            // ends at the next nonzero digit or dash, exactly as the
            // reference's `find_first_of(L"1234567890-")`.
            if a[ai] == '-' {
                ai += 1;
            }
            if b[bi] == '-' {
                bi += 1;
            }
            let a_chunk_end = a[ai..]
                .iter()
                .position(|c| *c == '-' || (is_digit(*c) && *c != '0'))
                .map_or(a.len(), |offset| ai + offset);
            let b_chunk_end = b[bi..]
                .iter()
                .position(|c| *c == '-' || (is_digit(*c) && *c != '0'))
                .map_or(b.len(), |offset| bi + offset);
            result = match cmp_chars(&a[ai..a_chunk_end], &b[bi..b_chunk_end]) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            };
            ai = a_chunk_end;
            bi = b_chunk_end;
        }
    }
    result.cmp(&0)
}

/// The decimal separator [`sort_lines_decimal`] expects in a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecimalSeparator {
    /// European form: `3,5`.
    Comma,
    /// English form: `3.5`.
    Dot,
}

/// Sorts the lines of `text` by the leading number on each line, the way
/// Notepad++'s "Sort Lines As Decimals" commands do.
///
/// Only the leading admissible part of each line participates: spaces,
/// tabs, digits, the chosen separator, and a sign. Everything from the
/// first other character on is ignored, so `12 apples` sorts as `12`, and
/// `+3` has no admissible part at all. Whitespace-only lines sort as
/// empties, grouped at the top for an ascending sort and at the bottom for
/// a descending one, keeping their original relative order. Lines whose
/// admissible part is not a number cancel the whole operation: the error
/// carries the 0-based index of the first such line and the input is left
/// untouched.
pub fn sort_lines_decimal(
    text: &Rope,
    order: SortOrder,
    separator: DecimalSeparator,
) -> Result<Rope, usize> {
    let lines = collect_lines(text);
    if lines.is_empty() {
        return Ok(Rope::new());
    }
    let ends_with_terminator = ends_with_terminator(&lines);
    let fallback = fallback_style(&lines);

    let mut empties: Vec<usize> = Vec::new();
    let mut numbers: Vec<(usize, f64)> = Vec::new();
    for (index, (content, _)) in lines.iter().enumerate() {
        let admissible: String = content
            .chars()
            .take_while(|c| match separator {
                DecimalSeparator::Comma => {
                    matches!(c, ' ' | '\t' | '\r' | '\n' | ',' | '-' | '0'..='9')
                }
                DecimalSeparator::Dot => {
                    matches!(c, ' ' | '\t' | '\r' | '\n' | '.' | '-' | '0'..='9')
                }
            })
            .collect();
        let admissible = match separator {
            DecimalSeparator::Comma => admissible.replace(',', "."),
            DecimalSeparator::Dot => admissible,
        };
        // A line of nothing but whitespace counts as empty.
        if admissible
            .chars()
            .all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
        {
            empties.push(index);
            continue;
        }
        match parse_leading_double(&admissible) {
            Some(value) if value.is_finite() => numbers.push((index, value)),
            // No number at all, or one too large for a double (the
            // reference treats an out-of-range conversion the same way).
            _ => return Err(index),
        }
    }

    // Stable, so equal values keep their original relative order.
    numbers.sort_by(|a, b| {
        let ordering = a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal);
        match order {
            SortOrder::Ascending => ordering,
            SortOrder::Descending => ordering.reverse(),
        }
    });

    let mut order_vec = Vec::with_capacity(lines.len());
    match order {
        SortOrder::Ascending => {
            order_vec.extend(empties.iter().copied());
            order_vec.extend(numbers.iter().map(|(index, _)| *index));
        }
        SortOrder::Descending => {
            order_vec.extend(numbers.iter().map(|(index, _)| *index));
            order_vec.extend(empties.iter().copied());
        }
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &lines, &order_vec, ends_with_terminator, fallback);
    Ok(out.finish())
}

/// Parses the leading decimal number out of `s`, the way `wcstod` does:
/// leading whitespace is skipped, an optional sign precedes digits with an
/// optional fraction, and anything from the first non-number character on
/// is ignored. `None` means "no number at all" (the reference throws).
fn parse_leading_double(s: &str) -> Option<f64> {
    let rest = s.trim_start_matches([' ', '\t', '\n', '\r']);
    let mut chars = rest.chars().peekable();
    let mut number = String::with_capacity(rest.len());

    if chars.peek() == Some(&'-') {
        number.push('-');
        chars.next();
    }

    let mut digits = 0usize;
    while let Some(c) = chars.peek() {
        if c.is_ascii_digit() {
            number.push(*c);
            digits += 1;
            chars.next();
        } else {
            break;
        }
    }
    if chars.peek() == Some(&'.') {
        number.push('.');
        chars.next();
        while let Some(c) = chars.peek() {
            if c.is_ascii_digit() {
                number.push(*c);
                digits += 1;
                chars.next();
            } else {
                break;
            }
        }
    }
    if digits == 0 {
        // A lone sign or dot is not a number.
        return None;
    }
    number.parse::<f64>().ok()
}

/// Characters the reference treats as single quotes in the case
/// conversions: the ASCII apostrophe and the typographic pair.
fn is_single_quote(ch: char) -> bool {
    matches!(ch, '\'' | '\u{2019}' | '\u{2018}')
}

fn push_upper(out: &mut SegBuffer, ch: char) {
    for mapped in ch.to_uppercase() {
        out.push_char(mapped);
    }
}

fn push_lower(out: &mut SegBuffer, ch: char) {
    for mapped in ch.to_lowercase() {
        out.push_char(mapped);
    }
}

/// Converts to Proper Case (title case), the way Notepad++'s
/// "Proper Case" commands do.
///
/// A character that starts a word — the first character of the text, or one
/// that follows a non-alphanumeric — is uppercased; everything else is
/// lowercased unless `blend` is set, in which case middles keep their
/// casing (the reference's FORCE and BLEND variants). A letter right after
/// a single quote that itself follows a letter or digit keeps lowercase in
/// force mode, so `don't` becomes `Don't`, not `Don'T`. Line terminators
/// are ordinary non-alphanumeric characters and start new words.
pub fn to_title_case(text: &Rope, blend: bool) -> Rope {
    let mut out = SegBuffer::new();
    let mut previous: Option<char> = None;
    let mut before_previous: Option<char> = None;
    for ch in text.chars() {
        if ch.is_alphabetic() {
            let after_quote = matches!((previous, before_previous), (Some(p), Some(p2)) if is_single_quote(p) && p2.is_alphanumeric());
            let word_start = previous.is_none_or(|p| !p.is_alphanumeric());
            if after_quote {
                if !blend {
                    push_lower(&mut out, ch);
                } else {
                    out.push_char(ch);
                }
            } else if word_start {
                push_upper(&mut out, ch);
            } else if !blend {
                push_lower(&mut out, ch);
            } else {
                out.push_char(ch);
            }
        } else {
            out.push_char(ch);
        }
        before_previous = previous;
        previous = Some(ch);
    }
    out.finish()
}

/// Converts to Sentence case, the way Notepad++'s "Sentence case" commands
/// do.
///
/// The first letter after a sentence boundary is uppercased; later letters
/// are lowercased unless `blend` is set (the reference's FORCE and BLEND
/// variants). A boundary is `.` `!` or `?` followed by anything but an
/// alphanumeric, or a blank line: a doubled CR or doubled LF. A single line
/// break is not a boundary, so wrapped sentences keep going. A lone `i`
/// between a space, `(` or quote before and a space or quote after becomes
/// `I` even mid-sentence, the reference's personal-pronoun exception.
pub fn to_sentence_case(text: &Rope, blend: bool) -> Rope {
    let mut out = SegBuffer::new();
    let mut new_sentence = true;
    let mut was_eol_cr = false;
    let mut was_eol_lf = false;
    let mut previous: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let next = chars.peek().copied();
        if ch.is_alphabetic() {
            // The standalone-i exception applies when the letter survives
            // as lowercase i: sentence starts are already uppercased.
            let standalone_i = ch == 'i'
                && !new_sentence
                && matches!(previous, Some(p) if p.is_whitespace() || p == '(' || p == '"')
                && matches!(next, Some(n) if n.is_whitespace() || n == '\'');
            if standalone_i {
                out.push_char('I');
            } else if new_sentence {
                push_upper(&mut out, ch);
                new_sentence = false;
            } else if !blend {
                push_lower(&mut out, ch);
            } else {
                out.push_char(ch);
            }
            was_eol_cr = false;
            was_eol_lf = false;
        } else if ch == '.' || ch == '!' || ch == '?' {
            // A punctuation mark followed by an alphanumeric (or by the end
            // of the text) does not end a sentence: 3.5 and e.g. stay one.
            new_sentence = match next {
                None => false,
                Some(n) => !n.is_alphanumeric(),
            };
            out.push_char(ch);
        } else if ch == '\r' {
            if was_eol_cr {
                new_sentence = true;
            } else {
                was_eol_cr = true;
            }
            out.push_char(ch);
        } else if ch == '\n' {
            if was_eol_lf {
                new_sentence = true;
            } else {
                was_eol_lf = true;
            }
            out.push_char(ch);
        } else {
            out.push_char(ch);
        }
        previous = Some(ch);
    }
    out.finish()
}

/// Inverts the case of every cased character; uncased characters pass
/// through. Notepad++'s "iNVERT cASE".
pub fn to_invert_case(text: &Rope) -> Rope {
    let mut out = SegBuffer::new();
    for ch in text.chars() {
        if ch.is_lowercase() {
            push_upper(&mut out, ch);
        } else {
            push_lower(&mut out, ch);
        }
    }
    out.finish()
}

/// Randomly uppercases or lowercases every alphabetic character.
/// Notepad++'s "ranDOm CasE".
///
/// The reference seeds from the clock; this core takes an explicit seed so
/// the result is reproducible and testable, and the application passes a
/// fresh seed for each invocation.
pub fn to_random_case(text: &Rope, seed: u64) -> Rope {
    let mut out = SegBuffer::new();
    let mut state = seed | 1;
    for ch in text.chars() {
        if ch.is_alphabetic() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if state & 1 == 1 {
                push_upper(&mut out, ch);
            } else {
                push_lower(&mut out, ch);
            }
        } else {
            out.push_char(ch);
        }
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
                mode: SortMode::Lexicographic,
                case_insensitive: false,
                remove_duplicates: false,
                seed: 0,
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

    #[test]
    fn integer_sort_compares_digit_runs_numerically() {
        let options = SortOptions {
            mode: SortMode::Integer,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(
                &rope("item10\nitem2\nitem1\nItem1\n"),
                &options
            )),
            "Item1\nitem1\nitem2\nitem10\n"
        );
    }

    #[test]
    fn integer_sort_handles_negatives_zeros_and_big_numbers() {
        let options = SortOptions {
            mode: SortMode::Integer,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(&rope("-3\n7\n-10\n0\n"), &options)),
            "-10\n-3\n0\n7\n"
        );
        // Values beyond 64-bit still compare by run length.
        assert_eq!(
            text_of(&sort_lines(
                &rope(&format!(
                    "{}{}\n{}{}\n",
                    "9",
                    "0".repeat(40),
                    "1",
                    "0".repeat(40)
                )),
                &options
            )),
            format!("{}{}\n{}{}\n", "1", "0".repeat(40), "9", "0".repeat(40))
        );
        // Equal values: the run with more leading zeros sorts first.
        assert_eq!(
            text_of(&sort_lines(&rope("7\n007\n"), &options)),
            "007\n7\n"
        );
    }

    #[test]
    fn integer_sort_mixed_text_ties_break_as_text() {
        let options = SortOptions {
            mode: SortMode::Integer,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(&rope("b2\na10\na2\n"), &options)),
            "a2\na10\nb2\n"
        );
    }

    #[test]
    fn length_sort_orders_by_character_count() {
        let options = SortOptions {
            mode: SortMode::ByLength,
            ..SortOptions::default()
        };
        // Equal lengths keep their original relative order (delta is first
        // in the input).
        assert_eq!(
            text_of(&sort_lines(&rope("delta\na\nhello\nab\n"), &options)),
            "a\nab\ndelta\nhello\n"
        );
        let descending = SortOptions {
            mode: SortMode::ByLength,
            order: SortOrder::Descending,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(&rope("delta\na\nhello\nab\n"), &descending)),
            "delta\nhello\nab\na\n"
        );
    }

    #[test]
    fn reverse_sort_is_the_original_order_backwards() {
        let options = SortOptions {
            mode: SortMode::Reverse,
            ..SortOptions::default()
        };
        assert_eq!(
            text_of(&sort_lines(&rope("1\n2\n3\n4\n"), &options)),
            "4\n3\n2\n1\n"
        );
    }

    #[test]
    fn random_sort_is_seedable_and_preserves_the_multiset() {
        let sample = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n";
        let seeded = SortOptions {
            mode: SortMode::Random,
            seed: 42,
            ..SortOptions::default()
        };
        let first = sort_lines(&rope(sample), &seeded);
        let second = sort_lines(&rope(sample), &seeded);
        assert_eq!(text_of(&first), text_of(&second), "a seed reproduces");
        let first_text = text_of(&first);
        let mut sorted: Vec<&str> = first_text.lines().collect();
        sorted.sort_unstable();
        assert_eq!(
            sorted,
            vec!["1", "10", "2", "3", "4", "5", "6", "7", "8", "9"],
            "the shuffle keeps every line"
        );
        let other = SortOptions {
            mode: SortMode::Random,
            seed: 7,
            ..SortOptions::default()
        };
        assert_ne!(
            text_of(&sort_lines(&rope(sample), &other)),
            text_of(&first),
            "different seeds shuffle differently"
        );
    }

    #[test]
    fn decimal_sort_orders_by_leading_number() {
        let dot = rope("2.5 apples\n10.1 bananas\n3 pears\n1 orange\n");
        let out = sort_lines_decimal(&dot, SortOrder::Ascending, DecimalSeparator::Dot).unwrap();
        assert_eq!(
            out.to_string(),
            "1 orange\n2.5 apples\n3 pears\n10.1 bananas\n"
        );
        let out = sort_lines_decimal(&dot, SortOrder::Descending, DecimalSeparator::Dot).unwrap();
        assert_eq!(
            out.to_string(),
            "10.1 bananas\n3 pears\n2.5 apples\n1 orange\n"
        );
    }

    #[test]
    fn decimal_comma_sort_treats_comma_as_separator() {
        let comma = rope("1,5\n0,5\n2\n");
        let out =
            sort_lines_decimal(&comma, SortOrder::Ascending, DecimalSeparator::Comma).unwrap();
        assert_eq!(out.to_string(), "0,5\n1,5\n2\n");
        // A dot sort sees only the integer prefix of comma lines: they
        // still sort, by the part before the comma.
        let out = sort_lines_decimal(&comma, SortOrder::Ascending, DecimalSeparator::Dot).unwrap();
        assert_eq!(out.to_string(), "0,5\n1,5\n2\n");
    }

    #[test]
    fn decimal_sort_groups_empties_by_direction() {
        let text = rope("\n7\n  \n3\n");
        let ascending =
            sort_lines_decimal(&text, SortOrder::Ascending, DecimalSeparator::Dot).unwrap();
        assert_eq!(ascending.to_string(), "\n  \n3\n7\n");
        let descending =
            sort_lines_decimal(&text, SortOrder::Descending, DecimalSeparator::Dot).unwrap();
        assert_eq!(descending.to_string(), "7\n3\n\n  \n");
    }

    #[test]
    fn decimal_sort_cancels_on_unparseable_line_without_touching_input() {
        // A dash has an admissible part but no number: the whole sort is
        // cancelled with the offending line's index.
        let text = rope("5\n-\n2\n");
        assert_eq!(
            sort_lines_decimal(&text, SortOrder::Ascending, DecimalSeparator::Dot),
            Err(1)
        );
        // Letters have no admissible part at all, so they sort as empties
        // instead of cancelling — matching the reference's empty check.
        let text = rope("5\nabc\n2\n");
        let out = sort_lines_decimal(&text, SortOrder::Ascending, DecimalSeparator::Dot).unwrap();
        assert_eq!(out.to_string(), "abc\n2\n5\n");
        // A plus sign is not admissible either, so "+3" sorts as an empty.
        let text = rope("2\n+3\n1\n");
        let out = sort_lines_decimal(&text, SortOrder::Ascending, DecimalSeparator::Dot).unwrap();
        assert_eq!(out.to_string(), "+3\n1\n2\n");
    }

    #[test]
    fn decimal_sort_ignores_text_after_the_number() {
        let text = rope("10 kg\n9 g\n9,5 g\n");
        let out = sort_lines_decimal(&text, SortOrder::Ascending, DecimalSeparator::Comma).unwrap();
        assert_eq!(out.to_string(), "9 g\n9,5 g\n10 kg\n");
    }

    #[test]
    fn title_case_uppercases_word_starts_and_lowercases_middles() {
        assert_eq!(
            text_of(&to_title_case(&rope("the quick brown FOX"), false)),
            "The Quick Brown Fox"
        );
        // Non-alphanumeric starts a new word; a line break is ordinary.
        assert_eq!(
            text_of(&to_title_case(&rope("two-part\nNAME (here)"), false)),
            "Two-Part\nName (Here)"
        );
    }

    #[test]
    fn title_case_keeps_contractions_lowercase() {
        // The apostrophe exception: a letter after a quote that follows a
        // letter or digit stays lowercase.
        assert_eq!(
            text_of(&to_title_case(&rope("don't stop"), false)),
            "Don't Stop"
        );
        assert_eq!(
            text_of(&to_title_case(&rope("don’t stop ‘here’"), false)),
            "Don’t Stop ‘Here’"
        );
    }

    #[test]
    fn title_case_blend_leaves_middles_alone() {
        assert_eq!(
            text_of(&to_title_case(&rope("hello WORLD today"), true)),
            "Hello WORLD Today"
        );
        assert_eq!(text_of(&to_title_case(&rope("don't"), true)), "Don't");
    }

    #[test]
    fn sentence_case_uppercases_after_boundaries_only() {
        assert_eq!(
            text_of(&to_sentence_case(
                &rope("hello there. general HELLO! yes?"),
                false
            )),
            "Hello there. General hello! Yes?"
        );
        // A period followed by an alphanumeric does not end the sentence.
        assert_eq!(
            text_of(&to_sentence_case(&rope("version 2.5 is out"), false)),
            "Version 2.5 is out"
        );
    }

    #[test]
    fn sentence_case_blank_lines_start_sentences_single_breaks_do_not() {
        assert_eq!(
            text_of(&to_sentence_case(
                &rope("first line\ncontinues HERE\n"),
                false
            )),
            "First line\ncontinues here\n"
        );
        assert_eq!(
            text_of(&to_sentence_case(&rope("first para\n\nsecond para"), false)),
            "First para\n\nSecond para"
        );
        // A wrapped sentence after a CRLF keeps going.
        assert_eq!(
            text_of(&to_sentence_case(&rope("one\r\ntwo\r\n\r\nthree"), false)),
            "One\r\ntwo\r\n\r\nThree"
        );
    }

    #[test]
    fn sentence_case_promotes_lone_i() {
        // The personal pronoun: surrounded by whitespace it becomes I even
        // mid-sentence, exactly as the reference promotes it.
        assert_eq!(
            text_of(&to_sentence_case(&rope("and i think it is ok"), false)),
            "And I think it is ok"
        );
        assert_eq!(
            text_of(&to_sentence_case(&rope("what i saw (i saw it)"), false)),
            "What I saw (I saw it)"
        );
    }

    #[test]
    fn sentence_case_blend_leaves_middles_alone() {
        // BLEND uppercases only the sentence-initial letter and leaves the
        // rest of every word exactly as it was.
        assert_eq!(
            text_of(&to_sentence_case(&rope("MIXED Case Text here. MORE"), true)),
            "MIXED Case Text here. MORE"
        );
        assert_eq!(
            text_of(&to_sentence_case(&rope("mixed case text here. more"), true)),
            "Mixed case text here. More"
        );
    }

    #[test]
    fn invert_case_flips_cased_characters_only() {
        assert_eq!(
            text_of(&to_invert_case(&rope("Hello World 123!"))),
            "hELLO wORLD 123!"
        );
        // The expansion convention is the codebase's shared one (ß uppercases
        // to SS, as to_upper does); the Win32 reference maps single wide
        // chars only and would leave ß alone.
        assert_eq!(text_of(&to_invert_case(&rope("äÖÜ ß"))), "Äöü SS");
    }

    #[test]
    fn random_case_only_touches_letters_and_respects_the_seed() {
        let seeded = to_random_case(&rope("abcdef ghij 123\n"), 9);
        assert_eq!(
            text_of(&seeded),
            text_of(&to_random_case(&rope("abcdef ghij 123\n"), 9))
        );
        let mut saw_upper = false;
        let mut saw_lower = false;
        for ch in seeded.to_string().chars() {
            if ch.is_ascii_alphabetic() {
                saw_upper |= ch.is_uppercase();
                saw_lower |= ch.is_lowercase();
            }
        }
        assert!(saw_upper && saw_lower, "both directions occur");
        assert_eq!(text_of(&to_random_case(&rope("123!@#"), 5)), "123!@#");
    }
}
