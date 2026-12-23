//! Lexer for Bash.
//!
//! Port of Lexilla's `lexers/LexBash.cxx` (adapted from LexPerl by
//! Kein-Hong Man): keywords and shell constructs, scalars/parameters,
//! quoted strings with nesting (`"..."`, `'...'`, `$'...'`, `$"..."`,
//! `` `...` ``, `${...}`, `$(...)`), arithmetic expressions `((...))` /
//! `$[...]`, test operators `[]`/`[[]]`, here-documents, zsh globs, `DD#DDDD`
//! number bases, substyles for identifiers/scalars, and the word folder.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::too_many_arguments
)]

use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_a_digit_in_base, is_a_graphic, is_a_space, is_upper_case,
    isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::in_list::in_list;
use crate::lex_accessor::{LexAccessor, SciPosition, fold_level_flags};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, join_word_list_descriptions, set_option_value_bool};
use crate::prop_set::atoi;
use crate::style_context::StyleContext;
use crate::sub_styles::{SUB_STYLES_AVAILABLE, SUB_STYLES_FIRST, SubStyles};
use crate::word_list::WordList;

const HERE_DELIM_MAX: usize = 256;

// define this if you want 'invalid octals' to be marked as errors
// usually, this is not a good idea, permissive lexing is better
// (#undef PEDANTIC_OCTAL in the reference)

const BASH_BASE_ERROR: i32 = 65;
const BASH_BASE_DECIMAL: i32 = 66;
const BASH_BASE_HEX: i32 = 67;

// state constants for parts of a bash command segment
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CmdState {
    Body = 0,
    Start = 1,
    Word = 2,
    Test = 3,
    SingleBracket = 4, // []
    DoubleBracket = 5, // [[]]
    Arithmetic = 6,
    Delimiter = 7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum CommandSubstitution {
    Backtick = 0,
    Inside = 1,
    InsideTrack = 2,
}

// state constants for nested delimiter pairs, used by
// SCE_SH_STRING, SCE_SH_PARAM and SCE_SH_BACKTICKS processing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuoteStyle {
    Literal,       // ''
    CString,       // $''
    String,        // ""
    LString,       // $""
    HereDoc,       // here document
    Backtick,      // ``
    Parameter,     // ${}
    Command,       // $()
    CommandInside, // $() with styling inside
    Arithmetic,    // $(()), $[]
}

const BASH_QUOTE_STACK_MAX: usize = 7;
const BASH_SPECIAL_PARAMETER: &str = "*@#?-$!";

const COMMAND_SUBSTITUTION_FLAG: i32 = 0x40;

fn mask_command(state: i32) -> i32 {
    state & !COMMAND_SUBSTITUTION_FLAG
}

const DECIMAL_BASE: i32 = 10;

fn translate_bash_digit(ch: i32) -> i32 {
    if ch >= i32::from(b'0') && ch <= i32::from(b'9') {
        ch - i32::from(b'0')
    } else if ch >= i32::from(b'a') && ch <= i32::from(b'z') {
        ch - i32::from(b'a') + DECIMAL_BASE
    } else if ch >= i32::from(b'A') && ch <= i32::from(b'Z') {
        ch - i32::from(b'A') + 36
    } else if ch == i32::from(b'@') {
        62
    } else if ch == i32::from(b'_') {
        63
    } else {
        BASH_BASE_ERROR
    }
}

fn get_bash_number_base(s: &[u8]) -> i32 {
    let mut i = 0;
    let mut base = 0;
    for &ch in s {
        base = (base * DECIMAL_BASE) + i32::from(ch - b'0');
        i += 1;
    }
    if base > 64 || i > 2 {
        return BASH_BASE_ERROR;
    }
    base
}

fn opposite(ch: i32) -> i32 {
    if ch == i32::from(b'(') {
        i32::from(b')')
    } else if ch == i32::from(b'[') {
        i32::from(b']')
    } else if ch == i32::from(b'{') {
        i32::from(b'}')
    } else if ch == i32::from(b'<') {
        i32::from(b'>')
    } else {
        ch
    }
}

fn glob_scan(sc: &mut StyleContext<'_>) -> i32 {
    // forward scan for zsh globs, disambiguate versus bash arrays
    // complex expressions may still fail, e.g. unbalanced () '' "" etc
    let mut s_len = 0;
    let mut p_count = 0;
    let mut hash = 0;
    loop {
        s_len += 1;
        let c = sc.get_relative_character(s_len as SciPosition);
        if c == 0 {
            break;
        }
        if is_a_space(c) {
            return 0;
        } else if c == i32::from(b'\'') || c == i32::from(b'"') {
            if hash != 2 {
                return 0;
            }
        } else if c == i32::from(b'#') && hash == 0 {
            hash = if s_len == 1 { 2 } else { 1 };
        } else if c == i32::from(b'(') {
            p_count += 1;
        } else if c == i32::from(b')') {
            if p_count == 0 {
                if hash != 0 {
                    return s_len;
                }
                return 0;
            }
            p_count -= 1;
        }
    }
    0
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

fn style_force_backtrack(state: i32) -> bool {
    crate::AnyOf!(
        state,
        SCE_SH_CHARACTER,
        SCE_SH_STRING,
        SCE_SH_BACKTICKS,
        SCE_SH_HERE_Q,
        SCE_SH_PARAM
    )
}

#[derive(Clone)]
struct OptionsBash {
    fold: bool,
    fold_comment: bool,
    fold_compact: bool,
    styling_inside_string: bool,
    styling_inside_backticks: bool,
    styling_inside_parameter: bool,
    styling_inside_heredoc: bool,
    nested_backticks: bool,
    command_substitution: i32, // CommandSubstitution as int for the option machinery
    special_parameter: Vec<u8>,
}

impl Default for OptionsBash {
    fn default() -> Self {
        Self {
            fold: false,
            fold_comment: false,
            fold_compact: true,
            styling_inside_string: false,
            styling_inside_backticks: false,
            styling_inside_parameter: false,
            styling_inside_heredoc: false,
            nested_backticks: true,
            command_substitution: CommandSubstitution::Backtick as i32,
            special_parameter: BASH_SPECIAL_PARAMETER.as_bytes().to_vec(),
        }
    }
}

impl OptionsBash {
    fn styling_inside(&self, state: i32) -> bool {
        match state {
            SCE_SH_STRING => self.styling_inside_string,
            SCE_SH_BACKTICKS => self.styling_inside_backticks,
            SCE_SH_PARAM => self.styling_inside_parameter,
            SCE_SH_HERE_Q => self.styling_inside_heredoc,
            _ => false,
        }
    }
}

const BASH_WORD_LIST_DESCRIPTION: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsBash> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "lexer.bash.styling.inside.string",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.styling_inside_string, v),
        "Set this property to 1 to highlight shell expansions inside string.",
    );
    os.define_property_bool(
        "lexer.bash.styling.inside.backticks",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.styling_inside_backticks, v),
        "Set this property to 1 to highlight shell expansions inside backticks.",
    );
    os.define_property_bool(
        "lexer.bash.styling.inside.parameter",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.styling_inside_parameter, v),
        "Set this property to 1 to highlight shell expansions inside ${} parameter expansion.",
    );
    os.define_property_bool(
        "lexer.bash.styling.inside.heredoc",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.styling_inside_heredoc, v),
        "Set this property to 1 to highlight shell expansions inside here document.",
    );
    os.define_property_int(
        "lexer.bash.command.substitution",
        |o: &mut OptionsBash, v| set_option_value_int_field(&mut o.command_substitution, v),
        "Set how to highlight $() command substitution. \
0 (the default) highlighted as backticks. \
1 highlighted inside. \
2 highlighted inside with extra scope tracking.",
    );
    os.define_property_bool(
        "lexer.bash.nested.backticks",
        |o: &mut OptionsBash, v| set_option_value_bool(&mut o.nested_backticks, v),
        "Set this property to 0 to disable nested backquoted command substitution.",
    );
    os.define_property_string(
        "lexer.bash.special.parameter",
        |o: &mut OptionsBash, v| {
            if o.special_parameter != v {
                o.special_parameter = v.to_vec();
                true
            } else {
                false
            }
        },
        "Set shell (default is Bash) special parameters.",
    );
    os.define_word_list_sets(&BASH_WORD_LIST_DESCRIPTION);
    os
}

/// `SetOptionValue` for the integer-backed command substitution enum.
fn set_option_value_int_field(current: &mut i32, val: &[u8]) -> bool {
    let option = atoi(val);
    if *current != option {
        *current = option;
        true
    } else {
        false
    }
}

/// Class to manage quote pairs (simplified vs LexPerl).
#[derive(Clone, Copy)]
struct QuoteCls {
    count: i32,
    up: i32,
    down: i32,
    style: QuoteStyle,
    outer: i32,
    state: CmdState,
}

impl Default for QuoteCls {
    fn default() -> Self {
        Self {
            count: 0,
            up: 0,
            down: 0,
            style: QuoteStyle::Literal,
            outer: SCE_SH_DEFAULT,
            state: CmdState::Body,
        }
    }
}

impl QuoteCls {
    fn clear(&mut self) {
        *self = Self::default();
    }

    fn start(&mut self, u: i32, s: QuoteStyle, outer: i32, state: CmdState) {
        self.count = 1;
        self.up = u;
        self.down = opposite(self.up);
        self.style = s;
        self.outer = outer;
        self.state = state;
    }
}

/// Class to manage quote pairs that nest.
struct QuoteStackCls<'a> {
    depth: i32,
    state: i32,
    line_continuation: bool,
    nested_backticks: bool,
    command_substitution: CommandSubstitution,
    inside_command: i32,
    backtick_level: u32,
    current: QuoteCls,
    stack: [QuoteCls; BASH_QUOTE_STACK_MAX],
    set_param_start: &'a CharacterSet,
}

impl<'a> QuoteStackCls<'a> {
    fn new(set_param_start: &'a CharacterSet) -> Self {
        Self {
            depth: 0,
            state: SCE_SH_DEFAULT,
            line_continuation: false,
            nested_backticks: false,
            command_substitution: CommandSubstitution::Backtick,
            inside_command: 0,
            backtick_level: 0,
            current: QuoteCls::default(),
            stack: [QuoteCls::default(); BASH_QUOTE_STACK_MAX],
            set_param_start,
        }
    }

    fn is_empty(&self) -> bool {
        self.current.up == 0
    }

    fn start(&mut self, u: i32, s: QuoteStyle, outer: i32, state: CmdState) {
        if self.is_empty() {
            self.current.start(u, s, outer, state);
            if s == QuoteStyle::Backtick {
                self.backtick_level += 1;
            }
        } else {
            self.push(u, s, outer, state);
        }
    }

    fn push(&mut self, u: i32, s: QuoteStyle, outer: i32, state: CmdState) {
        if self.depth >= BASH_QUOTE_STACK_MAX as i32 {
            return;
        }
        self.stack[self.depth as usize] = self.current;
        self.depth += 1;
        self.current.start(u, s, outer, state);
        if s == QuoteStyle::Backtick {
            self.backtick_level += 1;
        }
    }

    fn pop(&mut self) {
        if self.depth == 0 {
            self.clear();
            return;
        }
        if self.backtick_level != 0 && self.current.style == QuoteStyle::Backtick {
            self.backtick_level -= 1;
        }
        if self.inside_command != 0 && self.current.style == QuoteStyle::CommandInside {
            self.inside_command = 0;
            for i in 0..self.depth as usize {
                if self.stack[i].style == QuoteStyle::CommandInside {
                    self.inside_command = COMMAND_SUBSTITUTION_FLAG;
                    break;
                }
            }
        }
        self.depth -= 1;
        self.current = self.stack[self.depth as usize];
    }

    fn clear(&mut self) {
        self.depth = 0;
        self.state = SCE_SH_DEFAULT;
        self.inside_command = 0;
        self.backtick_level = 0;
        self.current.clear();
    }

    fn count_down(&mut self, sc: &mut StyleContext<'_>, cmd_state: &mut CmdState) -> bool {
        self.current.count -= 1;
        while self.current.count > 0 && sc.ch_next == self.current.down {
            self.current.count -= 1;
            sc.forward();
        }
        if self.current.count == 0 {
            *cmd_state = self.current.state;
            let outer = self.current.outer;
            self.pop();
            let inside = self.inside_command;
            sc.forward_set_state(outer | inside);
            true
        } else {
            false
        }
    }

    fn expand(
        &mut self,
        sc: &mut StyleContext<'_>,
        cmd_state: &mut CmdState,
        styling_inside: bool,
    ) {
        let mut styling_inside = styling_inside;
        let current = *cmd_state;
        let state = sc.state;
        let mut style = QuoteStyle::Literal;
        self.state = state;
        sc.set_state(SCE_SH_SCALAR);
        sc.forward();
        if sc.ch == i32::from(b'{') {
            style = QuoteStyle::Parameter;
            sc.change_state(SCE_SH_PARAM);
        } else if sc.ch == i32::from(b'\'') {
            style = QuoteStyle::CString;
            sc.change_state(SCE_SH_STRING);
        } else if sc.ch == i32::from(b'"') {
            style = QuoteStyle::LString;
            sc.change_state(SCE_SH_STRING);
        } else if sc.ch == i32::from(b'(') || sc.ch == i32::from(b'[') {
            if sc.ch == i32::from(b'[') || sc.ch_next == i32::from(b'(') {
                style = QuoteStyle::Arithmetic;
                *cmd_state = CmdState::Arithmetic;
                sc.change_state(SCE_SH_OPERATOR);
            } else {
                if styling_inside && self.command_substitution >= CommandSubstitution::Inside {
                    style = QuoteStyle::CommandInside;
                    *cmd_state = CmdState::Delimiter;
                    sc.change_state(SCE_SH_OPERATOR);
                    if self.command_substitution == CommandSubstitution::InsideTrack {
                        self.inside_command = COMMAND_SUBSTITUTION_FLAG;
                    }
                } else {
                    style = QuoteStyle::Command;
                    sc.change_state(SCE_SH_BACKTICKS);
                }
            }
        } else {
            // scalar has no delimiter pair
            if !self.set_param_start.contains(sc.ch) {
                styling_inside = false; // not scalar
            }
        }
        if !styling_inside {
            sc.change_state(state);
        } else {
            sc.change_state(sc.state | self.inside_command);
        }
        if style != QuoteStyle::Literal {
            self.start(sc.ch, style, state, current);
            sc.forward();
        }
    }

    fn escape(&mut self, sc: &mut StyleContext<'_>) {
        let mut count: u32 = 1;
        while sc.ch_next == i32::from(b'\\') {
            count += 1;
            sc.forward();
        }
        let mut escaped = (count & 1) != 0; // odd backslash escape next character
        if escaped && (sc.ch_next == i32::from(b'\r') || sc.ch_next == i32::from(b'\n')) {
            self.line_continuation = true;
            if sc.state == SCE_SH_IDENTIFIER {
                sc.set_state(SCE_SH_OPERATOR | self.inside_command);
            }
            return;
        }
        if self.backtick_level > 0 && self.nested_backticks {
            // for $k$ level substitution with $N$ backslashes:
            // * when $N/2^k$ is odd, following dollar is escaped.
            // * when $(N - 1)/2^k$ is even, following quote is escaped.
            // * when $N = n*2^(k + 1) - 1$, following backtick is escaped.
            // * when $N = n*2^(k + 1) + 2^k - 1$, following backtick starts inner substitution.
            // * when $N = m*2^k + 2^(k - 1) - 1$ and $k > 1$, following backtick ends current
            //   substitution.
            if sc.ch_next == i32::from(b'$') {
                escaped = ((count >> self.backtick_level) & 1) != 0;
            } else if sc.ch_next == i32::from(b'"') || sc.ch_next == i32::from(b'\'') {
                escaped = (((count - 1) >> self.backtick_level) & 1) == 0;
            } else if sc.ch_next == i32::from(b'`') && escaped {
                let mut mask: u32 = 1 << (self.backtick_level + 1);
                count += 1;
                escaped = (count & (mask - 1)) == 0;
                if !escaped {
                    // The reference computes these differences on unsigned int and relies on
                    // wraparound: a wrapped value is detected by the `as i32 >= 0` guard below.
                    let mut remain: u32 = count.wrapping_sub(mask >> 1);
                    if remain as i32 >= 0 && (remain & (mask - 1)) == 0 {
                        escaped = true;
                        self.backtick_level += 1;
                    } else if self.backtick_level > 1 {
                        mask >>= 1;
                        remain = count.wrapping_sub(mask >> 1);
                        if remain as i32 >= 0 && (remain & (mask - 1)) == 0 {
                            escaped = true;
                            self.backtick_level -= 1;
                        }
                    }
                }
            }
        }
        if escaped {
            sc.forward();
        }
    }
}

const STYLE_SUBABLE: [u8; 2] = [SCE_SH_IDENTIFIER as u8, SCE_SH_SCALAR as u8];

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer Bash SCLEX_BASH SCE_SH_:
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_SH_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_SH_ERROR",
        tags: "error",
        description: "Error",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_SH_COMMENTLINE",
        tags: "comment line",
        description: "Line comment: #",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_SH_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_SH_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_SH_STRING",
        tags: "literal string",
        description: "String",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_SH_CHARACTER",
        tags: "literal string",
        description: "Single quoted string",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_SH_OPERATOR",
        tags: "operator",
        description: "Operators",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_SH_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_SH_SCALAR",
        tags: "identifier",
        description: "Scalar variable",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_SH_PARAM",
        tags: "identifier",
        description: "Parameter",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_SH_BACKTICKS",
        tags: "literal string",
        description: "Backtick quoted command",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_SH_HERE_DELIM",
        tags: "operator",
        description: "Heredoc delimiter",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_SH_HERE_Q",
        tags: "here-doc literal string",
        description: "Heredoc quoted string",
    },
];

/// The bash lexer (`LexerBash`).
pub struct LexerBash {
    keywords: WordList,
    cmd_delimiter: WordList,
    bash_struct: WordList,
    bash_struct_in: WordList,
    test_operator: WordList,
    options: OptionsBash,
    option_set: OptionSet<OptionsBash>,
    set_param_start: CharacterSet,
    sub_styles: SubStyles,
}

impl Default for LexerBash {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerBash {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        let mut cmd_delimiter = WordList::new(false);
        cmd_delimiter.set(b"| || |& & && ; ;; ( ) { }", false);
        let mut bash_struct = WordList::new(false);
        bash_struct.set(b"if elif fi while until else then do done esac eval", false);
        let mut bash_struct_in = WordList::new(false);
        bash_struct_in.set(b"for case select", false);
        let mut test_operator = WordList::new(false);
        test_operator.set(b"eq ge gt le lt ne ef nt ot", false);
        let set_param_start = CharacterSet::new(
            SetBase::AlphaNum,
            &format!("_{BASH_SPECIAL_PARAMETER}"),
            false,
        );
        Self {
            keywords: WordList::new(false),
            cmd_delimiter,
            bash_struct,
            bash_struct_in,
            test_operator,
            options: OptionsBash::default(),
            option_set: make_option_set(),
            set_param_start,
            sub_styles: SubStyles::new(
                &[i32::from(STYLE_SUBABLE[0]), i32::from(STYLE_SUBABLE[1])],
                SUB_STYLES_FIRST,
                SUB_STYLES_AVAILABLE,
                0,
            ),
        }
    }

    fn is_test_operator(&self, s: &[u8], set_single_char_op: &CharacterSet) -> bool {
        (s.len() == 2 && set_single_char_op.contains_byte(s[1]))
            || self.test_operator.in_list(&s[1..])
    }

    fn lex_doc(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let set_word_start = CharacterSet::new(SetBase::Alpha, "_", false);
        // note that [+-] are often parts of identifiers in shell scripts
        let set_word = CharacterSet::new(SetBase::AlphaNum, "._+-", false);
        let mut set_meta_character = CharacterSet::new(SetBase::None, "|&;()<> \t\r\n", false);
        set_meta_character.add(0);
        let set_bash_operator =
            CharacterSet::new(SetBase::None, "^&%()-+=|{}[]:;>,*/<?!.~@", false);
        let set_single_char_op =
            CharacterSet::new(SetBase::None, "rwxoRWXOezsfdlpSbctugkTBMACahGLNn", false);
        let set_param = CharacterSet::new(SetBase::AlphaNum, "_", false);
        let set_here_doc = CharacterSet::new(SetBase::Alpha, "_\\-+!%*,./:?@[]^`{}~", false);
        let set_here_doc2 = CharacterSet::new(SetBase::AlphaNum, "_-+!%*,./:=?@[]^`{}~", false);
        let set_left_shift = CharacterSet::new(SetBase::Digits, "$", false);

        // Class to manage HERE document elements
        struct HereDocCls {
            state: i32,    // 0: '<<' encountered, 1: collect the delimiter, 2: here doc text
            quote: i32,    // the char after '<<'
            quoted: bool,  // true if Quote in ('\'','"','`')
            escaped: bool, // backslash in delimiter, common in configure script
            indent: bool,  // indented delimiter (for <<-)
            backslash_count: i32,
            delimiter_length: usize, // strlen(Delimiter)
            delimiter: Vec<u8>,      // the Delimiter
        }

        impl HereDocCls {
            fn new() -> Self {
                Self {
                    state: 0,
                    quote: 0,
                    quoted: false,
                    escaped: false,
                    indent: false,
                    backslash_count: 0,
                    delimiter_length: 0,
                    delimiter: vec![0u8; HERE_DELIM_MAX],
                }
            }

            fn append(&mut self, ch: i32) {
                self.delimiter[self.delimiter_length] = ch as u8;
                self.delimiter_length += 1;
                self.delimiter[self.delimiter_length] = 0;
            }
        }

        let mut here_doc = HereDocCls::new();

        let mut num_base = 0;
        #[allow(unused_assignments)]
        let mut digit = 0;
        let end_pos = start_pos as SciPosition + length;
        let mut cmd_state = CmdState::Start;
        let styler = LexAccessor::new(doc);

        // Always backtracks to the start of a line that is not a continuation
        // of the previous line (i.e. start of a bash command segment)
        let mut ln = styler.get_line(start_pos as SciPosition);
        let mut start_pos = start_pos as SciPosition;
        if ln > 0 && start_pos == styler.line_start(ln) {
            ln -= 1;
        }
        loop {
            start_pos = styler.line_start(ln);
            if ln == 0 || styler.get_line_state(ln) == CmdState::Start as i32 {
                break;
            }
            ln -= 1;
        }
        let init_style = SCE_SH_DEFAULT;

        let mut quote_stack = QuoteStackCls::new(&self.set_param_start);
        quote_stack.nested_backticks = self.options.nested_backticks;
        quote_stack.command_substitution = match self.options.command_substitution {
            1 => CommandSubstitution::Inside,
            2 => CommandSubstitution::InsideTrack,
            _ => CommandSubstitution::Backtick,
        };

        let classifier_identifiers_base = i32::from(STYLE_SUBABLE[0]);
        let classifier_scalars_base = i32::from(STYLE_SUBABLE[1]);

        let mut sc = StyleContext::new(start_pos as usize, end_pos - start_pos, init_style, styler);

        'outer: while sc.more() {
            // handle line continuation, updates per-line stored state
            if sc.at_line_start {
                let mut state = CmdState::Body; // force backtrack while retaining cmdState
                if !style_force_backtrack(mask_command(sc.state)) {
                    // retain last line's state
                    // arithmetic expression and double bracket test can span multiline without
                    // line continuation
                    if !quote_stack.line_continuation
                        && !crate::AnyOf!(cmd_state, CmdState::DoubleBracket, CmdState::Arithmetic)
                    {
                        cmd_state = CmdState::Start;
                    }
                    if quote_stack.is_empty() {
                        // force backtrack when nesting
                        state = cmd_state;
                    }
                }
                quote_stack.line_continuation = false;
                sc.styler.set_line_state(sc.current_line, state as i32);
            }

            // controls change of cmdState at the end of a non-whitespace element
            // states Body|Test|Arithmetic persist until the end of a command segment
            // state Word persist, but ends with 'in' or 'do' construct keywords
            let mut cmd_state_new = CmdState::Body;
            if cmd_state as i32 >= CmdState::Word as i32
                && cmd_state as i32 <= CmdState::Arithmetic as i32
            {
                cmd_state_new = cmd_state;
            }
            let style_prev = mask_command(sc.state);
            let inside_command = quote_stack.inside_command;

            // Determine if the current state should terminate.
            match mask_command(sc.state) {
                SCE_SH_OPERATOR => {
                    sc.set_state(SCE_SH_DEFAULT | inside_command);
                    if cmd_state == CmdState::Delimiter {
                        // if command delimiter, start new command
                        cmd_state_new = CmdState::Start;
                    } else if sc.ch_prev == i32::from(b'\\') {
                        // propagate command state if line continued
                        cmd_state_new = cmd_state;
                    }
                }
                SCE_SH_WORD => {
                    // "." never used in Bash variable names but used in file names
                    if !set_word.contains(sc.ch)
                        || sc.matches2(b'+', b'=')
                        || sc.matches2(b'.', b'.')
                    {
                        let identifier_bytes = sc.current_view().to_vec();
                        let mut identifier_style = SCE_SH_IDENTIFIER | inside_command;
                        let sub_style = self
                            .sub_styles
                            .classifier(classifier_identifiers_base)
                            .value_for(&identifier_bytes);
                        if sub_style >= 0 {
                            identifier_style = sub_style | inside_command;
                        }
                        // allow keywords ending in a whitespace, meta character or command
                        // delimiter
                        let keyword_ends = is_a_space(sc.ch)
                            || set_meta_character.contains(sc.ch)
                            || self
                                .cmd_delimiter
                                .in_list(std::slice::from_ref(&(sc.ch as u8)));
                        // 'in' or 'do' may be construct keywords
                        if cmd_state == CmdState::Word {
                            if identifier_bytes == b"in" && keyword_ends {
                                cmd_state_new = CmdState::Body;
                            } else if identifier_bytes == b"do" && keyword_ends {
                                cmd_state_new = CmdState::Start;
                            } else {
                                sc.change_state(identifier_style);
                            }
                            sc.set_state(SCE_SH_DEFAULT | inside_command);
                        } else {
                            // a 'test' keyword starts a test expression
                            if identifier_bytes == b"test" {
                                if cmd_state == CmdState::Start && keyword_ends {
                                    cmd_state_new = CmdState::Test;
                                } else {
                                    sc.change_state(identifier_style);
                                }
                            }
                            // detect bash construct keywords
                            else if self.bash_struct.in_list(&identifier_bytes) {
                                if cmd_state == CmdState::Start && keyword_ends {
                                    cmd_state_new = CmdState::Start;
                                } else {
                                    sc.change_state(identifier_style);
                                }
                            }
                            // 'for'|'case'|'select' needs 'in'|'do' to be highlighted later
                            else if self.bash_struct_in.in_list(&identifier_bytes) {
                                if cmd_state == CmdState::Start && keyword_ends {
                                    cmd_state_new = CmdState::Word;
                                } else {
                                    sc.change_state(identifier_style);
                                }
                            }
                            // disambiguate option items and file test operators
                            else if identifier_bytes.starts_with(b"-") {
                                if !crate::AnyOf!(
                                    cmd_state,
                                    CmdState::Test,
                                    CmdState::SingleBracket,
                                    CmdState::DoubleBracket
                                ) || !keyword_ends
                                    || !self
                                        .is_test_operator(&identifier_bytes, &set_single_char_op)
                                {
                                    sc.change_state(identifier_style);
                                }
                            }
                            // disambiguate keywords and identifiers
                            else if cmd_state != CmdState::Start
                                || !(self.keywords.in_list(&identifier_bytes) && keyword_ends)
                            {
                                sc.change_state(identifier_style);
                            }
                            sc.set_state(SCE_SH_DEFAULT | inside_command);
                        }
                    }
                }
                SCE_SH_IDENTIFIER => {
                    if !set_word.contains(sc.ch)
                        || (cmd_state == CmdState::Arithmetic && !set_word_start.contains(sc.ch))
                    {
                        let identifier_bytes = sc.current_view().to_vec();
                        let sub_style = self
                            .sub_styles
                            .classifier(classifier_identifiers_base)
                            .value_for(&identifier_bytes);
                        if sub_style >= 0 {
                            sc.change_state(sub_style | inside_command);
                        }
                        sc.set_state(SCE_SH_DEFAULT | inside_command);
                    }
                }
                SCE_SH_NUMBER => {
                    'number_switch: {
                        digit = translate_bash_digit(sc.ch);
                        if num_base == BASH_BASE_DECIMAL {
                            if sc.ch == i32::from(b'#') {
                                let number = sc.current_view().to_vec();
                                num_base = get_bash_number_base(&number);
                                if num_base != BASH_BASE_ERROR {
                                    break 'number_switch;
                                }
                            } else if is_a_digit(sc.ch) {
                                break 'number_switch;
                            }
                        } else if num_base == BASH_BASE_HEX {
                            if is_a_digit_in_base(sc.ch, 16) {
                                break 'number_switch;
                            }
                        } else if num_base == BASH_BASE_ERROR {
                            if digit <= 9 {
                                break 'number_switch;
                            }
                        } else {
                            // DD#DDDD number style handling
                            if digit != BASH_BASE_ERROR {
                                if num_base <= 36 {
                                    // case-insensitive if base<=36
                                    if digit >= 36 {
                                        digit -= 26;
                                    }
                                }
                                if digit < num_base {
                                    break 'number_switch;
                                }
                                if digit <= 9 {
                                    num_base = BASH_BASE_ERROR;
                                    break 'number_switch;
                                }
                            }
                        }
                        // fallthrough when number is at an end or error
                        if num_base == BASH_BASE_ERROR {
                            sc.change_state(SCE_SH_ERROR | inside_command);
                        } else if digit < 62
                            || digit == 63
                            || (cmd_state != CmdState::Arithmetic
                                && (sc.ch == i32::from(b'-')
                                    || (sc.ch == i32::from(b'.')
                                        && sc.ch_next != i32::from(b'.'))))
                        {
                            // current character is alpha numeric, underscore, hyphen or dot
                            sc.change_state(SCE_SH_IDENTIFIER | inside_command);
                            break 'number_switch;
                        }
                        sc.set_state(SCE_SH_DEFAULT | inside_command);
                    }
                }
                SCE_SH_COMMENTLINE => {
                    if sc.match_line_end() {
                        sc.set_state(SCE_SH_DEFAULT | inside_command);
                    }
                }
                SCE_SH_HERE_DELIM => {
                    // From Bash info:
                    // ---------------
                    // Specifier format is: <<[-]WORD
                    // Optional '-' is for removal of leading tabs from here-doc.
                    // Whitespace acceptable after <<[-] operator
                    if here_doc.state == 0 {
                        // '<<' encountered
                        here_doc.quote = sc.ch_next;
                        here_doc.quoted = false;
                        here_doc.escaped = false;
                        here_doc.backslash_count = 0;
                        here_doc.delimiter_length = 0;
                        here_doc.delimiter[here_doc.delimiter_length] = 0;
                        if sc.ch_next == i32::from(b'\'') || sc.ch_next == i32::from(b'"') {
                            // a quoted here-doc delimiter (' or ")
                            sc.forward();
                            here_doc.quoted = true;
                            here_doc.state = 1;
                        } else if set_here_doc.contains(sc.ch_next)
                            || (sc.ch_next == i32::from(b'=')
                                && cmd_state != CmdState::Arithmetic)
                        {
                            // an unquoted here-doc delimiter, no special handling
                            here_doc.state = 1;
                        } else if sc.ch_next == i32::from(b'<') {
                            // HERE string <<<
                            sc.forward();
                            sc.forward_set_state(SCE_SH_DEFAULT | inside_command);
                        } else if is_a_space(sc.ch_next) {
                            // eat whitespace
                        } else if set_left_shift.contains(sc.ch_next)
                            || (sc.ch_next == i32::from(b'=')
                                && cmd_state == CmdState::Arithmetic)
                        {
                            // left shift <<$var or <<= cases
                            sc.change_state(SCE_SH_OPERATOR | inside_command);
                            sc.forward_set_state(SCE_SH_DEFAULT | inside_command);
                        } else {
                            // symbols terminates; deprecated zero-length delimiter
                            here_doc.state = 1;
                        }
                    } else if here_doc.state == 1 {
                        // collect the delimiter
                        // * if single quoted, there's no escape
                        // * if double quoted, there are \\ and \" escapes
                        if here_doc.quoted
                            && sc.ch == here_doc.quote
                            && (here_doc.backslash_count & 1) == 0
                        {
                            // closing quote => end of delimiter
                            sc.forward_set_state(SCE_SH_DEFAULT | inside_command);
                        } else if sc.ch == i32::from(b'\\') && here_doc.quote != i32::from(b'\'')
                        {
                            here_doc.escaped = true;
                            here_doc.backslash_count += 1;
                            if (here_doc.backslash_count & 1) == 0
                                || (here_doc.quoted
                                    && !crate::AnyOf!(
                                        sc.ch_next,
                                        i32::from(b'"'),
                                        i32::from(b'\\')
                                    ))
                            {
                                // in quoted prefixes only \ and the quote eat the escape
                                here_doc.append(sc.ch);
                            } else {
                                // skip escape prefix
                            }
                        } else if here_doc.quoted
                            || set_here_doc2.contains(sc.ch)
                            || (is_a_graphic(sc.ch) && (here_doc.backslash_count & 1) != 0)
                        {
                            here_doc.backslash_count = 0;
                            here_doc.append(sc.ch);
                        } else {
                            sc.set_state(SCE_SH_DEFAULT | inside_command);
                        }
                        if here_doc.delimiter_length >= HERE_DELIM_MAX - 1 {
                            // force blowup
                            sc.set_state(SCE_SH_ERROR | inside_command);
                            here_doc.state = 0;
                        }
                    }
                }
                SCE_SH_SCALAR => {
                    // variable names
                    if !set_param.contains(sc.ch) {
                        let identifier_bytes = sc.current_view().to_vec();
                        let sub_style = self
                            .sub_styles
                            .classifier(classifier_scalars_base)
                            .value_for(&identifier_bytes[1..]); // skip the $
                        if sub_style >= 0 {
                            sc.change_state(sub_style | inside_command);
                        }
                        if sc.length_current() == 1 {
                            // Special variable
                            sc.forward();
                        }
                        sc.set_state(quote_stack.state | inside_command);
                        continue 'outer;
                    }
                }
                SCE_SH_HERE_Q
                | SCE_SH_STRING // delimited styles, can nest
                | SCE_SH_PARAM  // ${parameter}
                | SCE_SH_BACKTICKS => {
                    let in_here_q = mask_command(sc.state) == SCE_SH_HERE_Q;
                    let mut terminal = false;
                    if in_here_q && sc.at_line_start && quote_stack.current.style == QuoteStyle::HereDoc {
                        sc.set_state(SCE_SH_HERE_Q | inside_command);
                        if here_doc.indent {
                            // tabulation prefix
                            while sc.ch == i32::from(b'\t') {
                                sc.forward();
                            }
                        }
                        if (sc.current_pos as SciPosition
                            + here_doc.delimiter_length as SciPosition)
                            == sc.line_end
                            && (here_doc.delimiter_length == 0
                                || sc.matches(
                                    &here_doc.delimiter[..here_doc.delimiter_length],
                                ))
                        {
                            if here_doc.delimiter_length != 0 {
                                sc.set_state(SCE_SH_HERE_DELIM | inside_command);
                                while !sc.match_line_end() {
                                    sc.forward();
                                }
                            }
                            quote_stack.pop();
                            sc.set_state(SCE_SH_DEFAULT | quote_stack.inside_command);
                            terminal = true;
                        }
                    }
                    if !terminal
                        && (!in_here_q || !(here_doc.quoted || here_doc.escaped))
                    {
                        // fall through to handle nested shell expansions
                        if sc.ch == i32::from(b'\\') {
                            if quote_stack.current.style != QuoteStyle::Literal {
                                quote_stack.escape(&mut sc);
                            }
                        } else if sc.ch == quote_stack.current.down {
                            if quote_stack.count_down(&mut sc, &mut cmd_state) {
                                continue 'outer;
                            }
                        } else if sc.ch == quote_stack.current.up {
                            if quote_stack.current.style != QuoteStyle::Parameter {
                                quote_stack.current.count += 1;
                            }
                        } else {
                            if quote_stack.current.style == QuoteStyle::String
                                || quote_stack.current.style == QuoteStyle::HereDoc
                                || quote_stack.current.style == QuoteStyle::LString
                            {
                                // do nesting for "string", $"locale-string", heredoc
                                let styling_inside =
                                    self.options.styling_inside(mask_command(sc.state));
                                if sc.ch == i32::from(b'`') {
                                    quote_stack.push(
                                        sc.ch,
                                        QuoteStyle::Backtick,
                                        sc.state,
                                        cmd_state,
                                    );
                                    if styling_inside {
                                        sc.set_state(SCE_SH_BACKTICKS | inside_command);
                                    }
                                } else if sc.ch == i32::from(b'$')
                                    && !crate::AnyOf!(
                                        sc.ch_next,
                                        i32::from(b'"'),
                                        i32::from(b'\'')
                                    )
                                {
                                    quote_stack.expand(&mut sc, &mut cmd_state, styling_inside);
                                    continue 'outer;
                                }
                            } else if quote_stack.current.style == QuoteStyle::Command
                                || quote_stack.current.style == QuoteStyle::Parameter
                                || quote_stack.current.style == QuoteStyle::Backtick
                            {
                                // do nesting for $(command), `command`, ${parameter}
                                let styling_inside =
                                    self.options.styling_inside(mask_command(sc.state));
                                if sc.ch == i32::from(b'\'') {
                                    if styling_inside {
                                        quote_stack.state = sc.state;
                                        sc.set_state(SCE_SH_CHARACTER | inside_command);
                                    } else {
                                        quote_stack.push(
                                            sc.ch,
                                            QuoteStyle::Literal,
                                            sc.state,
                                            cmd_state,
                                        );
                                    }
                                } else if sc.ch == i32::from(b'"') {
                                    quote_stack.push(
                                        sc.ch,
                                        QuoteStyle::String,
                                        sc.state,
                                        cmd_state,
                                    );
                                    if styling_inside {
                                        sc.set_state(SCE_SH_STRING | inside_command);
                                    }
                                } else if sc.ch == i32::from(b'`') {
                                    quote_stack.push(
                                        sc.ch,
                                        QuoteStyle::Backtick,
                                        sc.state,
                                        cmd_state,
                                    );
                                    if styling_inside {
                                        sc.set_state(SCE_SH_BACKTICKS | inside_command);
                                    }
                                } else if sc.ch == i32::from(b'$') {
                                    quote_stack.expand(&mut sc, &mut cmd_state, styling_inside);
                                    continue 'outer;
                                }
                            }
                        }
                    }
                }
                SCE_SH_CHARACTER => {
                    // singly-quoted strings
                    if sc.ch == i32::from(b'\'') {
                        sc.forward_set_state(quote_stack.state | inside_command);
                        continue 'outer;
                    }
                }
                _ => {}
            }

            // Must check end of HereDoc state 1 before default state is handled
            if here_doc.state == 1 && sc.match_line_end() {
                // Begin of here-doc (the line after the here-doc delimiter):
                // Lexically, the here-doc starts from the next line after the >>, but the
                // first line of here-doc seem to follow the style of the last EOL sequence
                here_doc.state = 2;
                if here_doc.quoted {
                    if mask_command(sc.state) == SCE_SH_HERE_DELIM {
                        // Missing quote at end of string! Syntax error in bash 4.3
                        // Mark this bit as an error, do not colour any here-doc
                        sc.change_state(SCE_SH_ERROR | inside_command);
                        sc.set_state(SCE_SH_DEFAULT | inside_command);
                    } else {
                        // HereDoc.Quote always == '\''
                        sc.set_state(SCE_SH_HERE_Q | inside_command);
                        quote_stack.start(-1, QuoteStyle::HereDoc, SCE_SH_DEFAULT, cmd_state);
                    }
                } else if here_doc.delimiter_length == 0 {
                    // no delimiter, illegal (but '' and "" are legal)
                    sc.change_state(SCE_SH_ERROR | inside_command);
                    sc.set_state(SCE_SH_DEFAULT | inside_command);
                } else {
                    sc.set_state(SCE_SH_HERE_Q | inside_command);
                    quote_stack.start(-1, QuoteStyle::HereDoc, SCE_SH_DEFAULT, cmd_state);
                }
            }

            // update cmdState about the current command segment
            if style_prev != SCE_SH_DEFAULT && mask_command(sc.state) == SCE_SH_DEFAULT {
                cmd_state = cmd_state_new;
            }
            // Determine if a new state should be entered.
            if mask_command(sc.state) == SCE_SH_DEFAULT {
                if sc.ch == i32::from(b'\\') {
                    // Bash can escape any non-newline as a literal
                    sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                    quote_stack.escape(&mut sc);
                } else if is_a_digit(sc.ch) {
                    sc.set_state(SCE_SH_NUMBER | inside_command);
                    num_base = BASH_BASE_DECIMAL;
                    if sc.ch == i32::from(b'0') {
                        // hex,octal
                        if sc.ch_next == i32::from(b'x') || sc.ch_next == i32::from(b'X') {
                            num_base = BASH_BASE_HEX;
                            sc.forward();
                        } else if is_a_digit(sc.ch_next) {
                            // PEDANTIC_OCTAL disabled
                        }
                    }
                } else if set_word_start.contains(sc.ch) {
                    sc.set_state(
                        if cmd_state == CmdState::Arithmetic {
                            SCE_SH_IDENTIFIER
                        } else {
                            SCE_SH_WORD
                        } | inside_command,
                    );
                } else if sc.ch == i32::from(b'#') {
                    if style_prev != SCE_SH_WORD
                        && style_prev != SCE_SH_IDENTIFIER
                        && (sc.current_pos == 0 || set_meta_character.contains(sc.ch_prev))
                    {
                        sc.set_state(SCE_SH_COMMENTLINE | inside_command);
                    } else {
                        sc.set_state(SCE_SH_WORD | inside_command);
                    }
                    // handle some zsh features within arithmetic expressions only
                    if cmd_state == CmdState::Arithmetic {
                        if sc.ch_prev == i32::from(b'[') {
                            // [#8] [##8] output digit setting
                            sc.set_state(SCE_SH_WORD | inside_command);
                            if sc.ch_next == i32::from(b'#') {
                                sc.forward();
                            }
                        } else if sc.matches(b"##^") && is_upper_case(sc.get_relative(3, 0)) {
                            // ##^A
                            sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                            sc.forward_by(3);
                        } else if sc.ch_next == i32::from(b'#')
                            && !is_a_space(sc.get_relative(2, 0))
                        {
                            // ##a
                            sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                            sc.forward_by(2);
                        } else if set_word_start.contains(sc.ch_next) {
                            // #name
                            sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                        }
                    }
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_SH_STRING | inside_command);
                    quote_stack.start(sc.ch, QuoteStyle::String, SCE_SH_DEFAULT, cmd_state);
                } else if sc.ch == i32::from(b'\'') {
                    quote_stack.state = SCE_SH_DEFAULT;
                    sc.set_state(SCE_SH_CHARACTER | inside_command);
                } else if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_SH_BACKTICKS | inside_command);
                    quote_stack.start(sc.ch, QuoteStyle::Backtick, SCE_SH_DEFAULT, cmd_state);
                } else if sc.ch == i32::from(b'$') {
                    quote_stack.expand(&mut sc, &mut cmd_state, true);
                    continue 'outer;
                } else if cmd_state != CmdState::Arithmetic && sc.matches2(b'<', b'<') {
                    sc.set_state(SCE_SH_HERE_DELIM | inside_command);
                    here_doc.state = 0;
                    if sc.get_relative(2, 0) == i32::from(b'-') {
                        // <<- indent case
                        here_doc.indent = true;
                        sc.forward();
                    } else {
                        here_doc.indent = false;
                    }
                } else if sc.ch == i32::from(b'-')
                    // test operator or short and long option
                    && cmd_state != CmdState::Arithmetic
                    && sc.ch_prev != i32::from(b'~')
                    && !is_a_digit(sc.ch_next)
                {
                    if is_a_space(sc.ch_prev) || set_meta_character.contains(sc.ch_prev) {
                        sc.set_state(SCE_SH_WORD | inside_command);
                    } else {
                        sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                    }
                } else if set_bash_operator.contains(sc.ch) {
                    let mut is_cmd_delim = false;
                    sc.set_state(SCE_SH_OPERATOR | inside_command);
                    // arithmetic expansion and command substitution
                    if quote_stack.current.style == QuoteStyle::Arithmetic
                        || quote_stack.current.style == QuoteStyle::CommandInside
                    {
                        if sc.ch == quote_stack.current.down {
                            if quote_stack.count_down(&mut sc, &mut cmd_state) {
                                continue 'outer;
                            }
                        } else if sc.ch == quote_stack.current.up {
                            quote_stack.current.count += 1;
                        }
                    }
                    // globs have no whitespace, do not appear in arithmetic expressions
                    if cmd_state != CmdState::Arithmetic
                        && sc.ch == i32::from(b'(')
                        && sc.ch_next != i32::from(b'(')
                    {
                        let i = glob_scan(&mut sc);
                        if i > 1 {
                            sc.set_state(SCE_SH_IDENTIFIER | inside_command);
                            sc.forward_by(i as SciPosition + 1);
                            continue 'outer;
                        }
                    }
                    // handle opening delimiters for test/arithmetic expressions - ((,[[,[
                    if cmd_state == CmdState::Start || cmd_state == CmdState::Body {
                        if sc.matches2(b'(', b'(') {
                            cmd_state = CmdState::Arithmetic;
                            sc.forward();
                        } else if sc.matches2(b'[', b'[') && is_a_space(sc.get_relative(2, 0)) {
                            cmd_state = CmdState::DoubleBracket;
                            sc.forward();
                        } else if sc.ch == i32::from(b'[') && is_a_space(sc.ch_next) {
                            cmd_state = CmdState::SingleBracket;
                        }
                    }
                    // special state -- for ((x;y;z)) in ... looping
                    if cmd_state == CmdState::Word && sc.matches2(b'(', b'(') {
                        cmd_state = CmdState::Arithmetic;
                        sc.forward_by(2);
                        continue 'outer;
                    }
                    // handle command delimiters in command Start|Body|Word state, also Test if
                    // 'test' or '[]'
                    if (cmd_state as i32) < CmdState::DoubleBracket as i32 {
                        let mut delimiter = [0u8; 10];
                        delimiter[0] = sc.ch as u8;
                        if set_bash_operator.contains(sc.ch_next) {
                            delimiter[1] = sc.ch_next as u8;
                            is_cmd_delim = self.cmd_delimiter.in_list(&delimiter[..2]);
                            if is_cmd_delim {
                                sc.forward();
                            }
                        }
                        if !is_cmd_delim {
                            delimiter[1] = 0;
                            is_cmd_delim = self.cmd_delimiter.in_list(&delimiter[..1]);
                        }
                        if is_cmd_delim {
                            cmd_state = CmdState::Delimiter;
                            sc.forward();
                            continue 'outer;
                        }
                    }
                    // handle closing delimiters for test/arithmetic expressions - )),]],]
                    if cmd_state == CmdState::Arithmetic && sc.matches2(b')', b')') {
                        cmd_state = CmdState::Body;
                        sc.forward();
                    } else if sc.ch == i32::from(b']') && is_a_space(sc.ch_prev) {
                        if cmd_state == CmdState::SingleBracket {
                            cmd_state = CmdState::Body;
                        } else if cmd_state == CmdState::DoubleBracket
                            && sc.ch_next == i32::from(b']')
                        {
                            cmd_state = CmdState::Body;
                            sc.forward();
                        }
                    }
                }
            }

            sc.forward();
        }
        sc.complete();
        if mask_command(sc.state) == SCE_SH_HERE_Q {
            let length = sc.styler.length();
            let pos = sc.current_pos;
            sc.styler.change_lexer_state(pos as SciPosition, length);
        }
        sc.complete();
    }

    fn fold_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        mut init_style: i32,
        doc: &mut dyn Document,
    ) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let mut start_pos = start_pos as SciPosition;
        let end_pos = start_pos + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos);
        // Backtrack to previous line in case need to fix its fold status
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
        let mut ch_next = styler.char_at(start_pos);
        let mut style_next = mask_command(styler.style_index_at(start_pos));
        let mut style = mask_command(init_style);
        let mut wordlen = 0;
        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = mask_command(styler.style_index_at(i + 1));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            // Comment folding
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

            match style {
                SCE_SH_WORD => {
                    wordlen += 1;
                    if style_next != style {
                        let word = styler
                            .range_view(i - wordlen as SciPosition + 1, i + 1)
                            .to_vec();
                        wordlen = 0;
                        let word_str = String::from_utf8_lossy(&word).into_owned();
                        if in_list(&word_str, &["if", "case", "do"]) {
                            level_current += 1;
                        } else if in_list(&word_str, &["fi", "esac", "done"]) {
                            level_current -= 1;
                        }
                    }
                }
                SCE_SH_OPERATOR => {
                    if ch == b'{' {
                        level_current += 1;
                    } else if ch == b'}' {
                        level_current -= 1;
                    }
                }
                // Here Document folding
                SCE_SH_HERE_DELIM => {
                    if style_prev == SCE_SH_HERE_Q {
                        level_current -= 1;
                    } else if style_prev != SCE_SH_HERE_DELIM {
                        if ch == b'<' && ch_next == b'<' {
                            if styler.safe_get_char_at(i + 2, b' ') != b'<' {
                                level_current += 1;
                            }
                        }
                    }
                }
                SCE_SH_HERE_Q => {
                    if style_next == SCE_SH_DEFAULT {
                        level_current -= 1;
                    }
                }
                _ => {}
            }

            if at_eol {
                let lev = level_prev
                    | fold_level_flags(
                        level_prev,
                        level_current,
                        visible_chars == 0 && self.options.fold_compact,
                        visible_chars > 0,
                    );
                styler.set_level_if_different(line_current, lev);
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        // Fill in the real level of the next line, keeping the current flags as they will be
        // filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

impl Lexer5 for LexerBash {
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
            if key == "lexer.bash.special.parameter" {
                self.set_param_start = CharacterSet::new(SetBase::AlphaNum, "_", false);
                let parameter = if self.options.special_parameter.is_empty() {
                    BASH_SPECIAL_PARAMETER.as_bytes().to_vec()
                } else {
                    self.options.special_parameter.clone()
                };
                let as_str = String::from_utf8_lossy(&parameter).into_owned();
                self.set_param_start.add_string(&as_str);
            }
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        join_word_list_descriptions(&BASH_WORD_LIST_DESCRIPTION)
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

    fn lex(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        self.lex_doc(start_pos, length, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.fold_doc(start_pos, length, init_style, doc);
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
        self.sub_styles.free();
    }

    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        self.sub_styles.set_identifiers(style, identifiers, false);
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        self.sub_styles.distance_to_secondary_styles()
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
        "bash".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_BASH
    }
}

/// Module descriptor for the `bash` lexer.
pub static LM_BASH: LexerModule = LexerModule {
    language: SCLEX_BASH,
    language_name: "bash",
    word_list_descriptions: Some(&BASH_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerBash::new()),
};
