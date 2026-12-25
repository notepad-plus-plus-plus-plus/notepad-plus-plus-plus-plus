//! Helpers shared between lexer implementations.

use crate::alloc_compat::*;
use crate::character_set::CharacterSet;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::word_list::WordList;

/// Port of the `LexerModule::Fold` range adjustment: move the fold span
/// back to the start of the previous line "in case deletion wrecked current
/// line fold state". The length grows so the end of the range is unchanged.
/// Must only run when the `fold` property is non-zero (the `LexerSimple`
/// wrapper's gate); callers pass the adjusted span to their fold worker.
pub(crate) fn fold_rewind_span(
    doc: &mut dyn Document,
    start_pos: usize,
    length: isize,
) -> (usize, isize) {
    let styler = LexAccessor::new(doc);
    let line_current = styler.get_line(start_pos as SciPosition);
    if line_current > 0 {
        let new_line = line_current - 1;
        let new_start_pos = styler.line_start(new_line);
        let new_length = length + (start_pos as SciPosition - new_start_pos);
        (new_start_pos as usize, new_length)
    } else {
        (start_pos, length)
    }
}

/// [`fold_rewind_span`] for fold workers that consume the init style: the
/// style of the character before the adjusted start replaces the original
/// init style, as in `LexerModule::Fold`.
pub(crate) fn fold_rewind_span_with_init(
    doc: &mut dyn Document,
    start_pos: usize,
    length: isize,
    init_style: i32,
) -> (usize, isize, i32) {
    let styler = LexAccessor::new(doc);
    let line_current = styler.get_line(start_pos as SciPosition);
    if line_current > 0 {
        let new_line = line_current - 1;
        let new_start_pos = styler.line_start(new_line);
        let new_length = length + (start_pos as SciPosition - new_start_pos);
        let new_init = if new_start_pos > 0 {
            styler.style_index_at(new_start_pos - 1)
        } else {
            0
        };
        (new_start_pos as usize, new_length, new_init)
    } else {
        (start_pos, length, init_style)
    }
}

/// Whether the word starting at `current_pos` is in `keyword_list`
/// (`IsNextWordInList` in LexJSON): collects up to `max_len` word characters
/// then tests membership.
pub(crate) fn is_next_word_in_list(
    keyword_list: &WordList,
    word_set: &CharacterSet,
    current_pos: usize,
    styler: &mut LexAccessor<'_>,
    max_len: usize,
) -> bool {
    let curr_pos = current_pos as isize;
    let mut word = Vec::with_capacity(max_len);
    for i in 0..max_len {
        let ch = styler.safe_get_char_at(curr_pos + i as isize, b' ');
        if !word_set.contains_byte(ch) {
            break;
        }
        word.push(ch);
    }
    keyword_list.in_list(&word)
}
