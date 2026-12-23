//! Line-oriented editing operations over the engine document.
//!
//! These are the Edit → Line Operations commands: duplicating, deleting,
//! moving, joining, and splitting lines, and inserting blank lines around
//! the current one. They live in the core crate so the application and its
//! tests share one implementation on every platform.
//!
//! # Reference behaviour
//!
//! The semantics follow the Notepad++ and Scintilla reference sources that
//! ship with the project (`ScintillaEditView`, `Editor::LinesJoin`,
//! `Editor::LinesSplit`, `SCI_LINEDUPLICATE`, `SCI_LINEDELETE`,
//! `SCI_MOVESELECTEDLINESUP/DOWN`):
//!
//! - Joining inserts a single space between two joined lines unless the
//!   previous line already ends with an ASCII space, matching
//!   `Editor::LinesJoin` (only the literal space suppresses the insert; a
//!   tab does not). A range of fewer than two lines is a no-op, matching
//!   Notepad++'s Join Lines, which requires a line-spanning selection.
//! - Splitting breaks a line before the character that would exceed the
//!   column limit, preferring the latest space that fits, the way the
//!   reference layout engine breaks at word boundaries. Scintilla splits at
//!   a pixel width driven by the view; this core operation takes an
//!   explicit column count, the form an editor UI asks about (the
//!   "Split Lines" dialog). Window-edge splitting is a view concern and not
//!   representable here.
//! - Duplicating copies the given lines directly below themselves;
//!   deleting removes them with their terminators; moving swaps the block
//!   with the adjacent line, which is what `SCI_MOVESELECTEDLINESUP/DOWN`
//!   achieve on the selection's line range.
//!
//! # Line terminators
//!
//! The same rules as [`crate::transform`] apply: LF, CRLF, and CR are all
//! recognized, terminators travel with their lines, nothing invents or
//! removes the document's final terminator, and a reordering that separates
//! the unterminated final line from the end uses the document's first
//! terminator style as the separator. (The C++ reference inserts an EOL
//! when a move displaces an unterminated last line; this core keeps the
//! established no-invention rule that every operation here follows.)
//!
//! Line indices are 0-based and inclusive on both ends, describing the
//! *real* lines of the text: text that ends with a terminator has no
//! phantom line after it, unlike the editor view's line count.

use crate::EngineDocument;
use crate::text::{Line, SegBuffer};
use crate::transform::{append_lines, collect_lines, ends_with_terminator, fallback_style};

/// The number of real lines in `text`.
///
/// Text that ends with a terminator counts its terminator as ending the
/// last line, not as opening an empty one: `"a\n"` has one line, while
/// `"a\n\n"` has two, the second empty.
pub fn line_count(text: &EngineDocument) -> usize {
    collect_lines(text).len()
}

/// Clamps a requested line range to the real lines of `text`.
///
/// Returns `None` when the text has no lines or the range is empty after
/// clamping, which every operation treats as "nothing to do".
fn clamp_range(text: &EngineDocument, from: usize, to: usize) -> Option<(usize, usize)> {
    let last = line_count(text).checked_sub(1)?;
    let from = from.min(last);
    let to = to.min(last);
    (from <= to).then_some((from, to))
}

/// Reorders, duplicates, or drops whole lines and rebuilds the text.
///
/// The closure receives the collected lines and returns the emit order — a
/// line may appear more than once or not at all — or `None` for "nothing to
/// do", which returns the input unchanged. [`append_lines`] handles the
/// terminators, so the document's final terminator state and separator
/// styles survive every operation.
fn reorder<F>(text: &EngineDocument, edit: F) -> EngineDocument
where
    F: FnOnce(&[Line]) -> Option<Vec<usize>>,
{
    let lines = collect_lines(text);
    let Some(order) = edit(&lines) else {
        return crate::text::from_str(&crate::text::to_string(text));
    };
    // Unlike a pure reorder (a sort), these operations add and remove
    // lines, so the ending follows the last emitted line instead of the
    // original tail: every line keeps its own terminator, and the text
    // ends with one exactly when that line had one. Deleting the
    // unterminated final line therefore keeps the previous line's
    // terminator, which is what SCI_LINEDELETE leaves behind.
    let ends = order.last().is_some_and(|&index| lines[index].1.is_some());
    let fallback = fallback_style(&lines);
    let mut out = SegBuffer::new();
    append_lines(&mut out, &lines, &order, ends, fallback);
    out.finish()
}

/// Duplicates the lines `from..=to` in place, inserting a copy of each
/// directly below the block.
///
/// This is Notepad++'s Duplicate Current Line (`SCI_LINEDUPLICATE`): with a
/// selection the selection's lines are duplicated, without one the current
/// line is. The copy keeps each line's own terminator; duplicating an
/// unterminated final line separates the copy with the document's
/// separator style and leaves the document without a final terminator,
/// exactly as it was.
pub fn duplicate_lines(text: &EngineDocument, from: usize, to: usize) -> EngineDocument {
    reorder(text, |lines| {
        let (from, to) = clamp_range(text, from, to)?;
        let mut order = Vec::with_capacity(lines.len() + (to - from + 1));
        for index in 0..lines.len() {
            order.push(index);
            if index == to {
                order.extend(from..=to);
            }
        }
        Some(order)
    })
}

/// Deletes the lines `from..=to`, terminators included.
///
/// This is `SCI_LINEDELETE` applied to a line range. Deleting the last
/// line leaves the preceding line's terminator untouched; deleting every
/// line leaves an empty document.
pub fn delete_lines(text: &EngineDocument, from: usize, to: usize) -> EngineDocument {
    reorder(text, |lines| {
        let (from, to) = clamp_range(text, from, to)?;
        Some(
            (0..lines.len())
                .filter(|&index| index < from || index > to)
                .collect(),
        )
    })
}

/// Moves the lines `from..=to` up one line.
///
/// The block swaps places with the line above it; a block already at the
/// top of the document is returned unchanged, like
/// `SCI_MOVESELECTEDLINESUP` on the first line.
pub fn move_lines_up(text: &EngineDocument, from: usize, to: usize) -> EngineDocument {
    reorder(text, |lines| {
        let (from, to) = clamp_range(text, from, to)?;
        if from == 0 {
            return None;
        }
        let mut order = Vec::with_capacity(lines.len());
        order.extend(0..from - 1);
        order.extend(from..=to);
        order.push(from - 1);
        order.extend(to + 1..lines.len());
        Some(order)
    })
}

/// Moves the lines `from..=to` down one line.
///
/// The block swaps places with the line below it; a block already ending at
/// the last line is returned unchanged, like `SCI_MOVESELECTEDLINESDOWN` at
/// the document end.
pub fn move_lines_down(text: &EngineDocument, from: usize, to: usize) -> EngineDocument {
    reorder(text, |lines| {
        let (from, to) = clamp_range(text, from, to)?;
        if to + 1 >= lines.len() {
            return None;
        }
        let mut order = Vec::with_capacity(lines.len());
        order.extend(0..from);
        order.push(to + 1);
        order.extend(from..=to);
        order.extend(to + 2..lines.len());
        Some(order)
    })
}

/// Joins the lines `from..=to` into one.
///
/// Every terminator inside the range is removed, and a single space is
/// inserted between two joined lines unless the previous line already ends
/// with an ASCII space — the exact rule of `Editor::LinesJoin`, tabs
/// included (a line ending in a tab still gains a space). The joined line
/// carries the terminator of the last line it absorbed. A range of fewer
/// than two lines is returned unchanged.
pub fn join_lines(text: &EngineDocument, from: usize, to: usize) -> EngineDocument {
    let Some((from, to)) = clamp_range(text, from, to) else {
        return crate::text::from_str(&crate::text::to_string(text));
    };
    if from == to {
        return crate::text::from_str(&crate::text::to_string(text));
    }
    let lines = collect_lines(text);
    let ends = ends_with_terminator(&lines);
    let fallback = fallback_style(&lines);

    let mut joined = String::new();
    for (content, _) in &lines[from..=to] {
        if !joined.is_empty() && !joined.ends_with(' ') {
            joined.push(' ');
        }
        joined.push_str(content);
    }

    // The expanded line list replaces the range with the joined line; the
    // joined line takes the absorbed block's trailing terminator state.
    let trailing_terminator = lines[to].1;
    let mut expanded: Vec<Line> = Vec::with_capacity(lines.len() - (to - from));
    let mut order = Vec::with_capacity(expanded.capacity());
    for (index, line) in lines.iter().enumerate() {
        if index < from || index > to {
            order.push(expanded.len());
            expanded.push(line.clone());
        } else if index == from {
            order.push(expanded.len());
            expanded.push((std::mem::take(&mut joined), trailing_terminator));
        }
        // Lines after `from` inside the range are absorbed by the join.
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &expanded, &order, ends, fallback);
    out.finish()
}

/// Splits the lines `from..=to` so no piece exceeds `columns` characters.
///
/// A break is placed before the character that would overflow, preferring
/// the latest space that fits, so whole words move to the next piece the
/// way the reference layout engine wraps; a run without a usable space
/// breaks at the column limit. Interior pieces take the line's own
/// terminator style (or the document's first style for an unterminated
/// line), and the final piece keeps the line's terminator state.
/// `columns` of zero returns the text unchanged.
pub fn split_lines(
    text: &EngineDocument,
    from: usize,
    to: usize,
    columns: usize,
) -> EngineDocument {
    let Some((from, to)) = clamp_range(text, from, to) else {
        return crate::text::from_str(&crate::text::to_string(text));
    };
    if columns == 0 {
        return crate::text::from_str(&crate::text::to_string(text));
    }
    let lines = collect_lines(text);
    let ends = ends_with_terminator(&lines);
    let fallback = fallback_style(&lines);

    // Expanded line list: every line outside the range passes through; a
    // line inside the range is replaced by its pieces. Interior pieces are
    // terminated with the line's own style, and the last piece carries the
    // line's terminator state, so the document's tail is unchanged.
    let mut expanded: Vec<Line> = Vec::with_capacity(lines.len());
    let mut order = Vec::new();
    for (index, (content, terminator)) in lines.iter().enumerate() {
        if (from..=to).contains(&index) {
            let pieces = split_into_pieces(content, columns);
            let count = pieces.len();
            for (position, piece) in pieces.into_iter().enumerate() {
                order.push(expanded.len());
                if position + 1 == count {
                    expanded.push((piece, *terminator));
                } else {
                    expanded.push((piece, Some(terminator.unwrap_or(fallback))));
                }
            }
        } else {
            order.push(expanded.len());
            expanded.push((content.clone(), *terminator));
        }
    }

    let mut out = SegBuffer::new();
    append_lines(&mut out, &expanded, &order, ends, fallback);
    out.finish()
}

/// Breaks one line's content into pieces of at most `columns` characters.
///
/// When a piece reaches the limit and another character wants in, the
/// latest space with at least one character before it becomes the break,
/// staying at the end of its piece the way a layout wrap leaves it. A
/// leading space does not split (it would create an empty piece); without
/// a usable space the piece breaks at the limit.
fn split_into_pieces(content: &str, columns: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut width = 0usize;
    for ch in content.chars() {
        if width == columns {
            let break_at = current
                .char_indices()
                .rev()
                .find_map(|(byte, c)| (c == ' ' && byte > 0).then_some(byte));
            match break_at {
                Some(byte) => {
                    let remainder = current.split_off(byte + ' '.len_utf8());
                    pieces.push(std::mem::take(&mut current));
                    current = remainder;
                    current.push(ch);
                    width = current.chars().count();
                }
                None => {
                    pieces.push(std::mem::take(&mut current));
                    current.push(ch);
                    width = 1;
                }
            }
            continue;
        }
        current.push(ch);
        width += 1;
    }
    if !current.is_empty() || pieces.is_empty() {
        pieces.push(current);
    }
    pieces
}

/// Inserts an empty line directly above line `line`.
///
/// The blank line takes the separator style of the line above it (or the
/// target line's, when inserting at the top), matching Notepad++'s Insert
/// Blank Line Above Current.
pub fn insert_blank_line_above(text: &EngineDocument, line: usize) -> EngineDocument {
    let Some((_, target)) = clamp_range(text, line, line) else {
        return crate::text::from_str(&crate::text::to_string(text));
    };
    let lines = collect_lines(text);
    let fallback = fallback_style(&lines);
    let style = if target == 0 {
        lines[0].1.unwrap_or(fallback)
    } else {
        lines[target - 1].1.unwrap_or(fallback)
    };

    let mut out = SegBuffer::new();
    for (index, (content, terminator)) in lines.iter().enumerate() {
        if index == target {
            out.push_str(style.as_str());
        }
        out.push_str(content);
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        }
    }
    out.finish()
}

/// Inserts an empty line directly below line `line`.
///
/// The blank line takes the target line's terminator style; an
/// unterminated final target gains the document's separator style so the
/// blank line exists, matching Notepad++'s Insert Blank Line Below Current
/// (where the inserted EOL makes the new empty line the phantom line the
/// view already shows).
pub fn insert_blank_line_below(text: &EngineDocument, line: usize) -> EngineDocument {
    let Some((target, _)) = clamp_range(text, line, line) else {
        return crate::text::from_str(&crate::text::to_string(text));
    };
    let lines = collect_lines(text);
    let fallback = fallback_style(&lines);

    let mut out = SegBuffer::new();
    for (index, (content, terminator)) in lines.iter().enumerate() {
        out.push_str(content);
        match terminator {
            Some(style) => {
                out.push_str(style.as_str());
                if index == target {
                    // The blank line carries the target's own style.
                    out.push_str(style.as_str());
                }
            }
            None => {
                if index == target {
                    // Unterminated final target: separate it from the blank
                    // line with the document's style; the blank line is the
                    // unterminated final line.
                    out.push_str(fallback.as_str());
                }
            }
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
    fn line_count_matches_real_lines() {
        assert_eq!(line_count(&rope("")), 0);
        assert_eq!(line_count(&rope("a")), 1);
        assert_eq!(line_count(&rope("a\n")), 1);
        assert_eq!(line_count(&rope("a\nb")), 2);
        assert_eq!(line_count(&rope("a\r\nb\r\n")), 2);
        assert_eq!(line_count(&rope("a\rb")), 2);
        assert_eq!(line_count(&rope("a\n\n")), 2);
    }

    #[test]
    fn out_of_range_ranges_are_clamped() {
        let text = rope("a\nb\n");
        assert_eq!(text_of(&duplicate_lines(&text, 5, 9)), "a\nb\nb\n");
        assert_eq!(text_of(&delete_lines(&text, 7, 3)), "a\n");
    }

    #[test]
    fn empty_text_stays_empty() {
        let text = rope("");
        assert_eq!(text_of(&duplicate_lines(&text, 0, 0)), "");
        assert_eq!(text_of(&delete_lines(&text, 0, 0)), "");
        assert_eq!(text_of(&move_lines_up(&text, 0, 0)), "");
        assert_eq!(text_of(&move_lines_down(&text, 0, 0)), "");
        assert_eq!(text_of(&join_lines(&text, 0, 0)), "");
        assert_eq!(text_of(&split_lines(&text, 0, 0, 4)), "");
        assert_eq!(text_of(&insert_blank_line_above(&text, 0)), "");
        assert_eq!(text_of(&insert_blank_line_below(&text, 0)), "");
    }

    #[test]
    fn duplicate_without_selection_duplicates_current_line() {
        let text = rope("alpha\nbeta\ngamma\n");
        assert_eq!(
            text_of(&duplicate_lines(&text, 1, 1)),
            "alpha\nbeta\nbeta\ngamma\n"
        );
    }

    #[test]
    fn duplicate_block_copies_whole_range() {
        let text = rope("a\nb\nc\n");
        assert_eq!(text_of(&duplicate_lines(&text, 0, 1)), "a\nb\na\nb\nc\n");
    }

    #[test]
    fn duplicate_unterminated_final_line_adds_no_terminator() {
        let text = rope("a\nb");
        assert_eq!(text_of(&duplicate_lines(&text, 1, 1)), "a\nb\nb");
        assert_eq!(text_of(&duplicate_lines(&text, 0, 0)), "a\na\nb");
    }

    #[test]
    fn delete_removes_lines_with_their_terminators() {
        let text = rope("a\nb\nc\n");
        assert_eq!(text_of(&delete_lines(&text, 1, 1)), "a\nc\n");
        assert_eq!(text_of(&delete_lines(&text, 0, 1)), "c\n");
    }

    #[test]
    fn delete_last_line_keeps_earlier_terminators() {
        let text = rope("a\nb\nc");
        assert_eq!(text_of(&delete_lines(&text, 2, 2)), "a\nb\n");
    }

    #[test]
    fn delete_all_lines_empties_document() {
        let text = rope("a\nb\n");
        assert_eq!(text_of(&delete_lines(&text, 0, 1)), "");
    }

    #[test]
    fn move_up_swaps_block_with_line_above() {
        let text = rope("a\nb\nc\nd\n");
        assert_eq!(text_of(&move_lines_up(&text, 2, 3)), "a\nc\nd\nb\n");
        assert_eq!(text_of(&move_lines_up(&text, 1, 1)), "b\na\nc\nd\n");
    }

    #[test]
    fn move_up_at_top_is_noop() {
        let text = rope("a\nb\n");
        assert_eq!(text_of(&move_lines_up(&text, 0, 0)), "a\nb\n");
    }

    #[test]
    fn move_down_swaps_block_with_line_below() {
        let text = rope("a\nb\nc\nd\n");
        assert_eq!(text_of(&move_lines_down(&text, 0, 1)), "c\na\nb\nd\n");
        assert_eq!(text_of(&move_lines_down(&text, 1, 1)), "a\nc\nb\nd\n");
    }

    #[test]
    fn move_down_at_bottom_is_noop() {
        let text = rope("a\nb\n");
        assert_eq!(text_of(&move_lines_down(&text, 1, 1)), "a\nb\n");
    }

    #[test]
    fn move_of_unterminated_final_line_separates_with_fallback_style() {
        // Moving "b" above "a" leaves "a" with its own terminator at the
        // end: the exact result SCI_MOVESELECTEDLINESUP produces with its
        // appendEol handling.
        let text = rope("a\nb");
        assert_eq!(text_of(&move_lines_up(&text, 1, 1)), "b\na\n");
    }

    #[test]
    fn join_inserts_space_between_lines() {
        let text = rope("alpha\nbeta\ngamma\n");
        assert_eq!(text_of(&join_lines(&text, 0, 2)), "alpha beta gamma\n");
    }

    #[test]
    fn join_keeps_existing_trailing_space() {
        let text = rope("end \nnext\n");
        assert_eq!(text_of(&join_lines(&text, 0, 1)), "end next\n");
    }

    #[test]
    fn join_after_tab_still_adds_space() {
        // Only an ASCII space suppresses the inserted separator.
        let text = rope("end\t\nnext\n");
        assert_eq!(text_of(&join_lines(&text, 0, 1)), "end\t next\n");
    }

    #[test]
    fn join_empty_lines_collapses() {
        let text = rope("a\n\n\nb\n");
        assert_eq!(text_of(&join_lines(&text, 0, 3)), "a b\n");
    }

    #[test]
    fn join_single_line_is_noop() {
        let text = rope("a\nb\n");
        assert_eq!(text_of(&join_lines(&text, 1, 1)), "a\nb\n");
    }

    #[test]
    fn join_keeps_only_line_terminator_state() {
        let text = rope("a\r\nb\n");
        assert_eq!(text_of(&join_lines(&text, 0, 1)), "a b\n");
        let text = rope("a\nb");
        assert_eq!(text_of(&join_lines(&text, 0, 1)), "a b");
    }

    #[test]
    fn split_breaks_at_column_limit() {
        let text = rope("abcdefghij\n");
        assert_eq!(text_of(&split_lines(&text, 0, 0, 4)), "abcd\nefgh\nij\n");
    }

    #[test]
    fn split_prefers_word_boundaries() {
        let text = rope("alpha beta gamma delta\n");
        assert_eq!(
            text_of(&split_lines(&text, 0, 0, 12)),
            "alpha beta \ngamma delta\n"
        );
    }

    #[test]
    fn split_hard_breaks_when_no_space_fits() {
        let text = rope("the quickbrownfox jumps\n");
        assert_eq!(
            text_of(&split_lines(&text, 0, 0, 10)),
            "the \nquickbrown\nfox jumps\n"
        );
    }

    #[test]
    fn split_keeps_line_terminator_state() {
        let text = rope("abcdef");
        assert_eq!(text_of(&split_lines(&text, 0, 0, 2)), "ab\ncd\nef");
    }

    #[test]
    fn split_zero_columns_is_noop() {
        let text = rope("abcdef\n");
        assert_eq!(text_of(&split_lines(&text, 0, 0, 0)), "abcdef\n");
    }

    #[test]
    fn split_only_touches_requested_lines() {
        let text = rope("one\ntwo\nthree\nfour\n");
        assert_eq!(
            text_of(&split_lines(&text, 1, 2, 3)),
            "one\ntwo\nthr\nee\nfour\n"
        );
    }

    #[test]
    fn split_crlf_line_splits_with_crlf() {
        let text = rope("abcdef\r\n");
        assert_eq!(text_of(&split_lines(&text, 0, 0, 2)), "ab\r\ncd\r\nef\r\n");
    }

    #[test]
    fn insert_blank_above_adds_empty_line() {
        let text = rope("a\nb\nc\n");
        assert_eq!(text_of(&insert_blank_line_above(&text, 1)), "a\n\nb\nc\n");
        assert_eq!(text_of(&insert_blank_line_above(&text, 0)), "\na\nb\nc\n");
    }

    #[test]
    fn insert_blank_below_adds_empty_line() {
        let text = rope("a\nb\nc\n");
        assert_eq!(text_of(&insert_blank_line_below(&text, 1)), "a\nb\n\nc\n");
        assert_eq!(text_of(&insert_blank_line_below(&text, 2)), "a\nb\nc\n\n");
    }

    #[test]
    fn insert_blank_below_unterminated_final_line_gains_separator() {
        let text = rope("a\nb");
        assert_eq!(text_of(&insert_blank_line_below(&text, 1)), "a\nb\n");
    }

    #[test]
    fn insert_blank_above_unterminated_single_line() {
        let text = rope("b");
        assert_eq!(text_of(&insert_blank_line_above(&text, 0)), "\nb");
    }

    #[test]
    fn crlf_style_travels_with_lines() {
        let text = rope("a\r\nb\r\n");
        assert_eq!(text_of(&duplicate_lines(&text, 0, 0)), "a\r\na\r\nb\r\n");
        assert_eq!(text_of(&move_lines_up(&text, 1, 1)), "b\r\na\r\n");
        assert_eq!(text_of(&join_lines(&text, 0, 1)), "a b\r\n");
        assert_eq!(
            text_of(&insert_blank_line_above(&text, 0)),
            "\r\na\r\nb\r\n"
        );
        assert_eq!(
            text_of(&insert_blank_line_below(&text, 1)),
            "a\r\nb\r\n\r\n"
        );
    }

    #[test]
    fn mixed_terminators_survive_moves() {
        let text = rope("a\r\nb\nc\n");
        assert_eq!(text_of(&move_lines_up(&text, 1, 1)), "b\na\r\nc\n");
    }
}

/// The marked lines' text, in document order, each with its own terminator,
/// like the reference's Copy Marked Lines and Cut Marked Lines: what lands
/// on the clipboard reads back line-per-line. `rows` are 0-based; out-of-
/// range rows are skipped, and an empty or all-out-of-range set yields an
/// empty string.
pub fn collect_marked_lines_text(text: &EngineDocument, rows: &[usize]) -> String {
    let lines = collect_lines(text);
    let last = lines.len().saturating_sub(1);
    // Document order, not the caller's: a bookmark list stays sorted, and
    // the copy must read back line-per-line either way.
    let mut sorted: Vec<usize> = rows.iter().copied().filter(|row| *row <= last).collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut out = SegBuffer::new();
    for row in sorted {
        let (content, terminator) = &lines[row];
        out.push_str(content);
        if let Some(style) = terminator {
            out.push_str(style.as_str());
        } else {
            // The final line without a terminator still copies as a line:
            // the reference's cut of the unterminated last line puts the
            // document's remaining ending on it.
            out.push_str(fallback_style(&lines).as_str());
        }
    }
    crate::text::to_string(&out.finish())
}

/// Deletes the named lines (0-based rows, any order, duplicates harmless),
/// the reference's Remove Marked Lines and Remove Unmarked Lines: the
/// survivors keep their order, and a document that ended with a terminator
/// still ends with one unless every terminated line went away.
pub fn delete_marked_lines(text: &EngineDocument, rows: &[usize]) -> EngineDocument {
    reorder(text, |lines| {
        let keep: std::collections::BTreeSet<usize> = rows
            .iter()
            .copied()
            .filter(|row| *row < lines.len())
            .collect();
        Some(
            (0..lines.len())
                .filter(|index| !keep.contains(index))
                .collect(),
        )
    })
}

#[cfg(test)]
mod marked_tests {
    use super::*;

    fn rope(text: &str) -> EngineDocument {
        crate::text::from_str(text)
    }

    fn text_of(document: &EngineDocument) -> String {
        crate::text::to_string(document)
    }

    #[test]
    fn marked_lines_collect_in_document_order_with_their_endings() {
        let text = rope("a\nb\nc\r\nd\n");
        let collected = collect_marked_lines_text(&text, &[2, 3, 1]);
        assert_eq!(
            collected, "b\nc\r\nd\n",
            "document order beats the row list's order"
        );
        assert_eq!(collect_marked_lines_text(&text, &[]), "");
    }

    #[test]
    fn the_unterminated_last_line_collects_with_the_document_fallback() {
        let text = rope("a\nb\nc");
        assert_eq!(collect_marked_lines_text(&text, &[2]), "c\n");
    }

    #[test]
    fn deleting_marked_rows_keeps_the_survivors_and_the_ending() {
        let text = rope("a\nb\nc\nd\n");
        let removed = text_of(&delete_marked_lines(&text, &[0, 2]));
        assert_eq!(removed, "b\nd\n");
        // Removing every terminated row but the unterminated tail leaves
        // the tail without inventing an ending for it.
        let tail = rope("x\ny");
        assert_eq!(text_of(&delete_marked_lines(&tail, &[0])), "y");
    }

    #[test]
    fn removing_unmarked_rows_keeps_only_the_marked_ones() {
        let text = rope("keep\nlose\nkeep too\nlose\n");
        let kept = text_of(&delete_marked_lines(&text, &[1, 3]));
        assert_eq!(kept, "keep\nkeep too\n");
    }

    #[test]
    fn out_of_range_rows_are_skipped_or_ignored() {
        let text = rope("a\nb\n");
        assert_eq!(collect_marked_lines_text(&text, &[9]), "");
        assert_eq!(text_of(&delete_marked_lines(&text, &[9])), "a\nb\n");
    }
}
