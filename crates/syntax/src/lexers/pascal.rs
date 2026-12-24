//! Lexer for Pascal.
//!
//! Port of Lexilla's `lexers/LexPascal.cxx` (Laurent le Tynevez, Simon
//! Steele, Mathias Rauen, Marko Njezic): `{ }` and `(* *)` comments with
//! preprocessor variants, `//` line comments, `'` strings with doubled-quote
//! escapes, `'''` triple quoted multiline strings (5/7-quote variants), `#`
//! character literals, `$hex` numbers, smart highlighting for `property`
//! and `exports` sections, inline `asm` blocks, and folding of comments,
//! preprocessor blocks (`$IFDEF`/`$REGION`, nested up to 255 levels) and
//! code blocks (`begin`/`record`/`try`/`case`/`class`/`object`/`interface`
//! with the reference's forward-declaration exclusions).

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_set::{CharacterSet, SetBase, is_a_digit, is_a_space, is_a_space_or_tab};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

#[derive(Clone)]
struct OptionsPascal {
    b_smart_highlighting: bool,
    fold: bool,
    fold_comment: bool,
    fold_preprocessor: bool,
    fold_compact: bool,
}

impl Default for OptionsPascal {
    fn default() -> Self {
        Self {
            b_smart_highlighting: true,
            fold: false,
            fold_comment: false,
            fold_preprocessor: false,
            fold_compact: true,
        }
    }
}

const PASCAL_WORD_LIST_DESCRIPTION: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsPascal> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.pascal.smart.highlighting",
        |o: &mut OptionsPascal, v| set_option_value_bool(&mut o.b_smart_highlighting, v),
        "Set to 0 to not completely handle some complex features like 'property'.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsPascal, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsPascal, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.preprocessor",
        |o: &mut OptionsPascal, v| set_option_value_bool(&mut o.fold_preprocessor, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsPascal, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_word_list_sets(&PASCAL_WORD_LIST_DESCRIPTION);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer pascal SCLEX_PASCAL SCE_PAS_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_PAS_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_PAS_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_PAS_COMMENT",
        tags: "comment",
        description: "Comment: { ... }",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_PAS_COMMENT2",
        tags: "comment",
        description: "Comment: (* ... *)",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_PAS_COMMENTLINE",
        tags: "comment line",
        description: "Line Comment: // ...",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_PAS_PREPROCESSOR",
        tags: "preprocessor",
        description: "Preprocessor: {$ ... }",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_PAS_PREPROCESSOR2",
        tags: "preprocessor",
        description: "Preprocessor: (*$ ... *)",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_PAS_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_PAS_HEXNUMBER",
        tags: "literal numeric",
        description: "Hex Number",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_PAS_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_PAS_STRING",
        tags: "literal string",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_PAS_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_PAS_CHARACTER",
        tags: "literal string character",
        description: "Character",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_PAS_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_PAS_ASM",
        tags: "assembler",
        description: "Inline Assembler",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_PAS_MULTILINESTRING",
        tags: "literal string multiline",
        description: "Triple quoted multiline string",
    },
];

const STATE_IN_ASM: i32 = 0x1000;
const STATE_IN_PROPERTY: i32 = 0x2000;
const STATE_IN_EXPORT: i32 = 0x4000;
const STATE_FOLD_IN_PREPROCESSOR: i32 = 0x0100;
const STATE_FOLD_IN_RECORD: i32 = 0x0200;
const STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK: i32 = 0x00FF;
const STATE_FOLD_MASK_ALL: i32 = 0x0FFF;

/// `GetRangeLowered`: bytes of `[start, end]` lower cased, capped at `len`.
fn get_range_lowered(
    start: SciPosition,
    end: SciPosition,
    styler: &mut LexAccessor<'_>,
    len: usize,
) -> Vec<u8> {
    let mut s = Vec::new();
    let mut i = 0;
    while (i < end - start + 1) && (i < (len as SciPosition) - 1) {
        s.push(crate::character_set::make_lower_case_byte(
            styler.char_at(start + i),
        ));
        i += 1;
    }
    s
}

/// `GetForwardRangeLowered`: bytes from `start` while in `char_set`, lower
/// cased, capped at `len`.
fn get_forward_range_lowered(
    start: SciPosition,
    char_set: &CharacterSet,
    styler: &mut LexAccessor<'_>,
    len: usize,
) -> Vec<u8> {
    let mut s = Vec::new();
    let mut i = 0;
    while (i < (len as SciPosition) - 1)
        && char_set.contains(i32::from(styler.safe_get_char_at(start + i, 0)))
    {
        s.push(crate::character_set::make_lower_case_byte(
            styler.safe_get_char_at(start + i, 0),
        ));
        i += 1;
    }
    s
}

fn classify_pascal_word(
    keywords: &WordList,
    sc: &mut StyleContext<'_>,
    cur_line_state: &mut i32,
    b_smart_highlighting: bool,
) {
    let mut s = sc.get_current_string(crate::style_context::Transform::Lower);
    s.truncate(99);
    if keywords.in_list(&s) {
        if (*cur_line_state & STATE_IN_ASM) != 0 {
            if s == b"end" && sc.get_relative(-4, 0) != i32::from(b'@') {
                *cur_line_state &= !STATE_IN_ASM;
                sc.change_state(SCE_PAS_WORD);
            } else {
                sc.change_state(SCE_PAS_ASM);
            }
        } else {
            let mut ignore_keyword = false;
            if s == b"asm" {
                *cur_line_state |= STATE_IN_ASM;
            } else if b_smart_highlighting {
                if s == b"property" {
                    *cur_line_state |= STATE_IN_PROPERTY;
                } else if s == b"exports" {
                    *cur_line_state |= STATE_IN_EXPORT;
                } else if (*cur_line_state & (STATE_IN_PROPERTY | STATE_IN_EXPORT)) == 0
                    && s == b"index"
                {
                    ignore_keyword = true;
                } else if (*cur_line_state & STATE_IN_EXPORT) == 0 && s == b"name" {
                    ignore_keyword = true;
                } else if (*cur_line_state & STATE_IN_PROPERTY) == 0
                    && (s == b"read"
                        || s == b"write"
                        || s == b"default"
                        || s == b"nodefault"
                        || s == b"stored"
                        || s == b"implements"
                        || s == b"readonly"
                        || s == b"writeonly"
                        || s == b"add"
                        || s == b"remove")
                {
                    ignore_keyword = true;
                }
            }
            if !ignore_keyword {
                sc.change_state(SCE_PAS_WORD);
            }
        }
    } else if (*cur_line_state & STATE_IN_ASM) != 0 {
        sc.change_state(SCE_PAS_ASM);
    }
    sc.set_state(SCE_PAS_DEFAULT);
}

fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_PAS_COMMENT || style == SCE_PAS_COMMENT2
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        let ch_next = styler.safe_get_char_at(i + 1, 0);
        let style = styler.style_index_at(i);
        if ch == b'/' && ch_next == b'/' && style == SCE_PAS_COMMENTLINE {
            return true;
        } else if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
    }
    false
}

fn get_fold_in_preprocessor_level_flag(line_fold_state_current: i32) -> i32 {
    line_fold_state_current & STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK
}

fn set_fold_in_preprocessor_level_flag(line_fold_state_current: &mut i32, nest_level: i32) {
    *line_fold_state_current &= !STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK;
    *line_fold_state_current |= nest_level & STATE_FOLD_IN_PREPROCESSOR_LEVEL_MASK;
}

fn classify_pascal_preprocessor_fold_point(
    level_current: &mut i32,
    line_fold_state_current: &mut i32,
    start_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) {
    let set_word = CharacterSet::new(SetBase::Alpha, "", false);

    // Size of the longest possible keyword + one additional character + null
    let s = get_forward_range_lowered(start_pos, &set_word, styler, 11);

    let mut nest_level = get_fold_in_preprocessor_level_flag(*line_fold_state_current);

    if s == b"if" || s == b"ifdef" || s == b"ifndef" || s == b"ifopt" || s == b"region" {
        nest_level += 1;
        set_fold_in_preprocessor_level_flag(line_fold_state_current, nest_level);
        *line_fold_state_current |= STATE_FOLD_IN_PREPROCESSOR;
        *level_current += 1;
    } else if s == b"endif" || s == b"ifend" || s == b"endregion" {
        nest_level -= 1;
        set_fold_in_preprocessor_level_flag(line_fold_state_current, nest_level);
        if nest_level == 0 {
            *line_fold_state_current &= !STATE_FOLD_IN_PREPROCESSOR;
        }
        *level_current -= 1;
        if *level_current < SC_FOLDLEVELBASE {
            *level_current = SC_FOLDLEVELBASE;
        }
    }
}

fn skip_white_space(
    current_pos: SciPosition,
    end_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
    include_chars: bool,
) -> SciPosition {
    let set_word = CharacterSet::new(SetBase::AlphaNum, "_", false);
    let mut j = current_pos + 1;
    let mut ch = styler.safe_get_char_at(j, 0);
    while (j < end_pos)
        && (is_a_space_or_tab(i32::from(ch))
            || ch == b'\r'
            || ch == b'\n'
            || is_stream_comment_style(styler.style_at(j) as i32)
            || (include_chars && set_word.contains(i32::from(ch))))
    {
        j += 1;
        ch = styler.safe_get_char_at(j, 0);
    }
    j
}

fn classify_pascal_word_fold_point(
    level_current: &mut i32,
    line_fold_state_current: &mut i32,
    start_pos: SciPosition,
    end_pos: SciPosition,
    last_start: SciPosition,
    current_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
) {
    let s = get_range_lowered(last_start, current_pos, styler, 100);

    if s == b"record" {
        *line_fold_state_current |= STATE_FOLD_IN_RECORD;
        *level_current += 1;
    } else if s == b"begin"
        || s == b"asm"
        || s == b"try"
        || (s == b"case" && (*line_fold_state_current & STATE_FOLD_IN_RECORD) == 0)
    {
        *level_current += 1;
    } else if s == b"class" || s == b"object" {
        // "class" & "object" keywords require special handling...
        let mut ignore_keyword = false;
        let mut j = skip_white_space(current_pos, end_pos, styler, false);
        if j < end_pos {
            let set_word_start = CharacterSet::new(SetBase::Alpha, "_", false);
            let set_word = CharacterSet::new(SetBase::AlphaNum, "_", false);

            if styler.safe_get_char_at(j, 0) == b';' {
                // Handle forward class declarations ("type TMyClass = class;")
                // and object method declarations
                // ("TNotifyEvent = procedure(Sender: TObject) of object;")
                ignore_keyword = true;
            } else if s == b"class" {
                // "class" keyword has a few more special cases...
                if styler.safe_get_char_at(j, 0) == b'(' {
                    // Handle simplified complete class declarations
                    // ("type TMyClass = class(TObject);")
                    j = skip_white_space(j, end_pos, styler, true);
                    if j < end_pos && styler.safe_get_char_at(j, 0) == b')' {
                        j = skip_white_space(j, end_pos, styler, false);
                        if j < end_pos && styler.safe_get_char_at(j, 0) == b';' {
                            ignore_keyword = true;
                        }
                    }
                } else if set_word_start.contains(i32::from(styler.safe_get_char_at(j, 0))) {
                    // Size of the longest possible keyword + one additional character + null
                    let s2 = get_forward_range_lowered(j, &set_word, styler, 11);

                    if s2 == b"procedure"
                        || s2 == b"function"
                        || s2 == b"of"
                        || s2 == b"var"
                        || s2 == b"property"
                        || s2 == b"operator"
                    {
                        ignore_keyword = true;
                    }
                }
            }
        }
        if !ignore_keyword {
            *level_current += 1;
        }
    } else if s == b"interface" {
        // "interface" keyword requires special handling...
        let mut ignore_keyword = true;
        let mut j = last_start - 1;
        let mut ch = styler.safe_get_char_at(j, 0);
        while (j >= start_pos)
            && (is_a_space_or_tab(i32::from(ch))
                || ch == b'\r'
                || ch == b'\n'
                || is_stream_comment_style(styler.style_at(j) as i32))
        {
            j -= 1;
            ch = styler.safe_get_char_at(j, 0);
        }
        if j >= start_pos && styler.safe_get_char_at(j, 0) == b'=' {
            ignore_keyword = false;
        }
        if !ignore_keyword {
            let k = skip_white_space(current_pos, end_pos, styler, false);
            if k < end_pos && styler.safe_get_char_at(k, 0) == b';' {
                // Handle forward interface declarations
                // ("type IMyInterface = interface;")
                ignore_keyword = true;
            }
        }
        if !ignore_keyword {
            *level_current += 1;
        }
    } else if s == b"dispinterface" {
        // "dispinterface" keyword requires special handling...
        let mut ignore_keyword = false;
        let j = skip_white_space(current_pos, end_pos, styler, false);
        if j < end_pos && styler.safe_get_char_at(j, 0) == b';' {
            // Handle forward dispinterface declarations
            // ("type IMyInterface = dispinterface;")
            ignore_keyword = true;
        }
        if !ignore_keyword {
            *level_current += 1;
        }
    } else if s == b"end" {
        *line_fold_state_current &= !STATE_FOLD_IN_RECORD;
        *level_current -= 1;
        if *level_current < SC_FOLDLEVELBASE {
            *level_current = SC_FOLDLEVELBASE;
        }
    }
}

/// The Pascal lexer (`LexerPascal`).
pub struct LexerPascal {
    keywords: WordList,
    options: OptionsPascal,
    option_set: OptionSet<OptionsPascal>,
}

impl Default for LexerPascal {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPascal {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            options: OptionsPascal::default(),
            option_set: make_option_set(),
        }
    }

    fn lex_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_", true);
        let set_word = CharacterSet::new(SetBase::AlphaNum, "_", true);
        let set_number = CharacterSet::new(SetBase::Digits, ".-+eE", false);
        let set_hex_number = CharacterSet::new(SetBase::Digits, "abcdefABCDEF", false);
        let set_operator = CharacterSet::new(SetBase::None, "#$&'()*+,-./:;<=>@[]^{}", false);

        let styler = LexAccessor::new(doc);

        let mut start_pos = start_pos as SciPosition;
        let mut length = length;
        let mut init_style = init_style;

        // To terminate SCE_PAS_MULTILINESTRING, need to know number of quotes at start so
        // retreat to starting line.
        if init_style == SCE_PAS_MULTILINESTRING && start_pos > 0 {
            let end_pos = start_pos + length;
            // Look for line start not in SCE_PAS_MULTILINESTRING
            let mut line = core::cmp::max(styler.get_line(start_pos) - 1, 0);
            while line > 0
                && styler.style_index_at(styler.line_start(line)) == SCE_PAS_MULTILINESTRING
            {
                line -= 1;
            }
            start_pos = styler.line_start(line);
            length = end_pos - start_pos;
            init_style = if start_pos == 0 {
                SCE_PAS_DEFAULT
            } else {
                styler.style_index_at(start_pos - 1)
            };
        }

        let mut cur_line_state = 0;
        let mut count_quotes = 0usize;
        let mut in_string_indent = true;

        let mut sc = StyleContext::new(start_pos as usize, length, init_style, styler);
        if sc.current_line > 0 {
            cur_line_state = sc.styler.get_line_state(sc.current_line - 1);
        }

        while sc.more() {
            if sc.at_line_start {
                in_string_indent = true;
            }
            // Determine if the current state should terminate.
            match sc.state {
                SCE_PAS_NUMBER => {
                    if !set_number.contains(sc.ch)
                        || (sc.ch == i32::from(b'.') && sc.ch_next == i32::from(b'.'))
                    {
                        sc.set_state(SCE_PAS_DEFAULT);
                    } else if sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+') {
                        if sc.ch_prev != i32::from(b'E') && sc.ch_prev != i32::from(b'e') {
                            sc.set_state(SCE_PAS_DEFAULT);
                        }
                    }
                }
                SCE_PAS_IDENTIFIER => {
                    if !set_word.contains(sc.ch) {
                        classify_pascal_word(
                            &self.keywords,
                            &mut sc,
                            &mut cur_line_state,
                            self.options.b_smart_highlighting,
                        );
                    }
                }
                SCE_PAS_HEXNUMBER => {
                    if !set_hex_number.contains(sc.ch) {
                        sc.set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_COMMENT | SCE_PAS_PREPROCESSOR => {
                    if sc.ch == i32::from(b'}') {
                        sc.forward_set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_COMMENT2 | SCE_PAS_PREPROCESSOR2 => {
                    if sc.matches2(b'*', b')') {
                        sc.forward();
                        sc.forward_set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_COMMENTLINE => {
                    if sc.at_line_start {
                        sc.set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_STRING => {
                    if sc.at_line_end {
                        sc.change_state(SCE_PAS_STRINGEOL);
                    } else if sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'\'') {
                        sc.forward();
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_STRINGEOL => {
                    if sc.at_line_start {
                        sc.set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_MULTILINESTRING => {
                    if in_string_indent {
                        // Only terminate for first multi-quote on line
                        in_string_indent = is_a_space_or_tab(sc.ch);
                        if sc.matches(b"'''") {
                            let mut found_quotes = 3usize;
                            while sc.get_relative_char(found_quotes as SciPosition, 0) == b'\'' {
                                found_quotes += 1;
                            }
                            if found_quotes >= count_quotes {
                                sc.forward_by(count_quotes as SciPosition);
                                sc.set_state(SCE_PAS_DEFAULT);
                            }
                        }
                    }
                }
                SCE_PAS_CHARACTER => {
                    if !set_hex_number.contains(sc.ch) && sc.ch != i32::from(b'$') {
                        sc.set_state(SCE_PAS_DEFAULT);
                    }
                }
                SCE_PAS_OPERATOR => {
                    if self.options.b_smart_highlighting && sc.ch_prev == i32::from(b';') {
                        cur_line_state &= !(STATE_IN_PROPERTY | STATE_IN_EXPORT);
                    }
                    sc.set_state(SCE_PAS_DEFAULT);
                }
                SCE_PAS_ASM => {
                    sc.set_state(SCE_PAS_DEFAULT);
                }
                _ => {
                    // Only SCE_PAS_DEFAULT missing from cases
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_PAS_DEFAULT {
                if is_a_digit(sc.ch) && (cur_line_state & STATE_IN_ASM) == 0 {
                    sc.set_state(SCE_PAS_NUMBER);
                } else if set_word_start.contains(sc.ch) {
                    sc.set_state(SCE_PAS_IDENTIFIER);
                } else if sc.ch == i32::from(b'$') && (cur_line_state & STATE_IN_ASM) == 0 {
                    sc.set_state(SCE_PAS_HEXNUMBER);
                } else if sc.matches2(b'{', b'$') {
                    sc.set_state(SCE_PAS_PREPROCESSOR);
                } else if sc.ch == i32::from(b'{') {
                    sc.set_state(SCE_PAS_COMMENT);
                } else if sc.matches(b"(*$") {
                    sc.set_state(SCE_PAS_PREPROCESSOR2);
                } else if sc.matches2(b'(', b'*') {
                    sc.set_state(SCE_PAS_COMMENT2);
                    sc.forward(); // Eat the * so it isn't used for the end of the comment
                } else if sc.matches2(b'/', b'/') {
                    sc.set_state(SCE_PAS_COMMENTLINE);
                } else if sc.ch == i32::from(b'\'') {
                    if sc.matches(b"'''") {
                        // Count quotes for handling 5-quote and 7-quote ... variants
                        count_quotes = 3;
                        while sc.get_relative_char(count_quotes as SciPosition, 0) == b'\'' {
                            count_quotes += 1;
                        }
                        let q_after = sc.get_relative_char(count_quotes as SciPosition, 0);
                        if (count_quotes % 2 == 1)
                            && crate::AnyOf!(i32::from(q_after), i32::from(b'\r'), i32::from(b'\n'))
                        {
                            sc.set_state(SCE_PAS_MULTILINESTRING);
                            sc.forward_by(count_quotes as SciPosition);
                        } else {
                            sc.set_state(SCE_PAS_STRING);
                        }
                    } else {
                        sc.set_state(SCE_PAS_STRING);
                    }
                } else if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_PAS_CHARACTER);
                } else if set_operator.contains(sc.ch) && (cur_line_state & STATE_IN_ASM) == 0 {
                    sc.set_state(SCE_PAS_OPERATOR);
                } else if (cur_line_state & STATE_IN_ASM) != 0 {
                    sc.set_state(SCE_PAS_ASM);
                }
            }

            if sc.at_line_end {
                // Update the line state, so it can be seen by next line
                sc.styler.set_line_state(sc.current_line, cur_line_state);
            }
            sc.forward();
        }

        if sc.state == SCE_PAS_IDENTIFIER && set_word.contains(sc.ch_prev) {
            classify_pascal_word(
                &self.keywords,
                &mut sc,
                &mut cur_line_state,
                self.options.b_smart_highlighting,
            );
        }

        sc.complete();
    }

    fn fold_doc(
        &mut self,
        start_pos_: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let mut start_pos = start_pos_ as SciPosition;
        let end_pos = start_pos + length;
        let mut line_current = styler.get_line(start_pos);
        // Backtrack to previous line in case need to fix its fold status
        let mut init_style = init_style;
        if line_current > 0 {
            line_current -= 1;
            start_pos = styler.line_start(line_current);
            init_style = if start_pos > 0 {
                styler.style_index_at(start_pos - 1)
            } else {
                0
            };
        }

        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut line_fold_state_current = if line_current > 0 {
            styler.get_line_state(line_current - 1) & STATE_FOLD_MASK_ALL
        } else {
            0
        };
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = styler.style_index_at(start_pos);
        let mut style = init_style;

        let mut visible_chars = 0;

        let mut last_start: SciPosition = 0;
        let set_word = CharacterSet::new(SetBase::AlphaNum, "_", true);

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = styler.style_index_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if self.options.fold_comment && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) {
                    level_current += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_current -= 1;
                }
            }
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
            if self.options.fold_preprocessor {
                if style == SCE_PAS_PREPROCESSOR && ch == b'{' && ch_next == b'$' {
                    classify_pascal_preprocessor_fold_point(
                        &mut level_current,
                        &mut line_fold_state_current,
                        i + 2,
                        &mut styler,
                    );
                } else if style == SCE_PAS_PREPROCESSOR2
                    && ch == b'('
                    && ch_next == b'*'
                    && styler.safe_get_char_at(i + 2, b' ') == b'$'
                {
                    classify_pascal_preprocessor_fold_point(
                        &mut level_current,
                        &mut line_fold_state_current,
                        i + 3,
                        &mut styler,
                    );
                }
            }

            if style_prev != SCE_PAS_WORD && style == SCE_PAS_WORD {
                // Store last word start point.
                last_start = i;
            }
            if style_prev == SCE_PAS_WORD
                && (line_fold_state_current & STATE_FOLD_IN_PREPROCESSOR) == 0
                && set_word.contains(i32::from(ch))
                && !set_word.contains(i32::from(ch_next))
            {
                classify_pascal_word_fold_point(
                    &mut level_current,
                    &mut line_fold_state_current,
                    start_pos,
                    end_pos,
                    last_start,
                    i,
                    &mut styler,
                );
            }

            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                let new_line_state = (styler.get_line_state(line_current) & !STATE_FOLD_MASK_ALL)
                    | line_fold_state_current;
                styler.set_line_state(line_current, new_line_state);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            i += 1;
        }

        // If we didn't reach the EOL in previous loop, store line level and whitespace
        // information. The rest will be filled in later...
        let mut lev = level_prev;
        if visible_chars == 0 && self.options.fold_compact {
            lev |= SC_FOLDLEVELWHITEFLAG;
        }
        styler.set_level(line_current, lev);
    }
}

impl Lexer5 for LexerPascal {
    fn property_names(&mut self) -> String {
        self.option_set.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.option_set.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.option_set.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.option_set.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = if n == 0 {
            Some(&mut self.keywords)
        } else {
            None
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.lex_doc(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.fold_doc(start_pos, length, init_style, doc);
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
        "pascal".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PASCAL
    }
}

/// Module descriptor for the `pascal` lexer.
pub static LM_PASCAL: LexerModule = LexerModule {
    language: SCLEX_PASCAL,
    language_name: "pascal",
    word_list_descriptions: Some(&PASCAL_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerPascal::new()),
};
