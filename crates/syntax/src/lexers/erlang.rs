//! Lexer for Erlang.
//!
//! Port of Lexilla's `lexers/LexErlang.cxx`: `%` comments with the
//! three-level `%%`/`%%%` scheme and `@doc`/`@doc{...}` documentation
//! keywords, atoms (unquoted and `'quoted'`), `atom@node` node names,
//! `#record` and `?macro` forms with quoted variants, radix `16#FF`,
//! float and exponent numerals, variables, strings, `$` characters,
//! operators, `-preprocessor` directives, module attributes, and
//! keyword/brace/comment folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::single_match
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_alpha_numeric, is_lower_case, is_upper_case, is_upper_or_lower_case, isoperator,
    make_upper_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ERLANG_WORD_LIST_DESC: &[&str] = &[
    "Erlang Reserved words",
    "Erlang BIFs",
    "Erlang Preprocessor",
    "Erlang Module Attributes",
    "Erlang Documentation",
    "Erlang Documentation Macro",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Erlang SCLEX_ERLANG SCE_ERLANG_:
    LexicalClass {
        value: 0,
        name: "SCE_ERLANG_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_ERLANG_COMMENT",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_ERLANG_VARIABLE",
        tags: "identifier",
        description: "Variable",
    },
    LexicalClass {
        value: 3,
        name: "SCE_ERLANG_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 4,
        name: "SCE_ERLANG_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 5,
        name: "SCE_ERLANG_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 6,
        name: "SCE_ERLANG_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 7,
        name: "SCE_ERLANG_ATOM",
        tags: "identifier",
        description: "Atom",
    },
    LexicalClass {
        value: 8,
        name: "SCE_ERLANG_FUNCTION_NAME",
        tags: "identifier",
        description: "Function name",
    },
    LexicalClass {
        value: 9,
        name: "SCE_ERLANG_CHARACTER",
        tags: "literal",
        description: "Character",
    },
    LexicalClass {
        value: 10,
        name: "SCE_ERLANG_MACRO",
        tags: "identifier macro",
        description: "Macro",
    },
    LexicalClass {
        value: 11,
        name: "SCE_ERLANG_RECORD",
        tags: "identifier record",
        description: "Record",
    },
    LexicalClass {
        value: 12,
        name: "SCE_ERLANG_PREPROC",
        tags: "keyword preprocessor",
        description: "Preprocessor",
    },
    LexicalClass {
        value: 13,
        name: "SCE_ERLANG_NODE_NAME",
        tags: "identifier",
        description: "Node name",
    },
    LexicalClass {
        value: 14,
        name: "SCE_ERLANG_COMMENT_FUNCTION",
        tags: "comment line",
        description: "Comment (function)",
    },
    LexicalClass {
        value: 15,
        name: "SCE_ERLANG_COMMENT_MODULE",
        tags: "comment line",
        description: "Comment (module)",
    },
    LexicalClass {
        value: 16,
        name: "SCE_ERLANG_COMMENT_DOC",
        tags: "comment line documentation",
        description: "Comment (documentation)",
    },
    LexicalClass {
        value: 17,
        name: "SCE_ERLANG_COMMENT_DOC_MACRO",
        tags: "comment line documentation",
        description: "Comment (macro documentation)",
    },
    LexicalClass {
        value: 18,
        name: "SCE_ERLANG_ATOM_QUOTED",
        tags: "identifier",
        description: "Atom (quoted)",
    },
    LexicalClass {
        value: 19,
        name: "SCE_ERLANG_MACRO_QUOTED",
        tags: "identifier macro",
        description: "Macro (quoted)",
    },
    LexicalClass {
        value: 20,
        name: "SCE_ERLANG_RECORD_QUOTED",
        tags: "identifier record",
        description: "Record (quoted)",
    },
    LexicalClass {
        value: 21,
        name: "SCE_ERLANG_NODE_NAME_QUOTED",
        tags: "identifier",
        description: "Node name (quoted)",
    },
    LexicalClass {
        value: 22,
        name: "SCE_ERLANG_BIFS",
        tags: "keyword",
        description: "BIFs",
    },
    LexicalClass {
        value: 23,
        name: "SCE_ERLANG_MODULES",
        tags: "identifier",
        description: "Modules",
    },
    LexicalClass {
        value: 24,
        name: "SCE_ERLANG_MODULES_ATT",
        tags: "identifier",
        description: "Modules attributes",
    },
    LexicalClass {
        value: 31,
        name: "SCE_ERLANG_UNKNOWN",
        tags: "identifier",
        description: "Unknown",
    },
];

/// `atom_parse_state_t`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ParseState {
    Null,
    Comment,
    CommentFunction,
    CommentModule,
    CommentDoc,
    CommentDocMacro,
    AtomUnquoted,
    AtomQuoted,
    NodeNameUnquoted,
    NodeNameQuoted,
    MacroStart,
    MacroUnquoted,
    MacroQuoted,
    RecordStart,
    RecordUnquoted,
    RecordQuoted,
    NumeralStart,
    NumeralBaseValue,
    NumeralFloat,
    NumeralExponent,
    Preprocessor,
}

use ParseState::*;

/// `is_radix`.
fn is_radix(radix: i32, ch: i32) -> bool {
    if !(2..=36).contains(&radix) {
        return false;
    }

    let digit = if is_a_digit(ch) {
        ch - i32::from(b'0')
    } else if is_alpha_numeric(ch) {
        make_upper_case(ch) - i32::from(b'A') + 10
    } else {
        return false;
    };

    digit < radix
}

/// `IsAWordChar`.
fn is_a_word_char(ch: i32) -> bool {
    ch < 0x80 && ch != i32::from(b' ') && (is_alpha_numeric(ch) || ch == i32::from(b'_'))
}

pub struct LexerErlang {
    keywords: Vec<WordList>,
    props: PropSet,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    /// Refined mode removes the reference's `char cur[100]` truncation
    /// on keyword classification; classic keeps it byte-exact (pinned
    /// by `erlang_capacity_clamp_cur100`).
    mode: crate::lexer_module::Mode,
}

impl Default for LexerErlang {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerErlang {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            mode: crate::lexer_module::Mode::Classic,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut radix_digits = 0i32;
        let mut exponent_digits = 0i32;
        let mut parse_state = Null;
        let mut old_parse_state = Null;
        let mut to_late_to_comment = false;
        let mut old_style = SCE_ERLANG_DEFAULT;

        while sc.more() {
            let mut style = SCE_ERLANG_DEFAULT;
            if Null != parse_state {
                match parse_state {
                    Null => {
                        sc.set_state(SCE_ERLANG_DEFAULT);
                    }

                    /* COMMENTS ------------------------------------------------------ */
                    Comment | CommentFunction | CommentModule => {
                        // The reference case blocks fall through in order:
                        // COMMENT -> COMMENT_FUNCTION -> COMMENT_MODULE, each
                        // promoting the level on another '%'.
                        if parse_state == Comment {
                            if sc.ch != i32::from(b'%') {
                                to_late_to_comment = true;
                            } else if !to_late_to_comment {
                                // Switch to comment level 2 (Function)
                                sc.change_state(SCE_ERLANG_COMMENT_FUNCTION);
                                old_style = SCE_ERLANG_COMMENT_FUNCTION;
                                parse_state = CommentFunction;
                                sc.forward();
                            }
                        }
                        if parse_state == Comment || parse_state == CommentFunction {
                            if sc.ch != i32::from(b'%') {
                                to_late_to_comment = true;
                            } else if !to_late_to_comment {
                                // Switch to comment level 3 (Module)
                                sc.change_state(SCE_ERLANG_COMMENT_MODULE);
                                old_style = SCE_ERLANG_COMMENT_MODULE;
                                parse_state = CommentModule;
                                sc.forward();
                            }
                        }
                        if parse_state != Comment {
                            // Search for comment documentation
                            if sc.ch_next == i32::from(b'@') {
                                old_parse_state = parse_state;
                                parse_state = if sc.ch == i32::from(b'{') {
                                    CommentDocMacro
                                } else {
                                    CommentDoc
                                };
                                sc.forward_set_state(sc.state);
                            }
                        }

                        // All comments types fall here.
                        if sc.match_line_end() {
                            to_late_to_comment = false;
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    CommentDoc | CommentDocMacro => {
                        if !is_alpha_numeric(sc.ch) {
                            // Try to match documentation comment. The
                            // reference classifies through a `char
                            // cur[100]` buffer (LexErlang.cxx); classic
                            // mode keeps that capacity limit
                            // byte-for-byte, refined mode does not
                            // truncate.
                            let cur_str = String::from_utf8_lossy(&classified_token!(
                                sc,
                                self.mode == crate::lexer_module::Mode::Refined,
                                100,
                                None
                            ))
                            .into_owned();

                            if parse_state == CommentDocMacro
                                && self.keywords[5].in_list_str(&cur_str)
                            {
                                sc.change_state(SCE_ERLANG_COMMENT_DOC_MACRO);
                                while sc.ch != i32::from(b'}') && !sc.at_line_end {
                                    sc.forward();
                                }
                            } else if self.keywords[4].in_list_str(&cur_str) {
                                sc.change_state(SCE_ERLANG_COMMENT_DOC);
                            } else {
                                sc.change_state(old_style);
                            }

                            // Switch back to old state
                            sc.set_state(old_style);
                            parse_state = old_parse_state;
                        }

                        if sc.match_line_end() {
                            to_late_to_comment = false;
                            sc.change_state(old_style);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Atoms --------------------------------------------------------- */
                    AtomUnquoted => {
                        if sc.ch == i32::from(b'@') {
                            parse_state = NodeNameUnquoted;
                        } else if sc.ch == i32::from(b':') {
                            // Searching for module name
                            if sc.ch_next == i32::from(b' ') {
                                // error
                                sc.change_state(SCE_ERLANG_UNKNOWN);
                                parse_state = Null;
                            } else {
                                sc.forward();
                                if is_alpha_numeric(sc.ch) || sc.ch == i32::from(b'\'') {
                                    sc.change_state(SCE_ERLANG_MODULES);
                                    sc.set_state(SCE_ERLANG_MODULES);
                                }
                                if sc.ch == i32::from(b'\'') {
                                    parse_state = AtomQuoted;
                                }
                            }
                        } else if !is_a_word_char(sc.ch) {
                            // The reference's `char cur[100]` truncation
                            // applies here too (unquoted atoms).
                            let cur_str = String::from_utf8_lossy(&classified_token!(
                                sc,
                                self.mode == crate::lexer_module::Mode::Refined,
                                100,
                                None
                            ))
                            .into_owned();
                            if self.keywords[0].in_list_str(&cur_str) {
                                style = SCE_ERLANG_KEYWORD;
                            } else if self.keywords[1].in_list_str(&cur_str) && cur_str != "erlang:"
                            {
                                style = SCE_ERLANG_BIFS;
                            } else if sc.ch == i32::from(b'(') || sc.ch == i32::from(b'/') {
                                style = SCE_ERLANG_FUNCTION_NAME;
                            } else {
                                style = SCE_ERLANG_ATOM;
                            }

                            sc.change_state(style);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    AtomQuoted => {
                        if sc.ch == i32::from(b'@') {
                            parse_state = NodeNameQuoted;
                        } else if sc.ch == i32::from(b'\'') && sc.ch_prev != i32::from(b'\\') {
                            sc.change_state(SCE_ERLANG_ATOM_QUOTED);
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Node names ---------------------------------------------------- */
                    NodeNameUnquoted => {
                        if sc.ch == i32::from(b'@') {
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        } else if !is_a_word_char(sc.ch) {
                            sc.change_state(SCE_ERLANG_NODE_NAME);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    NodeNameQuoted => {
                        if sc.ch == i32::from(b'@') {
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        } else if sc.ch == i32::from(b'\'') && sc.ch_prev != i32::from(b'\\') {
                            sc.change_state(SCE_ERLANG_NODE_NAME_QUOTED);
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Records ------------------------------------------------------- */
                    RecordStart => {
                        if sc.ch == i32::from(b'\'') {
                            parse_state = RecordQuoted;
                        } else if is_upper_or_lower_case(sc.ch) && is_lower_case(sc.ch) {
                            parse_state = RecordUnquoted;
                        } else {
                            // error
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    RecordUnquoted => {
                        if !is_a_word_char(sc.ch) {
                            sc.change_state(SCE_ERLANG_RECORD);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    RecordQuoted => {
                        if sc.ch == i32::from(b'\'') && sc.ch_prev != i32::from(b'\\') {
                            sc.change_state(SCE_ERLANG_RECORD_QUOTED);
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Macros -------------------------------------------------------- */
                    MacroStart => {
                        if sc.ch == i32::from(b'\'') {
                            parse_state = MacroQuoted;
                        } else if is_upper_or_lower_case(sc.ch) {
                            parse_state = MacroUnquoted;
                        } else {
                            // error
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    MacroUnquoted => {
                        if !is_a_word_char(sc.ch) {
                            sc.change_state(SCE_ERLANG_MACRO);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    MacroQuoted => {
                        if sc.ch == i32::from(b'\'') && sc.ch_prev != i32::from(b'\\') {
                            sc.change_state(SCE_ERLANG_MACRO_QUOTED);
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Numerics ------------------------------------------------------ */
                    /* Simple integer */
                    NumeralStart => {
                        if is_a_digit(sc.ch) {
                            radix_digits *= 10;
                            radix_digits += sc.ch - i32::from(b'0'); // Assuming ASCII here!
                        } else if sc.ch == i32::from(b'#') {
                            if !(2..=36).contains(&radix_digits) {
                                sc.set_state(SCE_ERLANG_DEFAULT);
                                parse_state = Null;
                            } else {
                                parse_state = NumeralBaseValue;
                            }
                        } else if sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next) {
                            radix_digits = 0;
                            parse_state = NumeralFloat;
                        } else if sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E') {
                            exponent_digits = 0;
                            parse_state = NumeralExponent;
                        } else {
                            radix_digits = 0;
                            sc.change_state(SCE_ERLANG_NUMBER);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Integer in other base than 10 (x#yyy) */
                    NumeralBaseValue => {
                        if !is_radix(radix_digits, sc.ch) {
                            radix_digits = 0;

                            if !is_alpha_numeric(sc.ch) {
                                sc.change_state(SCE_ERLANG_NUMBER);
                            }

                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Float (x.yyy) */
                    NumeralFloat => {
                        if sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E') {
                            exponent_digits = 0;
                            parse_state = NumeralExponent;
                        } else if !is_a_digit(sc.ch) {
                            sc.change_state(SCE_ERLANG_NUMBER);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }

                    /* Exponent, either integer or float (xEyy, x.yyEzzz) */
                    NumeralExponent => {
                        if (sc.ch == i32::from(b'-') || sc.ch == i32::from(b'+'))
                            && is_a_digit(sc.ch_next)
                        {
                            sc.forward();
                        } else if !is_a_digit(sc.ch) {
                            if 0 < exponent_digits {
                                sc.change_state(SCE_ERLANG_NUMBER);
                            }
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        } else {
                            exponent_digits += 1;
                        }
                    }

                    /* Preprocessor -------------------------------------------------- */
                    Preprocessor => {
                        if !is_a_word_char(sc.ch) {
                            // `char cur[100]` here too (preprocessor
                            // keywords and module attributes).
                            let cur_str = String::from_utf8_lossy(&classified_token!(
                                sc,
                                self.mode == crate::lexer_module::Mode::Refined,
                                100,
                                None
                            ))
                            .into_owned();
                            if self.keywords[2].in_list_str(&cur_str) {
                                style = SCE_ERLANG_PREPROC;
                            } else if self.keywords[3].in_list_str(&cur_str) {
                                style = SCE_ERLANG_MODULES_ATT;
                            }

                            sc.change_state(style);
                            sc.set_state(SCE_ERLANG_DEFAULT);
                            parse_state = Null;
                        }
                    }
                }
            } else {
                /* End of : STATE_NULL != parse_state */
                match sc.state {
                    SCE_ERLANG_VARIABLE => {
                        if !is_a_word_char(sc.ch) {
                            sc.set_state(SCE_ERLANG_DEFAULT);
                        }
                    }
                    SCE_ERLANG_STRING => {
                        if sc.ch == i32::from(b'"') && sc.ch_prev != i32::from(b'\\') {
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                        }
                    }
                    SCE_ERLANG_COMMENT => {
                        if sc.at_line_end {
                            sc.set_state(SCE_ERLANG_DEFAULT);
                        }
                    }
                    SCE_ERLANG_CHARACTER => {
                        if sc.ch_prev == i32::from(b'\\') {
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                        } else if sc.ch != i32::from(b'\\') {
                            sc.forward_set_state(SCE_ERLANG_DEFAULT);
                        }
                    }
                    SCE_ERLANG_OPERATOR => {
                        if sc.ch_prev == i32::from(b'.') {
                            if sc.ch == i32::from(b'*')
                                || sc.ch == i32::from(b'/')
                                || sc.ch == i32::from(b'\\')
                                || sc.ch == i32::from(b'^')
                            {
                                sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            } else if sc.ch == i32::from(b'\'') {
                                sc.forward_set_state(SCE_ERLANG_DEFAULT);
                            } else {
                                sc.set_state(SCE_ERLANG_DEFAULT);
                            }
                        } else {
                            sc.set_state(SCE_ERLANG_DEFAULT);
                        }
                    }
                    _ => {}
                }
            }

            if sc.state == SCE_ERLANG_DEFAULT {
                let mut no_new_state = false;

                match sc.ch {
                    x if x == i32::from(b'"') => {
                        sc.set_state(SCE_ERLANG_STRING);
                    }
                    x if x == i32::from(b'$') => {
                        sc.set_state(SCE_ERLANG_CHARACTER);
                    }
                    x if x == i32::from(b'%') => {
                        parse_state = Comment;
                        sc.set_state(SCE_ERLANG_COMMENT);
                    }
                    x if x == i32::from(b'#') => {
                        parse_state = RecordStart;
                        sc.set_state(SCE_ERLANG_UNKNOWN);
                    }
                    x if x == i32::from(b'?') => {
                        parse_state = MacroStart;
                        sc.set_state(SCE_ERLANG_UNKNOWN);
                    }
                    x if x == i32::from(b'\'') => {
                        parse_state = AtomQuoted;
                        sc.set_state(SCE_ERLANG_UNKNOWN);
                    }
                    x if x == i32::from(b'+') || x == i32::from(b'-') => {
                        if is_a_digit(sc.ch_next) {
                            parse_state = NumeralStart;
                            radix_digits = 0;
                            sc.set_state(SCE_ERLANG_UNKNOWN);
                        } else if sc.ch != i32::from(b'+') {
                            parse_state = Preprocessor;
                            sc.set_state(SCE_ERLANG_UNKNOWN);
                        }
                    }
                    _ => {
                        no_new_state = true;
                    }
                }

                if no_new_state {
                    if is_a_digit(sc.ch) {
                        parse_state = NumeralStart;
                        radix_digits = sc.ch - i32::from(b'0');
                        sc.set_state(SCE_ERLANG_UNKNOWN);
                    } else if is_upper_case(sc.ch) || sc.ch == i32::from(b'_') {
                        sc.set_state(SCE_ERLANG_VARIABLE);
                    } else if is_upper_or_lower_case(sc.ch) {
                        parse_state = AtomUnquoted;
                        sc.set_state(SCE_ERLANG_UNKNOWN);
                    } else if isoperator(sc.ch) || sc.ch == i32::from(b'\\') {
                        sc.set_state(SCE_ERLANG_OPERATOR);
                    }
                }
            }

            sc.forward();
        }
        sc.complete();
    }

    /// `ClassifyErlangFoldPoint`.
    fn classify_fold_point(
        &self,
        styler: &mut LexAccessor<'_>,
        style_next: i32,
        keyword_start: isize,
    ) -> i32 {
        let mut lev = 0;
        if styler.matches(keyword_start, b"case")
            || (styler.matches(keyword_start, b"fun") && SCE_ERLANG_FUNCTION_NAME != style_next)
            || styler.matches(keyword_start, b"if")
            || styler.matches(keyword_start, b"query")
            || styler.matches(keyword_start, b"receive")
        {
            lev += 1;
        } else if styler.matches(keyword_start, b"end") {
            lev -= 1;
        }

        lev
    }

    /// `FoldErlangDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length, init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(doc, start_pos, length, init_style);

        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut current_line = styler.get_line(start_pos as isize);
        let mut previous_level = styler.level_at(current_line) & SC_FOLDLEVELNUMBERMASK;
        let mut current_level = previous_level;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut style = init_style;
        let mut keyword_start: isize = 0;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b' ');

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');

            // Get styles
            let style_prev = style;
            style = style_next;
            style_next = i32::from(styler.style_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if style_prev != SCE_ERLANG_KEYWORD && style == SCE_ERLANG_KEYWORD {
                keyword_start = i;
            }

            // Fold on keywords
            if style_prev == SCE_ERLANG_KEYWORD
                && style != SCE_ERLANG_KEYWORD
                && style != SCE_ERLANG_ATOM
            {
                current_level += self.classify_fold_point(&mut styler, style_next, keyword_start);
            }

            // Fold on comments
            if style == SCE_ERLANG_COMMENT
                || style == SCE_ERLANG_COMMENT_MODULE
                || style == SCE_ERLANG_COMMENT_FUNCTION
            {
                if ch == b'%' && ch_next == b'{' {
                    current_level += 1;
                } else if ch == b'%' && ch_next == b'}' {
                    current_level -= 1;
                }
            }

            // Fold on braces
            if style == SCE_ERLANG_OPERATOR {
                if ch == b'{' || ch == b'(' || ch == b'[' {
                    current_level += 1;
                } else if ch == b'}' || ch == b')' || ch == b']' {
                    current_level -= 1;
                }
            }

            if at_eol {
                let mut lev = previous_level;

                if current_level > previous_level {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }

                if lev != styler.level_at(current_line) {
                    styler.set_level(current_line, lev);
                }

                current_line += 1;
                previous_level = current_level;
            }
            i += 1;
        }

        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        styler.set_level(
            current_line,
            previous_level | (styler.level_at(current_line) & !SC_FOLDLEVELNUMBERMASK),
        );
        styler.flush();
    }
}

impl Lexer5 for LexerErlang {
    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(ERLANG_WORD_LIST_DESC)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if (n as usize) < self.keywords.len() {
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
        self.colourise(start_pos, length_doc, init_style, doc);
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
        "erlang".to_string()
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ERLANG
    }
}

/// Module descriptor for the `erlang` lexer.
pub static LM_ERLANG: LexerModule = LexerModule {
    language: SCLEX_ERLANG,
    language_name: "erlang",
    word_list_descriptions: Some(ERLANG_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerErlang::new()),
};
