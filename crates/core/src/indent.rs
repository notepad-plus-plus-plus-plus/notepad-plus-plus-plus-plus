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

use ropey::Rope;

use crate::transform::{SegBuffer, collect_lines};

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
pub fn increase_indent(rope: &Rope, from_line: usize, to_line: usize, unit: IndentUnit) -> Rope {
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
pub fn decrease_indent(rope: &Rope, from_line: usize, to_line: usize, unit: IndentUnit) -> Rope {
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

/// Rebuilds the rope with `rewrite` applied to the content of every line
/// between `from_line` and `to_line` (inclusive, clamped). Terminators,
/// including mixed ones, travel with their lines untouched.
fn rewrite_lines(
    rope: &Rope,
    from_line: usize,
    to_line: usize,
    rewrite: impl Fn(&str) -> String,
) -> Rope {
    let lines = collect_lines(rope);
    if lines.is_empty() {
        return Rope::new();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    #[test]
    fn increase_prefixes_every_line_in_range() {
        let out = increase_indent(&rope("a\nb\nc\n"), 0, 1, IndentUnit::Tab).to_string();
        assert_eq!(out, "\ta\n\tb\nc\n");
    }

    #[test]
    fn increase_with_spaces_uses_the_given_width() {
        let out = increase_indent(&rope("a\nb\nc\n"), 1, 2, IndentUnit::Spaces(4)).to_string();
        assert_eq!(out, "a\n    b\n    c\n");
    }

    #[test]
    fn increase_covers_blank_lines_and_preserves_endings() {
        let out = increase_indent(&rope("a\r\n\r\n"), 0, 1, IndentUnit::Tab).to_string();
        assert_eq!(out, "\ta\r\n\t\r\n");
    }

    #[test]
    fn increase_keeps_mixed_endings() {
        let out = increase_indent(&rope("a\nb\r\nc\n"), 0, 2, IndentUnit::Tab).to_string();
        assert_eq!(out, "\ta\n\tb\r\n\tc\n");
    }

    #[test]
    fn increase_clamps_out_of_range_lines() {
        let out = increase_indent(&rope("a\nb\n"), 4, 9, IndentUnit::Tab).to_string();
        assert_eq!(out, "a\n\tb\n");
    }

    #[test]
    fn increase_keeps_unterminated_final_line_unterminated() {
        let out = increase_indent(&rope("a\nb"), 0, 1, IndentUnit::Tab).to_string();
        assert_eq!(out, "\ta\n\tb");
    }

    #[test]
    fn decrease_removes_one_tab() {
        let out = decrease_indent(&rope("\ta\n\t\tb\nc\n"), 0, 2, IndentUnit::Tab).to_string();
        assert_eq!(out, "a\n\tb\nc\n");
    }

    #[test]
    fn decrease_removes_one_space_level_from_space_indented_lines() {
        let out =
            decrease_indent(&rope("    a\n        b\n  c\n"), 0, 2, IndentUnit::Tab).to_string();
        assert_eq!(out, "a\n    b\nc\n");
    }

    #[test]
    fn decrease_with_space_unit_stops_at_the_width() {
        // Four spaces go away per line; the fifth space of the second line
        // and the two spaces of the third stay.
        let out =
            decrease_indent(&rope("    a\n     b\n  c\n"), 0, 2, IndentUnit::Spaces(4)).to_string();
        assert_eq!(out, "a\n b\nc\n");
    }

    #[test]
    fn decrease_never_eats_line_content() {
        let out = decrease_indent(&rope("a\nb\n"), 0, 1, IndentUnit::Tab).to_string();
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn decrease_leaves_lines_outside_the_range_alone() {
        let out = decrease_indent(&rope("\ta\n\tb\n"), 0, 0, IndentUnit::Tab).to_string();
        assert_eq!(out, "a\n\tb\n");
    }

    #[test]
    fn operations_round_trip() {
        let text = rope("one\ntwo\nthree\n");
        let wider = increase_indent(&text, 0, 2, IndentUnit::Spaces(4));
        assert_eq!(
            decrease_indent(&wider, 0, 2, IndentUnit::Spaces(4)).to_string(),
            text.to_string()
        );
    }

    #[test]
    fn empty_document_is_left_alone() {
        let text = rope("");
        assert_eq!(
            increase_indent(&text, 0, 0, IndentUnit::Tab).to_string(),
            ""
        );
        assert_eq!(
            decrease_indent(&text, 0, 0, IndentUnit::Tab).to_string(),
            ""
        );
    }
}
