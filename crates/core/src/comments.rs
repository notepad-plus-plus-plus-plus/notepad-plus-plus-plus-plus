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

use ropey::Rope;

use crate::transform::{SegBuffer, collect_lines};

/// Toggles the `token` line comment over the line range (both inclusive,
/// 0-based, clamped to the document).
///
/// When every non-blank line in the range starts with `token` (after its
/// leading whitespace, with or without a following space) the tokens come
/// off; otherwise the token goes on every line that does not have it.
pub fn toggle_line_comments(rope: &Rope, from_line: usize, to_line: usize, token: &str) -> Rope {
    let lines = collect_lines(rope);
    if lines.is_empty() || token.is_empty() {
        return rope.clone();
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

    fn rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    #[test]
    fn comments_the_current_line_at_column_zero() {
        let out = toggle_line_comments(&rope("let x = 1;\n"), 0, 0, "//").to_string();
        assert_eq!(out, "// let x = 1;\n");
    }

    #[test]
    fn comments_keep_leading_indentation_visible_after_the_token() {
        let out = toggle_line_comments(&rope("    let x = 1;\n"), 0, 0, "//").to_string();
        assert_eq!(out, "//     let x = 1;\n");
    }

    #[test]
    fn a_mixed_range_comments_every_line() {
        let out = toggle_line_comments(&rope("// a\nb\n// c\n"), 0, 2, "//").to_string();
        assert_eq!(out, "// a\n// b\n// c\n");
    }

    #[test]
    fn a_fully_commented_range_uncomments() {
        let out = toggle_line_comments(&rope("// a\n// b\n"), 0, 1, "//").to_string();
        assert_eq!(out, "a\nb\n");
    }

    #[test]
    fn uncomment_strips_only_one_space() {
        // The token goes and exactly one space with it; the second space
        // stays, because the user may have wanted it there.
        let out = toggle_line_comments(&rope("//  tight\n"), 0, 0, "//").to_string();
        assert_eq!(out, " tight\n");
    }

    #[test]
    fn hand_commented_lines_without_space_uncomment() {
        let out = toggle_line_comments(&rope("//a\n"), 0, 0, "//").to_string();
        assert_eq!(out, "a\n");
    }

    #[test]
    fn blank_lines_stay_blank_but_count_for_the_decision() {
        // Non-blank lines are all commented, so the whole range uncomments;
        // the blank line simply has nothing to strip.
        let out = toggle_line_comments(&rope("// a\n\n// b\n"), 0, 2, "//").to_string();
        assert_eq!(out, "a\n\nb\n");
    }

    #[test]
    fn commenting_skips_blank_lines() {
        let out = toggle_line_comments(&rope("a\n\nb\n"), 0, 2, "#").to_string();
        assert_eq!(out, "# a\n\n# b\n");
    }

    #[test]
    fn lines_already_commented_are_not_re_commented() {
        let out = toggle_line_comments(&rope("// a\nb\n"), 0, 1, "//").to_string();
        assert_eq!(out, "// a\n// b\n");
    }

    #[test]
    fn hash_tokens_work_for_python_style_comments() {
        let out = toggle_line_comments(&rope("x = 1\n# y = 2\n"), 0, 1, "#").to_string();
        assert_eq!(out, "# x = 1\n# y = 2\n");
    }

    #[test]
    fn a_token_inside_the_line_does_not_confuse_the_toggle() {
        let out = toggle_line_comments(&rope("let url = \"http://x\";\n"), 0, 0, "//").to_string();
        assert_eq!(out, "// let url = \"http://x\";\n");
    }

    #[test]
    fn endings_survive_including_mixed_ones() {
        let out = toggle_line_comments(&rope("a\r\nb\n"), 0, 1, "//").to_string();
        assert_eq!(out, "// a\r\n// b\n");
    }

    #[test]
    fn out_of_range_lines_clamp_to_the_document() {
        // The range clamps to the last real line, which then comments.
        let out = toggle_line_comments(&rope("a\nb\n"), 5, 9, "//").to_string();
        assert_eq!(out, "a\n// b\n");
    }

    #[test]
    fn an_empty_token_is_a_no_op() {
        let original = rope("a\nb\n");
        assert_eq!(
            toggle_line_comments(&original, 0, 1, "").to_string(),
            original.to_string()
        );
    }
}
