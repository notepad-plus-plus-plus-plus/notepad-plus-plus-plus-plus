//! Line comment toggling for the Edit menu.
//!
//! The Edit → Toggle Line Comment command mirrors the reference's Ctrl+Q:
//! every line in the selection (or the current line without one) gains the
//! language's line-comment token at the start of the line, or loses it when
//! every non-blank line in range already carries one. Commenting inserts
//! the token followed by one space, so uncommenting strips the token and an
//! optional space — a line commented by hand as `//text` still uncomments,
//! and a line that merely contains the token further in is never touched.
//!
//! Line endings are preserved exactly, mixed endings included, and blank
//! lines stay blank when commenting (they have nothing to hide) but are
//! part of the mixed/all decision: a range whose non-blank lines are all
//! commented uncomments.

use crate::EngineDocument;
use crate::text::SegBuffer;
use crate::transform::collect_lines;

/// Toggles the `token` line comment over the line range (both inclusive,
/// 0-based, clamped to the document).
///
/// When every non-blank line in the range starts with `token` (after its
/// leading whitespace, with or without a following space) the tokens come
/// off; otherwise the token goes on every line that does not have it.
pub fn toggle_line_comments(
    rope: &EngineDocument,
    from_line: usize,
    to_line: usize,
    token: &str,
) -> EngineDocument {
    let lines = collect_lines(rope);
    if lines.is_empty() {
        return EngineDocument::new();
    }
    if token.is_empty() {
        // No line-comment token: the document passes through unchanged.
        return crate::text::from_str(&crate::text::to_string(rope));
    }
    let last = lines.len() - 1;
    let from_line = from_line.min(last);
    let to_line = to_line.min(last).max(from_line);

    let all_commented = lines[from_line..=to_line]
        .iter()
        .all(|(content, _)| content.trim_start().is_empty() || starts_with_token(content, token));

    let mut out = SegBuffer::new();
    for (index, (content, terminator)) in lines.iter().enumerate() {
        if (from_line..=to_line).contains(&index) {
            if all_commented {
                out.push_str(&uncomment_line(content, token));
            } else if !content.trim_start().is_empty() && !starts_with_token(content, token) {
                out.push_str(token);
                out.push_str(" ");
                out.push_str(content);
            } else {
                out.push_str(content);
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

/// Whether the line's content starts with `token` once its leading
/// whitespace is skipped. Line-comment tokens are symbolic (`//`, `#`,
/// `--`), so a bare prefix match is the rule; a space after the token is
/// optional.
fn starts_with_token(content: &str, token: &str) -> bool {
    content.trim_start().starts_with(token)
}

/// The line with a leading `token` comment removed.
///
/// The token goes away wherever the content starts (after indentation) and
/// exactly one space after it goes too; anything else stays.
fn uncomment_line(content: &str, token: &str) -> String {
    let trimmed = content.trim_start();
    let leading_len = content.len() - trimmed.len();
    let Some(rest) = trimmed.strip_prefix(token) else {
        return content.to_string();
    };
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    format!("{}{}", &content[..leading_len], rest)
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
    fn comments_the_current_line_at_column_zero() {
        let out = text_of(&toggle_line_comments(&rope("let x = 1;\n"), 0, 0, "//"));
        assert_eq!(out, "// let x = 1;\n");
    }

    #[test]
    fn comments_keep_leading_indentation_visible_after_the_token() {
        let out = text_of(&toggle_line_comments(&rope("    let x = 1;\n"), 0, 0, "//"));
        assert_eq!(out, "//     let x = 1;\n");
    }

    #[test]
    fn a_mixed_range_comments_every_line() {
        let out = text_of(&toggle_line_comments(&rope("// a\nb\n// c\n"), 0, 2, "//"));
        assert_eq!(out, "// a\n// b\n// c\n");
    }

    #[test]
    fn a_fully_commented_range_uncomments() {
        let out = text_of(&toggle_line_comments(&rope("// a\n// b\n"), 0, 1, "//"));
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn uncomment_strips_only_one_space() {
        // The token goes and exactly one space with it; the second space
        // stays, because the user may have wanted it there.
        let out = text_of(&toggle_line_comments(&rope("//  tight\n"), 0, 0, "//"));
        assert_eq!(out, " tight\n");
    }

    #[test]
    fn hand_commented_lines_without_space_uncomment() {
        let out = text_of(&toggle_line_comments(&rope("//a\n"), 0, 0, "//"));
        assert_eq!(out, "a\n");
    }

    #[test]
    fn blank_lines_stay_blank_but_count_for_the_decision() {
        // Non-blank lines are all commented, so the whole range uncomments;
        // the blank line simply has nothing to strip.
        let out = text_of(&toggle_line_comments(&rope("// a\n\n// b\n"), 0, 2, "//"));
        assert_eq!(out, "a\n\nb\n");
    }

    #[test]
    fn commenting_skips_blank_lines() {
        let out = text_of(&toggle_line_comments(&rope("a\n\nb\n"), 0, 2, "#"));
        assert_eq!(out, "# a\n\n# b\n");
    }

    #[test]
    fn lines_already_commented_are_not_re_commented() {
        let out = text_of(&toggle_line_comments(&rope("// a\nb\n"), 0, 1, "//"));
        assert_eq!(out, "// a\n// b\n");
    }

    #[test]
    fn hash_tokens_work_for_python_style_comments() {
        let out = text_of(&toggle_line_comments(&rope("x = 1\n# y = 2\n"), 0, 1, "#"));
        assert_eq!(out, "# x = 1\n# y = 2\n");
    }

    #[test]
    fn a_token_inside_the_line_does_not_confuse_the_toggle() {
        let out = text_of(&toggle_line_comments(
            &rope("let url = \"http://x\";\n"),
            0,
            0,
            "//",
        ));
        assert_eq!(out, "// let url = \"http://x\";\n");
    }

    #[test]
    fn endings_survive_including_mixed_ones() {
        let out = text_of(&toggle_line_comments(&rope("a\r\nb\n"), 0, 1, "//"));
        assert_eq!(out, "// a\r\n// b\n");
    }

    #[test]
    fn out_of_range_lines_clamp_to_the_document() {
        // The range clamps to the last real line, which then comments.
        let out = text_of(&toggle_line_comments(&rope("a\nb\n"), 5, 9, "//"));
        assert_eq!(out, "a\n// b\n");
    }

    #[test]
    fn an_empty_token_is_a_no_op() {
        let original = rope("a\nb\n");
        assert_eq!(
            text_of(&toggle_line_comments(&original, 0, 1, "")),
            text_of(&original)
        );
    }
}

/// The outcome of a stream comment or uncomment: the rewritten text and
/// where the selection lands afterwards, in byte offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamCommentEdit {
    /// The rewritten document text.
    pub text: String,
    /// The selection after the edit: `(start, end)`.
    pub selection: (usize, usize),
}

/// Stream-comments the selection with the language's stream tokens, the
/// reference's doStreamComment: `start` plus one space goes before the
/// selection's start, one space plus `end` after its end, and the
/// selection keeps covering the same content. Without a selection the
/// line's content — from the first non-blank column to the line's end —
/// becomes the range, so the whole line comments in place.
///
/// `None` when either token is empty (the language has no stream comment).
pub fn stream_comment(
    rope: &EngineDocument,
    start_token: &str,
    end_token: &str,
    selection_start: usize,
    selection_end: usize,
) -> Option<StreamCommentEdit> {
    if start_token.is_empty() || end_token.is_empty() {
        return None;
    }
    let len = rope.len();
    let mut selection_start = selection_start.min(len);
    let mut selection_end = selection_end.min(len).max(selection_start);
    if selection_start == selection_end {
        // Like the reference's GETLINEINDENTPOSITION / GETLINEENDPOSITION
        // pair: the line's content comments in place, indentation kept
        // outside the tokens.
        let line = rope.line_from_position(selection_start);
        let line_start = rope.position_from_line(line);
        // The engine's line end excludes the terminator, so the content
        // the tokens wrap stops in front of any trailing CR/LF.
        let line_end = rope.line_end_position(line).unwrap_or(len);
        let content = rope.slice_str(line_start..line_end).unwrap_or_default();
        let content = content.trim_end_matches(['\n', '\r']);
        let indent = content.len() - content.trim_start().len();
        selection_start = line_start + indent;
        selection_end = line_start + content.len();
    }
    let start_payload = format!("{start_token} ");
    let end_payload = format!(" {end_token}");
    let mut text = String::with_capacity(
        selection_start
            + start_payload.len()
            + (selection_end - selection_start)
            + end_payload.len()
            + (len - selection_end),
    );
    text.push_str(&rope.slice_str(0..selection_start).unwrap_or_default());
    text.push_str(&start_payload);
    text.push_str(
        &rope
            .slice_str(selection_start..selection_end)
            .unwrap_or_default(),
    );
    text.push_str(&end_payload);
    text.push_str(&rope.slice_str(selection_end..len).unwrap_or_default());
    Some(StreamCommentEdit {
        text,
        selection: (
            selection_start + start_payload.len(),
            selection_end + start_payload.len(),
        ),
    })
}

/// Stream-uncomments around the selection, the reference's
/// undoStreamComment: the last `start` token still open before the
/// selection and the first `end` token closing after it go away — the end
/// token alone, the start token with one optional following space, like
/// the reference's deletion order — and the selection keeps covering the
/// same content. Selections that contain whole pairs unwrap every contained
/// pair, the reference's do-while; one pair surrounds a selection at most
/// once. `None` when nothing to unwrap was found.
pub fn stream_uncomment(
    rope: &EngineDocument,
    start_token: &str,
    end_token: &str,
    selection_start: usize,
    selection_end: usize,
) -> Option<StreamCommentEdit> {
    if start_token.is_empty() || end_token.is_empty() {
        return None;
    }
    let len = rope.len();
    let selection_start = selection_start.min(len);
    let selection_end = selection_end.min(len).max(selection_start);
    let mut text = crate::text::to_string(rope);

    // One surrounding pair: the selection sits inside one comment.
    let prefix = text[..selection_start].to_string();
    let start_before = prefix.rfind(start_token);
    let end_before = prefix.rfind(end_token);
    let opened = match (start_before, end_before) {
        (Some(start), Some(end)) => start > end,
        (Some(_), None) => true,
        _ => false,
    };
    if let Some(start) = start_before
        && opened
    {
        let after = &text[selection_end..];
        let end_after = after.find(end_token);
        let start_after = after.find(start_token);
        let closed = match (end_after, start_after) {
            (Some(end), Some(start)) => end < start,
            (Some(_), None) => true,
            _ => false,
        };
        if let Some(end_offset) = end_after
            && closed
        {
            let end_at = selection_end + end_offset;
            text.replace_range(end_at..end_at + end_token.len(), "");
            // The start token takes one following space with it when there
            // is one, the reference's character check.
            let start_len = start_token.len()
                + usize::from(text.as_bytes().get(start + start_token.len()) == Some(&b' '));
            text.replace_range(start..start + start_len, "");
            // The reference's move table: the selection start keeps its
            // content when it sits past the start token, falls to the
            // token's start when inside it, and stays put when before it;
            // the selection end shifts by the deletions that happened
            // before it.
            let new_start = if selection_start > start {
                if selection_start >= start + start_len {
                    selection_start - start_len
                } else {
                    start
                }
            } else {
                selection_start
            };
            let new_end = if selection_end >= end_at + end_token.len() {
                selection_end - (start_len + end_token.len())
            } else if selection_end <= end_at {
                selection_end - start_len
            } else {
                selection_end - (start_len + (selection_end - end_at))
            };
            return Some(StreamCommentEdit {
                text,
                selection: (new_start, new_end.max(new_start)),
            });
        }
    }

    // Contained pairs: every complete pair inside the selection unwraps,
    // the reference's do-while over the selection's interior.
    let mut selection_end = selection_end;
    let mut removed = false;
    while let Some(start_offset) = text
        .get(selection_start..selection_end)
        .and_then(|slice| slice.find(start_token))
    {
        let start_at = selection_start + start_offset;
        if start_at + start_token.len() > selection_end {
            break;
        }
        let end_at = match text
            .get(start_at + start_token.len()..selection_end)
            .and_then(|slice| slice.find(end_token))
        {
            Some(end_offset) => start_at + start_token.len() + end_offset,
            None => break,
        };
        if end_at + end_token.len() > selection_end {
            break;
        }
        text.replace_range(end_at..end_at + end_token.len(), "");
        let start_len = start_token.len()
            + usize::from(text.as_bytes().get(start_at + start_token.len()) == Some(&b' '));
        text.replace_range(start_at..start_at + start_len, "");
        selection_end -= start_len + end_token.len();
        removed = true;
    }
    if removed {
        Some(StreamCommentEdit {
            text,
            selection: (selection_start, selection_end),
        })
    } else {
        None
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    fn rope(text: &str) -> EngineDocument {
        crate::text::from_str(text)
    }

    #[test]
    fn stream_comments_a_selection_with_spaced_tokens() {
        let edit = stream_comment(&rope("let x = 1;"), "/*", "*/", 4, 9).expect("an edit");
        assert_eq!(edit.text, "let /* x = 1 */;");
        assert_eq!(
            edit.selection,
            (7, 12),
            "the selection covers the same content"
        );
    }

    #[test]
    fn stream_comments_the_whole_line_without_a_selection() {
        // The caret sits after the indentation; the content from the first
        // non-blank column to the line's end is the range, and the line's
        // terminator stays outside the tokens.
        let edit = stream_comment(&rope("    let x = 1;\n"), "/*", "*/", 5, 5).expect("an edit");
        assert_eq!(edit.text, "    /* let x = 1; */\n");
        assert_eq!(edit.selection, (7, 17));
    }

    #[test]
    fn empty_tokens_are_a_no_op() {
        assert!(stream_comment(&rope("x"), "", "*/", 0, 1).is_none());
        assert!(stream_uncomment(&rope("x"), "/*", "", 0, 1).is_none());
    }

    #[test]
    fn stream_uncomment_removes_the_surrounding_pair_and_keeps_the_content_selected() {
        // The end token goes alone — the space in front of it stays — and
        // the start token takes its single following space with it, the
        // reference's deletion order.
        let edit =
            stream_uncomment(&rope("let /* x = 1; */ y"), "/*", "*/", 7, 12).expect("an edit");
        assert_eq!(edit.text, "let x = 1;  y");
        assert_eq!(edit.selection, (4, 9));
    }

    #[test]
    fn stream_uncomment_takes_one_space_after_the_start_token_only() {
        // Hand-written comments without spaces still uncomment.
        let edit = stream_uncomment(&rope("/*a b */"), "/*", "*/", 2, 4).expect("an edit");
        assert_eq!(edit.text, "a b ");
        assert_eq!(edit.selection, (0, 2));
    }

    #[test]
    fn an_unclosed_start_before_the_selection_does_not_uncomment() {
        // A start token that the selection already closed before is not
        // surrounding anything; nothing changes.
        assert!(stream_uncomment(&rope("a /* b */ c /* d"), "/*", "*/", 14, 14).is_none());
    }

    #[test]
    fn a_selection_containing_two_pairs_unwraps_both() {
        // The do-while re-measures after every removal: each pass takes the
        // first contained pair until none is left inside the selection.
        let edit =
            stream_uncomment(&rope("/* a */ b /* c */"), "/*", "*/", 0, 17).expect("an edit");
        assert_eq!(edit.text, "a  b c ");
        assert_eq!(edit.selection, (0, 7));
    }

    #[test]
    fn nested_pairs_inside_the_selection_unwrap_repeatedly() {
        let edit =
            stream_uncomment(&rope("a /* b /* c */ */ d"), "/*", "*/", 0, 19).expect("an edit");
        assert_eq!(edit.text, "a b c   d");
        assert_eq!(edit.selection, (0, 9));
    }

    #[test]
    fn the_caret_inside_a_comment_unwraps_it() {
        let edit = stream_uncomment(&rope("a /* b */ c"), "/*", "*/", 5, 5).expect("an edit");
        assert_eq!(edit.text, "a b  c");
        assert_eq!(edit.selection, (2, 2));
    }

    #[test]
    fn the_caret_after_the_comment_unwraps_nothing() {
        assert!(stream_uncomment(&rope("/* a */"), "/*", "*/", 99, 99).is_none());
    }
}
