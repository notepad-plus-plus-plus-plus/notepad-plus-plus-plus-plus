//! Lexer for Python.
//!
//! Port of Lexilla's `lexers/LexPython.cxx`. Supports f-strings/t-strings
//! (PEP 498 / PEP 701 lexing), unicode identifiers via XID tables, Cython
//! keywords, and the indentation-aware folder.
// Structure parity note: these modules are ports of the C++ reference
// implementations. Their branch nesting mirrors the upstream code so that
// behavioural review and future upstream diffs stay straightforward, so the
// structure-only clippy lints below are consciously allowed here rather
// than rewriting the control flow.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use std::collections::BTreeMap;

use crate::AnyOf;
use crate::character_category::{is_xid_continue, is_xid_start};
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, is_upper_or_lower_case, isoperator,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool, set_option_value_int};
use crate::style_context::StyleContext;
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

/* Notes on f-strings: f-strings are strings prefixed with f (e.g. f'') that may
   have arbitrary expressions in {}.  The tokens in the expressions are lexed as
   if they were outside of any string.  Expressions may contain { and }
   characters as long as there is a closing } for every {, may be 2+ lines in a
   triple quoted string, and may have a formatting specifier following a ! or :,
   but both ! and : are valid inside of a bracketed expression and != is a valid
   expression token even outside of a bracketed expression.

   When in an f-string expression, the lexer keeps track of the state value of
   the f-string and the nesting count for the expression (# of [, (, { seen - # of
   }, ), ] seen).  f-strings may be nested (e.g. f'{ a + f"{1+2}"') so a stack of
   states and nesting counts is kept.  If a f-string expression continues beyond
   the end of a line, this stack is saved in a map that maps a line number to
   the stack at the end of that line.

   The PEP for f-strings is at https://www.python.org/dev/peps/pep-0498/
*/
/* t-strings are lexed identically to f-strings and use the stack of state
   values and the lexer states for f-strings
*/

/// State and nesting count of one open f-string expression.
#[derive(Debug, Clone, Copy)]
struct SingleFStringExpState {
    state: i32,
    nesting_count: i32,
}

/// kwCDef, kwCTypeName only used for Cython.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum KwType {
    Other,
    Class,
    Def,
    Import,
    CDef,
    CTypeName,
    CPDef,
}

/// Bit flags for allowed string literal prefixes.
#[derive(Debug, Clone, Copy)]
pub struct LiteralsAllowed(u8);

impl LiteralsAllowed {
    /// No prefixes allowed.
    pub const NONE: Self = Self(0);
    /// `u` prefix allowed.
    pub const U: Self = Self(1);
    /// `b` prefix allowed.
    pub const B: Self = Self(2);
    /// `f` prefix allowed.
    pub const F: Self = Self(4);
    /// `t` prefix allowed.
    pub const T: Self = Self(8);

    fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) != 0
    }

    fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

const INDICATOR_WHITESPACE: i32 = 1;

fn is_py_comment(styler: &mut LexAccessor<'_>, pos: SciPosition, len: SciPosition) -> bool {
    len > 0 && styler.char_at(pos) == b'#'
}

fn is_py_string_type_char(ch: i32, allowed: LiteralsAllowed) -> bool {
    (allowed.contains(LiteralsAllowed::B) && AnyOf!(ch, i32::from(b'b'), i32::from(b'B')))
        || (allowed.contains(LiteralsAllowed::U) && AnyOf!(ch, i32::from(b'u'), i32::from(b'U')))
        || (allowed.contains(LiteralsAllowed::F) && AnyOf!(ch, i32::from(b'f'), i32::from(b'F')))
        || (allowed.contains(LiteralsAllowed::T) && AnyOf!(ch, i32::from(b't'), i32::from(b'T')))
}

fn is_quote(ch: i32) -> bool {
    AnyOf!(ch, i32::from(b'"'), i32::from(b'\''))
}

fn is_raw_prefix(ch: i32) -> bool {
    AnyOf!(ch, i32::from(b'r'), i32::from(b'R'))
}

fn is_py_string_start(ch: i32, ch_next: i32, ch_next2: i32, allowed: LiteralsAllowed) -> bool {
    // To cover both python2 and python3 lex character prefixes as --
    // ur'' is a string, but ru'' is not
    // fr'', rf'', br'', rb'', tr'', rt'' are all strings
    if is_quote(ch) {
        return true;
    }
    if is_py_string_type_char(ch, allowed) {
        if is_quote(ch_next) {
            return true;
        }
        if is_raw_prefix(ch_next) && is_quote(ch_next2) {
            return true;
        }
    }
    if is_raw_prefix(ch) {
        if is_quote(ch_next) {
            return true;
        }
        if is_py_string_type_char(ch_next, allowed)
            && !AnyOf!(ch_next, i32::from(b'u'), i32::from(b'U'))
            && is_quote(ch_next2)
        {
            return true;
        }
    }
    false
}

fn is_py_fstring_state(st: i32) -> bool {
    AnyOf!(
        st,
        SCE_P_FCHARACTER,
        SCE_P_FSTRING,
        SCE_P_FTRIPLE,
        SCE_P_FTRIPLEDOUBLE,
    )
}

fn is_py_single_quote_string_state(st: i32) -> bool {
    AnyOf!(
        st,
        SCE_P_CHARACTER,
        SCE_P_STRING,
        SCE_P_FCHARACTER,
        SCE_P_FSTRING,
    )
}

fn is_py_triple_quote_string_state(st: i32) -> bool {
    AnyOf!(
        st,
        SCE_P_TRIPLE,
        SCE_P_TRIPLEDOUBLE,
        SCE_P_FTRIPLE,
        SCE_P_FTRIPLEDOUBLE
    )
}

fn get_py_string_quote_char(st: i32) -> u8 {
    if AnyOf!(
        st,
        SCE_P_CHARACTER,
        SCE_P_FCHARACTER,
        SCE_P_TRIPLE,
        SCE_P_FTRIPLE
    ) {
        b'\''
    } else if AnyOf!(
        st,
        SCE_P_STRING,
        SCE_P_FSTRING,
        SCE_P_TRIPLEDOUBLE,
        SCE_P_FTRIPLEDOUBLE
    ) {
        b'"'
    } else {
        0
    }
}

/// Return the state to use for the string starting at `i`; `next_index` will
/// be set to the first index following the quote(s) (`GetPyStringState`).
fn get_py_string_state(
    styler: &mut LexAccessor<'_>,
    mut i: SciPosition,
    next_index: &mut usize,
    allowed: LiteralsAllowed,
) -> i32 {
    let mut ch = styler.safe_get_char_at(i, b'\0');
    let mut ch_next = styler.safe_get_char_at(i + 1, b'\0');
    let mut is_fstring = false;

    // Advance beyond r, a type char, or both (in either order)
    // Note that this depends on IsPyStringStart to enforce ru'' not being a string
    if is_raw_prefix(i32::from(ch)) {
        i += 1;
        if is_py_string_type_char(i32::from(ch_next), allowed) {
            if AnyOf!(
                i32::from(ch_next),
                i32::from(b'f'),
                i32::from(b'F'),
                i32::from(b't'),
                i32::from(b'T'),
            ) {
                is_fstring = true;
            }
            i += 1;
        }
        ch = styler.safe_get_char_at(i, b'\0');
        ch_next = styler.safe_get_char_at(i + 1, b'\0');
    } else if is_py_string_type_char(i32::from(ch), allowed) {
        if AnyOf!(
            i32::from(ch),
            i32::from(b'f'),
            i32::from(b'F'),
            i32::from(b't'),
            i32::from(b'T')
        ) {
            is_fstring = true;
        }
        if is_raw_prefix(i32::from(ch_next)) {
            i += 2;
        } else {
            i += 1;
        }
        ch = styler.safe_get_char_at(i, b'\0');
        ch_next = styler.safe_get_char_at(i + 1, b'\0');
    }

    // ch and i will be the first quote
    if !is_quote(i32::from(ch)) {
        *next_index = (i + 1) as usize;
        return SCE_P_DEFAULT;
    }

    if ch == ch_next && ch == styler.safe_get_char_at(i + 2, b'\0') {
        *next_index = (i + 3) as usize;

        if ch == b'"' {
            if is_fstring {
                SCE_P_FTRIPLEDOUBLE
            } else {
                SCE_P_TRIPLEDOUBLE
            }
        } else if is_fstring {
            SCE_P_FTRIPLE
        } else {
            SCE_P_TRIPLE
        }
    } else {
        *next_index = (i + 1) as usize;

        if ch == b'"' {
            if is_fstring {
                SCE_P_FSTRING
            } else {
                SCE_P_STRING
            }
        } else if is_fstring {
            SCE_P_FCHARACTER
        } else {
            SCE_P_CHARACTER
        }
    }
}

fn is_a_word_char(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_alpha_numeric(ch) || ch == i32::from(b'.') || ch == i32::from(b'_');
    }
    if !unicode_identifiers {
        return false;
    }
    // Python uses the XID_Continue set from Unicode data
    is_xid_continue(ch)
}

fn is_a_word_start(ch: i32, unicode_identifiers: bool) -> bool {
    if crate::character_set::is_ascii_char(ch) {
        return is_upper_or_lower_case(ch) || ch == i32::from(b'_');
    }
    if !unicode_identifiers {
        return false;
    }
    // Python uses the XID_Start set from Unicode data
    is_xid_start(ch)
}

fn is_first_non_whitespace(pos: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let line = styler.get_line(pos);
    let start_pos = styler.line_start(line);
    for i in start_pos..pos {
        let ch = styler.char_at(i);
        if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
    }
    true
}

fn get_next_non_whitespace_char(
    styler: &mut LexAccessor<'_>,
    mut pos: usize,
    max_pos: usize,
    char_pos_ptr: Option<&mut usize>,
) -> u8 {
    while pos < max_pos {
        let ch = styler.safe_get_char_at(pos as isize, 0);
        if !AnyOf!(
            i32::from(ch),
            i32::from(b' '),
            i32::from(b'\t'),
            i32::from(b'\n'),
            i32::from(b'\r')
        ) {
            if let Some(ptr) = char_pos_ptr {
                *ptr = pos;
            }
            return ch;
        }
        pos += 1;
    }
    0
}

/// Returns whether symbol is "match" or "case" and it is an identifier &
/// not a keyword. Does not require the line to end with ':' so "match\n"
/// and "match (x)\n" return false because match could be a keyword once
/// more text is added.
fn is_match_or_case_identifier(
    sc_current_pos: usize,
    sc_line_end: SciPosition,
    symbol: &[u8],
    styler: &mut LexAccessor<'_>,
) -> bool {
    if symbol != b"match" && symbol != b"case" {
        return false;
    }

    if !is_first_non_whitespace(
        sc_current_pos as SciPosition - symbol.len() as SciPosition,
        styler,
    ) {
        return true;
    }

    // The match keyword can be followed by an expression; the case keyword
    // is a bit more restrictive but not much. Here, we look for the next
    // char and return false if the char cannot start an expression; for '.'
    // we look at the following char to see if it's a digit because .1 is a
    // number
    let mut next_char_pos = 0usize;
    let next_char = get_next_non_whitespace_char(
        styler,
        sc_current_pos,
        sc_line_end.max(0) as usize,
        Some(&mut next_char_pos),
    );
    if next_char == b'=' || next_char == b'#' {
        return true;
    }
    if next_char == b'.' && next_char_pos >= sc_current_pos {
        let following_char = get_next_non_whitespace_char(
            styler,
            next_char_pos + 1,
            sc_line_end.max(0) as usize,
            None,
        );
        if !is_a_digit(i32::from(following_char)) {
            return true;
        }
    }

    false
}

#[derive(Default)]
#[allow(clippy::struct_field_names)]
struct OptionsPython {
    whinge_level: i32,
    base2or8_literals: bool,
    strings_u: bool,
    strings_b: bool,
    strings_f: bool,
    strings_t: bool,
    strings_over_newline: bool,
    keywords2_no_sub_identifiers: bool,
    fold: bool,
    fold_quotes: bool,
    fold_compact: bool,
    unicode_identifiers: bool,
    identifier_attributes: i32,
    decorator_attributes: i32,
    pep701_strings_f: bool,
}

impl OptionsPython {
    fn new() -> Self {
        Self {
            whinge_level: 0,
            base2or8_literals: true,
            strings_u: true,
            strings_b: true,
            strings_f: true,
            strings_t: true,
            strings_over_newline: false,
            keywords2_no_sub_identifiers: false,
            fold: false,
            fold_quotes: false,
            fold_compact: false,
            unicode_identifiers: true,
            identifier_attributes: 0,
            decorator_attributes: 0,
            pep701_strings_f: true,
        }
    }

    fn allowed_literals(&self) -> LiteralsAllowed {
        let mut allowed = if self.strings_u {
            LiteralsAllowed::U
        } else {
            LiteralsAllowed::NONE
        };
        if self.strings_b {
            allowed = allowed.union(LiteralsAllowed::B);
        }
        if self.strings_f {
            allowed = allowed.union(LiteralsAllowed::F);
        }
        if self.strings_t {
            allowed = allowed.union(LiteralsAllowed::T);
        }
        allowed
    }
}

const PYTHON_WORD_LIST_DESC: [&str; 2] = ["Keywords", "Highlighted identifiers"];

fn make_option_set() -> OptionSet<OptionsPython> {
    let mut os = OptionSet::new();
    os.define_property_int(
        "tab.timmy.whinge.level",
        |o: &mut OptionsPython, v| set_option_value_int(&mut o.whinge_level, v),
        "For Python code, checks whether indenting is consistent. \
         The default, 0 turns off indentation checking, \
         1 checks whether each line is potentially inconsistent with the previous line, \
         2 checks whether any space characters occur before a tab character in the indentation, \
         3 checks whether any spaces are in the indentation, and \
         4 checks for any tab characters in the indentation. \
         1 is a good level to use.",
    );
    os.define_property_bool(
        "lexer.python.literals.binary",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.base2or8_literals, v),
        "Set to 0 to not recognise Python 3 binary and octal literals: 0b1011 0o712.",
    );
    os.define_property_bool(
        "lexer.python.strings.u",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.strings_u, v),
        "Set to 0 to not recognise Python Unicode literals u\"x\" as used before Python 3.",
    );
    os.define_property_bool(
        "lexer.python.strings.b",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.strings_b, v),
        "Set to 0 to not recognise Python 3 bytes literals b\"x\".",
    );
    os.define_property_bool(
        "lexer.python.strings.f",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.strings_f, v),
        "Set to 0 to not recognise Python 3.6 f-string literals f\"var={var}\".",
    );
    os.define_property_bool(
        "lexer.python.strings.f.pep.701",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.pep701_strings_f, v),
        "Set to 0 to use pre-PEP 701 / Python 3.12 f-string lexing.",
    );
    os.define_property_bool(
        "lexer.python.strings.t",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.strings_t, v),
        "Set to 0 to not recognise Python 3.14 t-string literals t\"var={var}\".",
    );
    os.define_property_bool(
        "lexer.python.strings.over.newline",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.strings_over_newline, v),
        "Set to 1 to allow strings to span newline characters.",
    );
    os.define_property_bool(
        "lexer.python.keywords2.no.sub.identifiers",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.keywords2_no_sub_identifiers, v),
        "When enabled, it will not style keywords2 items that are used as a sub-identifier. \
         Example: when set, will not highlight \"foo.open\" when \"open\" is a keywords2 item.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.quotes.python",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.fold_quotes, v),
        "This option enables folding multi-line quoted strings when using the Python lexer.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "lexer.python.unicode.identifiers",
        |o: &mut OptionsPython, v| set_option_value_bool(&mut o.unicode_identifiers, v),
        "Set to 0 to not recognise Python 3 Unicode identifiers.",
    );
    os.define_property_int(
        "lexer.python.identifier.attributes",
        |o: &mut OptionsPython, v| set_option_value_int(&mut o.identifier_attributes, v),
        "Set to 1 to recognise Python identifier attributes.",
    );
    os.define_property_int(
        "lexer.python.decorator.attributes",
        |o: &mut OptionsPython, v| set_option_value_int(&mut o.decorator_attributes, v),
        "Set to 1 to recognise Python decorator attributes.",
    );
    os.define_word_list_sets(&PYTHON_WORD_LIST_DESC);
    os
}

const STYLE_SUBABLE: [u8; 1] = [SCE_P_IDENTIFIER as u8];

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer Python SCLEX_PYTHON SCE_P_:
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_P_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_P_COMMENTLINE",
        tags: "comment line",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_P_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_P_STRING",
        tags: "literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_P_CHARACTER",
        tags: "literal string",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_P_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_P_TRIPLE",
        tags: "literal string",
        description: "Triple quotes",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_P_TRIPLEDOUBLE",
        tags: "literal string",
        description: "Triple double quotes",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_P_CLASSNAME",
        tags: "identifier",
        description: "Class name definition",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_P_DEFNAME",
        tags: "identifier",
        description: "Function or method name definition",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_P_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_P_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_P_COMMENTBLOCK",
        tags: "comment",
        description: "Comment-blocks",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_P_STRINGEOL",
        tags: "error literal string",
        description: "End of line where string is not closed",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_P_WORD2",
        tags: "identifier",
        description: "Highlighted identifiers",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_P_DECORATOR",
        tags: "preprocessor",
        description: "Decorators",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_P_FSTRING",
        tags: "literal string interpolated",
        description: "F-String",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_P_FCHARACTER",
        tags: "literal string interpolated",
        description: "Single quoted f-string",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_P_FTRIPLE",
        tags: "literal string interpolated",
        description: "Triple quoted f-string",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_P_FTRIPLEDOUBLE",
        tags: "literal string interpolated",
        description: "Triple double quoted f-string",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_P_ATTRIBUTE",
        tags: "identifier",
        description: "Attribute of identifier",
    },
];

/// The Python lexer (`LexerPython`).
pub struct LexerPython {
    keywords: WordList,
    keywords2: WordList,
    options: OptionsPython,
    option_set: OptionSet<OptionsPython>,
    sub_styles: SubStyles,
    ftriple_state_at_eol: BTreeMap<SciPosition, Vec<SingleFStringExpState>>,
}

impl Default for LexerPython {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPython {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            options: OptionsPython::new(),
            option_set: make_option_set(),
            sub_styles: SubStyles::new(
                &[i32::from(STYLE_SUBABLE[0])],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
            ftriple_state_at_eol: BTreeMap::new(),
        }
    }

    fn process_line_end(
        &mut self,
        sc: &mut StyleContext<'_>,
        fstring_state_stack: &mut Vec<SingleFStringExpState>,
        current_fstring_exp: &mut Option<usize>,
        in_continued_string: &mut bool,
    ) {
        // Before pep 701 single quote f-strings could not continue to a 2nd+ line
        // Post pep 701, they can continue both with a trailing \ and if a { field
        // is not ended with a }
        if !self.options.pep701_strings_f {
            let mut deepest_single_state_index: Option<usize> = None;

            // Find the deepest single quote state because that string will end; no \ continuation in f-string
            for (i, exp) in fstring_state_stack.iter().enumerate() {
                if is_py_single_quote_string_state(exp.state) {
                    deepest_single_state_index = Some(i);
                    break;
                }
            }

            if let Some(index) = deepest_single_state_index {
                sc.set_state(fstring_state_stack[index].state);
                while fstring_state_stack.len() > index {
                    pop_from_state_stack(fstring_state_stack, current_fstring_exp);
                }
            }
        }

        if !fstring_state_stack.is_empty() {
            self.ftriple_state_at_eol
                .insert(sc.current_line, fstring_state_stack.clone());
        }

        if sc.state == SCE_P_DEFAULT || is_py_triple_quote_string_state(sc.state) {
            // Perform colourisation of white space and triple quoted strings at end of
            // each line to allow tab marking to work inside white space and triple
            // quoted strings
            let state = sc.state;
            sc.set_state(state);
        }
        if is_py_single_quote_string_state(sc.state) {
            if *in_continued_string || self.options.strings_over_newline {
                *in_continued_string = false;
            } else {
                sc.change_state(SCE_P_STRINGEOL);
                sc.forward_set_state(SCE_P_DEFAULT);
            }
        }
    }
}

fn push_state_to_stack(
    state: i32,
    stack: &mut Vec<SingleFStringExpState>,
    current_fstring_exp: &mut Option<usize>,
) {
    stack.push(SingleFStringExpState {
        state,
        nesting_count: 0,
    });
    *current_fstring_exp = Some(stack.len() - 1);
}

fn pop_from_state_stack(
    stack: &mut Vec<SingleFStringExpState>,
    current_fstring_exp: &mut Option<usize>,
) -> i32 {
    let mut state = 0;
    if let Some(exp) = stack.pop() {
        state = exp.state;
    }
    *current_fstring_exp = stack.last().map(|_| stack.len() - 1);
    state
}

impl Lexer5 for LexerPython {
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

        // Track whether in f-string expression; Vec is used for a stack to
        // handle nested f-strings such as f"""{f'''{f"{f'{1}'}"}'''}"""
        let mut fstring_state_stack: Vec<SingleFStringExpState> = Vec::new();
        let mut current_fstring_exp: Option<usize> = None;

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
                    if AnyOf!(eol_style, SCE_P_STRING, SCE_P_CHARACTER, SCE_P_STRINGEOL) {
                        line_current -= 1;
                    } else {
                        break;
                    }
                }
                start_pos = styler.line_start(line_current);
            }
            init_style = if start_pos == 0 {
                SCE_P_DEFAULT
            } else {
                styler.style_index_at(start_pos - 1)
            };
        }

        let allowed_literals = self.options.allowed_literals();

        if init_style == SCE_P_STRINGEOL {
            init_style = SCE_P_DEFAULT;
        }

        // Set up fstate stack from last line and remove any subsequent ftriple at eol states
        if let Some(stack) = self.ftriple_state_at_eol.get(&(line_current - 1)) {
            if !stack.is_empty() {
                fstring_state_stack = stack.clone();
                current_fstring_exp = Some(fstring_state_stack.len() - 1);
            }
        }
        let _ = self.ftriple_state_at_eol.split_off(&line_current);

        let mut kw_last = KwType::Other;
        let mut space_flags = 0;
        let _ = styler.indent_amount(line_current, &mut space_flags, Some(&is_py_comment));
        let mut base_n_number = false;

        let unicode_identifiers = self.options.unicode_identifiers;

        let mut sc = StyleContext::new(start_pos as usize, end_pos - start_pos, init_style, styler);

        let mut indent_good = true;
        let mut start_indent = sc.current_pos as SciPosition;
        let mut in_continued_string = false;

        while sc.more() {
            if sc.at_line_start {
                let _ =
                    sc.styler
                        .indent_amount(line_current, &mut space_flags, Some(&is_py_comment));
                indent_good = true;
                if self.options.whinge_level == 1 {
                    indent_good = (space_flags & crate::lex_accessor::ws::INCONSISTENT) == 0;
                } else if self.options.whinge_level == 2 {
                    indent_good = (space_flags & crate::lex_accessor::ws::SPACE_TAB) == 0;
                } else if self.options.whinge_level == 3 {
                    indent_good = (space_flags & crate::lex_accessor::ws::SPACE) == 0;
                } else if self.options.whinge_level == 4 {
                    indent_good = (space_flags & crate::lex_accessor::ws::TAB) == 0;
                }
                if !indent_good {
                    sc.styler.indicator_fill(
                        start_indent,
                        sc.current_pos as SciPosition,
                        INDICATOR_WHITESPACE,
                        0,
                    );
                    start_indent = sc.current_pos as SciPosition;
                }
            }

            if sc.at_line_end {
                self.process_line_end(
                    &mut sc,
                    &mut fstring_state_stack,
                    &mut current_fstring_exp,
                    &mut in_continued_string,
                );
                line_current += 1;
                if !sc.more() {
                    break;
                }
            }

            let mut need_eol_check = false;

            if sc.state == SCE_P_OPERATOR {
                kw_last = KwType::Other;
                sc.set_state(SCE_P_DEFAULT);
            } else if sc.state == SCE_P_NUMBER {
                if !is_a_word_char(sc.ch, false)
                    && !(!base_n_number
                        && ((sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-'))
                            && (sc.ch_prev == i32::from(b'e') || sc.ch_prev == i32::from(b'E'))))
                {
                    sc.set_state(SCE_P_DEFAULT);
                }
            } else if sc.state == SCE_P_IDENTIFIER {
                if (sc.ch == i32::from(b'.')) || (!is_a_word_char(sc.ch, unicode_identifiers)) {
                    let mut identifier = [0u8; 100];
                    sc.get_current(&mut identifier);
                    let identifier = &identifier[..identifier
                        .iter()
                        .position(|b| *b == 0)
                        .unwrap_or(identifier.len())];
                    let mut style = SCE_P_IDENTIFIER;
                    if (kw_last == KwType::Import) && (identifier == b"as") {
                        style = SCE_P_WORD;
                    } else if self.keywords.in_list(identifier)
                        && !{
                            let current_pos = sc.current_pos;
                            let line_end = sc.line_end;
                            is_match_or_case_identifier(
                                current_pos,
                                line_end,
                                identifier,
                                &mut sc.styler,
                            )
                        }
                    {
                        style = SCE_P_WORD;
                    } else if kw_last == KwType::Class {
                        style = SCE_P_CLASSNAME;
                    } else if kw_last == KwType::Def {
                        style = SCE_P_DEFNAME;
                    } else if kw_last == KwType::CDef || kw_last == KwType::CPDef {
                        let mut pos = sc.current_pos as SciPosition;
                        let mut ch = sc.styler.safe_get_char_at(pos, 0);
                        while ch != 0 {
                            if ch == b'(' {
                                style = SCE_P_DEFNAME;
                                break;
                            } else if ch == b':' {
                                style = SCE_P_CLASSNAME;
                                break;
                            } else if ch == b' ' || ch == b'\t' || ch == b'\n' || ch == b'\r' {
                                pos += 1;
                                ch = sc.styler.safe_get_char_at(pos, 0);
                            } else {
                                break;
                            }
                        }
                    } else if self.keywords2.in_list(identifier) {
                        if self.options.keywords2_no_sub_identifiers {
                            // We don't want to highlight keywords2
                            // that are used as a sub-identifier,
                            // i.e. not open in "foo.open".
                            let pos = sc.styler.get_start_segment() as SciPosition - 1;
                            if pos < 0 || sc.styler.safe_get_char_at(pos, 0) != b'.' {
                                style = SCE_P_WORD2;
                            }
                        } else {
                            style = SCE_P_WORD2;
                        }
                    } else {
                        let sub_style = self
                            .sub_styles
                            .classifier(i32::from(STYLE_SUBABLE[0]))
                            .value_for(identifier);
                        if sub_style >= 0 {
                            style = sub_style;
                        }
                        if self.options.identifier_attributes > 0
                            || self.options.decorator_attributes > 0
                        {
                            // Does the user even want attributes styled?
                            let mut pos = sc.styler.get_start_segment() as SciPosition - 1;
                            let mut ch = sc.styler.safe_get_char_at(pos, 0);
                            while ch != 0
                                && (ch == b'.'
                                    || ch == b' '
                                    || ch == b'\\'
                                    || ch == b'\t'
                                    || ch == b'\n'
                                    || ch == b'\r')
                            {
                                // Backwards search for a . while only allowing certain valid characters
                                if is_a_word_char(i32::from(ch), unicode_identifiers) {
                                    break;
                                }
                                pos -= 1;
                                ch = sc.styler.safe_get_char_at(pos, 0);
                            }
                            if ch == b'.' {
                                // Is this an attribute we could style? if it is, do as asked
                                let mut is_comment = AnyOf!(
                                    sc.styler.buffer_style_at(pos),
                                    SCE_P_COMMENTLINE,
                                    SCE_P_COMMENTBLOCK,
                                );
                                let mut is_decorator_attribute = false;
                                let attr_line = sc.styler.get_line(pos);
                                let attr_start = sc.styler.line_start(attr_line);
                                for i in attr_start..pos {
                                    let attr_ch = sc.styler.char_at(i);
                                    if attr_ch == b'@' {
                                        is_decorator_attribute = true;
                                    }
                                    if attr_ch == b'#' {
                                        is_comment = true;
                                    }
                                    // Detect if this attribute belongs to a decorator
                                    if !is_a_space_or_tab(i32::from(attr_ch)) {
                                        break;
                                    }
                                }
                                if is_decorator_attribute
                                    && !is_comment
                                    && ((self.options.decorator_attributes == 1
                                        && style == SCE_P_IDENTIFIER)
                                        || (self.options.decorator_attributes == 2))
                                {
                                    // Style decorator attributes as decorators but respect already styled
                                    // identifiers (unless requested to ignore already styled identifiers)
                                    style = SCE_P_DECORATOR;
                                }
                                if !is_decorator_attribute
                                    && !is_comment
                                    && ((self.options.identifier_attributes == 1
                                        && style == SCE_P_IDENTIFIER)
                                        || (self.options.identifier_attributes == 2))
                                {
                                    // Style attributes and ignore decorator attributes but respect already
                                    // styled identifiers (unless requested to ignore already styled identifiers)
                                    style = SCE_P_ATTRIBUTE;
                                }
                            }
                        }
                    }
                    sc.change_state(style);
                    sc.set_state(SCE_P_DEFAULT);
                    if style == SCE_P_WORD {
                        if identifier == b"class" {
                            kw_last = KwType::Class;
                        } else if identifier == b"def" {
                            kw_last = KwType::Def;
                        } else if identifier == b"import" {
                            kw_last = KwType::Import;
                        } else if identifier == b"cdef" {
                            kw_last = KwType::CDef;
                        } else if identifier == b"cpdef" {
                            kw_last = KwType::CPDef;
                        } else if identifier == b"cimport" {
                            kw_last = KwType::Import;
                        } else if kw_last != KwType::CDef && kw_last != KwType::CPDef {
                            kw_last = KwType::Other;
                        }
                    } else if kw_last != KwType::CDef && kw_last != KwType::CPDef {
                        kw_last = KwType::Other;
                    }
                }
            } else if (sc.state == SCE_P_COMMENTLINE) || (sc.state == SCE_P_COMMENTBLOCK) {
                if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                    sc.set_state(SCE_P_DEFAULT);
                }
            } else if sc.state == SCE_P_DECORATOR {
                if !is_a_word_start(sc.ch, unicode_identifiers) {
                    sc.set_state(SCE_P_DEFAULT);
                }
            } else if is_py_single_quote_string_state(sc.state) {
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
                } else if sc.ch == i32::from(get_py_string_quote_char(sc.state)) {
                    sc.forward_set_state(SCE_P_DEFAULT);
                    need_eol_check = true;
                }
            } else if (sc.state == SCE_P_TRIPLE) || (sc.state == SCE_P_FTRIPLE) {
                if sc.ch == i32::from(b'\\') {
                    sc.forward();
                } else if sc.matches(b"'''") {
                    sc.forward();
                    sc.forward();
                    sc.forward_set_state(SCE_P_DEFAULT);
                    need_eol_check = true;
                }
            } else if (sc.state == SCE_P_TRIPLEDOUBLE) || (sc.state == SCE_P_FTRIPLEDOUBLE) {
                if sc.ch == i32::from(b'\\') {
                    sc.forward();
                } else if sc.matches(b"\"\"\"") {
                    sc.forward();
                    sc.forward();
                    sc.forward_set_state(SCE_P_DEFAULT);
                    need_eol_check = true;
                }
            }

            // Note if used and not if else because string states also match
            // some of the above clauses
            if is_py_fstring_state(sc.state) && sc.ch == i32::from(b'{') {
                if sc.ch_next == i32::from(b'{') {
                    sc.forward();
                } else {
                    let state = sc.state;
                    push_state_to_stack(state, &mut fstring_state_stack, &mut current_fstring_exp);
                    sc.forward_set_state(SCE_P_DEFAULT);
                }
                need_eol_check = true;
            }

            // If in an f-string expression and pre pep 701 lexing is used,
            // check for the ending quote(s) and end f-string to handle
            // syntactically incorrect cases like f'{' and f"""{""". Post
            // pep 701, a quote may appear in a { } field so cases like
            // f"n = {":".join(seq)}" is valid
            if !self.options.pep701_strings_f && !fstring_state_stack.is_empty() && is_quote(sc.ch)
            {
                let mut matching_stack_i: Option<usize> = None;
                for (stack_i, exp) in fstring_state_stack.iter().enumerate() {
                    if matching_stack_i.is_some() {
                        break;
                    }
                    let quote = get_py_string_quote_char(exp.state);
                    if sc.ch == i32::from(quote) {
                        if is_py_single_quote_string_state(exp.state) {
                            matching_stack_i = Some(stack_i);
                        } else if (quote == b'"' && sc.matches(b"\"\"\""))
                            || (quote == b'\'' && sc.matches(b"'''"))
                        {
                            matching_stack_i = Some(stack_i);
                        }
                    }
                }

                if let Some(matching_stack_i) = matching_stack_i {
                    sc.set_state(fstring_state_stack[matching_stack_i].state);
                    if is_py_triple_quote_string_state(fstring_state_stack[matching_stack_i].state)
                    {
                        sc.forward();
                        sc.forward();
                    }
                    sc.forward_set_state(SCE_P_DEFAULT);
                    need_eol_check = true;

                    while fstring_state_stack.len() > matching_stack_i {
                        pop_from_state_stack(&mut fstring_state_stack, &mut current_fstring_exp);
                    }
                }
            }
            // End of code to find the end of a state

            if !indent_good && !is_a_space_or_tab(sc.ch) {
                sc.styler.indicator_fill(
                    start_indent,
                    sc.current_pos as SciPosition,
                    INDICATOR_WHITESPACE,
                    1,
                );
                start_indent = sc.current_pos as SciPosition;
                indent_good = true;
            }

            // One cdef or cpdef line, clear kwLast only at end of line
            if (kw_last == KwType::CDef || kw_last == KwType::CPDef) && sc.at_line_end {
                kw_last = KwType::Other;
            }

            // State exit code may have moved on to end of line
            if need_eol_check && sc.at_line_end {
                self.process_line_end(
                    &mut sc,
                    &mut fstring_state_stack,
                    &mut current_fstring_exp,
                    &mut in_continued_string,
                );
                line_current += 1;
                let _ =
                    sc.styler
                        .indent_amount(line_current, &mut space_flags, Some(&is_py_comment));
                if !sc.more() {
                    break;
                }
            }

            // If in f-string expression, check for }, :, ! to resume f-string state or update nesting count
            if let Some(exp_index) = current_fstring_exp {
                if !is_py_single_quote_string_state(sc.state)
                    && !is_py_triple_quote_string_state(sc.state)
                {
                    if fstring_state_stack[exp_index].nesting_count == 0
                        && (sc.ch == i32::from(b'}')
                            || sc.ch == i32::from(b':')
                            || (sc.ch == i32::from(b'!') && sc.ch_next != i32::from(b'=')))
                    {
                        let state = pop_from_state_stack(
                            &mut fstring_state_stack,
                            &mut current_fstring_exp,
                        );
                        sc.set_state(state);
                    } else {
                        if sc.ch == i32::from(b'{')
                            || sc.ch == i32::from(b'[')
                            || sc.ch == i32::from(b'(')
                        {
                            fstring_state_stack[exp_index].nesting_count += 1;
                        } else if sc.ch == i32::from(b'}')
                            || sc.ch == i32::from(b']')
                            || sc.ch == i32::from(b')')
                        {
                            fstring_state_stack[exp_index].nesting_count -= 1;
                        }
                    }
                }
            }

            // Check for a new state starting character
            if sc.state == SCE_P_DEFAULT {
                if is_a_digit(sc.ch) || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next)) {
                    if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X'))
                    {
                        base_n_number = true;
                        sc.set_state(SCE_P_NUMBER);
                    } else if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'o')
                            || sc.ch_next == i32::from(b'O')
                            || sc.ch_next == i32::from(b'b')
                            || sc.ch_next == i32::from(b'B'))
                    {
                        if self.options.base2or8_literals {
                            base_n_number = true;
                            sc.set_state(SCE_P_NUMBER);
                        } else {
                            sc.set_state(SCE_P_NUMBER);
                            sc.forward_set_state(SCE_P_IDENTIFIER);
                        }
                    } else {
                        base_n_number = false;
                        sc.set_state(SCE_P_NUMBER);
                    }
                } else if isoperator(sc.ch) || sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_P_OPERATOR);
                } else if sc.ch == i32::from(b'#') {
                    let state = if sc.ch_next == i32::from(b'#') {
                        SCE_P_COMMENTBLOCK
                    } else {
                        SCE_P_COMMENTLINE
                    };
                    sc.set_state(state);
                } else if sc.ch == i32::from(b'@') {
                    let is_first = {
                        let current_pos = sc.current_pos as SciPosition;
                        is_first_non_whitespace(current_pos, &mut sc.styler)
                    };
                    if is_first {
                        sc.set_state(SCE_P_DECORATOR);
                    } else {
                        sc.set_state(SCE_P_OPERATOR);
                    }
                } else if is_py_string_start(
                    sc.ch,
                    sc.ch_next,
                    sc.get_relative(2, b'\0'),
                    allowed_literals,
                ) {
                    let mut next_index = 0usize;
                    let state = {
                        let current_pos = sc.current_pos as SciPosition;
                        get_py_string_state(
                            &mut sc.styler,
                            current_pos,
                            &mut next_index,
                            allowed_literals,
                        )
                    };
                    sc.set_state(state);
                    while next_index > sc.current_pos + 1 && sc.more() {
                        sc.forward();
                    }
                } else if is_a_word_start(sc.ch, unicode_identifiers) {
                    sc.set_state(SCE_P_IDENTIFIER);
                }
            }
            sc.forward();
        }
        sc.styler.indicator_fill(
            start_indent,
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
        let mut prev_state = SCE_P_DEFAULT;
        if line_current >= 1 {
            prev_state = styler.style_index_at(start_pos - 1);
        }
        let mut prev_quote =
            self.options.fold_quotes && is_py_triple_quote_string_state(prev_state);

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
                let style = styler.style_index_at(look_at_pos);
                quote = self.options.fold_quotes && is_py_triple_quote_string_state(style);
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
        "python".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PYTHON
    }
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;
    for i in pos..eol_pos {
        let ch = styler.char_at(i);
        if ch == b'#' {
            return true;
        }
        if !is_a_space_or_tab(i32::from(ch)) {
            return false;
        }
    }
    false
}

fn is_quote_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let style = styler.style_index_at(styler.line_start(line));
    is_py_triple_quote_string_state(style)
}

/// Module descriptor for the `python` lexer.
pub static LM_PYTHON: LexerModule = LexerModule {
    language: SCLEX_PYTHON,
    language_name: "python",
    word_list_descriptions: Some(&PYTHON_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerPython::new()),
};
