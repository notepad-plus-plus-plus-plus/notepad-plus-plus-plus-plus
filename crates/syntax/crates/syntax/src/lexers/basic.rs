//! Lexers for the Basic family: BlitzBasic, PureBasic and FreeBasic.
//!
//! Port of Lexilla's `lexers/LexBasic.cxx`: the shared character
//! classification table, `.` labels (non-FreeBasic), `#identifier`
//! constants and preprocessor tokens, QBASIC `' $Include` hack, `/'`
//! `/` block comments with gtk-doc/Doxygen keyword styling,
//! `&h`/`&o` hex and `&b` binary numbers, `%binary` literals, and the
//! per-variant syntax folding (`End Function` multi-word tokens with the
//! single-blank whitespace rule) plus explicit `;{`/`';` marker folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const BLITZBASIC_WORD_LIST_DESC: &[&str] = &["BlitzBasic Keywords", "user1", "user2", "user3"];
const PUREBASIC_WORD_LIST_DESC: &[&str] = &[
    "PureBasic Keywords",
    "PureBasic PreProcessor Keywords",
    "user defined 1",
    "user defined 2",
];
const FREEBASIC_WORD_LIST_DESC: &[&str] = &[
    "FreeBasic Keywords",
    "FreeBasic PreProcessor Keywords",
    "user defined 1",
    "user defined 2",
];

/// Bits in [`CHARACTER_CLASSIFICATION`].
const CLASS_SPACE: i32 = 1;
const CLASS_OPERATOR: i32 = 2;
const CLASS_IDENTIFIER: i32 = 4;
const CLASS_DIGIT: i32 = 8;
const CLASS_HEX_DIGIT: i32 = 16;
const CLASS_BIN_DIGIT: i32 = 32;
const CLASS_LETTER: i32 = 64;

#[rustfmt::skip]
const CHARACTER_CLASSIFICATION: [i32; 128] = [
     0,  0,  0,  0,  0,  0,  0,  0,  0,  1,  1,  0,  0,  1,  0,  0,
     0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,  0,
     1,  2,  0,  2,  2,  2,  2,  2,  2,  2,  2,  2,  2,  2, 10,  2,
    60, 60, 28, 28, 28, 28, 28, 28, 28, 28,  2,  2,  2,  2,  2,  2,
     2, 84, 84, 84, 84, 84, 84, 68, 68, 68, 68, 68, 68, 68, 68, 68,
    68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68,  2,  2,  2,  2, 68,
     2, 84, 84, 84, 84, 84, 84, 68, 68, 68, 68, 68, 68, 68, 68, 68,
    68, 68, 68, 68, 68, 68, 68, 68, 68, 68, 68,  2,  2,  2,  2,  0,
];

/// `IsSpace`.
fn is_space_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_SPACE) != 0
}

/// `IsOperator`.
fn is_operator_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_OPERATOR) != 0
}

/// `IsIdentifier`.
fn is_identifier_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_IDENTIFIER) != 0
}

/// `IsDigit`.
fn is_digit_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_DIGIT) != 0
}

/// `IsHexDigit`.
fn is_hex_digit_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_HEX_DIGIT) != 0
}

/// `IsBinDigit`.
fn is_bin_digit_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_BIN_DIGIT) != 0
}

/// `IsLetter`.
fn is_letter_basic(c: i32) -> bool {
    (0..0x80).contains(&c) && (CHARACTER_CLASSIFICATION[c as usize] & CLASS_LETTER) != 0
}

/// `LowerCase`.
fn lower_case_basic(c: i32) -> i32 {
    if c >= i32::from(b'A') && c <= i32::from(b'Z') {
        i32::from(b'a') + c - i32::from(b'A')
    } else {
        c
    }
}

/// `CheckBlitzFoldPoint`.
fn check_blitz_fold_point(token: &[u8], level: &mut i32) -> i32 {
    if token == b"function" || token == b"type" {
        *level |= SC_FOLDLEVELHEADERFLAG;
        return 1;
    }
    if token == b"end function" || token == b"end type" {
        return -1;
    }
    0
}

/// `CheckPureFoldPoint`.
fn check_pure_fold_point(token: &[u8], level: &mut i32) -> i32 {
    if token == b"procedure"
        || token == b"enumeration"
        || token == b"interface"
        || token == b"structure"
    {
        *level |= SC_FOLDLEVELHEADERFLAG;
        return 1;
    }
    if token == b"endprocedure"
        || token == b"endenumeration"
        || token == b"endinterface"
        || token == b"endstructure"
    {
        return -1;
    }
    0
}

/// `CheckFreeFoldPoint`.
fn check_free_fold_point(token: &[u8], level: &mut i32) -> i32 {
    if token == b"function"
        || token == b"sub"
        || token == b"enum"
        || token == b"type"
        || token == b"union"
        || token == b"property"
        || token == b"destructor"
        || token == b"constructor"
    {
        *level |= SC_FOLDLEVELHEADERFLAG;
        return 1;
    }
    if token == b"end function"
        || token == b"end sub"
        || token == b"end enum"
        || token == b"end type"
        || token == b"end union"
        || token == b"end property"
        || token == b"end destructor"
        || token == b"end constructor"
    {
        return -1;
    }
    0
}

/// Set a byte-string option value (`std::string` member in the reference).
fn set_option_value_vec(current: &mut Vec<u8>, val: &[u8]) -> bool {
    *current = val.to_vec();
    true
}

/// `OptionsBasic`.
struct OptionsBasic {
    fold: bool,
    fold_syntax_based: bool,
    fold_comment_explicit: bool,
    fold_explicit_start: Vec<u8>,
    fold_explicit_end: Vec<u8>,
    fold_explicit_anywhere: bool,
    fold_compact: bool,
}

impl Default for OptionsBasic {
    fn default() -> Self {
        Self {
            fold: false,
            fold_syntax_based: true,
            fold_comment_explicit: false,
            fold_explicit_start: Vec::new(),
            fold_explicit_end: Vec::new(),
            fold_explicit_anywhere: false,
            fold_compact: true,
        }
    }
}

fn make_option_set(word_list_descriptions: &'static [&'static str]) -> OptionSet<OptionsBasic> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsBasic, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.basic.syntax.based",
        |o: &mut OptionsBasic, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "fold.basic.comment.explicit",
        |o: &mut OptionsBasic, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "This option enables folding explicit fold points when using the Basic lexer. \
         Explicit fold points allows adding extra folding by placing a ;{ (BB/PB) or '{ (FB) comment at the start \
         and a ;} (BB/PB) or '} (FB) at the end of a section that should be folded.",
    );
    os.define_property_string(
        "fold.basic.explicit.start",
        |o: &mut OptionsBasic, v| set_option_value_vec(&mut o.fold_explicit_start, v),
        "The string to use for explicit fold start points, replacing the standard ;{ (BB/PB) or '{ (FB).",
    );
    os.define_property_string(
        "fold.basic.explicit.end",
        |o: &mut OptionsBasic, v| set_option_value_vec(&mut o.fold_explicit_end, v),
        "The string to use for explicit fold end points, replacing the standard ;} (BB/PB) or '} (FB).",
    );
    os.define_property_bool(
        "fold.basic.explicit.anywhere",
        |o: &mut OptionsBasic, v| set_option_value_bool(&mut o.fold_explicit_anywhere, v),
        "Set this property to 1 to enable explicit fold points anywhere, not just in line comments.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsBasic, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_word_list_sets(word_list_descriptions);
    os
}

type CheckFoldPointFn = fn(&[u8], &mut i32) -> i32;

pub struct LexerBasic {
    comment_char: u8,
    check_fold_point: CheckFoldPointFn,
    keywords: [WordList; 4],
    options: OptionsBasic,
    option_set: OptionSet<OptionsBasic>,
    name: &'static str,
    identifier: i32,
}

impl LexerBasic {
    fn new(
        name: &'static str,
        identifier: i32,
        comment_char: u8,
        check_fold_point: CheckFoldPointFn,
        word_list_descriptions: &'static [&'static str],
    ) -> Self {
        Self {
            comment_char,
            check_fold_point,
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
            options: OptionsBasic::default(),
            option_set: make_option_set(word_list_descriptions),
            name,
            identifier,
        }
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);

        let mut wasfirst = true; // true if first token in a line
        let mut isfirst = true;
        styler.start_at(start_pos);
        let mut style_before_keyword = SCE_B_DEFAULT;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        // Can't use sc.More() here else we miss the last character
        loop {
            if sc.state == SCE_B_IDENTIFIER {
                if !is_identifier_basic(sc.ch) {
                    // Labels
                    if wasfirst && sc.matches_char(b':') {
                        sc.change_state(SCE_B_LABEL);
                        sc.forward_set_state(SCE_B_DEFAULT);
                    } else {
                        let mut s = [0u8; 100];
                        let kstates = [
                            SCE_B_KEYWORD,
                            SCE_B_KEYWORD2,
                            SCE_B_KEYWORD3,
                            SCE_B_KEYWORD4,
                        ];
                        sc.get_current_lowered(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        for i in 0..4 {
                            if self.keywords[i].in_list(&s[..len]) {
                                sc.change_state(kstates[i]);
                            }
                        }
                        // Types, must set them as operator else they will be
                        // matched as number/constant
                        if sc.matches_char(b'.')
                            || sc.matches_char(b'$')
                            || sc.matches_char(b'%')
                            || sc.matches_char(b'#')
                        {
                            sc.set_state(SCE_B_OPERATOR);
                        } else {
                            sc.set_state(SCE_B_DEFAULT);
                        }
                    }
                }
            } else if sc.state == SCE_B_OPERATOR {
                if !is_operator_basic(sc.ch) || sc.matches_char(b'#') {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_LABEL {
                if !is_identifier_basic(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_CONSTANT {
                if !is_identifier_basic(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_NUMBER {
                if !is_digit_basic(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_HEXNUMBER {
                if !is_hex_digit_basic(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_BINNUMBER {
                if !is_bin_digit_basic(sc.ch) {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_STRING {
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
                if sc.at_line_end {
                    sc.change_state(SCE_B_ERROR);
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_COMMENT || sc.state == SCE_B_PREPROCESSOR {
                if sc.at_line_end {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_DOCLINE {
                if sc.at_line_end {
                    sc.set_state(SCE_B_DEFAULT);
                } else if sc.ch == i32::from(b'\\') || sc.ch == i32::from(b'@') {
                    if is_letter_basic(sc.ch_next) && sc.ch_prev != i32::from(b'\\') {
                        style_before_keyword = sc.state;
                        sc.set_state(SCE_B_DOCKEYWORD);
                    }
                }
            } else if sc.state == SCE_B_DOCKEYWORD {
                if is_space_basic(sc.ch) {
                    sc.set_state(style_before_keyword);
                } else if sc.at_line_end && style_before_keyword == SCE_B_DOCLINE {
                    sc.set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_COMMENTBLOCK {
                if sc.matches(b"'/") {
                    sc.forward();
                    sc.forward_set_state(SCE_B_DEFAULT);
                }
            } else if sc.state == SCE_B_DOCBLOCK {
                if sc.matches(b"'/") {
                    sc.forward();
                    sc.forward_set_state(SCE_B_DEFAULT);
                } else if sc.ch == i32::from(b'\\') || sc.ch == i32::from(b'@') {
                    if is_letter_basic(sc.ch_next) && sc.ch_prev != i32::from(b'\\') {
                        style_before_keyword = sc.state;
                        sc.set_state(SCE_B_DOCKEYWORD);
                    }
                }
            }

            if sc.at_line_start {
                isfirst = true;
            }

            if sc.state == SCE_B_DEFAULT || sc.state == SCE_B_ERROR {
                if isfirst && sc.matches_char(b'.') && self.comment_char != b'\'' {
                    sc.set_state(SCE_B_LABEL);
                } else if isfirst && sc.matches_char(b'#') {
                    wasfirst = isfirst;
                    sc.set_state(SCE_B_IDENTIFIER);
                } else if sc.matches_char(self.comment_char) {
                    // Hack to make deprecated QBASIC '$Include show
                    // up in freebasic with SCE_B_PREPROCESSOR.
                    if self.comment_char == b'\'' && sc.matches2(self.comment_char, b'$') {
                        sc.set_state(SCE_B_PREPROCESSOR);
                    } else if sc.matches2(b'\'', b'*') || sc.matches2(b'\'', b'!') {
                        sc.set_state(SCE_B_DOCLINE);
                    } else {
                        sc.set_state(SCE_B_COMMENT);
                    }
                } else if sc.matches2(b'/', b'\'') {
                    if sc.matches(b"/'*") || sc.matches(b"/'!") {
                        // Support of gtk-doc/Doxygen doc. style
                        sc.set_state(SCE_B_DOCBLOCK);
                    } else {
                        sc.set_state(SCE_B_COMMENTBLOCK);
                    }
                    // Eat the ' so it isn't used for the end of the comment
                    sc.forward();
                } else if sc.matches_char(b'"') {
                    sc.set_state(SCE_B_STRING);
                } else if is_digit_basic(sc.ch) {
                    sc.set_state(SCE_B_NUMBER);
                } else if sc.matches_char(b'$')
                    || sc.matches2(b'&', b'h')
                    || sc.matches2(b'&', b'H')
                    || sc.matches2(b'&', b'o')
                    || sc.matches2(b'&', b'O')
                {
                    sc.set_state(SCE_B_HEXNUMBER);
                } else if sc.matches_char(b'%')
                    || sc.matches2(b'&', b'b')
                    || sc.matches2(b'&', b'B')
                {
                    sc.set_state(SCE_B_BINNUMBER);
                } else if sc.matches_char(b'#') {
                    sc.set_state(SCE_B_CONSTANT);
                } else if is_operator_basic(sc.ch) {
                    sc.set_state(SCE_B_OPERATOR);
                } else if is_identifier_basic(sc.ch) {
                    wasfirst = isfirst;
                    sc.set_state(SCE_B_IDENTIFIER);
                } else if !is_space_basic(sc.ch) {
                    sc.set_state(SCE_B_ERROR);
                }
            }

            if !is_space_basic(sc.ch) {
                isfirst = false;
            }

            if !sc.more() {
                break;
            }
            sc.forward();
        }
        sc.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let mut line = styler.get_line(start_pos as isize);
        let mut level = styler.level_at(line);
        let mut go = 0;
        let mut done = 0;
        let end_pos = start_pos as isize + length;
        let mut word = [0u8; 256];
        let mut wordlen = 0usize;
        let user_defined_fold_markers = !self.options.fold_explicit_start.is_empty()
            && !self.options.fold_explicit_end.is_empty();
        let mut c_next = styler.char_at(start_pos as isize);

        // Scan for tokens at the start of the line (they may include
        // whitespace, for tokens like "End Function"
        for i in start_pos as isize..end_pos {
            let c = i32::from(c_next);
            c_next = styler.safe_get_char_at(i + 1, b'\0');
            let at_eol = (c == i32::from(b'\r') && c_next != b'\n') || c == i32::from(b'\n');
            if self.options.fold_syntax_based && done == 0 && go == 0 {
                if wordlen != 0 {
                    // are we scanning a token already?
                    word[wordlen] = lower_case_basic(c) as u8;
                    if !is_identifier_basic(c) {
                        // done with token
                        word[wordlen] = 0;
                        go = (self.check_fold_point)(&word[..wordlen], &mut level);
                        if go == 0 {
                            // Treat any whitespace as single blank, for
                            // things like "End   Function".
                            if is_space_basic(c)
                                && wordlen >= 1
                                && is_identifier_basic(i32::from(word[wordlen - 1]))
                            {
                                word[wordlen] = b' ';
                                if wordlen < 255 {
                                    wordlen += 1;
                                }
                            } else {
                                // done with this line
                                done = 1;
                            }
                        }
                    } else if wordlen < 255 {
                        wordlen += 1;
                    }
                } else {
                    // start scanning at first non-whitespace character
                    if !is_space_basic(c) {
                        if is_identifier_basic(c) {
                            word[0] = lower_case_basic(c) as u8;
                            wordlen = 1;
                        } else {
                            // done with this line
                            done = 1;
                        }
                    }
                }
            }
            if self.options.fold_comment_explicit
                && (i32::from(styler.style_at(i)) == SCE_B_COMMENT
                    || self.options.fold_explicit_anywhere)
            {
                if user_defined_fold_markers {
                    if styler.matches(i, &self.options.fold_explicit_start) {
                        level |= SC_FOLDLEVELHEADERFLAG;
                        go = 1;
                    } else if styler.matches(i, &self.options.fold_explicit_end) {
                        go = -1;
                    }
                } else if c == i32::from(self.comment_char) {
                    if c_next == b'{' {
                        level |= SC_FOLDLEVELHEADERFLAG;
                        go = 1;
                    } else if c_next == b'}' {
                        go = -1;
                    }
                }
            }
            if at_eol {
                // line end
                if done == 0 && wordlen == 0 && self.options.fold_compact {
                    // line was only space
                    level |= SC_FOLDLEVELWHITEFLAG;
                }
                if level != styler.level_at(line) {
                    styler.set_level(line, level);
                }
                level += go;
                line += 1;
                // reset state
                wordlen = 0;
                level &= !SC_FOLDLEVELHEADERFLAG;
                level &= !SC_FOLDLEVELWHITEFLAG;
                go = 0;
                done = 0;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerBasic {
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
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < 4 {
            if self.keywords[n as usize].set(wl, false) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.lex(start_pos, length_doc, init_style, doc);
    }

    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `blitzbasic` lexer.
pub static LM_BLITZBASIC: LexerModule = LexerModule {
    language: SCLEX_BLITZBASIC,
    language_name: "blitzbasic",
    word_list_descriptions: Some(BLITZBASIC_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || {
        Box::new(LexerBasic::new(
            "blitzbasic",
            SCLEX_BLITZBASIC,
            b';',
            check_blitz_fold_point,
            BLITZBASIC_WORD_LIST_DESC,
        ))
    },
};

/// Module descriptor for the `purebasic` lexer.
pub static LM_PUREBASIC: LexerModule = LexerModule {
    language: SCLEX_PUREBASIC,
    language_name: "purebasic",
    word_list_descriptions: Some(PUREBASIC_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || {
        Box::new(LexerBasic::new(
            "purebasic",
            SCLEX_PUREBASIC,
            b';',
            check_pure_fold_point,
            PUREBASIC_WORD_LIST_DESC,
        ))
    },
};

/// Module descriptor for the `freebasic` lexer.
pub static LM_FREEBASIC: LexerModule = LexerModule {
    language: SCLEX_FREEBASIC,
    language_name: "freebasic",
    word_list_descriptions: Some(FREEBASIC_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || {
        Box::new(LexerBasic::new(
            "freebasic",
            SCLEX_FREEBASIC,
            b'\'',
            check_free_fold_point,
            FREEBASIC_WORD_LIST_DESC,
        ))
    },
};
