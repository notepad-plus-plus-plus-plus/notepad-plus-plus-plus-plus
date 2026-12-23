//! Line indentation: increasing and decreasing the leading whitespace of a
//! range of lines.
//!
//! The Edit → Indent commands mirror the reference's "Increase Line Indent"
//! and "Decrease Line Indent": every line in the range gains or loses one
//! indent level, where a level is a tab character or a fixed run of spaces.
//! Increasing prefixes the line's content; decreasing removes up to one
//! level of leading whitespace and stops there — a line that was already
//! flush left stays flush left, and removing never eats into the line's
//! own text. Blank lines gain a level like any other line and lose nothing.
//!
//! Line endings are preserved exactly, mixed endings included: the
//! operations rewrite each line's leading whitespace and re-emit the line's
//! own terminator untouched.

use crate::EngineDocument;
use crate::text::SegBuffer;
use crate::transform::collect_lines;

/// The whitespace one indent level consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndentUnit {
    /// One tab character, the reference editor's default.
    Tab,
    /// A run of spaces; the width comes from the tab-size preference.
    Spaces(u8),
}

impl IndentUnit {
    /// The text one indent level inserts.
    fn text(self) -> String {
        match self {
            IndentUnit::Tab => "\t".to_string(),
            // A width of zero is nonsense; one space keeps the operation
            // meaningful if a caller still manages to pass it.
            IndentUnit::Spaces(width) if width > 0 => " ".repeat(usize::from(width)),
            IndentUnit::Spaces(_) => " ".to_string(),
        }
    }
}

/// Adds one indent level to the start of every line from `from_line` to
/// `to_line` (both inclusive, 0-based, clamped to the document).
pub fn increase_indent(
    rope: &EngineDocument,
    from_line: usize,
    to_line: usize,
    unit: IndentUnit,
) -> EngineDocument {
    let indent = unit.text();
    rewrite_lines(rope, from_line, to_line, |line| format!("{indent}{line}"))
}

/// Removes up to one indent level from the start of every line from
/// `from_line` to `to_line` (both inclusive, 0-based, clamped).
///
/// A leading tab counts as one full level. Otherwise up to the unit's
/// space width of leading spaces goes away, so a space-indented line loses
/// one level even though it has no tab, and a line with a partial level
/// (one space in a four-space layout) loses just that space. For the tab
/// unit, a space-indented line is trimmed by one tab width of spaces, the
/// way the reference's BACKTAB works on space-indented text.
pub fn decrease_indent(
    rope: &EngineDocument,
    from_line: usize,
    to_line: usize,
    unit: IndentUnit,
) -> EngineDocument {
    let spaces = match unit {
        // A tab unit removes one tab, or one tab width of spaces when the
        // line is space-indented; four is the reference's default width.
        IndentUnit::Tab => 4,
        IndentUnit::Spaces(0) => 1,
        IndentUnit::Spaces(width) => usize::from(width),
    };
    rewrite_lines(rope, from_line, to_line, |line| {
        remove_one_indent(line, spaces).to_string()
    })
}

/// Rebuilds the document with `rewrite` applied to the content of every line
/// between `from_line` and `to_line` (inclusive, clamped). Terminators,
/// including mixed ones, travel with their lines untouched.
fn rewrite_lines(
    rope: &EngineDocument,
    from_line: usize,
    to_line: usize,
    rewrite: impl Fn(&str) -> String,
) -> EngineDocument {
    let lines = collect_lines(rope);
    if lines.is_empty() {
        return EngineDocument::new();
    }
    let last = lines.len() - 1;
    let from_line = from_line.min(last);
    let to_line = to_line.min(last).max(from_line);

    let mut out = SegBuffer::new();
    for (index, (content, terminator)) in lines.iter().enumerate() {
        if (from_line..=to_line).contains(&index) {
            out.push_str(&rewrite(content));
        } else {
            out.push_str(content);
        }
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// The line with one indent level removed from its leading whitespace.
///
/// A leading tab goes first; otherwise up to `space_width` leading spaces
/// go, and a line with less than that loses just what it has.
fn remove_one_indent(line_text: &str, space_width: usize) -> &str {
    if let Some(rest) = line_text.strip_prefix('\t') {
        rest
    } else {
        let spaces = line_text.len() - line_text.trim_start_matches(' ').len();
        &line_text[spaces.min(space_width)..]
    }
}

/// The tab width the conversion commands work with; a zero width is
/// nonsense and gets one space per tab instead of dividing by nothing.
fn tab_width(width: usize) -> usize {
    width.max(1)
}

/// Expands every tab in the document into spaces, keeping the following
/// character on the same tab-stop column: a tab advances to the next
/// multiple of `width`, so a tab at column 2 with width 4 becomes two
/// spaces and one at column 4 becomes four.
///
/// This is the Blank Operations "Tab to Space" command. The result aligns
/// exactly like the tabbed text under the same tab width — round-tripping
/// the other command's output reproduces the leading layout, while tabs
/// inside a line keep the visual position of everything after them.
pub fn tabs_to_spaces(rope: &EngineDocument, width: usize) -> EngineDocument {
    let width = tab_width(width);
    rewrite_lines(rope, 0, usize::MAX, |line| {
        let mut out = String::with_capacity(line.len());
        let mut column = 0usize;
        for character in line.chars() {
            match character {
                '\t' => {
                    let run = width - (column % width);
                    out.push_str(&" ".repeat(run));
                    column += run;
                }
                _ => {
                    out.push(character);
                    column += 1;
                }
            }
        }
        out
    })
}

/// Compresses runs of spaces into tabs.
///
/// With `leading_only` (Blank Operations "Space to Tab (Leading)") only the
/// whitespace before a line's first other character converts, which is what
/// indentation normally wants; otherwise ("Space to Tab (All)") every
/// aligned run of `width` spaces anywhere in the line becomes a tab. A
/// space run that does not start on a tab stop cannot round-trip through a
/// tab, so it is left as spaces — the conversion never shifts a following
/// character onto a different column.
pub fn spaces_to_tabs(rope: &EngineDocument, width: usize, leading_only: bool) -> EngineDocument {
    let width = tab_width(width);
    rewrite_lines(rope, 0, usize::MAX, |line| {
        let mut out = String::with_capacity(line.len());
        let mut column = 0usize;
        let mut chars = line.chars().peekable();
        let mut leading = true;
        while let Some(character) = chars.next() {
            match character {
                ' ' => {
                    let mut run = 1usize;
                    while chars.peek() == Some(&' ') {
                        chars.next();
                        run += 1;
                    }
                    // A run can compress only from a tab stop: an aligned
                    // stretch of width spaces becomes one tab per width.
                    while run >= width && column.is_multiple_of(width) {
                        out.push('\t');
                        column += width;
                        run -= width;
                    }
                    out.push_str(&" ".repeat(run));
                    column += run;
                    leading = false;
                }
                '\t' => {
                    out.push('\t');
                    column += width - (column % width);
                }
                _ => {
                    out.push(character);
                    column += 1;
                    leading = false;
                }
            }
            if leading_only && !leading {
                // Everything after the line's first real character is off
                // limits; copy the rest verbatim.
                for rest in chars {
                    out.push(rest);
                }
                break;
            }
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(text: &str) -> EngineDocument {
        crate::text::from_str(text)
    }

    fn text_of(document: &EngineDocument) -> String {
        crate::text::to_string(document)
    }

    #[test]
    fn increase_prefixes_every_line_in_range() {
        let out = text_of(&increase_indent(&rope("a\nb\nc\n"), 0, 1, IndentUnit::Tab));
        assert_eq!(out, "\ta\n\tb\nc\n");
    }

    #[test]
    fn increase_with_spaces_uses_the_given_width() {
        let out = text_of(&increase_indent(
            &rope("a\nb\nc\n"),
            1,
            2,
            IndentUnit::Spaces(4),
        ));
        assert_eq!(out, "a\n    b\n    c\n");
    }

    #[test]
    fn increase_covers_blank_lines_and_preserves_endings() {
        let out = text_of(&increase_indent(&rope("a\r\n\r\n"), 0, 1, IndentUnit::Tab));
        assert_eq!(out, "\ta\r\n\t\r\n");
    }

    #[test]
    fn increase_keeps_mixed_endings() {
        let out = text_of(&increase_indent(
            &rope("a\nb\r\nc\n"),
            0,
            2,
            IndentUnit::Tab,
        ));
        assert_eq!(out, "\ta\n\tb\r\n\tc\n");
    }

    #[test]
    fn increase_clamps_out_of_range_lines() {
        let out = text_of(&increase_indent(&rope("a\nb\n"), 4, 9, IndentUnit::Tab));
        assert_eq!(out, "a\n\tb\n");
    }

    #[test]
    fn increase_keeps_unterminated_final_line_unterminated() {
        let out = text_of(&increase_indent(&rope("a\nb"), 0, 1, IndentUnit::Tab));
        assert_eq!(out, "\ta\n\tb");
    }

    #[test]
    fn decrease_removes_one_tab() {
        let out = text_of(&decrease_indent(
            &rope("\ta\n\t\tb\nc\n"),
            0,
            2,
            IndentUnit::Tab,
        ));
        assert_eq!(out, "a\n\tb\nc\n");
    }

    #[test]
    fn decrease_removes_one_space_level_from_space_indented_lines() {
        let out = text_of(&decrease_indent(
            &rope("    a\n        b\n  c\n"),
            0,
            2,
            IndentUnit::Tab,
        ));
        assert_eq!(out, "a\n    b\nc\n");
    }

    #[test]
    fn decrease_with_space_unit_stops_at_the_width() {
        // Four spaces go away per line; the fifth space of the second line
        // and the two spaces of the third stay.
        let out = text_of(&decrease_indent(
            &rope("    a\n     b\n  c\n"),
            0,
            2,
            IndentUnit::Spaces(4),
        ));
        assert_eq!(out, "a\n b\nc\n");
    }

    #[test]
    fn decrease_never_eats_line_content() {
        let out = text_of(&decrease_indent(&rope("a\nb\n"), 0, 1, IndentUnit::Tab));
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn decrease_leaves_lines_outside_the_range_alone() {
        let out = text_of(&decrease_indent(&rope("\ta\n\tb\n"), 0, 0, IndentUnit::Tab));
        assert_eq!(out, "a\n\tb\n");
    }

    #[test]
    fn operations_round_trip() {
        let text = rope("one\ntwo\nthree\n");
        let wider = increase_indent(&text, 0, 2, IndentUnit::Spaces(4));
        assert_eq!(
            text_of(&decrease_indent(&wider, 0, 2, IndentUnit::Spaces(4))),
            text_of(&text)
        );
    }

    #[test]
    fn empty_document_is_left_alone() {
        let text = rope("");
        assert_eq!(text_of(&increase_indent(&text, 0, 0, IndentUnit::Tab)), "");
        assert_eq!(text_of(&decrease_indent(&text, 0, 0, IndentUnit::Tab)), "");
    }

    #[test]
    fn tabs_expand_to_the_next_tab_stop() {
        // Width 4: a tab in column 0 covers four, one after two spaces
        // covers the remaining two.
        let out = text_of(&tabs_to_spaces(&rope("ab\tc\n\tx\n"), 4));
        assert_eq!(out, "ab  c\n    x\n");
    }

    #[test]
    fn tabs_expand_to_width_from_a_tab_stop() {
        let out = text_of(&tabs_to_spaces(&rope("\t\tx\n"), 4));
        assert_eq!(out, "        x\n");
    }

    #[test]
    fn tab_expansion_preserves_line_endings() {
        let out = text_of(&tabs_to_spaces(&rope("\ta\r\n\tb\n"), 2));
        assert_eq!(out, "  a\r\n  b\n");
    }

    #[test]
    fn zero_tab_width_still_expands() {
        let out = text_of(&tabs_to_spaces(&rope("\tx\n"), 0));
        assert_eq!(out, " x\n");
    }

    #[test]
    fn leading_space_runs_compress_to_tabs() {
        let out = text_of(&spaces_to_tabs(&rope("    a\n        b\n"), 4, true));
        assert_eq!(out, "\ta\n\t\tb\n");
    }

    #[test]
    fn partial_leading_runs_stay_spaces() {
        // Two spaces cannot reach the next tab stop from column 0, and the
        // two spaces after the tab start at column 2 — both stay spaces.
        let out = text_of(&spaces_to_tabs(&rope("  ab\n\t  c\n"), 4, true));
        assert_eq!(out, "  ab\n\t  c\n");
    }

    #[test]
    fn space_to_tab_leading_leaves_interior_runs_alone() {
        let out = text_of(&spaces_to_tabs(&rope("    a    b\n"), 4, true));
        assert_eq!(out, "\ta    b\n");
    }

    #[test]
    fn space_to_tab_all_converts_every_aligned_run() {
        // "ab\t    cd": after the tab the run starts on column 4, a tab
        // stop, so "all" compresses it; "leading" stops at the letter a
        // and leaves interior runs as spaces.
        let all = text_of(&spaces_to_tabs(&rope("ab\t    cd\n"), 4, false));
        assert_eq!(all, "ab\t\tcd\n");
        let leading = text_of(&spaces_to_tabs(&rope("ab\t    cd\n"), 4, true));
        assert_eq!(leading, "ab\t    cd\n");
    }

    #[test]
    fn misaligned_interior_runs_stay_spaces_even_in_all_mode() {
        // "ab    " starts the run at column 2, not a tab stop.
        let out = text_of(&spaces_to_tabs(&rope("ab    cd\n"), 4, false));
        assert_eq!(out, "ab    cd\n");
    }

    #[test]
    fn tab_space_conversion_round_trips_leading_layout() {
        let original = rope("\t\ta\n\tb\n");
        let as_spaces = tabs_to_spaces(&original, 4);
        assert_eq!(text_of(&as_spaces), "        a\n    b\n");
        let back = spaces_to_tabs(&as_spaces, 4, true);
        assert_eq!(text_of(&back), text_of(&original));
    }
}
