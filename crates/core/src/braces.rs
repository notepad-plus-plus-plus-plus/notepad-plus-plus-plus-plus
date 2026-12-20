//! Bracket matching over a [`Rope`].
//!
//! This is the Search menu's Go to Matching Brace command. The semantics
//! follow the reference: the bracket immediately *before* the caret has
//! priority over the one at the caret (`Notepad_plus::findMatchingBracePos`),
//! and the match is found by depth-counting the same bracket pair in its
//! natural direction, exactly what `Document::BraceMatch` does for the
//! pairs Notepad++ exposes — `()`, `[]`, and `{}`.
//!
//! Matching is a byte-level scan over the rope. Brackets are ASCII, and in
//! UTF-8 an ASCII byte can only appear as a whole character, so the scan can
//! never split a character or match a byte inside a multi-byte sequence.
//! Unlike the C++ engine this core has no lexer styles to consult, so
//! brackets inside string literals participate in matching; the editor layer
//! can refine that later if its highlighting integration allows.

use ropey::Rope;

/// The bracket that pairs with `ch`, and whether the search from `ch` moves
/// forward through the text. `None` when `ch` is not a bracket the command
/// recognizes.
fn pair_of(ch: char) -> Option<(char, bool)> {
    match ch {
        '(' => Some((')', true)),
        '[' => Some((']', true)),
        '{' => Some(('}', true)),
        ')' => Some(('(', false)),
        ']' => Some(('[', false)),
        '}' => Some(('{', false)),
        _ => None,
    }
}

/// Finds the bracket matching the one at the caret.
///
/// The caret is a byte offset, as the editor reports it. The bracket
/// immediately before the caret is considered first, then the bracket under
/// it, matching the reference's priority rule. Returns the byte offset of
/// the bracket at the caret and the byte offset of its match; `None` when
/// no bracket sits at the caret or the match is missing (unbalanced text).
pub fn matching_brace(text: &Rope, caret: usize) -> Option<(usize, usize)> {
    let len = text.len();
    if len == 0 {
        return None;
    }
    let caret = caret.min(len);

    // Priority to the bracket immediately before the caret, then the one
    // under it — the reference's findMatchingBracePos order.
    let before = (caret > 0)
        .then(|| text.char_indices_at(caret).prev())
        .flatten()
        .filter(|(_, ch)| pair_of(*ch).is_some());
    let under = (caret < len)
        .then(|| text.char_indices_at(caret).next())
        .flatten()
        .filter(|(_, ch)| pair_of(*ch).is_some());
    let at = before.or(under).map(|(offset, _)| offset)?;

    let (seek, forward) = pair_of(text.char_indices_at(at).next()?.1)?;
    let open = text.char_indices_at(at).next()?.1;

    let mut depth = 1usize;
    if forward {
        let mut bytes = text.bytes_at(at + 1);
        let mut position = at + 1;
        while let Some(byte) = bytes.next() {
            if byte == open as u8 {
                depth += 1;
            } else if byte == seek as u8 {
                depth -= 1;
                if depth == 0 {
                    return Some((at, position));
                }
            }
            position += 1;
        }
    } else {
        // The stream starts at `at`, so the first `prev` reads the byte
        // before the bracket itself.
        let mut bytes = text.bytes_at(at);
        let mut position = at.checked_sub(1)?;
        while let Some(byte) = bytes.prev() {
            if byte == open as u8 {
                depth += 1;
            } else if byte == seek as u8 {
                depth -= 1;
                if depth == 0 {
                    return Some((at, position));
                }
            }
            if position == 0 {
                break;
            }
            position -= 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(text: &str) -> Rope {
        Rope::from_str(text)
    }

    #[test]
    fn matches_forward_from_open_bracket() {
        // f0 n1 ' '2 m3 a4 i5 n6 (7 )8 ' '9 {10 }11
        let text = rope("fn main() {}");
        // Caret on the '(' at offset 7.
        assert_eq!(matching_brace(&text, 7), Some((7, 8)));
        // Caret on the '{' at offset 10.
        assert_eq!(matching_brace(&text, 10), Some((10, 11)));
    }

    #[test]
    fn matches_backward_from_close_bracket() {
        let text = rope("fn main() {}");
        // Caret directly before the ')' at offset 8: the bracket before the
        // caret takes priority and resolves to the '(' at 7, exactly as the
        // reference's before-first rule does.
        assert_eq!(matching_brace(&text, 8), Some((7, 8)));
        // Caret after the ')': now the ')' itself is the bracket before the
        // caret and matches backward.
        assert_eq!(matching_brace(&text, 9), Some((8, 7)));
    }

    #[test]
    fn bracket_before_the_caret_has_priority() {
        let text = rope("()");
        // Caret between the brackets: both candidates exist, the one before
        // the caret wins.
        assert_eq!(matching_brace(&text, 1), Some((0, 1)));
    }

    #[test]
    fn nested_brackets_match_at_depth() {
        let text = rope("{ a { b } c }");
        // {0 ' '1 a2 ' '3 {4 ' '5 b6 ' '7 }8 ' '9 c10 ' '11 }12
        let outer_open = 0;
        let outer_close = 12;
        let inner_open = 4;
        let inner_close = 8;
        assert_eq!(
            matching_brace(&text, outer_open),
            Some((outer_open, outer_close))
        );
        assert_eq!(
            matching_brace(&text, outer_close + 1),
            Some((outer_close, outer_open))
        );
        assert_eq!(
            matching_brace(&text, inner_open),
            Some((inner_open, inner_close))
        );
        assert_eq!(
            matching_brace(&text, inner_close + 1),
            Some((inner_close, inner_open))
        );
    }

    #[test]
    fn unmatched_brackets_have_no_match() {
        let text = rope("( open");
        assert_eq!(matching_brace(&text, 0), None);
        assert_eq!(matching_brace(&text, 6), None);
        let text = rope("close )");
        assert_eq!(matching_brace(&text, 6), None);
    }

    #[test]
    fn mixed_bracket_types_do_not_pair() {
        let text = rope("(]");
        assert_eq!(matching_brace(&text, 0), None);
        assert_eq!(matching_brace(&text, 2), None);
    }

    #[test]
    fn no_bracket_at_the_caret_is_none() {
        // p0 l1 a2 i3 n4 ' '5 t6 e7 x8 t9 ' '10 (11 x12 )13
        let text = rope("plain text (x)");
        assert_eq!(matching_brace(&text, 0), None);
        assert_eq!(matching_brace(&text, 6), None);
        // Past the end clamps; the bracket before the caret still matches.
        assert_eq!(matching_brace(&text, 13), Some((13, 11)));
        assert_eq!(matching_brace(&text, text.len()), Some((13, 11)));
    }

    #[test]
    fn empty_text_is_none() {
        assert_eq!(matching_brace(&rope(""), 0), None);
    }

    #[test]
    fn offsets_survive_multibyte_neighbors() {
        // Each 你 is three bytes; the brackets are ASCII bytes further in.
        // 你[0..3) (3 你[4..7) )7 你[8..11) — byte offsets.
        let text = rope("你(你)你");
        let open = 3;
        let close = 7;
        assert_eq!(matching_brace(&text, open), Some((open, close)));
        assert_eq!(matching_brace(&text, close + 1), Some((close, open)));
        assert_eq!(matching_brace(&text, close), Some((close, open)));
    }

    #[test]
    fn scan_passes_through_multibyte_characters() {
        // (0 {1 日[2..5) }5 本[6..9) )9 — byte offsets.
        let text = rope("({日}本)");
        // Caret after '{': the bracket before the caret is matched.
        assert_eq!(matching_brace(&text, 2), Some((1, 5)));
        // Caret on '(': the outer pair matches across the inner one.
        assert_eq!(matching_brace(&text, 0), Some((0, 9)));
        // Caret after ')': backward from the close bracket.
        assert_eq!(matching_brace(&text, 10), Some((9, 0)));
    }

    #[test]
    fn square_and_curly_pairs_work_both_directions() {
        let text = rope("x[a]y");
        assert_eq!(matching_brace(&text, 1), Some((1, 3)));
        assert_eq!(matching_brace(&text, 4), Some((3, 1)));
        let text = rope("{x}");
        assert_eq!(matching_brace(&text, 0), Some((0, 2)));
        assert_eq!(matching_brace(&text, 3), Some((2, 0)));
    }

    #[test]
    fn angle_brackets_are_not_brackets_here() {
        // The reference command only recognizes ()[]{} at the caret, even
        // though the Scintilla engine itself knows about <>.
        let text = rope("<a>");
        assert_eq!(matching_brace(&text, 0), None);
        assert_eq!(matching_brace(&text, 3), None);
    }
}
