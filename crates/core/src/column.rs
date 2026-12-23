//! Column-editor insertion: putting text or a number sequence at one
//! column across a range of lines.
//!
//! The Edit → Column Editor command mirrors the reference's Alt+C: with a
//! multi-line selection, the same text (or an incrementing number) lands
//! at the selection's column on every selected line. A line shorter than
//! the insertion column is padded with spaces first, so the insertions
//! line up in a visual column the way the reference's editor does.
//!
//! Line endings are preserved exactly, mixed endings included, and lines
//! outside the range are untouched.

use crate::EngineDocument;
use crate::text::SegBuffer;
use crate::transform::collect_lines;

/// What the column editor inserts on each line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnValue {
    /// The same text on every line.
    Text(String),
    /// Decimal numbers starting at `start` and changing by `step` per line.
    /// Arithmetic is exact: counts far beyond any real document are fine.
    Numbers { start: i128, step: i128 },
}

/// Inserts `value` at character column `column` on every line from
/// `from_line` to `to_line` (both inclusive, 0-based, clamped).
///
/// `column` counts characters from the line start; a line with fewer
/// characters gets padded with spaces up to the column before the
/// insertion, keeping every insertion on the same visual column. Column 0
/// inserts before the line's first character.
pub fn insert_column_at(
    rope: &EngineDocument,
    from_line: usize,
    to_line: usize,
    column: usize,
    value: &ColumnValue,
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
            let line_column = content.chars().count();
            let insert = match value {
                ColumnValue::Text(text) => text.clone(),
                ColumnValue::Numbers { start, step } => {
                    (start + step * (index - from_line) as i128).to_string()
                }
            };
            if line_column >= column {
                let at = content
                    .char_indices()
                    .nth(column)
                    .map_or(content.len(), |(offset, _)| offset);
                out.push_str(&content[..at]);
                out.push_str(&insert);
                out.push_str(&content[at..]);
            } else {
                out.push_str(content);
                out.push_str(&" ".repeat(column - line_column));
                out.push_str(&insert);
            }
        } else {
            out.push_str(content);
        }
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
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
    fn text_lands_at_the_column_on_every_selected_line() {
        let out = text_of(&insert_column_at(
            &rope("one\ntwo\nthree\n"),
            0,
            2,
            3,
            &ColumnValue::Text("|".to_string()),
        ));
        assert_eq!(out, "one|\ntwo|\nthr|ee\n");
    }

    #[test]
    fn short_lines_are_padded_to_the_column() {
        // Every line in range participates, so the two-character last line
        // pads up to column 6 as well.
        let out = text_of(&insert_column_at(
            &rope("a\nlonger line\nab\n"),
            0,
            2,
            6,
            &ColumnValue::Text("X".to_string()),
        ));
        assert_eq!(out, "a     X\nlongerX line\nab    X\n");
    }

    #[test]
    fn numbers_increment_per_line_from_the_start() {
        let out = text_of(&insert_column_at(
            &rope("a\nb\nc\n"),
            0,
            2,
            1,
            &ColumnValue::Numbers { start: 10, step: 5 },
        ));
        assert_eq!(out, "a10\nb15\nc20\n");
    }

    #[test]
    fn negative_steps_count_down() {
        let out = text_of(&insert_column_at(
            &rope("a\nb\nc\n"),
            0,
            2,
            1,
            &ColumnValue::Numbers { start: 3, step: -1 },
        ));
        assert_eq!(out, "a3\nb2\nc1\n");
    }

    #[test]
    fn column_zero_inserts_before_the_line() {
        let out = text_of(&insert_column_at(
            &rope("a\nb\n"),
            0,
            1,
            0,
            &ColumnValue::Text("> ".to_string()),
        ));
        assert_eq!(out, "> a\n> b\n");
    }

    #[test]
    fn lines_outside_the_range_stay_untouched() {
        let out = text_of(&insert_column_at(
            &rope("a\nb\nc\n"),
            1,
            1,
            0,
            &ColumnValue::Text("-".to_string()),
        ));
        assert_eq!(out, "a\n-b\nc\n");
    }

    #[test]
    fn endings_survive_including_mixed_ones() {
        let out = text_of(&insert_column_at(
            &rope("a\r\nb\n"),
            0,
            1,
            1,
            &ColumnValue::Text("X".to_string()),
        ));
        assert_eq!(out, "aX\r\nbX\n");
    }

    #[test]
    fn a_column_past_every_line_pads_the_whole_line() {
        let out = text_of(&insert_column_at(
            &rope("ab\n"),
            0,
            0,
            10,
            &ColumnValue::Text("end".to_string()),
        ));
        assert_eq!(out, "ab        end\n");
    }

    #[test]
    fn an_empty_document_is_left_alone() {
        let text = rope("");
        assert_eq!(
            text_of(&insert_column_at(
                &text,
                0,
                0,
                0,
                &ColumnValue::Text("x".to_string())
            )),
            ""
        );
    }

    #[test]
    fn unicode_content_is_counted_in_characters_not_bytes() {
        // "héllo" has 5 characters; column 2 sits between é and l even
        // though é is two bytes long.
        let out = text_of(&insert_column_at(
            &rope("héllo\n"),
            0,
            0,
            2,
            &ColumnValue::Text("|".to_string()),
        ));
        assert_eq!(out, "hé|llo\n");
    }
}
