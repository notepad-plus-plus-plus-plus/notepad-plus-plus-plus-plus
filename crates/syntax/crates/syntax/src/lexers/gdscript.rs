//! Lexer for GDScript.
//!
//! Port of Lexilla's `lexers/LexGDScript.cxx` (a Python-lexer derivative):
//! `#` line comments and `##` block comments, both quote kinds plus triple
//! quoted strings, backslash string continuation, numbers including `0x`/`0o`/
//! `0b` literals (optionally disabled), `@annotations` at line start,
//! `$Node/Path` and `%UniqueNode` node paths, `class`/`func`/`extends`
//! name-definition tracking with `keywords2` sub-identifier suppression,
//! identifier sub-styles, and the indentation-whinge indicator plus the
//! Python-style indentation folder with optional quote folding.
//!
//! Deviation from the reference layout: the unused C++ member
//! `SubStyles subStyles{styleSubable}` default distance is mirrored exactly
//! (secondary distance 0); `kwExtends` is tracked but never read upstream, so
//! the variant is kept with `#[allow(dead_code)]`.

// Structure parity note: this module is a port of the C++ reference
// implementation. Branch nesting mirrors the upstream code so that
// behavioural review and future upstream diffs stay straightforward, so the
// structure-only clippy lints below are consciously allowed here rather
// than rewriting the control flow.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, is_upper_or_lower_case, isoperator,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::{LexAccessor, ws};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool, set_option_value_int};
use crate::style_context::StyleContext;
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

/// kwClass / kwDef / kwExtends tracking (`kwType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum KwType {
    Other,
    Class,
    Def,
    Extends,
}

const INDICATOR_WHITESPACE: i32 = 1;

/// `IsGDStringStart`.
fn is_gd_string_start(ch: i32) -> bool {
    ch == i32::from(b'\'') || ch == i32::from(b'"')
}

/// `IsGDComment` — the comment leader used by `IndentAmount`.
fn is_gd_comment(styler: &mut LexAccessor<'_>, pos: SciPosition, len: SciPosition) -> bool {
    len > 0 && styler.char_at(pos) == b'#'
}

/// `IsGDSingleQuoteStringState`.
fn is_gd_single_quote_string_state(st: i32) -> bool {
    st == SCE_GD_CHARACTER || st == SCE_GD_STRING
}

/// `IsGDTripleQuoteStringState`.
fn is_gd_triple_quote_string_state(st: i32) -> bool {
    st == SCE_GD_TRIPLE || st == SCE_GD_TRIPLEDOUBLE
}

/// `GetGDStringQuoteChar`.
fn get_gd_string_quote_char(st: i32) -> u8 {
    if st == SCE_GD_CHARACTER || st == SCE_GD_TRIPLE {
        b'\''
    } else if st == SCE_GD_STRING || st == SCE_GD_TRIPLEDOUBLE {
        b'"'
    } else {
        0
    }
}

/// `GetGDStringState` (accessor variant): return the state to use for the
/// string starting at `i`; `next_index` will be set to the first index
/// following the quote(s).
fn get_gd_string_state(
    styler: &mut LexAccessor<'_>,
    i: SciPosition,
    next_index: &mut usize,
) -> i32 {
    // The reference reads with SafeGetCharAt's default (' ') here.
    let ch = styler.safe_get_char_at(i, b' ');
    let ch_next = styler.safe_get_char_at(i + 1, b' ');

    if ch != b'"' && ch != b'\'' {
        *next_index = (i + 1) as usize;
        return SCE_GD_DEFAULT;
    }

    if ch == ch_next && ch == styler.safe_get_char_at(i + 2, b' ') {
        *next_index = (i + 3) as usize;

        if ch == b'"' {
            SCE_GD_TRIPLEDOUBLE
        } else {
            SCE_GD_TRIPLE
        }
    } else {
        *next_index = (i + 1) as usize;

        if ch == b'"' {
            SCE_GD_STRING
        } else {
            SCE_GD_CHARACTER
        }
    }
}

/// `GetGDStringState` (character variant).
fn get_gd_string_state_char(ch: i32) -> i32 {
    if ch != i32::from(b'"') && ch != i32::from(b'\'') {
        return SCE_GD_DEFAULT;
    }

    if ch == i32::from(b'"') {
        SCE_GD_STRING
    } else {
        SCE_GD_CHARACTER
    }
}

/// `IsAWordChar`.
fn is_a_word_char(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_');
    }

    if !unicode_identifiers {
        return false;
    }

    crate::character_category::is_xid_continue(ch)
}

/// `IsANodePathChar`.
fn is_a_node_path_char(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_alpha_numeric(ch)
            || ch == i32::from(b'_')
            || ch == i32::from(b'/')
            || ch == i32::from(b'%');
    }

    if !unicode_identifiers {
        return false;
    }

    crate::character_category::is_xid_continue(ch)
}

/// `IsAWordStart`.
fn is_a_word_start(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_upper_or_lower_case(ch) || ch == i32::from(b'_');
    }

    if !unicode_identifiers {
        return false;
    }

    crate::character_category::is_xid_start(ch)
}

/// `IsFirstNonWhitespace`.
fn is_first_non_whitespace(pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let line = styler.get_line(pos);
    let start_pos = styler.line_start(line);
    for i in start_pos..pos {
        let ch = styler.char_at(i);
        if !(ch == b' ' || ch == b'\t') {
            return false;
        }
    }
    true
}

/// Options used for LexerGDScript (`OptionsGDScript`).
#[derive(Default)]
#[allow(clippy::struct_field_names)]
struct OptionsGDScript {
    whinge_level: i32,
    base2or8_literals: bool,
    strings_over_newline: bool,
    keywords2_no_sub_identifiers: bool,
    fold: bool,
    fold_quotes: bool,
    fold_compact: bool,
    unicode_identifiers: bool,
}

impl OptionsGDScript {
    fn new() -> Self {
        Self {
            whinge_level: 0,
            base2or8_literals: true,
            strings_over_newline: false,
            keywords2_no_sub_identifiers: false,
            fold: false,
            fold_quotes: false,
            fold_compact: false,
            unicode_identifiers: true,
        }
    }
}

/// Word list descriptors (`gdscriptWordListDesc`).
const GDSCRIPT_WORD_LIST_DESC: [&str; 2] = ["Keywords", "Highlighted identifiers"];

fn make_option_set() -> OptionSet<OptionsGDScript> {
    let mut os = OptionSet::new();
    os.define_property_int(
        "lexer.gdscript.whinge.level",
        |o: &mut OptionsGDScript, v| set_option_value_int(&mut o.whinge_level, v),
        "For GDScript code, checks whether indenting is consistent. \
         The default, 0 turns off indentation checking, \
         1 checks whether each line is potentially inconsistent with the previous line, \
         2 checks whether any space characters occur before a tab character in the indentation, \
         3 checks whether any spaces are in the indentation, and \
         4 checks for any tab characters in the indentation. \
         1 is a good level to use.",
    );
    os.define_property_bool(
        "lexer.gdscript.literals.binary",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.base2or8_literals, v),
        "Set to 0 to not recognise binary and octal literals: 0b1011 0o712.",
    );
    os.define_property_bool(
        "lexer.gdscript.strings.over.newline",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.strings_over_newline, v),
        "Set to 1 to allow strings to span newline characters.",
    );
    os.define_property_bool(
        "lexer.gdscript.keywords2.no.sub.identifiers",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.keywords2_no_sub_identifiers, v),
        "When enabled, it will not style keywords2 items that are used as a sub-identifier. \
         Example: when set, will not highlight \"foo.open\" when \"open\" is a keywords2 item.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.gdscript.quotes",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.fold_quotes, v),
        "This option enables folding multi-line quoted strings when using the GDScript lexer.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "lexer.gdscript.unicode.identifiers",
        |o: &mut OptionsGDScript, v| set_option_value_bool(&mut o.unicode_identifiers, v),
        "Set to 0 to not recognise Unicode identifiers.",
    );
    os.define_word_list_sets(&GDSCRIPT_WORD_LIST_DESC);
    os
}

/// Styles that can be replaced with sub-styles (`styleSubable`).
const STYLE_SUBABLE: [u8; 1] = [SCE_GD_IDENTIFIER as u8];

/// Lexical classes (`lexicalClasses`).
const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer GDScript SCLEX_GDSCRIPT SCE_GD_:
    LexicalClass {
        value: 0,
        name: "SCE_GD_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: 1,
        name: "SCE_GD_COMMENTLINE",
        tags: "comment line",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_GD_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 3,
        name: "SCE_GD_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 4,
        name: "SCE_GD_CHARACTER",
        tags: "literal string",
        description: "Single quoted string",
    },
    LexicalClass {
        value: 5,
        name: "SCE_GD_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 6,
        name: "SCE_GD_TRIPLE",
        tags: "literal string",
        description: "Triple quotes",
    },
    LexicalClass {
        value: 7,
        name: "SCE_GD_TRIPLEDOUBLE",
        tags: "literal string",
        description: "Triple double quotes",
    },
    LexicalClass {
        value: 8,
        name: "SCE_GD_CLASSNAME",
        tags: "identifier",
        description: "Class name definition",
    },
    LexicalClass {
        value: 9,
        name: "SCE_GD_FUNCNAME",
        tags: "identifier",
        description: "Function or method name definition",
    },
    LexicalClass {
        value: 10,
        name: "SCE_GD_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    LexicalClass {
        value: 11,
        name: "SCE_GD_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    LexicalClass {
        value: 12,
        name: "SCE_GD_COMMENTBLOCK",
        tags: "comment",
        description: "Comment-blocks",
    },
    LexicalClass {
        value: 13,
        name: "SCE_GD_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    LexicalClass {
        value: 14,
        name: "SCE_GD_WORD2",
        tags: "identifier",
        description: "Highlighted identifiers",
    },
    LexicalClass {
        value: 15,
        name: "SCE_GD_ANNOTATION",
        tags: "annotation",
        description: "Annotations",
    },
    LexicalClass {
        value: 16,
        name: "SCE_GD_NODEPATH",
        tags: "path",
        description: "Node path",
    },
];

/// The GDScript lexer (`LexerGDScript`).
pub struct LexerGDScript {
    keywords: WordList,
    keywords2: WordList,
    options: OptionsGDScript,
    option_set: OptionSet<OptionsGDScript>,
    sub_styles: SubStyles,
}

impl Default for LexerGDScript {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerGDScript {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            options: OptionsGDScript::new(),
            option_set: make_option_set(),
            sub_styles: SubStyles::new(
                &[i32::from(STYLE_SUBABLE[0])],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
        }
    }

    /// `LexerGDScript::ProcessLineEnd`.
    fn process_line_end(&mut self, sc: &mut StyleContext<'_>, in_continued_string: &mut bool) {
        if sc.state == SCE_GD_DEFAULT || is_gd_triple_quote_string_state(sc.state) {
            // Perform colourisation of white space and triple quoted strings at end of
            // each line to allow tab marking to work inside white space and triple
            // quoted strings
            let state = sc.state;
            sc.set_state(state);
        }

        if is_gd_single_quote_string_state(sc.state) {
            if *in_continued_string || self.options.strings_over_newline {
                *in_continued_string = false;
            } else {
                sc.change_state(SCE_GD_STRINGEOL);
                sc.forward_set_state(SCE_GD_DEFAULT);
            }
        }
    }
}

impl Lexer5 for LexerGDScript {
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
        let word_list_n = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.keywords2),
            _ => None,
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
        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as SciPosition + length;

        // Backtrack to previous line in case need to fix its tab whinging
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut start_pos = start_pos as SciPosition;
        let mut init_style = init_style;
        if start_pos > 0 {
            if line_current > 0 {
                line_current -= 1;
                // Look for backslash-continued lines
                while line_current > 0 {
                    let eol_pos = styler.line_start(line_current) - 1;
                    let eol_style = styler.style_index_at(eol_pos);
                    if crate::AnyOf!(eol_style, SCE_GD_STRING, SCE_GD_CHARACTER, SCE_GD_STRINGEOL) {
                        line_current -= 1;
                    } else {
                        break;
                    }
                }
                start_pos = styler.line_start(line_current);
            }
            init_style = if start_pos == 0 {
                SCE_GD_DEFAULT
            } else {
                styler.style_index_at(start_pos - 1)
            };
        }

        init_style &= 31;
        if init_style == SCE_GD_STRINGEOL {
            init_style = SCE_GD_DEFAULT;
        }

        let mut kw_last = KwType::Other;
        let mut space_flags = 0;
        let _ = styler.indent_amount(line_current, &mut space_flags, Some(&is_gd_comment));
        let mut base_n_number = false;

        let unicode_identifiers = self.options.unicode_identifiers;

        let mut sc = StyleContext::new(start_pos as usize, end_pos - start_pos, init_style, styler);

        let mut indent_good = true;
        let mut start_indicator = sc.current_pos as SciPosition;
        let mut in_continued_string = false;
        let mut percent_is_node_path = false;
        let mut node_path_string_state = SCE_GD_DEFAULT;

        while sc.more() {
            if sc.at_line_start {
                let _ =
                    sc.styler
                        .indent_amount(line_current, &mut space_flags, Some(&is_gd_comment));
                indent_good = true;
                if self.options.whinge_level == 1 {
                    indent_good = (space_flags & ws::INCONSISTENT) == 0;
                } else if self.options.whinge_level == 2 {
                    indent_good = (space_flags & ws::SPACE_TAB) == 0;
                } else if self.options.whinge_level == 3 {
                    indent_good = (space_flags & ws::SPACE) == 0;
                } else if self.options.whinge_level == 4 {
                    indent_good = (space_flags & ws::TAB) == 0;
                }
                if !indent_good {
                    sc.styler.indicator_fill(
                        start_indicator,
                        sc.current_pos as SciPosition,
                        INDICATOR_WHITESPACE,
                        0,
                    );
                    start_indicator = sc.current_pos as SciPosition;
                }
            }

            if sc.at_line_end {
                percent_is_node_path = false;
                self.process_line_end(&mut sc, &mut in_continued_string);
                line_current += 1;
                if !sc.more() {
                    break;
                }
            }

            let mut need_eol_check = false;

            if sc.state == SCE_GD_OPERATOR {
                kw_last = KwType::Other;
                sc.set_state(SCE_GD_DEFAULT);
            } else if sc.state == SCE_GD_NUMBER {
                if !is_a_word_char(sc.ch, false)
                    && !(!base_n_number
                        && ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))))
                {
                    sc.set_state(SCE_GD_DEFAULT);
                }
            } else if sc.state == SCE_GD_IDENTIFIER {
                if (sc.ch == i32::from(b'.')) || (!is_a_word_char(sc.ch, unicode_identifiers)) {
                    let mut identifier = vec![0u8; 100];
                    sc.get_current(&mut identifier);
                    let identifier = &identifier[..identifier
                        .iter()
                        .position(|b| *b == 0)
                        .unwrap_or(identifier.len())];
                    let identifier_str = String::from_utf8_lossy(identifier).to_string();
                    let mut style = SCE_GD_IDENTIFIER;
                    if self.keywords.in_list(identifier) {
                        style = SCE_GD_WORD;
                    } else if kw_last == KwType::Class {
                        style = SCE_GD_CLASSNAME;
                    } else if kw_last == KwType::Def {
                        style = SCE_GD_FUNCNAME;
                    } else if self.keywords2.in_list(identifier) {
                        if self.options.keywords2_no_sub_identifiers {
                            // We don't want to highlight keywords2
                            // that are used as a sub-identifier,
                            // i.e. not open in "foo.open".
                            let pos = sc.styler.get_start_segment() as SciPosition - 1;
                            if pos < 0 || sc.styler.safe_get_char_at(pos, 0) != b'.' {
                                style = SCE_GD_WORD2;
                            }
                        } else {
                            style = SCE_GD_WORD2;
                        }
                    } else {
                        let sub_style = self
                            .sub_styles
                            .classifier(i32::from(STYLE_SUBABLE[0]))
                            .value_for(identifier_str.as_bytes());
                        if sub_style >= 0 {
                            style = sub_style;
                        }
                    }
                    sc.change_state(style);
                    sc.set_state(SCE_GD_DEFAULT);
                    if style == SCE_GD_WORD {
                        if identifier_str == "class" {
                            kw_last = KwType::Class;
                        } else if identifier_str == "func" {
                            kw_last = KwType::Def;
                        } else if identifier_str == "extends" {
                            kw_last = KwType::Extends;
                        } else {
                            kw_last = KwType::Other;
                        }
                    } else {
                        kw_last = KwType::Other;
                    }
                }
            } else if (sc.state == SCE_GD_COMMENTLINE) || (sc.state == SCE_GD_COMMENTBLOCK) {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_GD_DEFAULT);
                }
            } else if sc.state == SCE_GD_ANNOTATION {
                if !is_a_word_start(sc.ch, unicode_identifiers) {
                    sc.set_state(SCE_GD_DEFAULT);
                }
            } else if sc.state == SCE_GD_NODEPATH {
                if node_path_string_state != SCE_GD_DEFAULT {
                    if sc.ch == i32::from(get_gd_string_quote_char(node_path_string_state)) {
                        node_path_string_state = SCE_GD_DEFAULT;
                    }
                } else if is_gd_string_start(sc.ch) {
                    node_path_string_state = get_gd_string_state_char(sc.ch);
                } else if !is_a_node_path_char(sc.ch, unicode_identifiers) {
                    sc.set_state(SCE_GD_DEFAULT);
                }
            } else if is_gd_single_quote_string_state(sc.state) {
                if sc.ch == i32::from(b'\\') {
                    if (sc.ch_next == i32::from(b'\r'))
                        && (sc.get_relative(2, b'\0') == i32::from(b'\n'))
                    {
                        sc.forward();
                    }
                    if sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r') {
                        in_continued_string = true;
                    } else {
                        // Don't roll over the newline.
                        sc.forward();
                    }
                } else if sc.ch == i32::from(get_gd_string_quote_char(sc.state)) {
                    sc.forward_set_state(SCE_GD_DEFAULT);
                    need_eol_check = true;
                }
            } else if sc.state == SCE_GD_TRIPLE {
                if sc.ch == i32::from(b'\\') {
                    sc.forward();
                } else if sc.matches(b"'''") {
                    sc.forward();
                    sc.forward();
                    sc.forward_set_state(SCE_GD_DEFAULT);
                    need_eol_check = true;
                }
            } else if sc.state == SCE_GD_TRIPLEDOUBLE {
                if sc.ch == i32::from(b'\\') {
                    sc.forward();
                } else if sc.matches(b"\"\"\"") {
                    sc.forward();
                    sc.forward();
                    sc.forward_set_state(SCE_GD_DEFAULT);
                    need_eol_check = true;
                }
            }

            if !indent_good && !is_a_space_or_tab(sc.ch) {
                sc.styler.indicator_fill(
                    start_indicator,
                    sc.current_pos as SciPosition,
                    INDICATOR_WHITESPACE,
                    1,
                );
                start_indicator = sc.current_pos as SciPosition;
                indent_good = true;
            }

            // State exit code may have moved on to end of line
            if need_eol_check && sc.at_line_end {
                self.process_line_end(&mut sc, &mut in_continued_string);
                line_current += 1;
                let _ =
                    sc.styler
                        .indent_amount(line_current, &mut space_flags, Some(&is_gd_comment));
                if !sc.more() {
                    break;
                }
            }

            // Check for a new state starting character
            if sc.state == SCE_GD_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X'))
                    {
                        base_n_number = true;
                        sc.set_state(SCE_GD_NUMBER);
                    } else if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'o')
                            || sc.ch_next == i32::from(b'O')
                            || sc.ch_next == i32::from(b'b')
                            || sc.ch_next == i32::from(b'B'))
                    {
                        if self.options.base2or8_literals {
                            base_n_number = true;
                            sc.set_state(SCE_GD_NUMBER);
                        } else {
                            sc.set_state(SCE_GD_NUMBER);
                            sc.forward_set_state(SCE_GD_IDENTIFIER);
                        }
                    } else {
                        base_n_number = false;
                        sc.set_state(SCE_GD_NUMBER);
                    }
                } else if (sc.ch == i32::from(b'$'))
                    || (sc.ch == i32::from(b'%')
                        && (percent_is_node_path || {
                            let current_pos = sc.current_pos as SciPosition;
                            is_first_non_whitespace(current_pos, &mut sc.styler)
                        }))
                {
                    percent_is_node_path = false;
                    sc.set_state(SCE_GD_NODEPATH);
                } else if isoperator(sc.ch) || sc.ch == i32::from(b'`') {
                    percent_is_node_path = !((sc.ch == i32::from(b')'))
                        || (sc.ch == i32::from(b']'))
                        || (sc.ch == i32::from(b'}')));
                    sc.set_state(SCE_GD_OPERATOR);
                } else if sc.ch == i32::from(b'#') {
                    let state = if sc.ch_next == i32::from(b'#') {
                        SCE_GD_COMMENTBLOCK
                    } else {
                        SCE_GD_COMMENTLINE
                    };
                    sc.set_state(state);
                } else if sc.ch == i32::from(b'@') {
                    let is_first = {
                        let current_pos = sc.current_pos as SciPosition;
                        is_first_non_whitespace(current_pos, &mut sc.styler)
                    };
                    if is_first {
                        sc.set_state(SCE_GD_ANNOTATION);
                    } else {
                        sc.set_state(SCE_GD_OPERATOR);
                    }
                } else if is_gd_string_start(sc.ch) {
                    let mut next_index = 0usize;
                    let state = {
                        let current_pos = sc.current_pos as SciPosition;
                        get_gd_string_state(&mut sc.styler, current_pos, &mut next_index)
                    };
                    sc.set_state(state);
                    while next_index > sc.current_pos + 1 && sc.more() {
                        sc.forward();
                    }
                } else if is_a_word_start(sc.ch, unicode_identifiers) {
                    sc.set_state(SCE_GD_IDENTIFIER);
                }
            }
            sc.forward();
        }
        sc.styler.indicator_fill(
            start_indicator,
            sc.current_pos as SciPosition,
            INDICATOR_WHITESPACE,
            0,
        );
        sc.complete();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let max_pos = start_pos as SciPosition + length;
        // Requested last line
        let max_lines = if max_pos == styler.length() {
            styler.get_line(max_pos)
        } else {
            styler.get_line(max_pos - 1)
        };
        // Available last line
        let doc_lines = styler.get_line(styler.length());

        // Backtrack to previous non-blank line so we can determine indent level
        // for any white space lines (needed esp. within triple quoted strings)
        // and so we can fix any preceding fold level (which is why we go back
        // at least one line in all cases)
        let mut space_flags = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut indent_current = styler.indent_amount(line_current, &mut space_flags, None);
        while line_current > 0 {
            line_current -= 1;
            indent_current = styler.indent_amount(line_current, &mut space_flags, None);
            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0
                && !is_comment_line(line_current, &mut styler)
                && !is_quote_line(line_current, &mut styler)
            {
                break;
            }
        }
        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;

        // Set up initial loop state
        let start_pos = styler.line_start(line_current);
        let mut prev_state = SCE_GD_DEFAULT & 31;
        if line_current >= 1 {
            prev_state = styler.style_index_at(start_pos - 1) & 31;
        }
        let mut prev_quote =
            self.options.fold_quotes && is_gd_triple_quote_string_state(prev_state);

        // Process all characters to end of requested range or end of any triple quote
        // that hangs over the end of the range.  Cap processing in all cases
        // to end of document (in case of unclosed quote at end).
        while (line_current <= doc_lines) && ((line_current <= max_lines) || prev_quote) {
            // Gather info
            let mut lev = indent_current;
            let mut line_next = line_current + 1;
            let mut indent_next = indent_current;
            let mut quote = false;
            if line_next <= doc_lines {
                // Information about next line is only available if not at end of document
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
                let look_at_pos = if styler.line_start(line_next) == styler.length() {
                    styler.length() - 1
                } else {
                    styler.line_start(line_next)
                };
                let style = styler.style_index_at(look_at_pos) & 31;
                quote = self.options.fold_quotes && is_gd_triple_quote_string_state(style);
            }
            let quote_start = quote && !prev_quote;
            let quote_continue = quote && prev_quote;
            if !quote || !prev_quote {
                indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;
            }
            if quote {
                indent_next = indent_current_level;
            }
            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            if quote_start {
                // Place fold point at start of triple quoted string
                lev |= SC_FOLDLEVELHEADERFLAG;
            } else if quote_continue || prev_quote {
                // Add level to rest of lines in the string
                lev += 1;
            }

            // Skip past any blank lines for next indent level info; we skip also
            // comments (all comments, not just those starting in column 0)
            // which effectively folds them into surrounding code rather
            // than screwing up folding.  If comments end file, use the min
            // comment indent as the level after

            let mut min_comment_level = indent_current_level;
            while !quote
                && (line_next < doc_lines)
                && ((indent_next & SC_FOLDLEVELWHITEFLAG) != 0
                    || is_comment_line(line_next, &mut styler))
            {
                if is_comment_line(line_next, &mut styler) && indent_next < min_comment_level {
                    min_comment_level = indent_next;
                }

                line_next += 1;
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }

            let level_after_comments = if line_next < doc_lines {
                indent_next & SC_FOLDLEVELNUMBERMASK
            } else {
                min_comment_level
            };
            let level_before_comments = indent_current_level.max(level_after_comments);

            // Now set all the indent levels on the lines we skipped
            // Do this from end to start.  Once we encounter one line
            // which is indented more than the line after the end of
            // the comment-block, use the level of the block before

            let mut skip_line = line_next;
            let mut skip_level = level_after_comments;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = styler.indent_amount(skip_line, &mut space_flags, None);

                if self.options.fold_compact {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments {
                        skip_level = level_before_comments;
                    }

                    let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;

                    styler.set_level(skip_line, skip_level | white_flag);
                } else {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments
                        && (skip_line_indent & SC_FOLDLEVELWHITEFLAG) == 0
                        && !is_comment_line(skip_line, &mut styler)
                    {
                        skip_level = level_before_comments;
                    }

                    styler.set_level(skip_line, skip_level);
                }
            }

            // Set fold header on non-quote line
            if !quote && (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            // Keep track of triple quote state of previous line
            prev_quote = quote;

            // Set fold level for this line and move to next line
            styler.set_level(
                line_current,
                if self.options.fold_compact {
                    lev
                } else {
                    lev & !SC_FOLDLEVELWHITEFLAG
                },
            );
            indent_current = indent_next;
            line_current = line_next;
        }

        // NOTE: Cannot set level of last line here because indentCurrent doesn't have
        // header flag set; the loop above is crafted to take care of this case!
    }

    fn private_call(&mut self, _operation: i32, _pointer: usize) -> usize {
        0
    }

    fn line_end_types_supported(&mut self) -> i32 {
        SC_LINE_END_TYPE_UNICODE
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
        // The reference returns the plain base style, preserving nothing else.
        self.sub_styles.base_style(sub_style)
    }

    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        style
    }

    fn free_sub_styles(&mut self) {
        self.sub_styles.free();
    }

    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.sub_styles.set_identifiers(style, identifiers, false);
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        0
    }

    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        STYLE_SUBABLE.to_vec()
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
        "gdscript".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_GDSCRIPT
    }
}

/// `IsCommentLine`.
fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        if ch == b'#' {
            return true;
        } else if ch != b' ' && ch != b'\t' {
            return false;
        }
    }
    false
}

/// `IsQuoteLine`.
fn is_quote_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let style = styler.style_index_at(styler.line_start(line)) & 31;
    is_gd_triple_quote_string_state(style)
}

/// Module descriptor for the `gdscript` lexer.
pub static LM_GDSCRIPT: LexerModule = LexerModule {
    language: SCLEX_GDSCRIPT,
    language_name: "gdscript",
    word_list_descriptions: Some(&GDSCRIPT_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerGDScript::new()),
};
