//! Lexer for Ruby.
//!
//! Port of Lexilla's `lexers/LexRuby.cxx`: keywords with demotion of
//! modifier forms (`if`/`unless`/`while`/`until`/`for`/`do`), class/module/
//! def name classification, `?`-character literals with control/escape
//! sequences, numbers, instance/class variables, globals, symbols (incl.
//! operator symbols from the pickaxe table), percent literals
//! (`%q %Q %r %w %W %x %i %I %s`), quoted strings, backticks, regexes with
//! option tails, `#{}` interpolation with nested expression tracking,
//! here-docs (indentable `<<-`/`<<~`, quoted delimiters), `=begin/=end` POD,
//! `__END__` data sections, and indentation-echoing fold levels with
//! endless-method-definition fix-up.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::len_zero,
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::mut_range_bound
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_digit_in_base, is_a_space, is_a_space_or_tab, is_alpha_numeric,
    is_an_octal_digit, is_upper_or_lower_case, isoperator, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::document::SciPosition;
use crate::in_list::in_list_bytes;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

use crate::character_category::LexicalClass;

const HERE_DELIM_MAX: usize = 256; // maximum length of HERE doc delimiter

// pseudo style: prefer regex after identifier
const SCE_RB_IDENTIFIER_PREFERRE: i32 = SCE_RB_UPPER_BOUND;

const fn is_eol_char(ch: u8) -> bool {
    ch == b'\r' || ch == b'\n'
}

const fn is_high_bit_char(ch: u8) -> bool {
    ch > 127
}

fn is_safe_alpha(ch: u8) -> bool {
    is_upper_or_lower_case(ch as i32) || ch == b'_'
}

fn is_safe_alpha_or_high(ch: u8) -> bool {
    is_high_bit_char(ch) || is_upper_or_lower_case(ch as i32) || ch == b'_'
}

fn is_safe_alnum(ch: u8) -> bool {
    is_alpha_numeric(ch as i32) || ch == b'_'
}

fn is_safe_alnum_or_high(ch: u8) -> bool {
    is_high_bit_char(ch) || is_alpha_numeric(ch as i32) || ch == b'_'
}

fn is_safe_digit(ch: u8) -> bool {
    is_a_digit(ch as i32)
}

fn is_safe_wordchar_or_high(ch: u8) -> bool {
    // Error: scintilla's KeyWords.h includes '.' as a word-char
    // we want to separate things that can take methods from the
    // methods.
    is_high_bit_char(ch) || is_alpha_numeric(ch as i32) || ch == b'_'
}

const fn is_white_space(ch: u8) -> bool {
    ch == b' ' || ch == b'\t' || ch == b'\r' || ch == b'\n'
}

fn is_operator_name(ch: u8) -> bool {
    // see operator list at https://docs.ruby-lang.org/en/master/syntax/methods_rdoc.html#method-names
    crate::AnyOf!(
        ch, b'[', b'*', b'!', b'~', b'+', b'-', b'/', b'%', b'=', b'<', b'>', b'&', b'^', b'|'
    )
}

fn is_question_mark_char(ch_next: u8, ch_next2: u8) -> bool {
    // followed by a single character or escape sequence that corresponds to a single codepoint
    if is_safe_alnum(ch_next) {
        return !is_safe_wordchar_or_high(ch_next2);
    }
    // multibyte character, escape sequence, punctuation
    !is_a_space(ch_next as i32)
}

fn get_escape_sequence_length(
    styler: &mut LexAccessor<'_>,
    pos: SciPosition,
    ch_next: &mut u8,
    mut ch_next2: u8,
) -> SciPosition {
    // https://docs.ruby-lang.org/en/master/syntax/literals_rdoc.html#escape-sequences
    let mut width: SciPosition = 1;
    if is_high_bit_char(*ch_next) {
        let mut w: SciPosition = 1;
        let _ = styler.character_and_width_at(pos, Some(&mut w));
        width = w;
        // the reference leaves chNext untouched on this path
        return width;
    }
    let mut digits: SciPosition = 3; // \xHH, \nnn
    let mut pos = pos;
    let base: i32 = if *ch_next == b'u' {
        if ch_next2 == b'{' {
            digits = 9; // \u{HHHHHH}
            width += 1;
            pos += 1;
        }
        16
    } else if is_an_octal_digit(*ch_next as i32) {
        8
    } else if *ch_next != b'x' {
        // the reference returns without touching chNext on this path
        return width;
    } else {
        16
    };
    loop {
        pos += 1;
        ch_next2 = styler.safe_get_char_at(pos, 0);
        if !is_a_digit_in_base(ch_next2 as i32, base) {
            if ch_next2 == b'}' && digits == 9 {
                width += 1;
            }
            break;
        }
        width += 1;
        if width >= digits {
            break;
        }
    }
    *ch_next = ch_next2;
    width
}

// Options used for LexerRuby
#[derive(Debug, Clone, Copy)]
struct OptionsRuby {
    fold_compact: bool,
    fold_comment: bool,
}

impl Default for OptionsRuby {
    fn default() -> Self {
        Self {
            fold_compact: true,
            fold_comment: false,
        }
    }
}

const RUBY_WORD_LIST_DESC: &[&str] = &["Keywords"];

fn follows_dot(mut pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    while pos >= 1 {
        let style = styler.buffer_style_at(pos);
        if style == SCE_RB_DEFAULT {
            if is_a_space_or_tab(styler.char_at(pos) as i32) {
                // continue
            } else {
                return false;
            }
        } else if style == SCE_RB_OPERATOR {
            return styler.char_at(pos) == b'.';
        } else {
            return false;
        }
        pos -= 1;
    }
    false
}

const fn is_identifier_style(style: i32) -> bool {
    style == SCE_RB_IDENTIFIER || style >= SUB_STYLES_FIRST
}

fn classify_word_rb(
    end: SciPosition,
    ch: u8,
    ch_next: u8,
    keywords: &WordList,
    styler: &mut LexAccessor<'_>,
    prev_word: &mut Vec<u8>,
    id_classer: &crate::sub_styles::WordClassifier,
) -> i32 {
    let start = styler.get_start_segment() as SciPosition;
    let word_bytes = styler.get_range(start, end);
    let mut ch_attr = SCE_RB_IDENTIFIER;
    let mut style = SCE_RB_DEFAULT;
    if prev_word == b"class" {
        ch_attr = SCE_RB_CLASSNAME;
    } else if prev_word == b"module" {
        ch_attr = SCE_RB_MODULE_NAME;
    } else if prev_word == b"def" {
        ch_attr = SCE_RB_DEFNAME;
        if ch == b'.' || (ch == b':' && ch_next == b':') {
            if word_bytes == b"self" {
                style = SCE_RB_WORD_DEMOTED;
            } else {
                style = SCE_RB_IDENTIFIER;
                let sub_style = id_classer.value_for(&word_bytes);
                if sub_style >= 0 {
                    style = sub_style;
                }
            }
        }
    } else if (start == 0) || !follows_dot(start - 1, styler) {
        if keywords.in_list(&word_bytes) {
            if keyword_is_ambiguous(&word_bytes) && keyword_is_modifier(&word_bytes, start, styler)
            {
                // Demoted keywords are colored as keywords,
                // but do not affect changes in indentation.
                //
                // Consider the word 'if':
                // 1. <<if test ...>> : normal
                // 2. <<stmt if test>> : demoted
                // 3. <<lhs = if ...>> : normal: start a new indent level
                // 4. <<obj.if = 10>> : color as identifier, since it follows '.'
                ch_attr = SCE_RB_WORD_DEMOTED;
            } else {
                ch_attr = SCE_RB_WORD;
                style = SCE_RB_WORD;
                *prev_word = word_bytes.clone();
            }
        } else {
            let sub_style = id_classer.value_for(&word_bytes);
            if sub_style >= 0 {
                style = sub_style;
            }
        }
    }
    if style == SCE_RB_DEFAULT {
        style = ch_attr;
        prev_word.clear();
    }
    styler.colour_to((end - 1) as usize, style);

    if ch_attr == SCE_RB_IDENTIFIER {
        // find heredoc in lib/ruby folder: rg "\w+\s+<<[\w\-~'\"`]"
        // Kernel methods
        if in_list_bytes(&word_bytes, &["puts", "print", "warn", "eval"]) {
            ch_attr = SCE_RB_IDENTIFIER_PREFERRE;
        }
    }
    ch_attr
}

fn is_match(
    styler: &mut LexAccessor<'_>,
    length_doc: SciPosition,
    pos: SciPosition,
    val: &[u8],
) -> bool {
    if (pos < 0) || (pos + val.len() as SciPosition >= length_doc) {
        return false;
    }
    for (n, b) in val.iter().enumerate() {
        if styler.char_at(pos + n as SciPosition) != *b {
            return false;
        }
    }
    true
}

// Do Ruby better -- find the end of the line, work back,
// and then check for leading white space

// Precondition: the here-doc target can be indented
fn looking_at_here_doc_delim(
    styler: &mut LexAccessor<'_>,
    mut pos: SciPosition,
    length_doc: SciPosition,
    here_doc_delim: &[u8],
) -> bool {
    if !is_match(styler, length_doc, pos, here_doc_delim) {
        return false;
    }
    loop {
        pos -= 1;
        if pos <= 0 {
            break;
        }
        let ch = styler.char_at(pos);
        if is_eol_char(ch) {
            return true;
        }
        if ch != b' ' && ch != b'\t' {
            return false;
        }
    }
    false
}

const fn opposite(ch: u8) -> u8 {
    if ch == b'(' {
        b')'
    } else if ch == b'[' {
        b']'
    } else if ch == b'{' {
        b'}'
    } else if ch == b'<' {
        b'>'
    } else {
        ch
    }
}

// Null transitions when we see we've reached the end
// and need to re-lex the curr char.

fn redo_char(i: &mut SciPosition, ch: u8, ch_next: &mut u8, ch_next2: &mut u8, state: &mut i32) {
    *i -= 1;
    *ch_next2 = *ch_next;
    *ch_next = ch;
    *state = SCE_RB_DEFAULT;
}

fn advance_char(i: &mut SciPosition, ch: &mut u8, ch_next: &mut u8, ch_next2: &mut u8) {
    *i += 1;
    *ch = *ch_next;
    *ch_next = *ch_next2;
}

// precondition: startPos points to one after the EOL char
fn curr_line_contains_here_delims(
    start_pos: &mut SciPosition,
    styler: &mut LexAccessor<'_>,
) -> bool {
    if *start_pos <= 1 {
        return false;
    }

    let mut pos = *start_pos - 1;
    while pos > 0 {
        let ch = styler.safe_get_char_at(pos, 0);
        if is_eol_char(ch) {
            // Leave the pointers where they are -- there are no
            // here doc delimiters on the current line, even if
            // the EOL isn't default style

            return false;
        }
        if styler.style_index_at(pos) == SCE_RB_HERE_DELIM {
            break;
        }
        pos -= 1;
    }
    if pos == 0 {
        return false;
    }
    // Update the pointers so we don't have to re-analyze the string
    *start_pos = pos;
    true
}

// This class is used by the enter and exit methods, so it needs
// to be hoisted out of the function.

#[derive(Clone, Copy, Default)]
struct QuoteCls {
    count: i32,
    up: u8,
    down: u8,
}

impl QuoteCls {
    fn new_(&mut self) {
        self.count = 0;
        self.up = 0;
        self.down = 0;
    }
    fn open(&mut self, u: u8) {
        self.count += 1;
        self.up = u;
        self.down = opposite(self.up);
    }
}

const fn is_percent_literal(state: i32) -> bool {
    state == SCE_RB_STRING_Q
        || state == SCE_RB_STRING_QQ
        // excluded SCE_RB_STRING_QR
        || state == SCE_RB_STRING_W
        || state == SCE_RB_STRING_QW
        || state == SCE_RB_STRING_I
        || state == SCE_RB_STRING_QI
        || state == SCE_RB_STRING_QS
        || state == SCE_RB_STRING_QX
}

const fn is_interpolable_literal(state: i32) -> bool {
    state != SCE_RB_STRING_Q
        && state != SCE_RB_STRING_W
        && state != SCE_RB_STRING_I
        && state != SCE_RB_STRING_QS
        && state != SCE_RB_CHARACTER
}

fn is_single_special_variable(ch: u8) -> bool {
    // https://docs.ruby-lang.org/en/master/globals_rdoc.html
    crate::AnyOf!(
        ch, b'~', b'*', b'$', b'?', b'!', b'@', b'/', b'\\', b';', b',', b'.', b'=', b':', b'<',
        b'>', b'"', b'&', b'`', b'\'', b'+'
    )
}

fn interpolate_variable(
    styler: &mut LexAccessor<'_>,
    state: i32,
    i: &mut SciPosition,
    ch: &mut u8,
    ch_next: &mut u8,
    ch_next2: u8,
) {
    let mut pos = *i;
    let mut state = state;
    styler.colour_to((pos - 1) as usize, state);
    styler.colour_to(pos as usize, SCE_RB_OPERATOR);
    state = SCE_RB_GLOBAL;
    pos += 2;
    let mut len: i32 = 0;
    if *ch_next == b'$' {
        if ch_next2 == b'-' {
            pos += 1;
            len = 2;
        } else if is_single_special_variable(ch_next2) {
            pos += 1;
            len = 1;
        }
    } else {
        state = SCE_RB_INSTANCE_VAR;
        if ch_next2 == b'@' {
            state = SCE_RB_CLASS_VAR;
            pos += 1;
        }
    }
    let mut ch_next2;
    loop {
        ch_next2 = styler.safe_get_char_at(pos, 0);
        len -= 1;
        if len == 0 || !is_safe_wordchar_or_high(ch_next2) {
            break;
        }
        pos += 1;
    }
    pos -= 1;
    styler.colour_to(pos as usize, state);
    *i = pos;
    *ch = *ch_next;
    *ch_next = ch_next2;
}

fn is_empty_line(pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let mut space_flags: i32 = 0;
    let line_current = styler.get_line(pos);
    let indent_current = styler.indent_amount(line_current, &mut space_flags, None);
    (indent_current & SC_FOLDLEVELWHITEFLAG) != 0
}

fn re_can_follow_keyword(keyword: &[u8]) -> bool {
    in_list_bytes(
        keyword,
        &[
            "and", "begin", "break", "case", "do", "else", "elsif", "if", "next", "return", "when",
            "unless", "until", "not", "or",
        ],
    )
}

// Look at chars up to but not including endPos
// Don't look at styles in case we're looking forward

fn skip_whitespace(
    start_pos: SciPosition,
    end_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) -> SciPosition {
    for i in start_pos..end_pos {
        if !is_a_space_or_tab(styler.char_at(i) as i32) {
            return i;
        }
    }
    end_pos
}

// This routine looks for false positives like
// undef foo, <<
// There aren't too many.
//
// iPrev points to the start of <<

fn sure_this_is_heredoc(
    i_prev: SciPosition,
    styler: &mut LexAccessor<'_>,
    prev_word: &mut Vec<u8>,
) -> bool {
    // Not so fast, since Ruby's so dynamic.  Check the context
    // to make sure we're OK.
    let line_start = styler.get_line(i_prev);
    let line_start_posn = styler.line_start(line_start);
    styler.flush();

    // Find the first word after some whitespace
    let first_word_posn = skip_whitespace(line_start_posn, i_prev, styler);
    if first_word_posn >= i_prev {
        // Have something like {^     <<}
        // XXX Look at the first previous non-comment non-white line
        // to establish the context.  Not too likely though.
        return true;
    }
    let prev_style = styler.style_index_at(first_word_posn);
    if !(prev_style == SCE_RB_WORD
        || prev_style == SCE_RB_WORD_DEMOTED
        || prev_style == SCE_RB_IDENTIFIER)
    {
        return true;
    }
    let mut first_word_end_posn = first_word_posn;
    prev_word.clear();
    loop {
        if first_word_end_posn >= i_prev || styler.style_index_at(first_word_end_posn) != prev_style
        {
            break;
        }
        prev_word.push(styler.char_at(first_word_end_posn));
        first_word_end_posn += 1;
    }
    // XXX Write a style-aware thing to regex scintilla buffer objects
    // These keywords are what we were looking for
    !in_list_bytes(prev_word, &["undef", "def", "alias"])
}

// Routine that saves us from allocating a buffer for the here-doc target
// targetEndPos points one past the end of the current target
fn have_target_match(
    curr_pos: SciPosition,
    length_doc: SciPosition,
    target_start_pos: SciPosition,
    target_end_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) -> bool {
    if length_doc - curr_pos < target_end_pos - target_start_pos {
        return false;
    }
    for (i, j) in (target_start_pos..target_end_pos).zip(curr_pos..) {
        if styler.char_at(i) != styler.char_at(j) {
            return false;
        }
    }
    true
}

// Finds the start position of the expression containing @p pos
// @p min_pos should be a known expression start, e.g. the start of the line
fn find_expression_start(
    pos: SciPosition,
    min_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) -> SciPosition {
    let mut depth = 0;
    let mut pos = pos;
    while pos > min_pos {
        let style = styler.style_index_at(pos - 1);
        if style == SCE_RB_OPERATOR {
            let ch = styler.char_at(pos - 1);
            if ch == b'}' || ch == b')' || ch == b']' {
                depth += 1;
            } else if ch == b'{' || ch == b'(' || ch == b'[' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if ch == b';' && depth == 0 {
                break;
            }
        }
        pos -= 1;
    }
    pos
}

// We need a check because the form
// [identifier] <<[target]
// is ambiguous.  The Ruby lexer/parser resolves it by
// looking to see if [identifier] names a variable or a
// function.  If it's the first, it's the start of a here-doc.
// If it's a var, it's an operator.  This lexer doesn't
// maintain a symbol table, so it looks ahead to see what's
// going on, in cases where we have
// ^[white-space]*[identifier([.|::]identifier)*][white-space]*<<[target]
//
// If there's no occurrence of [target] on a line, assume we don't.

// return true == yes, we have no heredocs

fn sure_this_is_not_heredoc(lt2_start_pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    // Use full document, not just part we're styling
    let length_doc = styler.length();
    let line_start = styler.get_line(lt2_start_pos);
    let line_start_posn = styler.line_start(line_start);
    styler.flush();
    const DEFINITELY_NOT_A_HERE_DOC: bool = true;
    const LOOKS_LIKE_A_HERE_DOC: bool = false;

    // find the expression start rather than the line start
    let expr_start_posn = find_expression_start(lt2_start_pos, line_start_posn, styler);

    // Find the first word after some whitespace
    let mut first_word_posn = skip_whitespace(expr_start_posn, lt2_start_pos, styler);
    if first_word_posn >= lt2_start_pos {
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    let mut prev_style = styler.style_index_at(first_word_posn);
    // If we have '<<' following a keyword, it's not a heredoc
    if !is_identifier_style(prev_style)
        && prev_style != SCE_RB_GLOBAL // $stdout and $stderr
        && prev_style != SCE_RB_SYMBOL
        && prev_style != SCE_RB_INSTANCE_VAR
        && prev_style != SCE_RB_CLASS_VAR
    {
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    let mut new_style = prev_style;
    // Some compilers incorrectly warn about uninit newStyle
    first_word_posn += 1;
    while first_word_posn <= lt2_start_pos {
        // Inner loop looks at the name
        while first_word_posn <= lt2_start_pos {
            new_style = styler.style_index_at(first_word_posn);
            if new_style != prev_style {
                break;
            }
            first_word_posn += 1;
        }
        // Do we have '::' or '.'?
        if first_word_posn < lt2_start_pos && new_style == SCE_RB_OPERATOR {
            let ch = styler.char_at(first_word_posn);
            if ch == b'.' {
                // yes
            } else if ch == b':' {
                first_word_posn += 1;
                if styler.style_index_at(first_word_posn) != SCE_RB_OPERATOR {
                    return DEFINITELY_NOT_A_HERE_DOC;
                }
                if styler.char_at(first_word_posn) != b':' {
                    return DEFINITELY_NOT_A_HERE_DOC;
                }
            } else {
                break;
            }
        } else {
            break;
        }
        // on second and next passes, only identifiers may appear since
        // class and instance variable are private
        prev_style = SCE_RB_IDENTIFIER;
        first_word_posn += 1;
    }
    // Skip next batch of white-space
    first_word_posn = skip_whitespace(first_word_posn, lt2_start_pos, styler);
    // possible symbol for an implicit hash argument
    if first_word_posn < lt2_start_pos && styler.style_index_at(first_word_posn) == SCE_RB_SYMBOL {
        while first_word_posn <= lt2_start_pos {
            if styler.style_index_at(first_word_posn) != SCE_RB_SYMBOL {
                break;
            }
            first_word_posn += 1;
        }
        // Skip next batch of white-space
        first_word_posn = skip_whitespace(first_word_posn, lt2_start_pos, styler);
    }
    if first_word_posn != lt2_start_pos {
        // Have [[^ws[identifier]ws[*something_else*]ws<<
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    // OK, now 'j' will point to the current spot moving ahead
    let mut j = first_word_posn + 1;
    if styler.style_index_at(j) != SCE_RB_OPERATOR || styler.char_at(j) != b'<' {
        // This shouldn't happen
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    let next_line_start_posn = styler.line_start(line_start + 1);
    if next_line_start_posn >= length_doc {
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    j = skip_whitespace(j + 1, next_line_start_posn, styler);
    if j >= length_doc {
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    let allow_indent;
    let target_start: SciPosition;
    let mut target_end: SciPosition;
    // From this point on no more styling, since we're looking ahead
    if styler.char_at(j) == b'-' || styler.char_at(j) == b'~' {
        allow_indent = true;
        j += 1;
    } else {
        allow_indent = false;
    }

    // Allow for quoted targets.
    let mut target_quote = 0u8;
    match styler.char_at(j) {
        b'\'' | b'"' | b'`' => {
            target_quote = styler.char_at(j);
            j += 1;
        }
        _ => {}
    }

    if is_safe_alnum_or_high(styler.char_at(j)) {
        // Initialize target_end because some compilers think it won't
        // be initialized by the time it's used
        target_start = j;
        target_end = j;
        j += 1;
    } else {
        return DEFINITELY_NOT_A_HERE_DOC;
    }
    while j < length_doc {
        if !is_safe_alnum_or_high(styler.char_at(j)) {
            if target_quote != 0 && styler.char_at(j) != target_quote {
                // unquoted end
                return DEFINITELY_NOT_A_HERE_DOC;
            }

            // And for now make sure that it's a newline
            // don't handle arbitrary expressions yet

            target_end = j;
            if target_quote != 0 {
                // Now we can move to the character after the string delimiter.
                j += 1;
            }
            j = skip_whitespace(j, length_doc, styler);
            if j >= length_doc {
                return DEFINITELY_NOT_A_HERE_DOC;
            }
            let ch = styler.char_at(j);
            if ch == b'#'
                || is_eol_char(ch)
                || ch == b'.'
                || ch == b','
                || is_upper_or_lower_case(ch as i32)
            {
                // This is OK, so break and continue;
                break;
            }
            return DEFINITELY_NOT_A_HERE_DOC;
        }
        j += 1;
    }

    // Just look at the start of each line
    // But don't go too far
    const LOOK_AHEAD_MAX: SciPosition = 50;
    let last_line = styler
        .get_line(length_doc - 1)
        .min(line_start + LOOK_AHEAD_MAX);
    let mut line_num = line_start + 1;
    while line_num <= last_line {
        j = styler.line_start(line_num);
        if allow_indent {
            j = skip_whitespace(j, length_doc, styler);
        }
        // target_end is one past the end
        if have_target_match(j, length_doc, target_start, target_end, styler) {
            // We got it
            return LOOKS_LIKE_A_HERE_DOC;
        }
        line_num += 1;
    }
    DEFINITELY_NOT_A_HERE_DOC
}

// todo: if we aren't looking at a stdio character,
// move to the start of the first line that is not in a
// multiline construct

fn synchronize_doc_start(
    start_pos: &mut SciPosition,
    length: &mut SciPosition,
    init_style: &mut i32,
    styler: &mut LexAccessor<'_>,
    skip_white_space: bool,
) {
    // Retreat one line to match function lexer
    let line_current = styler.get_line(*start_pos);
    if line_current > 0 {
        let end_pos = *start_pos + *length;
        *start_pos = styler.line_start(line_current - 1);
        *length = end_pos - *start_pos;
        *init_style = if *start_pos > 0 {
            styler.style_index_at(*start_pos - 1)
        } else {
            0
        };
    }

    let style = styler.style_index_at(*start_pos);
    if style == SCE_RB_STDIN || style == SCE_RB_STDOUT || style == SCE_RB_STDERR {
        // Don't do anything else with these.
        return;
    }

    let mut pos = *start_pos;
    // Quick way to characterize each line
    let mut line_start = styler.get_line(pos);
    while line_start > 0 {
        // Now look at the style before the previous line's EOL
        pos = styler.line_start(line_start) - 1;
        if pos <= 10 {
            line_start = 0;
            break;
        }
        let ch = styler.safe_get_char_at(pos, 0);
        let ch_prev = styler.safe_get_char_at(pos - 1, 0);
        if ch == b'\n' && ch_prev == b'\r' {
            pos -= 1;
        }
        if styler.safe_get_char_at(pos - 1, 0) == b'\\' {
            // Continuation line -- keep going
        } else if styler.style_index_at(pos) != SCE_RB_DEFAULT {
            // Part of multiline construct -- keep going
        } else if curr_line_contains_here_delims(&mut pos, styler) {
            // Keep going, with pos and length now pointing
            // at the end of the here-doc delimiter
        } else if skip_white_space && is_empty_line(pos, styler) {
            // Keep going
        } else {
            break;
        }
        line_start -= 1;
    }
    pos = styler.line_start(line_start);
    *length += *start_pos - pos;
    *start_pos = pos;
    *init_style = SCE_RB_DEFAULT;
}

// Helper functions for folding, disambiguation keywords
// Assert that there are no high-bit chars

fn get_prev_word(pos: SciPosition, styler: &mut LexAccessor<'_>, word_state: i32) -> Vec<u8> {
    let mut i = pos - 1;
    while i > 0 {
        if styler.style_index_at(i) != word_state {
            i += 1;
            break;
        }
        i -= 1;
    }
    i = i.max(0);
    let mut prev_word: Vec<u8> = Vec::new();
    while i <= pos {
        prev_word.push(styler.char_at(i));
        i += 1;
    }
    prev_word
}

fn keyword_is_ambiguous(prev_word: &[u8]) -> bool {
    // Order from most likely used to least likely
    // Lots of ways to do a loop in Ruby besides 'while/until'
    in_list_bytes(prev_word, &["if", "do", "while", "unless", "until", "for"])
}

// Demote keywords in the following conditions:
// if, while, unless, until modify a statement
// do after a while or until, as a noise word (like then after if)

fn keyword_is_modifier(word: &[u8], mut pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    if word == b"do" {
        return keyword_do_starts_loop(pos, styler);
    }
    let mut style = SCE_RB_DEFAULT;
    let mut line_start = styler.get_line(pos);
    let mut line_start_posn = styler.line_start(line_start);
    // We want to step backwards until we don't care about the current
    // position. But first move lineStartPosn back behind any
    // continuations immediately above word.
    while line_start_posn > 0 {
        let ch = styler.char_at(line_start_posn - 1);
        if ch == b'\n' || ch == b'\r' {
            let ch_prev = styler.safe_get_char_at(line_start_posn - 2, 0);
            let ch_prev2 = styler.safe_get_char_at(line_start_posn - 3, 0);
            line_start = styler.get_line(line_start_posn - 1);
            // If we find a continuation line, include it in our analysis.
            if ch_prev == b'\\' {
                line_start_posn = styler.line_start(line_start);
            } else if ch == b'\n' && ch_prev == b'\r' && ch_prev2 == b'\\' {
                line_start_posn = styler.line_start(line_start);
            } else {
                break;
            }
        } else {
            break;
        }
    }

    styler.flush();
    pos -= 1;
    while pos >= line_start_posn {
        style = styler.style_index_at(pos);
        if style == SCE_RB_DEFAULT {
            let ch = styler.char_at(pos);
            if is_a_space_or_tab(ch as i32) {
                // continue
            } else if ch == b'\r' || ch == b'\n' {
                // Scintilla's LineStart() and GetLine() routines aren't
                // platform-independent, so if we have text prepared with
                // a different system we can't rely on it.

                // Also, lineStartPosn may have been moved to more than one
                // line above word's line while pushing past continuations.
                let ch_prev = styler.safe_get_char_at(pos - 1, 0);
                let ch_prev2 = styler.safe_get_char_at(pos - 2, 0);
                if ch_prev == b'\\' {
                    pos -= 1; // gloss over the "\\"
                // continue
                } else if ch == b'\n' && ch_prev == b'\r' && ch_prev2 == b'\\' {
                    pos -= 2; // gloss over the "\\\r"
                // continue
                } else {
                    return false;
                }
            } else {
                break;
            }
        } else {
            break;
        }
        pos -= 1;
    }
    if pos < line_start_posn {
        return false;
    }
    // First things where the action is unambiguous
    match style {
        SCE_RB_DEFAULT | SCE_RB_COMMENTLINE | SCE_RB_POD | SCE_RB_CLASSNAME | SCE_RB_DEFNAME
        | SCE_RB_MODULE_NAME => return false,
        SCE_RB_OPERATOR => {}
        SCE_RB_WORD => {
            // Watch out for uses of 'else if'
            // XXX: Make a list of other keywords where 'if' isn't a modifier
            //      and can appear legitimately
            // Formulate this to avoid warnings from most compilers
            if word == b"if" {
                let prev_word = get_prev_word(pos, styler, SCE_RB_WORD);
                return prev_word != b"else";
            }
            return true;
        }
        _ => return true,
    }
    // Assume that if the keyword follows an operator,
    // usually it's a block assignment, like
    // a << if x then y else z

    crate::AnyOf!(styler.char_at(pos), b')', b']', b'}')
}

const WHILE_BACKWARDS: &str = "elihw";
const UNTIL_BACKWARDS: &str = "litnu";
const FOR_BACKWARDS: &str = "rof";

// Nothing fancy -- look to see if we follow a while/until somewhere
// on the current line

fn keyword_do_starts_loop(mut pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let line_start = styler.get_line(pos);
    let line_start_posn = styler.line_start(line_start);
    styler.flush();
    pos -= 1;
    while pos >= line_start_posn {
        let style = styler.style_index_at(pos);
        if style == SCE_RB_DEFAULT {
            let ch = styler.char_at(pos);
            if ch == b'\r' || ch == b'\n' {
                // Scintilla's LineStart() and GetLine() routines aren't
                // platform-independent, so if we have text prepared with
                // a different system we can't rely on it.
                return false;
            }
        } else if style == SCE_RB_WORD {
            // Check for while or until, but write the word in backwards
            let mut prev_word: Vec<u8> = Vec::new();
            let mut start_word = pos;
            while start_word >= line_start_posn && styler.style_index_at(start_word) == SCE_RB_WORD
            {
                prev_word.push(styler.char_at(start_word));
                start_word -= 1;
            }
            // Did we see our keyword?
            if in_list_bytes(
                &prev_word,
                &[WHILE_BACKWARDS, UNTIL_BACKWARDS, FOR_BACKWARDS],
            ) {
                return true;
            }
            // We can move pos to the beginning of the keyword, and then
            // accept another decrement, as we can never have two contiguous
            // keywords:
            // word1 word2
            //           ^
            //        <-  move to start_word
            //      ^
            //      <- loop decrement
            //     ^  # pointing to end of word1 is fine
            pos = start_word;
        }
        pos -= 1;
    }
    false
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        if ch == b'#' {
            return true;
        }
        if ch != b' ' && ch != b'\t' {
            return false;
        }
    }
    false
}

// States for endless method definition detection in Fold
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MethodDefinition {
    None,
    Define,
    Operator,
    Name,
    Argument,
}

/// Class to manage HERE document elements
struct HereDocCls {
    state: i32,
    // States
    // 0: '<<' encountered
    // 1: collect the delimiter
    // 1b: text between the end of the delimiter and the EOL
    // 2: here doc text (lines after the delimiter)
    quote: u8,               // the char after '<<'
    quoted: bool,            // true if Quote in ('\'','"','`')
    delimiter_length: usize, // strlen(Delimiter)
    delimiter: Vec<u8>,      // the Delimiter
    can_be_indented: bool,
}

impl Default for HereDocCls {
    fn default() -> Self {
        Self {
            state: 0,
            quote: 0,
            quoted: false,
            delimiter_length: 0,
            delimiter: vec![0u8; HERE_DELIM_MAX],
            can_be_indented: false,
        }
    }
}

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer ruby SCLEX_RUBY SCE_RB_
    LexicalClass {
        value: 0,
        name: "SCE_RB_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_RB_ERROR",
        tags: "error",
        description: "Error",
    },
    LexicalClass {
        value: 2,
        name: "SCE_RB_COMMENTLINE",
        tags: "comment",
        description: "Comment",
    },
    LexicalClass {
        value: 3,
        name: "SCE_RB_POD",
        tags: "data",
        description: "POD",
    },
    LexicalClass {
        value: 4,
        name: "SCE_RB_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 5,
        name: "SCE_RB_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 6,
        name: "SCE_RB_STRING",
        tags: "literal string",
        description: "Quoted string",
    },
    LexicalClass {
        value: 7,
        name: "SCE_RB_CHARACTER",
        tags: "literal string character",
        description: "Quoted string",
    },
    LexicalClass {
        value: 8,
        name: "SCE_RB_CLASSNAME",
        tags: "identifier",
        description: "Class name definition",
    },
    LexicalClass {
        value: 9,
        name: "SCE_RB_DEFNAME",
        tags: "identifier",
        description: "Function or method name definition",
    },
    LexicalClass {
        value: 10,
        name: "SCE_RB_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 11,
        name: "SCE_RB_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    LexicalClass {
        value: 12,
        name: "SCE_RB_REGEX",
        tags: "literal regex",
        description: "RegEx",
    },
    LexicalClass {
        value: 13,
        name: "SCE_RB_GLOBAL",
        tags: "identifier",
        description: "Global",
    },
    LexicalClass {
        value: 14,
        name: "SCE_RB_SYMBOL",
        tags: "identifier symbol",
        description: "",
    },
    LexicalClass {
        value: 15,
        name: "SCE_RB_MODULE_NAME",
        tags: "identifier",
        description: "Module name",
    },
    LexicalClass {
        value: 16,
        name: "SCE_RB_INSTANCE_VAR",
        tags: "identifier",
        description: "Instance variable",
    },
    LexicalClass {
        value: 17,
        name: "SCE_RB_CLASS_VAR",
        tags: "identifier",
        description: "Class variable",
    },
    LexicalClass {
        value: 18,
        name: "SCE_RB_BACKTICKS",
        tags: "literal string interpolated",
        description: "Back ticks",
    },
    LexicalClass {
        value: 19,
        name: "SCE_RB_DATASECTION",
        tags: "data",
        description: "Data section",
    },
    LexicalClass {
        value: 20,
        name: "SCE_RB_HERE_DELIM",
        tags: "here-doc literal string",
        description: "Here-doc (delimiter)",
    },
    LexicalClass {
        value: 21,
        name: "SCE_RB_HERE_Q",
        tags: "here-doc literal string",
        description: "Here-doc (single quoted, q)",
    },
    LexicalClass {
        value: 22,
        name: "SCE_RB_HERE_QQ",
        tags: "here-doc literal string",
        description: "Here-doc (double quoted, qq)",
    },
    LexicalClass {
        value: 23,
        name: "SCE_RB_HERE_QX",
        tags: "here-doc literal string",
        description: "Here-doc (back ticks, qx)",
    },
    LexicalClass {
        value: 24,
        name: "SCE_RB_STRING_Q",
        tags: "literal string",
        description: "Single quoted string, generic",
    },
    LexicalClass {
        value: 25,
        name: "SCE_RB_STRING_QQ",
        tags: "literal string interpolated",
        description: "qq = double quoted string",
    },
    LexicalClass {
        value: 26,
        name: "SCE_RB_STRING_QX",
        tags: "literal string interpolated",
        description: "qx = back ticks",
    },
    LexicalClass {
        value: 27,
        name: "SCE_RB_STRING_QR",
        tags: "literal regex",
        description: "qr = regex",
    },
    LexicalClass {
        value: 28,
        name: "SCE_RB_STRING_QW",
        tags: "literal string interpolated",
        description: "qw = array",
    },
    LexicalClass {
        value: 29,
        name: "SCE_RB_WORD_DEMOTED",
        tags: "keyword",
        description: "Keyword demoted",
    },
    LexicalClass {
        value: 30,
        name: "SCE_RB_STDIN",
        tags: "file",
        description: "Standard input stream",
    },
    LexicalClass {
        value: 31,
        name: "SCE_RB_STDOUT",
        tags: "file",
        description: "Standard output stream",
    },
    LexicalClass {
        value: 32,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 33,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 34,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 35,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 36,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 37,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 38,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 39,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 40,
        name: "SCE_RB_STDERR",
        tags: "file",
        description: "Standard error stream",
    },
    LexicalClass {
        value: 41,
        name: "SCE_RB_STRING_W",
        tags: "literal string",
        description: "String array",
    },
    LexicalClass {
        value: 42,
        name: "SCE_RB_STRING_I",
        tags: "literal string",
        description: "Symbol array",
    },
    LexicalClass {
        value: 43,
        name: "SCE_RB_STRING_QI",
        tags: "literal string interpolated",
        description: "Interpolable symbol array",
    },
    LexicalClass {
        value: 44,
        name: "SCE_RB_STRING_QS",
        tags: "identifier symbol",
        description: "Symbol",
    },
];

pub struct LexerRuby {
    keywords: WordList,
    options: OptionsRuby,
    os_ruby: OptionSet<OptionsRuby>,
    sub_styles: SubStyles,
}

impl Default for LexerRuby {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerRuby {
    pub fn new() -> Self {
        let mut os_ruby = OptionSet::<OptionsRuby>::new();
        os_ruby.define_property_bool(
            "fold.compact",
            |o: &mut OptionsRuby, v| set_option_value_bool(&mut o.fold_compact, v),
            // The reference defines this property without a description.
            "",
        );
        os_ruby.define_property_bool(
            "fold.comment",
            |o: &mut OptionsRuby, v| set_option_value_bool(&mut o.fold_comment, v),
            "",
        );
        os_ruby.define_word_list_sets(RUBY_WORD_LIST_DESC);
        Self {
            keywords: WordList::new(false),
            options: OptionsRuby::default(),
            os_ruby,
            sub_styles: SubStyles::new(
                &[SCE_RB_IDENTIFIER],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
        }
    }
}

impl LexerRuby {
    fn word_list_set_impl(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if n == 0 && self.keywords.set(wl, false) {
            first_modification = 0;
        }
        first_modification
    }

    fn lex(&mut self, start_pos_u: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);

        let mut start_pos = start_pos_u as SciPosition;
        let mut length = length;
        let mut init_style = init_style;

        // Lexer for Ruby often has to backtrack to start of current style to determine
        // which characters are being used as quotes, how deeply nested is the
        // start position and what the termination string is for here documents

        let mut here_doc = HereDocCls::default();

        let mut quote = QuoteCls::default();

        synchronize_doc_start(
            &mut start_pos,
            &mut length,
            &mut init_style,
            &mut styler,
            false,
        );

        let mut prefer_re = true;
        let mut after_def = false;
        let mut state = init_style;
        let length_doc: SciPosition = start_pos + length;

        let mut prev_word: Vec<u8> = Vec::new();
        if length == 0 {
            return;
        }

        let mut ch_prev = styler.safe_get_char_at(start_pos - 1, 0);
        let mut ch_next = styler.safe_get_char_at(start_pos, 0);
        let mut is_real_number = true; // Differentiate between constants and ?-sequences.
        styler.start_at(start_pos as usize);
        styler.start_segment(start_pos as usize);

        let q_states: [i32; 9] = [
            SCE_RB_STRING_Q,
            SCE_RB_STRING_QQ,
            SCE_RB_STRING_QR,
            SCE_RB_STRING_W,
            SCE_RB_STRING_QW,
            SCE_RB_STRING_QX,
            SCE_RB_STRING_I,
            SCE_RB_STRING_QI,
            SCE_RB_STRING_QS,
        ];
        let q_chars = b"qQrwWxiIs";

        // In most cases a value of 2 should be ample for the code in the
        // Ruby library, and the code the user is likely to enter.
        // For example,
        // fu_output_message "mkdir #{options[:mode] ? ('-m %03o ' % options[:mode]) : ''}#{list.join ' '}"
        //     if options[:verbose]
        // from fileutils.rb nests to a level of 2
        // If the user actually hits a 6th occurrence of '#{' in a double-quoted
        // string (including regex'es, %Q, %<sym>, %w, and other strings
        // that interpolate), it will stay as a string.  The problem with this
        // is that quotes might flip, a 7th '#{' will look like a comment,
        // and code-folding might be wrong.

        // If anyone runs into this problem, I recommend raising this
        // value slightly higher to replacing the fixed array with a linked
        // list.  Keep in mind this code will be called every time the lexer
        // is invoked.

        const INNER_STRINGS_COUNT: usize = 5;
        // These vars track our instances of "...#{,,,%Q<..#{,,,}...>,,,}..."
        struct InnerExpression {
            inner_string_types: [i32; INNER_STRINGS_COUNT],
            // Track # braces when we push a new #{ thing
            inner_expn_brace_counts: [i32; INNER_STRINGS_COUNT],
            inner_quotes: [QuoteCls; INNER_STRINGS_COUNT],
            inner_string_count: usize,
            brace_counts: i32, // Number of #{ ... } things within an expression
        }

        impl InnerExpression {
            fn new() -> Self {
                Self {
                    inner_string_types: [0; INNER_STRINGS_COUNT],
                    inner_expn_brace_counts: [0; INNER_STRINGS_COUNT],
                    inner_quotes: [QuoteCls {
                        count: 0,
                        up: 0,
                        down: 0,
                    }; INNER_STRINGS_COUNT],
                    inner_string_count: 0,
                    brace_counts: 0,
                }
            }
            fn can_enter(&self) -> bool {
                self.inner_string_count < INNER_STRINGS_COUNT
            }
            fn can_exit(&self) -> bool {
                self.inner_string_count > 0
            }
            fn enter(&mut self, state_to_set: &mut i32, curr_quote: &QuoteCls) {
                self.inner_string_types[self.inner_string_count] = *state_to_set;
                *state_to_set = SCE_RB_DEFAULT;
                self.inner_expn_brace_counts[self.inner_string_count] = self.brace_counts;
                self.brace_counts = 0;
                self.inner_quotes[self.inner_string_count] = *curr_quote;
                self.inner_string_count += 1;
            }
            fn exit(&mut self, state_to_set: &mut i32, curr_quote: &mut QuoteCls) {
                self.inner_string_count -= 1;
                *state_to_set = self.inner_string_types[self.inner_string_count];
                self.brace_counts = self.inner_expn_brace_counts[self.inner_string_count];
                *curr_quote = self.inner_quotes[self.inner_string_count];
            }
        }

        let mut inner_expr = InnerExpression::new();

        let mut i: SciPosition = start_pos;
        while i < length_doc {
            let mut ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let mut ch_next2 = styler.safe_get_char_at(i + 2, 0);

            if styler.is_lead_byte(ch) {
                ch_next = ch_next2;
                ch_prev = b' ';
                i += 2;
                continue;
            }

            if here_doc.state == 1 && is_eol_char(ch) {
                // Begin of here-doc (the line after the here-doc delimiter):
                here_doc.state = 2;
                if state == SCE_RB_WORD {
                    classify_word_rb(
                        i,
                        ch,
                        ch_next,
                        &self.keywords,
                        &mut styler,
                        &mut prev_word,
                        self.sub_styles.classifier(SCE_RB_IDENTIFIER),
                    );
                } else {
                    styler.colour_to((i - 1) as usize, state);
                }
                // Don't check for a missing quote, just jump into
                // the here-doc state
                state = SCE_RB_HERE_QQ;
                if here_doc.quoted {
                    if here_doc.quote == b'\'' {
                        state = SCE_RB_HERE_Q;
                    } else if here_doc.quote == b'`' {
                        state = SCE_RB_HERE_QX;
                    }
                }
            }

            // Regular transitions
            if state == SCE_RB_DEFAULT {
                if is_safe_digit(ch) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_NUMBER;
                    is_real_number = true;
                } else if is_safe_alpha_or_high(ch) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_WORD;
                } else if ch == b'#' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_COMMENTLINE;
                } else if ch == b'=' {
                    // =begin indicates the start of a comment (doc) block
                    if (i == 0 || is_eol_char(ch_prev))
                        && ch_next == b'b'
                        && styler.safe_get_char_at(i + 2, 0) == b'e'
                        && styler.safe_get_char_at(i + 3, 0) == b'g'
                        && styler.safe_get_char_at(i + 4, 0) == b'i'
                        && styler.safe_get_char_at(i + 5, 0) == b'n'
                        && !is_safe_wordchar_or_high(styler.safe_get_char_at(i + 6, 0))
                    {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_RB_POD;
                    } else {
                        styler.colour_to((i - 1) as usize, state);
                        styler.colour_to(i as usize, SCE_RB_OPERATOR);
                        prefer_re = true;
                    }
                } else if ch == b'"' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_STRING;
                    quote.new_();
                    quote.open(ch);
                } else if ch == b'\'' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_CHARACTER;
                    quote.new_();
                    quote.open(ch);
                } else if ch == b'`' {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_BACKTICKS;
                    quote.new_();
                    quote.open(ch);
                } else if ch == b'@' {
                    // Instance or class var
                    styler.colour_to((i - 1) as usize, state);
                    if ch_next == b'@' {
                        state = SCE_RB_CLASS_VAR;
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2); // pass by ref
                    } else {
                        state = SCE_RB_INSTANCE_VAR;
                    }
                } else if ch == b'$' {
                    // Check for a builtin global
                    styler.colour_to((i - 1) as usize, state);
                    // Recognize it bit by bit
                    state = SCE_RB_GLOBAL;
                } else if ch == b'/' && prefer_re {
                    // Ambiguous operator
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_REGEX;
                    quote.new_();
                    quote.open(ch);
                } else if ch == b'<' && ch_next == b'<' && ch_next2 != b'=' {
                    if after_def {
                        after_def = false;
                        prev_word.clear();
                    }
                    // Recognise the '<<' symbol - either a here document or a binary op
                    styler.colour_to((i - 1) as usize, state);
                    i += 1;
                    ch_next = ch_next2;
                    styler.colour_to(i as usize, SCE_RB_OPERATOR);

                    if !(crate::AnyOf!(ch_next2, b'"', b'\'', b'`', b'-', b'~')
                        || is_safe_alpha_or_high(ch_next2))
                    {
                        // It's definitely not a here-doc,
                        // based on Ruby's lexer/parser in the
                        // heredoc_identifier routine.
                        // Nothing else to do.
                    } else if prefer_re {
                        if sure_this_is_heredoc(i - 1, &mut styler, &mut prev_word) {
                            state = SCE_RB_HERE_DELIM;
                            here_doc.state = 0;
                        }
                        // else leave it in default state
                    } else if sure_this_is_not_heredoc(i - 1, &mut styler) {
                        // leave state as default
                        // We don't have all the heuristics Perl has for indications
                        // of a here-doc, because '<<' is overloadable and used
                        // for so many other classes.
                    } else {
                        state = SCE_RB_HERE_DELIM;
                        here_doc.state = 0;
                    }
                    prefer_re = state != SCE_RB_HERE_DELIM;
                } else if ch == b':' {
                    after_def = false;
                    styler.colour_to((i - 1) as usize, state);
                    if ch_next == b':' {
                        // Mark "::" as an operator, not symbol start
                        styler.colour_to((i + 1) as usize, SCE_RB_OPERATOR);
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2); // pass by ref
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                    } else if is_safe_wordchar_or_high(ch_next) {
                        state = SCE_RB_SYMBOL;
                    } else if (ch_next == b'@' || ch_next == b'$')
                        && is_safe_wordchar_or_high(ch_next2)
                    {
                        // instance and global variable followed by an identifier
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                        state = SCE_RB_SYMBOL;
                    } else if ((ch_next == b'@' && ch_next2 == b'@')
                        || (ch_next == b'$' && ch_next2 == b'-'))
                        && is_safe_wordchar_or_high(styler.safe_get_char_at(i + 3, 0))
                    {
                        // class variables and special global variable "$-IDENTCHAR"
                        state = SCE_RB_SYMBOL;
                        // $-IDENTCHAR doesn't continue past the IDENTCHAR
                        if ch_next == b'$' {
                            styler.colour_to((i + 3) as usize, SCE_RB_SYMBOL);
                            state = SCE_RB_DEFAULT;
                        }
                        i += 3;
                        ch = styler.safe_get_char_at(i, 0);
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                    } else if ch_next == b'$' && is_single_special_variable(ch_next2) {
                        // single-character special global variables
                        i += 2;
                        ch = ch_next2;
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                        styler.colour_to(i as usize, SCE_RB_SYMBOL);
                        state = SCE_RB_DEFAULT;
                    } else if is_operator_name(ch_next) {
                        // Do the operator analysis in-line, looking ahead
                        // Based on the table in pickaxe 2nd ed., page 339
                        let mut do_coloring = true;
                        match ch_next {
                            b'[' => {
                                if ch_next2 == b']' {
                                    let ch_tmp = styler.safe_get_char_at(i + 3, 0);
                                    if ch_tmp == b'=' {
                                        i += 3;
                                        ch = ch_tmp;
                                        ch_next = styler.safe_get_char_at(i + 1, 0);
                                    } else {
                                        i += 2;
                                        ch = ch_next2;
                                        ch_next = ch_tmp;
                                    }
                                } else {
                                    do_coloring = false;
                                }
                            }
                            b'*' => {
                                if ch_next2 == b'*' {
                                    i += 2;
                                    ch = ch_next2;
                                    ch_next = styler.safe_get_char_at(i + 1, 0);
                                } else {
                                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                                }
                            }
                            b'!' => {
                                if ch_next2 == b'=' || ch_next2 == b'~' {
                                    i += 2;
                                    ch = ch_next2;
                                    ch_next = styler.safe_get_char_at(i + 1, 0);
                                } else {
                                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                                }
                            }
                            b'<' => {
                                if ch_next2 == b'<' {
                                    i += 2;
                                    ch = ch_next2;
                                    ch_next = styler.safe_get_char_at(i + 1, 0);
                                } else if ch_next2 == b'=' {
                                    let ch_tmp = styler.safe_get_char_at(i + 3, 0);
                                    if ch_tmp == b'>' {
                                        // <=> operator
                                        i += 3;
                                        ch = ch_tmp;
                                        ch_next = styler.safe_get_char_at(i + 1, 0);
                                    } else {
                                        i += 2;
                                        ch = ch_next2;
                                        ch_next = ch_tmp;
                                    }
                                } else {
                                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                                }
                            }
                            _ => {
                                // Simple one-character operators
                                advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                            }
                        }
                        if do_coloring {
                            styler.colour_to(i as usize, SCE_RB_SYMBOL);
                            state = SCE_RB_DEFAULT;
                        }
                    } else if !prefer_re && !is_a_space(ch_next as i32) {
                        // Don't color symbol strings (yet)
                        // Just color the ":" and color rest as string
                        styler.colour_to(i as usize, SCE_RB_SYMBOL);
                        state = SCE_RB_DEFAULT;
                    } else {
                        styler.colour_to(i as usize, SCE_RB_OPERATOR);
                        state = SCE_RB_DEFAULT;
                        prefer_re = true;
                    }
                } else if ch == b'%' && !after_def {
                    styler.colour_to((i - 1) as usize, state);
                    let mut have_string = false;
                    let hit = q_chars.iter().position(|c| *c == ch_next);
                    if let Some(idx) = hit {
                        if !is_safe_wordchar_or_high(ch_next2) {
                            quote.new_();
                            state = q_states[idx];
                            quote.open(ch_next2);
                            i += 2;
                            ch = ch_next2;
                            ch_next = styler.safe_get_char_at(i + 1, 0);
                            have_string = true;
                        }
                    }
                    if !have_string
                        && (prefer_re || (!is_white_space(ch_next) && ch_next != b'='))
                        && !is_safe_wordchar_or_high(ch_next)
                    {
                        // Ruby doesn't allow high bit chars here,
                        // but the editor host might
                        quote.new_();
                        state = SCE_RB_STRING_QQ;
                        quote.open(ch_next);
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2); // pass by ref
                        have_string = true;
                    }
                    if !have_string {
                        styler.colour_to(i as usize, SCE_RB_OPERATOR);
                        // stay in default
                        prefer_re = true;
                    }
                } else if ch == b'?' {
                    after_def = false;
                    styler.colour_to((i - 1) as usize, state);
                    if is_high_bit_char(ch_next) {
                        prefer_re = false;
                        let mut width: SciPosition = 1;
                        let _ = styler.character_and_width_at(i + 1, Some(&mut width));
                        ch_next = styler.safe_get_char_at(i + 1 + width, 0);
                        if is_safe_wordchar_or_high(ch_next) {
                            styler.colour_to(i as usize, SCE_RB_OPERATOR);
                            i += width;
                            state = SCE_RB_WORD;
                        } else {
                            i += width;
                            styler.colour_to(i as usize, SCE_RB_NUMBER);
                        }
                    } else if !is_question_mark_char(ch_next, ch_next2) {
                        styler.colour_to(i as usize, SCE_RB_OPERATOR);
                        prefer_re = ch_next <= b' ';
                    } else {
                        // It's the start of a character code escape sequence
                        // Color it as a number.
                        state = SCE_RB_NUMBER;
                        is_real_number = false;
                    }
                } else if isoperator(ch as i32) || ch == b'.' {
                    styler.colour_to((i - 1) as usize, state);
                    if after_def && ch != b'.' {
                        after_def = false;
                        prev_word.clear();
                        if ch_next == b'@' && (ch == b'+' || ch == b'-' || ch == b'!') {
                            // unary operator method
                            ch = ch_next;
                            ch_next = ch_next2;
                            i += 1;
                        }
                    }
                    styler.colour_to(i as usize, SCE_RB_OPERATOR);
                    // If we're ending an expression or block,
                    // assume it ends an object, and the ambivalent
                    // constructs are binary operators
                    //
                    // So if we don't have one of these chars,
                    // we aren't ending an object expression, and ops
                    // like : << / are unary operators.

                    if ch == b'{' {
                        inner_expr.brace_counts += 1;
                        prefer_re = true;
                    } else if ch == b'}' {
                        inner_expr.brace_counts -= 1;
                        if inner_expr.brace_counts < 0 && inner_expr.can_exit() {
                            styler.colour_to(i as usize, SCE_RB_OPERATOR);
                            inner_expr.exit(&mut state, &mut quote);
                        }
                    } else {
                        prefer_re = !crate::AnyOf!(ch, b')', b'}', b']', b'.');
                    }
                    // Stay in default state
                } else if is_eol_char(ch) {
                    after_def = false;
                    // Make sure it's a true line-end, with no backslash
                    if (ch == b'\r' || (ch == b'\n' && ch_prev != b'\r')) && ch_prev != b'\\' {
                        // Assume we've hit the end of the statement.
                        prefer_re = true;
                    }
                }
                if after_def && state != SCE_RB_DEFAULT {
                    after_def = false;
                }
            } else if state == SCE_RB_WORD {
                if ch == b'.' || !is_safe_wordchar_or_high(ch) {
                    // Words include x? in all contexts,
                    // and <letters>= after either 'def' or a dot
                    // Move along until a complete word is on our left

                    // Default accessor treats '.' as word-chars,
                    // but we don't for now.

                    if ch == b'='
                        && is_safe_wordchar_or_high(ch_prev)
                        && (ch_next == b'(' || is_white_space(ch_next))
                        && (prev_word == b"def"
                            || follows_dot(styler.get_start_segment() as SciPosition, &mut styler))
                    {
                        // <name>= is a name only when being defined -- Get it the next time
                        // This means that <name>=<name> is always lexed as
                        // <name>, (op, =), <name>
                    } else if ch == b':'
                        && is_safe_wordchar_or_high(ch_prev)
                        && is_white_space(ch_next)
                    {
                        // keyword argument, symbol Hash key
                        styler.colour_to(i as usize, SCE_RB_SYMBOL);
                        state = SCE_RB_DEFAULT;
                        prefer_re = true;
                    } else if (ch == b'?' || ch == b'!')
                        && is_safe_wordchar_or_high(ch_prev)
                        && !is_safe_wordchar_or_high(ch_next)
                    {
                        // <name>? is a name -- Get it the next time
                        // But <name>?<name> is always lexed as
                        // <name>, (op, ?), <name>
                        // Same with <name>! to indicate a method that
                        // modifies its target
                    } else if is_eol_char(ch)
                        && is_match(&mut styler, length_doc, i - 7, b"__END__")
                    {
                        styler.colour_to(i as usize, SCE_RB_DATASECTION);
                        state = SCE_RB_DATASECTION;
                        // No need to handle this state -- we'll just move to the end
                        prefer_re = false;
                    } else {
                        let word_style = classify_word_rb(
                            i,
                            ch,
                            ch_next,
                            &self.keywords,
                            &mut styler,
                            &mut prev_word,
                            self.sub_styles.classifier(SCE_RB_IDENTIFIER),
                        );
                        match word_style {
                            SCE_RB_WORD => {
                                after_def = prev_word == b"def";
                                prefer_re = re_can_follow_keyword(&prev_word);
                            }
                            SCE_RB_WORD_DEMOTED | SCE_RB_DEFNAME | SCE_RB_IDENTIFIER_PREFERRE => {
                                prefer_re = true;
                            }
                            SCE_RB_IDENTIFIER => {
                                prefer_re = is_eol_char(ch);
                            }
                            _ => {
                                prefer_re = false;
                            }
                        }
                        if ch == b'.' {
                            // We might be redefining an operator-method
                            after_def = word_style == SCE_RB_DEFNAME;
                        }
                        // And if it's the first
                        redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state); // pass by ref
                    }
                }
            } else if state == SCE_RB_NUMBER {
                if !is_real_number {
                    if ch != b'\\' || is_eol_char(ch_next) {
                        styler.colour_to(i as usize, state);
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                    } else if (ch_next == b'C' || ch_next == b'M') && ch_next2 == b'-' {
                        // Move from abc?\C-x
                        //               ^
                        // to
                        //                 ^
                        i += 2;
                        ch = ch_next2;
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                    } else if ch_next == b'c' {
                        // Stay here, \c is a combining sequence
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2); // pass by ref
                    } else {
                        // ?\x, including ?\\ is final.
                        let width =
                            get_escape_sequence_length(&mut styler, i + 1, &mut ch_next, ch_next2);
                        i += width;
                        styler.colour_to(i.min(length_doc - 1) as usize, state);
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                        ch = ch_next;
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                    }
                } else if is_safe_alnum_or_high(ch)
                    || ch == b'_'
                    || (ch == b'.' && is_safe_digit(ch_next))
                {
                    // Keep going
                } else if ch == b'.' && ch_next == b'.' {
                    styler.colour_to((i - 1) as usize, state);
                    redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state); // pass by ref
                } else {
                    styler.colour_to((i - 1) as usize, state);
                    redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state); // pass by ref
                    prefer_re = false;
                }
            } else if state == SCE_RB_COMMENTLINE {
                if is_eol_char(ch) {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_DEFAULT;
                    // Use whatever setting we had going into the comment
                }
            } else if state == SCE_RB_HERE_DELIM {
                // See the comment for SCE_RB_HERE_DELIM in LexPerl.cxx
                // Slightly different: if we find an immediate '-',
                // the target can appear indented.

                if here_doc.state == 0 {
                    // '<<' encountered
                    here_doc.state = 1;
                    here_doc.delimiter_length = 0;
                    if ch == b'-' || ch == b'~' {
                        here_doc.can_be_indented = true;
                        advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2); // pass by ref
                    } else {
                        here_doc.can_be_indented = false;
                    }
                    if is_eol_char(ch) {
                        // Bail out of doing a here doc if there's no target
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                    } else {
                        here_doc.quote = ch;

                        if ch == b'\'' || ch == b'"' || ch == b'`' {
                            here_doc.quoted = true;
                            here_doc.delimiter[0] = 0;
                        } else {
                            here_doc.quoted = false;
                            here_doc.delimiter[0] = ch;
                            here_doc.delimiter[1] = 0;
                            here_doc.delimiter_length = 1;
                        }
                    }
                } else if here_doc.state == 1 {
                    // collect the delimiter
                    if is_eol_char(ch) {
                        // End the quote now, and go back for more
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_RB_DEFAULT;
                        i -= 1;
                        ch_next = ch;
                        prefer_re = false;
                    } else if here_doc.quoted {
                        if ch == here_doc.quote {
                            // closing quote => end of delimiter
                            styler.colour_to(i as usize, state);
                            state = SCE_RB_DEFAULT;
                            prefer_re = false;
                        } else {
                            if ch == b'\\' && !is_eol_char(ch_next) {
                                advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                            }
                            here_doc.delimiter[here_doc.delimiter_length] = ch;
                            here_doc.delimiter_length += 1;
                            here_doc.delimiter[here_doc.delimiter_length] = 0;
                        }
                    } else {
                        // an unquoted here-doc delimiter
                        if is_safe_alnum_or_high(ch) || ch == b'_' {
                            here_doc.delimiter[here_doc.delimiter_length] = ch;
                            here_doc.delimiter_length += 1;
                            here_doc.delimiter[here_doc.delimiter_length] = 0;
                        } else {
                            styler.colour_to((i - 1) as usize, state);
                            redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state);
                            prefer_re = false;
                        }
                    }
                    if here_doc.delimiter_length >= HERE_DELIM_MAX - 1 {
                        styler.colour_to((i - 1) as usize, state);
                        state = SCE_RB_ERROR;
                        prefer_re = false;
                    }
                }
            } else if state == SCE_RB_HERE_Q || state == SCE_RB_HERE_QQ || state == SCE_RB_HERE_QX {
                if ch == b'\\' && !is_eol_char(ch_next) {
                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                } else if ch == b'#'
                    && state != SCE_RB_HERE_Q
                    && (ch_next == b'{' || ch_next == b'@' || ch_next == b'$')
                {
                    if ch_next == b'{' {
                        if inner_expr.can_enter() {
                            // process #{ ... }
                            styler.colour_to((i - 1) as usize, state);
                            styler.colour_to((i + 1) as usize, SCE_RB_OPERATOR);
                            inner_expr.enter(&mut state, &quote);
                            prefer_re = true;
                            // Skip one
                            advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                        }
                    } else {
                        interpolate_variable(
                            &mut styler,
                            state,
                            &mut i,
                            &mut ch,
                            &mut ch_next,
                            ch_next2,
                        );
                    }
                } else if !here_doc.can_be_indented {
                    // Not needed: HereDoc.State == 2
                    // Indentable here docs: look backwards
                    // Non-indentable: look forwards, like in Perl
                    //
                    // Why: so we can quickly resolve things like <<-" abc"
                    if is_eol_char(ch_prev)
                        && is_match(
                            &mut styler,
                            length_doc,
                            i,
                            &here_doc.delimiter[..here_doc.delimiter_length],
                        )
                    {
                        styler.colour_to((i - 1) as usize, state);
                        i += here_doc.delimiter_length as SciPosition - 1;
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                        if is_eol_char(ch_next) {
                            styler.colour_to(i as usize, SCE_RB_HERE_DELIM);
                            state = SCE_RB_DEFAULT;
                            here_doc.state = 0;
                            prefer_re = false;
                        }
                        // Otherwise we skipped through the here doc faster.
                    }
                } else if is_eol_char(ch_next)
                    && looking_at_here_doc_delim(
                        &mut styler,
                        i - here_doc.delimiter_length as SciPosition + 1,
                        length_doc,
                        &here_doc.delimiter[..here_doc.delimiter_length],
                    )
                {
                    styler.colour_to(
                        (i - here_doc.delimiter_length as SciPosition) as usize,
                        state,
                    );
                    styler.colour_to(i as usize, SCE_RB_HERE_DELIM);
                    state = SCE_RB_DEFAULT;
                    prefer_re = false;
                    here_doc.state = 0;
                }
            } else if state == SCE_RB_CLASS_VAR
                || state == SCE_RB_INSTANCE_VAR
                || state == SCE_RB_SYMBOL
            {
                if state == SCE_RB_SYMBOL
                    // FIDs suffices '?' and '!'
                    && (((ch == b'!' || ch == b'?') && ch_next != b'=')
                        // identifier suffix '='
                        || (ch == b'='
                            && ch_next != b'~'
                            && ch_next != b'>'
                            && (ch_next != b'=' || ch_next2 == b'>')))
                {
                    styler.colour_to(i as usize, state);
                    state = SCE_RB_DEFAULT;
                    prefer_re = false;
                } else if !is_safe_wordchar_or_high(ch) {
                    styler.colour_to((i - 1) as usize, state);
                    redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state);
                    prefer_re = false;
                }
            } else if state == SCE_RB_GLOBAL {
                if !is_safe_wordchar_or_high(ch) {
                    // handle special globals here as well
                    if ch_prev == b'$' {
                        if ch == b'-' {
                            // Include the next char, like $-a
                            advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                        }
                        styler.colour_to(i as usize, state);
                        state = SCE_RB_DEFAULT;
                    } else {
                        styler.colour_to((i - 1) as usize, state);
                        redo_char(&mut i, ch, &mut ch_next, &mut ch_next2, &mut state);
                    }
                    prefer_re = false;
                }
            } else if state == SCE_RB_POD {
                // PODs end with ^=end\s, -- any whitespace can follow =end
                if is_white_space(ch)
                    && i > 5
                    && is_eol_char(styler.char_at(i - 5))
                    && is_match(&mut styler, length_doc, i - 4, b"=end")
                {
                    styler.colour_to((i - 1) as usize, state);
                    state = SCE_RB_DEFAULT;
                    prefer_re = false;
                }
            } else if state == SCE_RB_REGEX || state == SCE_RB_STRING_QR {
                if ch == b'\\' && quote.up != b'\\' {
                    // Skip one
                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                } else if ch == quote.down {
                    quote.count -= 1;
                    if quote.count == 0 {
                        // Include the options
                        while is_safe_alpha(ch_next) {
                            i += 1;
                            ch = ch_next;
                            ch_next = styler.safe_get_char_at(i + 1, 0);
                        }
                        styler.colour_to(i as usize, state);
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                    }
                } else if ch == quote.up {
                    // Only if close quoter != open quoter
                    quote.count += 1;
                } else if ch == b'#' {
                    if ch_next == b'{' {
                        if inner_expr.can_enter() {
                            // process #{ ... }
                            styler.colour_to((i - 1) as usize, state);
                            styler.colour_to((i + 1) as usize, SCE_RB_OPERATOR);
                            inner_expr.enter(&mut state, &quote);
                            prefer_re = true;
                            // Skip one
                            advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                        }
                    } else if ch_next == b'@' || ch_next == b'$' {
                        interpolate_variable(
                            &mut styler,
                            state,
                            &mut i,
                            &mut ch,
                            &mut ch_next,
                            ch_next2,
                        );
                    } else {
                        // todo: distinguish comments from pound chars
                        // for now, handle as comment
                        styler.colour_to((i - 1) as usize, state);
                        let mut in_escape = false;
                        loop {
                            i += 1;
                            if i >= length_doc {
                                break;
                            }
                            ch = styler.safe_get_char_at(i, 0);
                            if ch == b'\\' {
                                in_escape = true;
                            } else if is_eol_char(ch) {
                                // Comment inside a regex
                                styler.colour_to((i - 1) as usize, SCE_RB_COMMENTLINE);
                                break;
                            } else if in_escape {
                                in_escape = false; // don't look at char
                            } else if ch == quote.down {
                                // Have the regular handler deal with this
                                // to get trailing modifiers.
                                i -= 1;
                                ch = styler.char_at(i);
                                break;
                            }
                        }
                        ch_next = styler.safe_get_char_at(i + 1, 0);
                    }
                }
                // Quotes of all kinds...
            } else if is_percent_literal(state)
                || state == SCE_RB_STRING
                || state == SCE_RB_CHARACTER
                || state == SCE_RB_BACKTICKS
            {
                if quote.down == 0 && !isspacechar(ch as i32) {
                    quote.open(ch);
                } else if ch == b'\\' && quote.up != b'\\' {
                    // Riddle me this: Is it safe to skip *every* escaped char?
                    advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                } else if ch == quote.down {
                    quote.count -= 1;
                    if quote.count == 0 {
                        styler.colour_to(i as usize, state);
                        state = SCE_RB_DEFAULT;
                        prefer_re = false;
                    }
                } else if ch == quote.up {
                    quote.count += 1;
                } else if ch == b'#' && is_interpolable_literal(state) {
                    if ch_next == b'{' {
                        if inner_expr.can_enter() {
                            // process #{ ... }
                            styler.colour_to((i - 1) as usize, state);
                            styler.colour_to((i + 1) as usize, SCE_RB_OPERATOR);
                            inner_expr.enter(&mut state, &quote);
                            prefer_re = true;
                            // Skip one
                            advance_char(&mut i, &mut ch, &mut ch_next, &mut ch_next2);
                        }
                    } else if ch_next == b'@' || ch_next == b'$' {
                        interpolate_variable(
                            &mut styler,
                            state,
                            &mut i,
                            &mut ch,
                            &mut ch_next,
                            ch_next2,
                        );
                    }
                }
            }

            if state == SCE_RB_ERROR {
                break;
            }
            ch_prev = ch;
            i += 1;
        }
        if state == SCE_RB_WORD {
            // We've ended on a word, possibly at EOF, and need to
            // classify it.
            classify_word_rb(
                length_doc,
                0,
                0,
                &self.keywords,
                &mut styler,
                &mut prev_word,
                self.sub_styles.classifier(SCE_RB_IDENTIFIER),
            );
        } else {
            styler.colour_to((length_doc - 1) as usize, state);
        }
        styler.flush();
    }

    fn fold(&mut self, start_pos_u: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);

        let mut start_pos = start_pos_u as SciPosition;
        let mut length = length;
        let mut init_style = init_style;

        synchronize_doc_start(
            &mut start_pos,
            &mut length,
            &mut init_style,
            &mut styler,
            false,
        );
        let end_pos = start_pos + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos);
        let mut level_prev = if start_pos == 0 {
            0
        } else {
            styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK & !SC_FOLDLEVELBASE
        };
        let mut level_current = level_prev;
        let mut ch_prev = 0u8;
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = styler.style_index_at(start_pos);
        let mut style_prev = if start_pos <= 1 {
            SCE_RB_DEFAULT
        } else {
            styler.style_index_at(start_pos - 1)
        };
        // detect endless method definition to fix up code folding
        let mut method_definition = MethodDefinition::None;
        let mut argument_paren_count = 0;
        let mut heredoc_open = false;

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, 0);
            let style = style_next;
            style_next = styler.style_index_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            /* Multiline comment patch */
            if self.options.fold_comment && at_eol && is_comment_line(line_current, &mut styler) {
                if !is_comment_line(line_current - 1, &mut styler)
                    && is_comment_line(line_current + 1, &mut styler)
                {
                    level_current += 1;
                } else if is_comment_line(line_current - 1, &mut styler)
                    && !is_comment_line(line_current + 1, &mut styler)
                {
                    level_current -= 1;
                }
            }

            if style == SCE_RB_COMMENTLINE {
                if self.options.fold_comment && style_prev != SCE_RB_COMMENTLINE {
                    if ch_next == b'{' {
                        level_current += 1;
                    } else if ch_next == b'}' && level_current > 0 {
                        level_current -= 1;
                    }
                }
            } else if style == SCE_RB_OPERATOR {
                if crate::AnyOf!(ch, b'[', b'{', b'(') {
                    level_current += 1;
                } else if crate::AnyOf!(ch, b']', b'}', b')') {
                    // Don't decrement below 0
                    if level_current > 0 {
                        level_current -= 1;
                    }
                }
            } else if style == SCE_RB_WORD && style_next != SCE_RB_WORD {
                // Look at the keyword on the left and decide what to do
                let prev_word = get_prev_word(i, &mut styler, SCE_RB_WORD);
                if prev_word == b"end" {
                    // Don't decrement below 0
                    if level_current > 0 {
                        level_current -= 1;
                    }
                } else if prev_word == b"def" {
                    level_current += 1;
                    method_definition = MethodDefinition::Define;
                } else if in_list_bytes(
                    &prev_word,
                    &[
                        "if", "class", "module", "begin", "case", "do", "while", "unless", "until",
                        "for",
                    ],
                ) {
                    level_current += 1;
                }
            } else if style == SCE_RB_HERE_DELIM && !heredoc_open {
                if style_prev == SCE_RB_OPERATOR
                    && ch_prev == b'<'
                    && styler.safe_get_char_at(i - 2, 0) == b'<'
                {
                    level_current += 1;
                    heredoc_open = true;
                } else if style_next != SCE_RB_HERE_DELIM {
                    level_current -= 1;
                }
            } else if style == SCE_RB_STRING_QW || style == SCE_RB_STRING_W {
                if style_prev != style {
                    level_current += 1;
                }
                if style_next != style {
                    level_current -= 1;
                }
            }
            if method_definition != MethodDefinition::None {
                if method_definition == MethodDefinition::Define {
                    if style == SCE_RB_OPERATOR {
                        method_definition = MethodDefinition::Operator;
                    } else if style == SCE_RB_DEFNAME
                        || style == SCE_RB_WORD_DEMOTED
                        || style == SCE_RB_CLASSNAME
                        || is_identifier_style(style)
                    {
                        method_definition = MethodDefinition::Name;
                    } else if !(style == SCE_RB_WORD || is_a_space_or_tab(ch as i32)) {
                        method_definition = MethodDefinition::None;
                    }
                }
                // fall through for unary operator or single letter name
                if method_definition == MethodDefinition::Operator
                    || method_definition == MethodDefinition::Name
                {
                    if is_eol_char(ch_next) || ch_next == b'#' {
                        method_definition = MethodDefinition::None;
                    } else if ch_next == b'(' || ch_next <= b' ' {
                        // setter method cannot be defined in an endless method definition.
                        if ch == b'='
                            && (method_definition == MethodDefinition::Name || ch_prev == b']')
                        {
                            method_definition = MethodDefinition::None;
                        } else {
                            method_definition = MethodDefinition::Argument;
                            argument_paren_count = 0;
                        }
                    }
                } else if method_definition == MethodDefinition::Argument {
                    if style == SCE_RB_OPERATOR {
                        if ch == b'(' {
                            argument_paren_count += 1;
                        } else if ch == b')' {
                            argument_paren_count -= 1;
                        } else if argument_paren_count == 0 {
                            method_definition = MethodDefinition::None;
                            if ch == b'=' && level_current > 0 {
                                level_current -= 1;
                            }
                        }
                    } else if argument_paren_count == 0 && !is_a_space_or_tab(ch as i32) {
                        // '=' must be first character after method name or right parenthesis
                        method_definition = MethodDefinition::None;
                    }
                }
            }
            if at_eol || i == end_pos - 1 {
                let mut lev = level_prev;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                styler.set_level(line_current, lev | SC_FOLDLEVELBASE);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
                method_definition = MethodDefinition::None;
                argument_paren_count = 0;
                heredoc_open = false;
            } else if !isspacechar(ch as i32) {
                visible_chars += 1;
            }
            ch_prev = ch;
            style_prev = style;
            i += 1;
        }
        let _ = ch_prev;
    }
}

impl Lexer5 for LexerRuby {
    fn property_names(&mut self) -> String {
        self.os_ruby.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.os_ruby.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.os_ruby.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.os_ruby.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.os_ruby.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.os_ruby.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        self.word_list_set_impl(n, wl)
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.lex(start_pos, length_doc, init_style, doc)
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc)
    }

    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        self.sub_styles.allocate(style_base, number_styles)
    }

    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        self.sub_styles.start(style_base)
    }

    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        self.sub_styles.length(style_base)
    }

    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        self.sub_styles.base_style(sub_style)
    }

    fn free_sub_styles(&mut self) {
        self.sub_styles.free()
    }

    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.sub_styles.set_identifiers(style, identifiers, false)
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        self.sub_styles.distance_to_secondary_styles()
    }

    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        vec![SCE_RB_IDENTIFIER as u8]
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "ruby".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_RUBY
    }
}

/// Module descriptor for the `ruby` lexer.
pub static LM_RUBY: LexerModule = LexerModule {
    language: SCLEX_RUBY,
    language_name: "ruby",
    word_list_descriptions: Some(RUBY_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerRuby::new()),
};
