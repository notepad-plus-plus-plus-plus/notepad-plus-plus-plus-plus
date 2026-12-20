//! Blank-line and whitespace operations over a [`Rope`].
//!
//! These are the other half of the Text menu's whitespace tools, next to the
//! [`crate::transform`] module: trimming leading or all whitespace per line,
//! removing blank lines, and collapsing runs of blank lines. The conventions
//! are the same as there: platform-independent, GPUI-free, Unicode-safe, and
//! exact about line terminators.
//!
//! # Memory and text safety
//!
//! Nothing here materializes the document as a whole. Every operation walks
//! the rope line by line through a small state machine and streams the kept
//! text through reusable segment buffers into a [`RopeBuilder`]; the largest
//! live state is one held line plus the current blank run, never the
//! document. All iteration is char-based, so no UTF-8 sequence can be split.
//!
//! (The line iterator and segment buffer below mirror the private copies in
//! `transform.rs`; hoisting them into one internal module would touch a file
//! outside this task's scope.)
//!
//! # Line terminators
//!
//! LF, CRLF, and CR are all recognized, mixed documents included, and
//! terminators always travel with their lines: removing or collapsing lines
//! removes the terminators those lines carried and keeps every other line's
//! own style. Because no operation here reorders lines, the output ends with
//! a terminator exactly when the last *kept* line had one. In the ordinary
//! case that is the input's final terminator state; the one divergence is
//! deliberate — when the input's final line is itself blank and gets
//! removed, its missing terminator goes with it (`"a\nb\n "` becomes
//! `"a\nb\n"`, not `"a\nb"`), so removing a trailing blank line never strips
//! the separator of a real line. A blank final line without a terminator
//! therefore contributes nothing to the output.
//!
//! # What counts as blank or whitespace
//!
//! Spaces and tabs only, matching the editor's whitespace conventions and
//! the `transform` module's trimming: a line is blank when it contains
//! nothing but spaces and tabs (empty lines included), and trimming strips
//! spaces and tabs at line ends. Line terminators are never treated as
//! removable whitespace and are never trimmed.

use ropey::iter::Chars;
use ropey::{Rope, RopeBuilder};

use crate::line_ending::LineEnding;

/// Output segment size at which the buffer is handed to the rope builder.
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
/// [`crate::LineEndingCensus`].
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

/// The separator style for a line that must be separated from the next one
/// but carried no terminator of its own. Every non-final line of the input
/// carries a terminator, so this only guards a state that cannot arise; it
/// keeps the output well-formed even if that invariant ever slipped.
fn fallback_style() -> LineEnding {
    LineEnding::Lf
}

/// Whether a line is blank: empty or made up of spaces and tabs only.
fn is_blank(content: &str) -> bool {
    content.chars().all(|ch| ch == ' ' || ch == '\t')
}

/// Removes spaces and tabs at the start of every line.
///
/// Whitespace directly after a line terminator is removed; the terminators
/// themselves are left untouched, mixed styles included, as is whitespace at
/// the end of lines. Blank lines stay in place (they only lose their
/// content).
pub fn trim_leading_whitespace(text: &Rope) -> Rope {
    let mut out = SegBuffer::new();
    for (content, terminator) in LineIter::new(text) {
        out.push_str(content.trim_start_matches([' ', '\t']));
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// Removes spaces and tabs at both ends of every line.
///
/// This is [`trim_leading_whitespace`] and trailing trimming combined:
/// spaces and tabs around line content go, terminators stay exactly as they
/// were, and a line left with no content at all stays in place as a blank
/// line (removing blank lines is [`remove_blank_lines`]'s job).
pub fn trim_all_whitespace(text: &Rope) -> Rope {
    let mut out = SegBuffer::new();
    for (content, terminator) in LineIter::new(text) {
        out.push_str(content.trim_matches([' ', '\t']));
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// Removes every blank line — empty or made up of spaces and tabs only.
///
/// The terminators of removed lines go with them, so `"a\n\n\n"` becomes
/// `"a\n"` and `"a\n\nb"` becomes `"a\nb"`. Lines that carry any other
/// content are untouched, and the styles of surviving terminators are
/// unchanged (mixed documents stay mixed). If the input's final line is
/// blank and removed, its missing terminator goes with it, so a document
/// that ended `"a\nb\n "` ends up as `"a\nb\n"` — removing a trailing blank
/// line never strips the separator of a real line.
pub fn remove_blank_lines(text: &Rope) -> Rope {
    remove_lines_if(text, is_blank)
}

/// Removes every line that is truly empty: no characters at all.
///
/// This is Notepad++'s "Remove Empty Lines", which the reference
/// implements as the regex `^[\r\n]+`; lines made only of spaces and tabs
/// survive here and fall to [`remove_blank_lines`] instead (the reference's
/// "Containing Blank characters" variant). Terminator rules match
/// [`remove_blank_lines`] exactly.
pub fn remove_empty_lines(text: &Rope) -> Rope {
    remove_lines_if(text, str::is_empty)
}

/// Shared body of the two remove-variants: drops the lines `predicate`
/// accepts, terminators included.
fn remove_lines_if(text: &Rope, predicate: fn(&str) -> bool) -> Rope {
    let mut out = SegBuffer::new();
    // The last kept line, held back so the input's final line — the only one
    // that may carry no terminator — is emitted with the right ending.
    let mut held: Option<Line> = None;
    for line in LineIter::new(text) {
        let (content, terminator) = line;
        if predicate(&content) {
            if let Some((held_content, held_terminator)) = held.take() {
                out.push_str(&held_content);
                match held_terminator {
                    Some(style) => out.push_str(style.as_str()),
                    None => out.push_str(fallback_style().as_str()),
                }
            }
            continue;
        }
        match held.replace((content, terminator)) {
            Some((held_content, Some(style))) => {
                out.push_str(&held_content);
                out.push_str(style.as_str());
            }
            // A held line displaced by another kept line always has a
            // terminator: only the input's final line has none.
            Some((held_content, None)) => {
                out.push_str(&held_content);
                out.push_str(fallback_style().as_str());
            }
            None => {}
        }
    }
    if let Some((held_content, terminator)) = held {
        // The input's final line, kept: emit it with its own ending, which
        // preserves a terminator-less tail.
        out.push_str(&held_content);
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// Collapses every run of consecutive blank lines into a single empty line.
///
/// A run of two or more blank lines becomes one line with no content;
/// isolated blank lines are kept (and, like all collapsed lines, have their
/// spaces and tabs stripped). The collapsed empty line keeps the terminator
/// style of the run's first line, so `"a\r\n\n\nb"` collapses with LF, the
/// style the run started with. A run at the very end of the document keeps
/// its terminator if the run's final line carried one and contributes
/// nothing when the document's last line is an unterminated blank line.
pub fn collapse_blank_lines(text: &Rope) -> Rope {
    let mut out = SegBuffer::new();
    // The last non-blank line, held back so the input's final line — the
    // only one that may carry no terminator — is emitted with the right
    // ending.
    let mut held: Option<(String, Option<LineEnding>)> = None;
    let mut in_run = false;
    // The terminator the collapsed empty line will carry: the run's first
    // line's style. It is cleared when a blank line of the run carries no
    // terminator — only possible for a run ending at the document's
    // unterminated final line, whose collapsed line must not gain a
    // terminator that was never there.
    let mut run_style: Option<LineEnding> = None;
    for (content, terminator) in LineIter::new(text) {
        if is_blank(&content) {
            if !in_run {
                in_run = true;
                run_style = terminator;
                if let Some((held_content, held_terminator)) = held.take() {
                    out.push_str(&held_content);
                    match held_terminator {
                        Some(style) => out.push_str(style.as_str()),
                        None => out.push_str(fallback_style().as_str()),
                    }
                }
            } else if terminator.is_none() {
                run_style = None;
            }
            continue;
        }
        if in_run {
            // Close the run with one empty line, then hold this line.
            in_run = false;
            if let Some(style) = run_style {
                out.push_str(style.as_str());
            }
        }
        match held.replace((content, terminator)) {
            Some((held_content, Some(style))) => {
                out.push_str(&held_content);
                out.push_str(style.as_str());
            }
            // A held line displaced by another kept line always has a
            // terminator: only the input's final line has none.
            Some((held_content, None)) => {
                out.push_str(&held_content);
                out.push_str(fallback_style().as_str());
            }
            None => {}
        }
    }
    if in_run {
        // The document ends with a blank run: emit the held line, then the
        // collapsed empty line — unless the run ended at an unterminated
        // blank line, in which case the collapsed line contributes nothing.
        if let Some((held_content, held_terminator)) = held.take() {
            out.push_str(&held_content);
            match held_terminator {
                Some(style) => out.push_str(style.as_str()),
                None => out.push_str(fallback_style().as_str()),
            }
        }
        if let Some(style) = run_style {
            out.push_str(style.as_str());
        }
    }
    if let Some((held_content, terminator)) = held {
        // The input's final line, kept: emit it with its own ending, which
        // preserves a terminator-less tail.
        out.push_str(&held_content);
        if let Some(style) = terminator {
            out.push_str(style.as_str());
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
    fn trim_leading_removes_spaces_and_tabs_at_line_starts_only() {
        assert_eq!(
            text_of(&trim_leading_whitespace(&rope("  a\n\tb\r  c \r\n"))),
            "a\nb\rc \r\n",
            "leading blanks go; terminators and trailing blanks stay"
        );
    }

    #[test]
    fn trim_leading_is_idempotent_and_keeps_terminators_intact() {
        let sample = "  a\n\tb\r  c \r\n \n";
        let original = census(&rope(sample));
        let trimmed = trim_leading_whitespace(&rope(sample));
        assert_eq!(census(&trimmed), original);
        assert_eq!(
            text_of(&trim_leading_whitespace(&trimmed)),
            text_of(&trimmed)
        );
    }

    #[test]
    fn trim_all_removes_spaces_and_tabs_at_both_line_ends() {
        assert_eq!(
            text_of(&trim_all_whitespace(&rope(
                "  a \n\tb\t\r  c \r\n   \n  x  "
            ))),
            "a\nb\rc\r\n\nx"
        );
    }

    #[test]
    fn trim_all_is_idempotent_and_leaves_blank_lines_in_place() {
        // Note the middle of the output: the CR-terminated line b and the
        // line whose spaces were all trimmed end up adjacent in the bytes
        // ("b\r\n"), so a terminator scan of the result sees one CRLF pair
        // where the input had a CR and an LF around a blank line. The
        // terminator bytes themselves are untouched — this is the usual
        // ambiguity of blank lines next to CR terminators.
        let trimmed = trim_all_whitespace(&rope("  a \n\tb\t\r   \n  x  "));
        assert_eq!(text_of(&trimmed), "a\nb\r\nx");
        assert_eq!(text_of(&trim_all_whitespace(&trimmed)), text_of(&trimmed));
        // Blank lines are trimmed, not removed — that is remove_blank_lines.
        assert_eq!(
            text_of(&trim_all_whitespace(&rope("a\n   \nb\n"))),
            "a\n\nb\n"
        );
    }

    #[test]
    fn remove_blank_lines_removes_empty_and_whitespace_only_lines() {
        assert_eq!(
            text_of(&remove_blank_lines(&rope("a\n\nb\n  \n\t\nc\n"))),
            "a\nb\nc\n"
        );
    }

    #[test]
    fn remove_blank_lines_collapses_runs_and_keeps_survivor_styles() {
        // The required case.
        assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n\n"))), "a\n");
        // Terminator-less variants: a run before content and trailing
        // unterminated blank lines.
        assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n\nb"))), "a\nb");
        assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n"))), "a\n");
        assert_eq!(text_of(&remove_blank_lines(&rope("a\n\n\n "))), "a\n");
        // Mixed styles travel with their lines: the LF of the removed blank
        // goes away, the CRLF of b stays.
        assert_eq!(
            text_of(&remove_blank_lines(&rope("a\r\n\nb\r\nc\n"))),
            "a\r\nb\r\nc\n"
        );
        // A lone-CR terminated blank line is still blank.
        assert_eq!(text_of(&remove_blank_lines(&rope("a\r\r\r\nb"))), "a\rb");
        // When the input's final line is blank and removed, its missing
        // terminator goes with it: a real line's separator survives.
        assert_eq!(text_of(&remove_blank_lines(&rope("a\nb\n "))), "a\nb\n");
    }

    #[test]
    fn remove_blank_lines_is_idempotent() {
        let sample = "a\n\nb\n  \n\t\nc\n \n";
        let stripped = remove_blank_lines(&rope(sample));
        assert_eq!(text_of(&remove_blank_lines(&stripped)), text_of(&stripped));
    }

    #[test]
    fn remove_blank_lines_on_empty_and_all_blank_documents() {
        assert_eq!(remove_blank_lines(&Rope::new()).len_chars(), 0);
        assert_eq!(text_of(&remove_blank_lines(&rope(" \n\t\n  \n"))), "");
        assert_eq!(text_of(&remove_blank_lines(&rope(" \n\t "))), "");
        // A single non-blank line passes through unchanged.
        assert_eq!(
            text_of(&remove_blank_lines(&rope("only line"))),
            "only line"
        );
        assert_eq!(text_of(&remove_blank_lines(&rope("  x  "))), "  x  ");
    }

    #[test]
    fn collapse_blank_lines_merges_runs_into_one_empty_line() {
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\n\n\n\nb\n"))),
            "a\n\nb\n"
        );
        // The required shape: a trailing run keeps one empty line.
        assert_eq!(text_of(&collapse_blank_lines(&rope("a\n\n\n"))), "a\n\n");
        // Isolated blank lines are left alone, so collapsing is a no-op on
        // documents without runs.
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\n\nb\n"))),
            "a\n\nb\n"
        );
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\n\nb\n\n\nc\n\n"))),
            "a\n\nb\n\nc\n\n"
        );
    }

    #[test]
    fn collapse_keeps_the_run_first_terminator_style() {
        // The run's first line is LF-terminated, so the collapsed line is LF
        // even though its last line was CRLF.
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\n\n\r\nb\n"))),
            "a\n\nb\n"
        );
        // CR runs keep CR.
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\r\r\rb\n"))),
            "a\r\rb\n"
        );
        // CRLF-first run keeps CRLF.
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\r\n\n\nb\n"))),
            "a\r\n\nb\n"
        );
    }

    #[test]
    fn collapse_normalizes_whitespace_only_blank_lines() {
        // A whitespace-only line is blank: single ones become empty, runs
        // collapse to one empty line.
        assert_eq!(text_of(&collapse_blank_lines(&rope("a\n \n"))), "a\n\n");
        assert_eq!(
            text_of(&collapse_blank_lines(&rope("a\n \n \nb\n"))),
            "a\n\nb\n"
        );
    }

    #[test]
    fn collapse_handles_trailing_unterminated_blank_lines() {
        // The trailing blank line has no terminator, so the collapsed line
        // contributes nothing.
        assert_eq!(text_of(&collapse_blank_lines(&rope("a\n "))), "a\n");
        assert_eq!(text_of(&collapse_blank_lines(&rope("a\n\n "))), "a\n");
    }

    #[test]
    fn collapse_is_idempotent() {
        let sample = "a\n\n\nb\n \n\nc\r\n\n\n d \n";
        let collapsed = collapse_blank_lines(&rope(sample));
        assert_eq!(
            text_of(&collapse_blank_lines(&collapsed)),
            text_of(&collapsed)
        );
    }

    #[test]
    fn blank_ops_handle_empty_and_unterminated_single_lines() {
        let empty = Rope::new();
        assert_eq!(trim_leading_whitespace(&empty).len_chars(), 0);
        assert_eq!(trim_all_whitespace(&empty).len_chars(), 0);
        assert_eq!(remove_blank_lines(&empty).len_chars(), 0);
        assert_eq!(collapse_blank_lines(&empty).len_chars(), 0);

        let line = rope("  x  ");
        assert_eq!(text_of(&trim_leading_whitespace(&line)), "x  ");
        assert_eq!(text_of(&trim_all_whitespace(&line)), "x");
        assert_eq!(text_of(&remove_blank_lines(&line)), "  x  ");
        assert_eq!(text_of(&collapse_blank_lines(&line)), "  x  ");
    }

    #[test]
    fn cjk_and_mixed_terminators_pass_through_blank_ops() {
        let sample = "日本語\n\n東京\r\n\n";
        // Removing the blanks keeps each survivor's own style.
        assert_eq!(
            text_of(&remove_blank_lines(&rope(sample))),
            "日本語\n東京\r\n"
        );
        // Collapsing keeps the two isolated runs as empty lines.
        assert_eq!(
            text_of(&collapse_blank_lines(&rope(sample))),
            "日本語\n\n東京\r\n\n"
        );
        assert_eq!(text_of(&trim_all_whitespace(&rope(sample))), sample);
        assert_eq!(text_of(&trim_leading_whitespace(&rope(sample))), sample);
    }

    #[test]
    fn large_document_stays_bounded_and_correct() {
        // 30k lines, every third blank, extra whitespace-only lines, some
        // content padded — all four operations must hold up over a
        // multi-chunk rope.
        let mut source = String::new();
        for index in 0..30_000 {
            match index % 3 {
                0 => source.push('\n'),
                1 => source.push_str(&format!("line {}\n", index)),
                _ => source.push_str(&format!("  padded {}\n", index)),
            }
            if index % 5 == 0 && index % 3 != 0 {
                source.push_str("   \n");
            }
        }
        let input = rope(&source);
        assert!(input.chunks().count() > 1, "the input spans several chunks");

        // Every third line is blank, plus an extra whitespace-only line
        // after every fifth non-blank index (6000 - 2000 = 4000 of them),
        // so the source holds 34k lines and 14k of them are blank.
        let blanks = 10_000 + 30_000 / 5 - 30_000 / 15;
        let stripped = remove_blank_lines(&input);
        assert_eq!(census(&stripped).lines, 34_000 - blanks);
        assert!(text_of(&stripped).ends_with('\n'));

        let collapsed = collapse_blank_lines(&input);
        // Collapsing merges runs, so fewer lines remain than the input had
        // but more than removing every blank line would leave.
        assert!(census(&collapsed).lines < census(&input).lines);
        assert!(census(&collapsed).lines > census(&stripped).lines);
        assert_eq!(
            text_of(&collapse_blank_lines(&collapsed)),
            text_of(&collapsed)
        );

        let led = trim_leading_whitespace(&input);
        for line in text_of(&led).lines() {
            assert_eq!(line.trim_start_matches([' ', '\t']), line);
        }
        let all = trim_all_whitespace(&led);
        for line in text_of(&all).lines() {
            assert_eq!(line.trim_matches([' ', '\t']), line);
        }
        // Trimming never adds or removes terminators.
        assert_eq!(census(&all).lines, census(&input).lines);
    }
}
