//! Lexers for Assembly (`asm`, MASM/NASM style) and GNU Assembler (`as`).
//!
//! Port of Lexilla's `lexers/LexAsm.cxx`: eight keyword lists (CPU/FPU
//! instructions, registers, directives, directive operands, extended
//! instructions and fold start/end directives), `COMMENT ~...~` delimited
//! directive comments (with the `lexer.asm.comment.delimiter` override),
//! strings with line-continuations and the three quote kinds, numbers,
//! operators, and folding driven by directives, explicit `;{`/`;}` fold
//! markers (both user- and default-defined) and multi-line comments.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_a_space, is_a_space_or_tab, is_alpha_numeric, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{
    LexAccessor, SciPosition, fold_level_flags, fold_level_for_current,
    fold_level_for_current_next, fold_level_start,
};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const NUM_ASM_KEYWORD_LISTS: usize = 8;

const ASM_WORD_LIST_DESC: [&str; NUM_ASM_KEYWORD_LISTS] = [
    "CPU instructions",
    "FPU instructions",
    "Registers",
    "Directives",
    "Directive operands",
    "Extended instructions",
    "Directives4Foldstart",
    "Directives4Foldend",
];

/// `OptionsAsm`.
#[derive(Default)]
struct OptionsAsm {
    delimiter: String,
    fold: bool,
    fold_syntax_based: bool,
    fold_comment_multiline: bool,
    fold_comment_explicit: bool,
    fold_explicit_start: String,
    fold_explicit_end: String,
    fold_explicit_anywhere: bool,
    fold_compact: bool,
    comment_char: String,
}

// `Default` derives false for bools; the reference struct initialises
// `foldSyntaxBased` and `foldCompact` to true.
impl OptionsAsm {
    fn new() -> Self {
        Self {
            delimiter: String::new(),
            fold: false,
            fold_syntax_based: true,
            fold_comment_multiline: false,
            fold_comment_explicit: false,
            fold_explicit_start: String::new(),
            fold_explicit_end: String::new(),
            fold_explicit_anywhere: false,
            fold_compact: true,
            comment_char: String::new(),
        }
    }

    /// `OptionsAsm::Delimiter`.
    fn delimiter_char(&self) -> u8 {
        if self.delimiter.is_empty() {
            b'~'
        } else {
            self.delimiter.as_bytes()[0]
        }
    }
}

/// Set a `String` option value from raw property bytes (mirrors the
/// reference's std::string members).
fn set_option_value_string(current: &mut String, val: &[u8]) -> bool {
    let changed = current.as_bytes() != val;
    if changed {
        *current = String::from_utf8_lossy(val).into_owned();
    }
    changed
}

fn make_option_set() -> OptionSet<OptionsAsm> {
    let mut os = OptionSet::new();
    os.define_property_string(
        "lexer.asm.comment.delimiter",
        |o: &mut OptionsAsm, v| set_option_value_string(&mut o.delimiter, v),
        "Character used for COMMENT directive's delimiter, replacing the standard \"~\".",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.asm.syntax.based",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold_syntax_based, v),
        "Set this property to 0 to disable syntax based folding.",
    );
    os.define_property_bool(
        "fold.asm.comment.multiline",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold_comment_multiline, v),
        "Set this property to 1 to enable folding multi-line comments.",
    );
    os.define_property_bool(
        "fold.asm.comment.explicit",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold_comment_explicit, v),
        "This option enables folding explicit fold points when using the Asm lexer. \
         Explicit fold points allows adding extra folding by placing a ;{ comment at the start and a ;} \
         at the end of a section that should fold.",
    );
    os.define_property_string(
        "fold.asm.explicit.start",
        |o: &mut OptionsAsm, v| set_option_value_string(&mut o.fold_explicit_start, v),
        "The string to use for explicit fold start points, replacing the standard ;{.",
    );
    os.define_property_string(
        "fold.asm.explicit.end",
        |o: &mut OptionsAsm, v| set_option_value_string(&mut o.fold_explicit_end, v),
        "The string to use for explicit fold end points, replacing the standard ;}.",
    );
    os.define_property_bool(
        "fold.asm.explicit.anywhere",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold_explicit_anywhere, v),
        "Set this property to 1 to enable explicit fold points anywhere, not just in line comments.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsAsm, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_string(
        "lexer.as.comment.character",
        |o: &mut OptionsAsm, v| set_option_value_string(&mut o.comment_char, v),
        "Overrides the default comment character (which is ';' for asm and '#' for as).",
    );
    os.define_word_list_sets(&ASM_WORD_LIST_DESC);
    os
}

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Assembler SCLEX_ASM SCE_ASM_:
    LexicalClass {
        value: 0,
        name: "SCE_ASM_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_ASM_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_ASM_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 3,
        name: "SCE_ASM_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 4,
        name: "SCE_ASM_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 5,
        name: "SCE_ASM_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 6,
        name: "SCE_ASM_CPUINSTRUCTION",
        tags: "keyword",
        description: "CPU Instruction",
    },
    LexicalClass {
        value: 7,
        name: "SCE_ASM_MATHINSTRUCTION",
        tags: "keyword",
        description: "FPU Instruction",
    },
    LexicalClass {
        value: 8,
        name: "SCE_ASM_REGISTER",
        tags: "keyword identifier",
        description: "Register",
    },
    LexicalClass {
        value: 9,
        name: "SCE_ASM_DIRECTIVE",
        tags: "keyword",
        description: "Directive",
    },
    LexicalClass {
        value: 10,
        name: "SCE_ASM_DIRECTIVEOPERAND",
        tags: "keyword",
        description: "Directive Operand",
    },
    LexicalClass {
        value: 11,
        name: "SCE_ASM_COMMENTBLOCK",
        tags: "comment",
        description: "Comment block",
    },
    LexicalClass {
        value: 12,
        name: "SCE_ASM_CHARACTER",
        tags: "literal string",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 13,
        name: "SCE_ASM_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    LexicalClass {
        value: 14,
        name: "SCE_ASM_EXTINSTRUCTION",
        tags: "keyword",
        description: "Extended Instruction",
    },
    LexicalClass {
        value: 15,
        name: "SCE_ASM_COMMENTDIRECTIVE",
        tags: "comment",
        description: "Directive Comment",
    },
    LexicalClass {
        value: 16,
        name: "SCE_ASM_STRINGBACKQUOTE",
        tags: "literal string",
        description: "Back quoted string",
    },
];

/// `IsAWordChar`.
fn is_a_word_char_asm(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_') || ch == i32::from(b'?')
}

/// `IsAWordStart`.
fn is_a_word_start_asm(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || ch == i32::from(b'_')
        || ch == i32::from(b'.')
        || ch == i32::from(b'%')
        || ch == i32::from(b'@')
        || ch == i32::from(b'$')
        || ch == i32::from(b'?')
}

/// `IsAsmOperator` ('.' left out as it is used to make up numbers).
fn is_asm_operator(ch: i32) -> bool {
    if is_alpha_numeric(ch) {
        return false;
    }
    crate::AnyOf!(
        ch,
        i32::from(b'*'),
        i32::from(b'/'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'='),
        i32::from(b'^'),
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'<'),
        i32::from(b'&'),
        i32::from(b'>'),
        i32::from(b','),
        i32::from(b'|'),
        i32::from(b'~'),
        i32::from(b'%'),
        i32::from(b':')
    )
}

/// `IsStreamCommentStyle`.
fn is_stream_comment_style(style: i32) -> bool {
    style == SCE_ASM_COMMENTDIRECTIVE || style == SCE_ASM_COMMENTBLOCK
}

pub struct LexerAsm {
    keywords: [WordList; NUM_ASM_KEYWORD_LISTS],
    options: OptionsAsm,
    option_set: OptionSet<OptionsAsm>,
    comment_char: u8,
    name: &'static str,
    identifier: i32,
}

impl LexerAsm {
    fn new(name: &'static str, identifier: i32, comment_char: u8) -> Self {
        Self {
            keywords: [
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
                WordList::new(false),
            ],
            options: OptionsAsm::new(),
            option_set: make_option_set(),
            comment_char,
            name,
            identifier,
        }
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style_in: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);

        let comment_character = if self.options.comment_char.is_empty() {
            self.comment_char
        } else {
            self.options.comment_char.as_bytes()[0]
        };

        // Do not leak onto next line
        let mut init_style = init_style_in;
        if init_style == SCE_ASM_STRINGEOL {
            init_style = SCE_ASM_DEFAULT;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.at_line_start {
                match sc.state {
                    SCE_ASM_STRING | SCE_ASM_CHARACTER | SCE_ASM_STRINGBACKQUOTE => {
                        // Prevent SCE_ASM_STRINGEOL from leaking back to previous line
                        let state = sc.state;
                        sc.set_state(state);
                    }
                    SCE_ASM_COMMENT => {
                        sc.set_state(SCE_ASM_DEFAULT);
                    }
                    _ => {}
                }
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'\\') {
                if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                    sc.forward();
                    if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                        sc.forward();
                    }
                    sc.forward();
                    continue;
                }
            }

            // Determine if the current state should terminate.
            match sc.state {
                SCE_ASM_OPERATOR => {
                    if !is_asm_operator(sc.ch) {
                        sc.set_state(SCE_ASM_DEFAULT);
                    }
                }
                SCE_ASM_NUMBER => {
                    if !is_a_word_char_asm(sc.ch) {
                        sc.set_state(SCE_ASM_DEFAULT);
                    }
                }
                SCE_ASM_IDENTIFIER => {
                    if !is_a_word_char_asm(sc.ch) {
                        let mut s = [0u8; 100];
                        sc.get_current_lowered(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        let word = String::from_utf8_lossy(&s[..len]).into_owned();
                        let mut is_directive = false;

                        if self.keywords[0].in_list_str(&word) {
                            sc.change_state(SCE_ASM_CPUINSTRUCTION);
                        } else if self.keywords[1].in_list_str(&word) {
                            sc.change_state(SCE_ASM_MATHINSTRUCTION);
                        } else if self.keywords[2].in_list_str(&word) {
                            sc.change_state(SCE_ASM_REGISTER);
                        } else if self.keywords[3].in_list_str(&word) {
                            sc.change_state(SCE_ASM_DIRECTIVE);
                            is_directive = true;
                        } else if self.keywords[4].in_list_str(&word) {
                            sc.change_state(SCE_ASM_DIRECTIVEOPERAND);
                        } else if self.keywords[5].in_list_str(&word) {
                            sc.change_state(SCE_ASM_EXTINSTRUCTION);
                        }
                        sc.set_state(SCE_ASM_DEFAULT);
                        if is_directive && word == "comment" {
                            while is_a_space_or_tab(sc.ch) && !sc.at_line_end {
                                sc.forward_set_state(SCE_ASM_DEFAULT);
                            }
                            if sc.ch == i32::from(self.options.delimiter_char()) {
                                sc.set_state(SCE_ASM_COMMENTDIRECTIVE);
                            }
                        }
                    }
                }
                SCE_ASM_COMMENTDIRECTIVE => {
                    if sc.ch == i32::from(self.options.delimiter_char()) {
                        while !sc.match_line_end() {
                            sc.forward();
                        }
                        sc.set_state(SCE_ASM_DEFAULT);
                    }
                }
                SCE_ASM_STRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_ASM_STRINGEOL);
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    }
                }
                SCE_ASM_CHARACTER => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_ASM_STRINGEOL);
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    }
                }
                SCE_ASM_STRINGBACKQUOTE => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                            || sc.ch_next == i32::from(b'`')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'`') {
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    } else if sc.at_line_end {
                        sc.change_state(SCE_ASM_STRINGEOL);
                        sc.forward_set_state(SCE_ASM_DEFAULT);
                    }
                }
                _ => {}
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_ASM_DEFAULT {
                if sc.ch == i32::from(comment_character) {
                    sc.set_state(SCE_ASM_COMMENT);
                } else if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_ASM_NUMBER);
                } else if is_a_word_start_asm(sc.ch) {
                    sc.set_state(SCE_ASM_IDENTIFIER);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_ASM_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_ASM_CHARACTER);
                } else if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_ASM_STRINGBACKQUOTE);
                } else if is_asm_operator(sc.ch) {
                    sc.set_state(SCE_ASM_OPERATOR);
                }
            }
            sc.forward();
        }
        sc.complete();
    }

    fn fold(
        &mut self,
        start_pos_in: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let start_pos = start_pos_in as SciPosition;
        let end_pos = start_pos + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = fold_level_start(styler.level_at(line_current - 1));
        }
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = styler.style_index_at(start_pos);
        let mut style = init_style;
        let mut word = Vec::new();
        let user_defined_fold_markers = !self.options.fold_explicit_start.is_empty()
            && !self.options.fold_explicit_end.is_empty();
        for i in start_pos..end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = styler.style_index_at(i + 1);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if self.options.fold_comment_multiline && is_stream_comment_style(style) {
                if !is_stream_comment_style(style_prev) {
                    level_next += 1;
                } else if !is_stream_comment_style(style_next) && !at_eol {
                    // Comments don't end at end of line and the next character may be unstyled.
                    level_next -= 1;
                }
            }
            if self.options.fold_comment_explicit
                && ((style == SCE_ASM_COMMENT) || self.options.fold_explicit_anywhere)
            {
                if user_defined_fold_markers {
                    if styler.matches(i, self.options.fold_explicit_start.as_bytes()) {
                        level_next += 1;
                    } else if styler.matches(i, self.options.fold_explicit_end.as_bytes()) {
                        level_next -= 1;
                    }
                } else if ch == b';' {
                    if ch_next == b'{' {
                        level_next += 1;
                    } else if ch_next == b'}' {
                        level_next -= 1;
                    }
                }
            }
            if self.options.fold_syntax_based && style == SCE_ASM_DIRECTIVE {
                word.push(make_lower_case(i32::from(ch)) as u8);
                if style_next != SCE_ASM_DIRECTIVE {
                    // reading directive ready
                    if self.keywords[6].in_list(&word) {
                        level_next += 1;
                    } else if self.keywords[7].in_list(&word) {
                        level_next -= 1;
                    }
                    word.clear();
                }
            }
            if !is_a_space(i32::from(ch)) {
                visible_chars += 1;
            }
            if at_eol || i == end_pos - 1 {
                let lev = fold_level_for_current_next(level_current, level_next)
                    | fold_level_flags(
                        level_current,
                        level_next,
                        visible_chars == 0 && self.options.fold_compact,
                        true,
                    );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                level_current = level_next;
                if at_eol && i == styler.length() - 1 {
                    // There is an empty line at end of file so give it same level and empty
                    styler.set_level(
                        line_current,
                        fold_level_for_current(level_current) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                visible_chars = 0;
            }
        }
        styler.flush();
    }
}

impl Lexer5 for LexerAsm {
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
        if n >= 0 && (n as usize) < NUM_ASM_KEYWORD_LISTS {
            if self.keywords[n as usize].set(wl, true) {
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

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.name.to_string())
            .unwrap_or_default()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.tags.to_string())
            .unwrap_or_default()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.description.to_string())
            .unwrap_or_default()
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `asm` lexer.
pub static LM_ASM: LexerModule = LexerModule {
    language: SCLEX_ASM,
    language_name: "asm",
    word_list_descriptions: Some(&ASM_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerAsm::new("asm", SCLEX_ASM, b';')),
};

/// Module descriptor for the GNU Assembler `as` lexer.
pub static LM_AS: LexerModule = LexerModule {
    language: SCLEX_AS,
    language_name: "as",
    word_list_descriptions: Some(&ASM_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerAsm::new("as", SCLEX_AS, b'#')),
};
