//! Lexer for Verilog / SystemVerilog.
//!
//! Port of Lexilla's `lexers/LexVerilog.cxx`: identifiers classified against
//! five keyword lists with the port-styling `input`/`output`/`inout`/`.port`
//! line-state machine, numbers including `'h`-style literals, strings with
//! EOL error style, `//` and `/* */` comments with documentation keywords,
//! escaped identifiers, `` ` `` preprocessor directives with the full
//! `ifdef/else/elsif/endif/define/undef/undefineall` machinery (the
//! definition table, the per-line `LinePPState` history and the
//! inactive-code `activeFlag` style bit), `protected` regions, and the
//! keyword-driven folder with `begin`/`end`, case/fork/class variants,
//! `extern`/`wait`/`typedef` line states and comment folding.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::too_many_arguments,
    clippy::manual_range_patterns
)]

use crate::character_category::LexicalClass;
use crate::character_set::{
    CharacterSet, SetBase, is_a_digit, is_alpha_numeric, isoperator, isspacechar,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, join_word_list_descriptions, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;
use std::collections::BTreeMap;

const VERILOG_WORD_LISTS: &[&str] = &[
    "Primary keywords and identifiers",
    "Secondary keywords and identifiers",
    "System Tasks",
    "User defined tasks and identifiers",
    "Documentation comment keywords",
    "Preprocessor definitions",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Verilog SCLEX_VERILOG SCE_V_:
    LexicalClass {
        value: 0,
        name: "SCE_V_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_V_COMMENT",
        tags: "comment block",
        description: "Comment",
    },
    LexicalClass {
        value: 2,
        name: "SCE_V_COMMENTLINE",
        tags: "comment line",
        description: "Comment Line",
    },
    LexicalClass {
        value: 3,
        name: "SCE_V_COMMENTLINEBANG",
        tags: "comment line documentation",
        description: "Comment Line (bang)",
    },
    LexicalClass {
        value: 4,
        name: "SCE_V_NUMBER",
        tags: "literal numeric",
        description: "Number",
    },
    LexicalClass {
        value: 5,
        name: "SCE_V_WORD",
        tags: "keyword",
        description: "Keyword",
    },
    LexicalClass {
        value: 6,
        name: "SCE_V_STRING",
        tags: "literal string",
        description: "String",
    },
    LexicalClass {
        value: 7,
        name: "SCE_V_WORD2",
        tags: "keyword",
        description: "Keyword (secondary)",
    },
    LexicalClass {
        value: 8,
        name: "SCE_V_WORD3",
        tags: "keyword",
        description: "Keyword (system task)",
    },
    LexicalClass {
        value: 9,
        name: "SCE_V_PREPROCESSOR",
        tags: "keyword preprocessor",
        description: "Preprocessor",
    },
    LexicalClass {
        value: 10,
        name: "SCE_V_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    LexicalClass {
        value: 11,
        name: "SCE_V_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: 12,
        name: "SCE_V_STRINGEOL",
        tags: "error literal string",
        description: "String (end of line)",
    },
    LexicalClass {
        value: 19,
        name: "SCE_V_USER",
        tags: "identifier",
        description: "User defined tasks and identifiers",
    },
    LexicalClass {
        value: 20,
        name: "SCE_V_COMMENT_WORD",
        tags: "comment keyword",
        description: "Documentation comment keyword",
    },
    LexicalClass {
        value: 21,
        name: "SCE_V_INPUT",
        tags: "keyword",
        description: "Input port",
    },
    LexicalClass {
        value: 22,
        name: "SCE_V_OUTPUT",
        tags: "keyword",
        description: "Output port",
    },
    LexicalClass {
        value: 23,
        name: "SCE_V_INOUT",
        tags: "keyword",
        description: "Input/Output port",
    },
    LexicalClass {
        value: 24,
        name: "SCE_V_PORT_CONNECT",
        tags: "operator",
        description: "Port connect",
    },
];

/// `LinePPState`.
#[derive(Clone, Copy, Default)]
struct LinePpState {
    state: i32,
    if_taken: i32,
    level: i32,
}

impl LinePpState {
    fn new() -> Self {
        Self {
            state: 0,
            if_taken: 0,
            level: -1,
        }
    }

    fn valid_level(&self) -> bool {
        (0..32).contains(&self.level)
    }

    fn mask_level(&self) -> i32 {
        if self.level >= 0 { 1 << self.level } else { 1 }
    }

    fn is_inactive(&self) -> bool {
        self.state != 0
    }

    fn current_if_taken(&self) -> bool {
        (self.if_taken & self.mask_level()) != 0
    }

    fn start_section(&mut self, on: bool) {
        self.level += 1;
        if self.valid_level() {
            if on {
                self.state &= !self.mask_level();
                self.if_taken |= self.mask_level();
            } else {
                self.state |= self.mask_level();
                self.if_taken &= !self.mask_level();
            }
        }
    }

    fn end_section(&mut self) {
        if self.valid_level() {
            self.state &= !self.mask_level();
            self.if_taken &= !self.mask_level();
        }
        self.level -= 1;
    }

    fn invert_current_level(&mut self) {
        if self.valid_level() {
            self.state ^= self.mask_level();
            self.if_taken |= self.mask_level();
        }
    }
}

/// `PPStates`.
#[derive(Default)]
struct PpStates {
    vlls: Vec<LinePpState>,
}

impl PpStates {
    fn for_line(&self, line: isize) -> LinePpState {
        if (line > 0) && (self.vlls.len() > line as usize) {
            self.vlls[line as usize]
        } else {
            LinePpState::new()
        }
    }

    fn add(&mut self, line: isize, lls: LinePpState) {
        if self.vlls.len() <= line as usize {
            self.vlls.resize(line as usize + 1, LinePpState::new());
        }
        self.vlls[line as usize] = lls;
    }
}

/// `PPDefinition`.
#[derive(Clone)]
struct PpDefinition {
    line: isize,
    key: String,
    value: String,
    is_undef: bool,
    arguments: String,
}

impl PpDefinition {
    fn new(line: isize, key: String, value: String) -> Self {
        Self {
            line,
            key,
            value,
            is_undef: false,
            arguments: String::new(),
        }
    }

    fn with_args(line: isize, key: String, value: String, arguments: String) -> Self {
        Self {
            line,
            key,
            value,
            is_undef: false,
            arguments,
        }
    }

    fn undef(line: isize, key: String) -> Self {
        Self {
            line,
            key,
            value: String::new(),
            is_undef: true,
            arguments: String::new(),
        }
    }
}

/// `SymbolValue`. The stored value/arguments mirror the reference table; the
/// lexer only ever queries membership.
#[derive(Clone, Default)]
struct SymbolValue {
    #[allow(dead_code)]
    value: String,
    #[allow(dead_code)]
    arguments: String,
}

impl SymbolValue {
    fn new(value: &str, arguments: &str) -> Self {
        Self {
            value: value.to_string(),
            arguments: arguments.to_string(),
        }
    }
}

type SymbolTable = BTreeMap<String, SymbolValue>;

/// Options used for `LexerVerilog` (`OptionsVerilog`).
#[derive(Clone, Copy)]
struct OptionsVerilog {
    fold_comment: bool,
    fold_preprocessor: bool,
    fold_preprocessor_else: bool,
    fold_compact: bool,
    fold_at_else: bool,
    fold_at_module: bool,
    track_preprocessor: bool,
    update_preprocessor: bool,
    port_styling: bool,
    all_uppercase_doc_keyword: bool,
}

impl Default for OptionsVerilog {
    // The explicit defaults mirror the reference constructor.
    #[allow(clippy::derivable_impls)]
    fn default() -> Self {
        Self {
            fold_comment: false,
            fold_preprocessor: false,
            fold_preprocessor_else: false,
            fold_compact: false,
            fold_at_else: false,
            fold_at_module: false,
            // for backwards compatibility, preprocessor functionality is disabled by default
            track_preprocessor: false,
            update_preprocessor: false,
            // for backwards compatibility, treat input/output/inout as regular keywords
            port_styling: false,
            // for backwards compatibility, don't treat all uppercase identifiers as documentation keywords
            all_uppercase_doc_keyword: false,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsVerilog> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold.comment",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_comment, v),
        "This option enables folding multi-line comments when using the Verilog lexer.",
    );
    os.define_property_bool(
        "fold.preprocessor",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_preprocessor, v),
        "This option enables folding preprocessor directives when using the Verilog lexer.",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.at.else",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_at_else, v),
        "This option enables folding on the else line of an if statement.",
    );
    os.define_property_bool(
        "fold.verilog.flags",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_at_module, v),
        "This option enables folding module definitions. Typically source files \
contain only one module definition so this option is somewhat useless.",
    );
    os.define_property_bool(
        "lexer.verilog.track.preprocessor",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.track_preprocessor, v),
        "Set to 1 to interpret `if/`else/`endif to grey out code that is not active.",
    );
    os.define_property_bool(
        "lexer.verilog.update.preprocessor",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.update_preprocessor, v),
        "Set to 1 to update preprocessor definitions when `define, `undef, or `undefineall found.",
    );
    os.define_property_bool(
        "lexer.verilog.portstyling",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.port_styling, v),
        "Set to 1 to style input, output, and inout ports differently from regular keywords.",
    );
    os.define_property_bool(
        "lexer.verilog.allupperkeywords",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.all_uppercase_doc_keyword, v),
        "Set to 1 to style identifiers that are all uppercase as documentation keyword.",
    );
    os.define_property_bool(
        "lexer.verilog.fold.preprocessor.else",
        |o: &mut OptionsVerilog, v| set_option_value_bool(&mut o.fold_preprocessor_else, v),
        "This option enables folding on `else and `elsif preprocessor directives.",
    );
    os.define_word_list_sets(VERILOG_WORD_LISTS);
    os
}

fn is_a_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'\'') || ch == i32::from(b'$')
}

fn is_a_word_start(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'$')
}

fn all_upper_case(a: &[u8]) -> bool {
    a.iter().all(|&b| !b.is_ascii_lowercase())
}

/// `IsSpaceOrTab`.
fn is_space_or_tab(ch: i32) -> bool {
    ch == i32::from(b' ') || ch == i32::from(b'\t')
}

/// `GetRestOfLine`.
fn get_rest_of_line(styler: &mut LexAccessor<'_>, start: isize, allow_space: bool) -> String {
    let mut rest_of_line = String::new();
    let mut i: isize = 0;
    let mut ch = styler.safe_get_char_at(start, b'\n');
    let end_line = styler.line_end(styler.get_line(start));
    while ((start + i) < end_line) && (ch != b'\r') {
        let ch_next = styler.safe_get_char_at(start + i + 1, b'\n');
        if ch == b'/' && (ch_next == b'/' || ch_next == b'*') {
            break;
        }
        if allow_space || (ch != b' ') {
            rest_of_line.push(ch as char);
        }
        i += 1;
        ch = ch_next;
    }
    rest_of_line
}

const KW_OTHER: i32 = 0;
const KW_DOT: i32 = 0x100;
const KW_INPUT: i32 = 0x200;
const KW_OUTPUT: i32 = 0x300;
const KW_INOUT: i32 = 0x400;
const KW_PROTECTED: i32 = 0x800;
const ACTIVE_FLAG: i32 = 0x40;

// states at end of line (EOL) during fold operations:
//              foldExternFlag: EOL while parsing an extern function/task declaration terminated by ';'
//              foldWaitDisableFlag: EOL while parsing wait or disable statement, terminated by "fork" or '('
//              typdefFlag: EOL while parsing typedef statement, terminated by ';'
const FOLD_EXTERN_FLAG: i32 = 0x01;
const FOLD_WAIT_DISABLE_FLAG: i32 = 0x02;
const TYPEDEF_FLAG: i32 = 0x04;
const PROTECTED_FLAG: i32 = 0x08;

fn mask_active(style: i32) -> i32 {
    style & !ACTIVE_FLAG
}

pub struct LexerVerilog {
    set_word: CharacterSet,
    keywords: Vec<WordList>,
    options: OptionsVerilog,
    option_set: OptionSet<OptionsVerilog>,
    pp_definitions_start: SymbolTable,
    pp_define_history: Vec<PpDefinition>,
    vlls: PpStates,
    fold_state: BTreeMap<isize, i32>,
}

impl Default for LexerVerilog {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerVerilog {
    pub fn new() -> Self {
        Self {
            set_word: CharacterSet::new(SetBase::AlphaNum, "._", true),
            keywords: (0..6).map(|_| WordList::new(false)).collect(),
            options: OptionsVerilog::default(),
            option_set: make_option_set(),
            pp_definitions_start: SymbolTable::new(),
            pp_define_history: Vec::new(),
            vlls: PpStates::default(),
            fold_state: BTreeMap::new(),
        }
    }

    /// `Tokenize`.
    fn tokenize(&self, expr: &str) -> Vec<String> {
        // Break into tokens
        let mut tokens = Vec::new();
        let bytes = expr.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            let mut word = Vec::new();
            if self.set_word.contains(i32::from(bytes[i])) {
                // Identifiers and numbers
                while i < bytes.len() && self.set_word.contains(i32::from(bytes[i])) {
                    word.push(bytes[i]);
                    i += 1;
                }
            } else if is_space_or_tab(i32::from(bytes[i])) {
                while i < bytes.len() && is_space_or_tab(i32::from(bytes[i])) {
                    i += 1;
                }
                continue;
            } else {
                // Should handle strings, characters, and comments here
                word.push(bytes[i]);
                i += 1;
            }
            tokens.push(String::from_utf8_lossy(&word).into_owned());
        }
        tokens
    }

    /// Rebuild `pp_definitions_start` from keyword list 5 (`WordListSet(5)`).
    fn rebuild_definitions(&mut self) {
        self.pp_definitions_start.clear();
        let list = &self.keywords[5];
        for n in 0..list.len() {
            let definition = list.word_at(n).to_vec();
            let equals = definition.iter().position(|&b| b == b'=');
            if let Some(equals) = equals {
                let name = String::from_utf8_lossy(&definition[..equals]).into_owned();
                let val = String::from_utf8_lossy(&definition[equals + 1..]).into_owned();
                let bracket = name.find('(');
                let bracket_end = name.find(')');
                if let (Some(bracket), Some(bracket_end)) = (bracket, bracket_end) {
                    // Macro
                    let args = name[bracket + 1..bracket_end].to_string();
                    let name = name[..bracket].to_string();
                    self.pp_definitions_start
                        .insert(name, SymbolValue::new(&val, &args));
                } else {
                    self.pp_definitions_start
                        .insert(name, SymbolValue::new(&val, ""));
                }
            } else {
                let name = String::from_utf8_lossy(&definition).into_owned();
                self.pp_definitions_start
                    .insert(name, SymbolValue::new("1", ""));
            }
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let mut line_state: i32 = KW_OTHER;
        let mut continuation_line = false;

        let mut cur_line = styler.get_line(start_pos as isize);
        if cur_line > 0 {
            line_state = styler.get_line_state(cur_line - 1);
        }

        // Do not leak onto next line
        let mut init_style = init_style;
        if init_style == SCE_V_STRINGEOL {
            init_style = SCE_V_DEFAULT;
        }

        if (mask_active(init_style) == SCE_V_PREPROCESSOR)
            || (mask_active(init_style) == SCE_V_COMMENTLINE)
            || (mask_active(init_style) == SCE_V_COMMENTLINEBANG)
        {
            // Set continuationLine if last character of previous line is '\'
            if cur_line > 0 {
                let end_line_previous = styler.line_end(cur_line - 1);
                if end_line_previous > 0 {
                    continuation_line =
                        styler.safe_get_char_at(end_line_previous - 1, b' ') == b'\\';
                }
            }
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut preproc = self.vlls.for_line(cur_line);

        let mut definitions_changed = false;

        // Truncate ppDefineHistory before current line

        if !self.options.update_preprocessor {
            self.pp_define_history.clear();
        }

        let invalid_from = self
            .pp_define_history
            .iter()
            .position(|p| p.line > cur_line - 1);
        if let Some(from) = invalid_from {
            self.pp_define_history.truncate(from);
            definitions_changed = true;
        }

        let mut preprocessor_definitions = self.pp_definitions_start.clone();
        for def in &self.pp_define_history {
            if def.is_undef {
                preprocessor_definitions.remove(&def.key);
            } else {
                preprocessor_definitions.insert(
                    def.key.clone(),
                    SymbolValue::new(&def.value, &def.arguments),
                );
            }
        }

        let mut activity_set = if preproc.is_inactive() {
            ACTIVE_FLAG
        } else {
            0
        };
        let mut line_end_next = sc.styler.line_end(cur_line);
        let mut is_escaped_id = false; // true when parsing an escaped Identifier
        let mut is_protected = (line_state & KW_PROTECTED) != 0; // true when parsing a protected region

        while sc.more() {
            if sc.at_line_start {
                if sc.state == SCE_V_STRING {
                    // Prevent SCE_V_STRINGEOL from leaking back to previous line
                    sc.set_state(SCE_V_STRING);
                }
                if (mask_active(sc.state) == SCE_V_PREPROCESSOR) && !continuation_line {
                    sc.set_state(SCE_V_DEFAULT | activity_set);
                }
                if preproc.is_inactive() {
                    activity_set = ACTIVE_FLAG;
                    sc.set_state(sc.state | activity_set);
                }
            }

            if sc.match_line_end() {
                cur_line += 1;
                line_end_next = sc.styler.line_end(cur_line);
                self.vlls.add(cur_line, preproc);
                // Update the line state, so it can be seen by next line
                sc.styler.set_line_state(cur_line, line_state);
                is_escaped_id = false; // EOL terminates an escaped Identifier
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'\\') && (sc.current_pos as isize + 1) >= line_end_next {
                cur_line += 1;
                line_end_next = sc.styler.line_end(cur_line);
                self.vlls.add(cur_line, preproc);
                // Update the line state, so it can be seen by next line
                sc.styler.set_line_state(cur_line, line_state);
                sc.forward();
                if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                    // Even in UTF-8, \r and \n are separate
                    sc.forward();
                }
                continuation_line = true;
                sc.forward();
                continue;
            }

            // for comment keyword: `keywords5` is word list index 4, as in
            // the reference `WordListSet` switch.
            if mask_active(sc.state) == SCE_V_COMMENT_WORD && !is_a_word_char(sc.ch) {
                let state = line_state & 0xff;
                let s = sc.current_view().to_vec();
                let s_str = String::from_utf8_lossy(&s).into_owned();
                if self.keywords[4].in_list_str(&s_str) {
                    sc.change_state(SCE_V_COMMENT_WORD | activity_set);
                } else {
                    sc.change_state(state | activity_set);
                }
                sc.set_state(state | activity_set);
            }

            let at_line_end_before_switch = sc.match_line_end();

            // Determine if the current state should terminate.
            match mask_active(sc.state) {
                SCE_V_OPERATOR => {
                    sc.set_state(SCE_V_DEFAULT | activity_set);
                }
                SCE_V_NUMBER => {
                    if !(is_a_word_char(sc.ch) || sc.ch == i32::from(b'?')) {
                        sc.set_state(SCE_V_DEFAULT | activity_set);
                    }
                }
                SCE_V_IDENTIFIER => {
                    if !is_escaped_id && (!is_a_word_char(sc.ch) || sc.ch == i32::from(b'.')) {
                        line_state &= 0xff00;
                        let s = sc.current_view().to_vec();
                        let s_str = String::from_utf8_lossy(&s).into_owned();
                        if self.options.port_styling && s_str == "input" {
                            line_state = KW_INPUT;
                            sc.change_state(SCE_V_INPUT | activity_set);
                        } else if self.options.port_styling && s_str == "output" {
                            line_state = KW_OUTPUT;
                            sc.change_state(SCE_V_OUTPUT | activity_set);
                        } else if self.options.port_styling && s_str == "inout" {
                            line_state = KW_INOUT;
                            sc.change_state(SCE_V_INOUT | activity_set);
                        } else if line_state == KW_INPUT {
                            sc.change_state(SCE_V_INPUT | activity_set);
                        } else if line_state == KW_OUTPUT {
                            sc.change_state(SCE_V_OUTPUT | activity_set);
                        } else if line_state == KW_INOUT {
                            sc.change_state(SCE_V_INOUT | activity_set);
                        } else if line_state == KW_DOT {
                            line_state = KW_OTHER;
                            if self.options.port_styling {
                                sc.change_state(SCE_V_PORT_CONNECT | activity_set);
                            }
                        } else if self.keywords[0].in_list_str(&s_str) {
                            sc.change_state(SCE_V_WORD | activity_set);
                        } else if self.keywords[1].in_list_str(&s_str) {
                            sc.change_state(SCE_V_WORD2 | activity_set);
                        } else if self.keywords[2].in_list_str(&s_str) {
                            sc.change_state(SCE_V_WORD3 | activity_set);
                        } else if self.keywords[3].in_list_str(&s_str) {
                            sc.change_state(SCE_V_USER | activity_set);
                        } else if self.options.all_uppercase_doc_keyword && all_upper_case(&s) {
                            sc.change_state(SCE_V_USER | activity_set);
                        }
                        sc.set_state(SCE_V_DEFAULT | activity_set);
                    }
                }
                SCE_V_PREPROCESSOR => {
                    if !is_a_word_char(sc.ch) || sc.match_line_end() {
                        sc.set_state(SCE_V_DEFAULT | activity_set);
                    }
                }
                SCE_V_COMMENT => {
                    if sc.matches2(b'*', b'/') {
                        sc.forward();
                        sc.forward_set_state(SCE_V_DEFAULT | activity_set);
                    } else if is_a_word_start(sc.ch) {
                        line_state = sc.state | (line_state & 0xff00);
                        sc.set_state(SCE_V_COMMENT_WORD | activity_set);
                    }
                }
                SCE_V_COMMENTLINE | SCE_V_COMMENTLINEBANG => {
                    if sc.at_line_start {
                        sc.set_state(SCE_V_DEFAULT | activity_set);
                    } else if is_a_word_start(sc.ch) {
                        line_state = sc.state | (line_state & 0xff00);
                        sc.set_state(SCE_V_COMMENT_WORD | activity_set);
                    }
                }
                SCE_V_STRING => {
                    if sc.ch == i32::from(b'\\') {
                        if sc.ch_next == i32::from(b'"')
                            || sc.ch_next == i32::from(b'\'')
                            || sc.ch_next == i32::from(b'\\')
                        {
                            sc.forward();
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.forward_set_state(SCE_V_DEFAULT | activity_set);
                    } else if sc.match_line_end() {
                        sc.change_state(SCE_V_STRINGEOL | activity_set);
                        if sc.matches2(b'\r', b'\n') {
                            sc.forward();
                        }
                        sc.forward_set_state(SCE_V_DEFAULT | activity_set);
                    }
                }
                _ => {}
            }

            if sc.match_line_end() && !at_line_end_before_switch {
                // State exit processing consumed characters up to end of line.
                cur_line += 1;
                line_end_next = sc.styler.line_end(cur_line);
                self.vlls.add(cur_line, preproc);
                // Update the line state, so it can be seen by next line
                sc.styler.set_line_state(cur_line, line_state);
                is_escaped_id = false; // EOL terminates an escaped Identifier
            }

            // Determine if a new state should be entered.
            if mask_active(sc.state) == SCE_V_DEFAULT {
                if sc.ch == i32::from(b'`') {
                    sc.set_state(SCE_V_PREPROCESSOR | activity_set);
                    // Skip whitespace between ` and preprocessor word
                    loop {
                        sc.forward();
                        if !(sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) || !sc.more() {
                            break;
                        }
                    }
                    if sc.match_line_end() {
                        sc.set_state(SCE_V_DEFAULT | activity_set);
                        sc.styler.set_line_state(cur_line, line_state);
                    } else {
                        if sc.matches(b"protected") {
                            is_protected = true;
                            line_state |= KW_PROTECTED;
                            sc.styler.set_line_state(cur_line, line_state);
                        } else if sc.matches(b"endprotected") {
                            is_protected = false;
                            line_state &= !KW_PROTECTED;
                            sc.styler.set_line_state(cur_line, line_state);
                        } else if !is_protected && self.options.track_preprocessor {
                            if sc.matches(b"ifdef") || sc.matches(b"ifndef") {
                                let is_if_def = sc.matches(b"ifdef");
                                let i = if is_if_def { 5 } else { 6 };
                                let rest_of_line = get_rest_of_line(
                                    &mut sc.styler,
                                    sc.current_pos as isize + i + 1,
                                    false,
                                );
                                let found_def =
                                    preprocessor_definitions.contains_key(&rest_of_line);
                                preproc.start_section(is_if_def == found_def);
                            } else if sc.matches(b"else") {
                                if !preproc.current_if_taken() {
                                    preproc.invert_current_level();
                                    activity_set = if preproc.is_inactive() {
                                        ACTIVE_FLAG
                                    } else {
                                        0
                                    };
                                    if activity_set == 0 {
                                        sc.change_state(SCE_V_PREPROCESSOR | activity_set);
                                    }
                                } else if !preproc.is_inactive() {
                                    preproc.invert_current_level();
                                    activity_set = if preproc.is_inactive() {
                                        ACTIVE_FLAG
                                    } else {
                                        0
                                    };
                                    if activity_set == 0 {
                                        sc.change_state(SCE_V_PREPROCESSOR | activity_set);
                                    }
                                }
                            } else if sc.matches(b"elsif") {
                                // Ensure only one chosen out of `if .. `elsif .. `elsif .. `else .. `endif
                                if !preproc.current_if_taken() {
                                    // Similar to `ifdef
                                    let rest_of_line = get_rest_of_line(
                                        &mut sc.styler,
                                        sc.current_pos as isize + 6,
                                        true,
                                    );
                                    let if_good =
                                        preprocessor_definitions.contains_key(&rest_of_line);
                                    if if_good {
                                        preproc.invert_current_level();
                                        activity_set = if preproc.is_inactive() {
                                            ACTIVE_FLAG
                                        } else {
                                            0
                                        };
                                        if activity_set == 0 {
                                            sc.change_state(SCE_V_PREPROCESSOR | activity_set);
                                        }
                                    }
                                } else if !preproc.is_inactive() {
                                    preproc.invert_current_level();
                                    activity_set = if preproc.is_inactive() {
                                        ACTIVE_FLAG
                                    } else {
                                        0
                                    };
                                    if activity_set == 0 {
                                        sc.change_state(SCE_V_PREPROCESSOR | activity_set);
                                    }
                                }
                            } else if sc.matches(b"endif") {
                                preproc.end_section();
                                activity_set = if preproc.is_inactive() {
                                    ACTIVE_FLAG
                                } else {
                                    0
                                };
                                sc.change_state(SCE_V_PREPROCESSOR | activity_set);
                            } else if sc.matches(b"define") {
                                if self.options.update_preprocessor && !preproc.is_inactive() {
                                    let rest_of_line = get_rest_of_line(
                                        &mut sc.styler,
                                        sc.current_pos as isize + 6,
                                        true,
                                    );
                                    let rest = rest_of_line.as_bytes();
                                    let mut start_name = 0usize;
                                    while start_name < rest.len()
                                        && is_space_or_tab(i32::from(rest[start_name]))
                                    {
                                        start_name += 1;
                                    }
                                    let mut end_name = start_name;
                                    while end_name < rest.len()
                                        && self.set_word.contains(i32::from(rest[end_name]))
                                    {
                                        end_name += 1;
                                    }
                                    let key = String::from_utf8_lossy(&rest[start_name..end_name])
                                        .into_owned();
                                    if end_name < rest.len() && rest[end_name] == b'(' {
                                        // Macro
                                        let mut end_args = end_name;
                                        while end_args < rest.len() && rest[end_args] != b')' {
                                            end_args += 1;
                                        }
                                        let args = String::from_utf8_lossy(
                                            &rest[end_name + 1..end_args.min(rest.len())],
                                        )
                                        .into_owned();
                                        let mut start_value = end_args + 1;
                                        while start_value < rest.len()
                                            && is_space_or_tab(i32::from(rest[start_value]))
                                        {
                                            start_value += 1;
                                        }
                                        let value = if start_value < rest.len() {
                                            String::from_utf8_lossy(&rest[start_value..])
                                                .into_owned()
                                        } else {
                                            String::new()
                                        };
                                        preprocessor_definitions
                                            .insert(key.clone(), SymbolValue::new(&value, &args));
                                        self.pp_define_history.push(PpDefinition::with_args(
                                            cur_line, key, value, args,
                                        ));
                                        definitions_changed = true;
                                    } else {
                                        // Value
                                        let mut start_value = end_name;
                                        while start_value < rest.len()
                                            && is_space_or_tab(i32::from(rest[start_value]))
                                        {
                                            start_value += 1;
                                        }
                                        let value = String::from_utf8_lossy(&rest[start_value..])
                                            .into_owned();
                                        preprocessor_definitions
                                            .insert(key.clone(), SymbolValue::new(&value, ""));
                                        self.pp_define_history
                                            .push(PpDefinition::new(cur_line, key, value));
                                        definitions_changed = true;
                                    }
                                }
                            } else if sc.matches(b"undefineall") {
                                if self.options.update_preprocessor && !preproc.is_inactive() {
                                    // remove all preprocessor definitions
                                    let keys: Vec<String> =
                                        preprocessor_definitions.keys().cloned().collect();
                                    for key in keys {
                                        self.pp_define_history
                                            .push(PpDefinition::undef(cur_line, key));
                                    }
                                    preprocessor_definitions.clear();
                                    definitions_changed = true;
                                }
                            } else if sc.matches(b"undef") {
                                if self.options.update_preprocessor && !preproc.is_inactive() {
                                    let rest_of_line = get_rest_of_line(
                                        &mut sc.styler,
                                        sc.current_pos as isize + 5,
                                        true,
                                    );
                                    let tokens = self.tokenize(&rest_of_line);
                                    if !tokens.is_empty() {
                                        let key = tokens[0].clone();
                                        preprocessor_definitions.remove(&key);
                                        self.pp_define_history
                                            .push(PpDefinition::undef(cur_line, key));
                                        definitions_changed = true;
                                    }
                                }
                            }
                        }
                    }
                } else if !is_protected {
                    if is_a_digit(sc.ch)
                        || (sc.ch == i32::from(b'\''))
                        || (sc.ch == i32::from(b'.') && is_a_digit(sc.ch_next))
                    {
                        sc.set_state(SCE_V_NUMBER | activity_set);
                    } else if is_a_word_start(sc.ch) {
                        sc.set_state(SCE_V_IDENTIFIER | activity_set);
                    } else if sc.matches2(b'/', b'*') {
                        sc.set_state(SCE_V_COMMENT | activity_set);
                        sc.forward(); // Eat the * so it isn't used for the end of the comment
                    } else if sc.matches2(b'/', b'/') {
                        if sc.matches(b"//!") {
                            // Nice to have a different comment style
                            sc.set_state(SCE_V_COMMENTLINEBANG | activity_set);
                        } else {
                            sc.set_state(SCE_V_COMMENTLINE | activity_set);
                        }
                    } else if sc.ch == i32::from(b'"') {
                        sc.set_state(SCE_V_STRING | activity_set);
                    } else if sc.ch == i32::from(b'\\') {
                        // escaped identifier, everything is ok up to whitespace
                        is_escaped_id = true;
                        sc.set_state(SCE_V_IDENTIFIER | activity_set);
                    } else if isoperator(sc.ch)
                        || sc.ch == i32::from(b'@')
                        || sc.ch == i32::from(b'#')
                    {
                        sc.set_state(SCE_V_OPERATOR | activity_set);
                        if sc.ch == i32::from(b'.') {
                            line_state = KW_DOT;
                        }
                        if sc.ch == i32::from(b';') {
                            line_state = KW_OTHER;
                        }
                    }
                }
            }
            if is_escaped_id && isspacechar(sc.ch) {
                is_escaped_id = false;
            }

            sc.forward();
        }
        if definitions_changed {
            sc.styler
                .change_lexer_state(start_pos as isize, start_pos as isize + length);
        }
        sc.complete();
    }

    /// `IsCommentLine`.
    fn is_comment_line(line: isize, styler: &mut LexAccessor<'_>) -> bool {
        let pos = styler.line_start(line);
        let eol_pos = styler.line_start(line + 1) - 1;
        let mut i = pos;
        while i < eol_pos {
            let ch = styler.safe_get_char_at(i, b' ');
            let ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style = i32::from(styler.style_at(i));
            if ch == b'/'
                && ch_next == b'/'
                && (style == SCE_V_COMMENTLINE || style == SCE_V_COMMENTLINEBANG)
            {
                return true;
            } else if !is_space_or_tab(i32::from(ch)) {
                return false;
            }
            i += 1;
        }
        false
    }

    /// `LexerVerilog::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let fold_at_brace = true;
        let fold_at_parenthese = true;

        let mut line_current = styler.get_line(start_pos as isize);
        // Move back one line to be compatible with LexerModule::Fold behavior, fixes problem with foldComment behavior
        let mut start_pos = start_pos as isize;
        let mut length = length;
        let mut init_style = init_style;
        if line_current > 0 {
            line_current -= 1;
            let new_start_pos = styler.line_start(line_current);
            length += start_pos - new_start_pos;
            start_pos = new_start_pos;
            init_style = 0;
            if start_pos > 0 {
                init_style = i32::from(styler.style_at(start_pos - 1));
            }
        }
        let end_pos = start_pos + length;
        let mut visible_chars = 0isize;
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.safe_get_char_at(start_pos, b' ');
        let mut style_next = mask_active(i32::from(styler.style_at(start_pos)));
        let mut style = mask_active(init_style);

        // restore fold state (if it exists) for prior line
        let mut state_current = self
            .fold_state
            .get(&(line_current - 1))
            .copied()
            .unwrap_or(0);

        // remove all foldState entries after lineCurrent-1
        let retained: BTreeMap<isize, i32> = self
            .fold_state
            .iter()
            .filter(|(k, _)| **k < line_current)
            .map(|(k, v)| (*k, *v))
            .collect();
        self.fold_state = retained;

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = mask_active(i32::from(styler.style_at(i + 1)));
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if (state_current & PROTECTED_FLAG) == 0 {
                if self.options.fold_comment && style == SCE_V_COMMENT {
                    if style_prev != SCE_V_COMMENT {
                        level_next += 1;
                    } else if style_next != SCE_V_COMMENT && !at_eol {
                        // Comments don't end at end of line and the next character may be unstyled.
                        level_next -= 1;
                    }
                }
                if self.options.fold_comment
                    && at_eol
                    && Self::is_comment_line(line_current, &mut styler)
                {
                    if !Self::is_comment_line(line_current - 1, &mut styler)
                        && Self::is_comment_line(line_current + 1, &mut styler)
                    {
                        level_next += 1;
                    } else if Self::is_comment_line(line_current - 1, &mut styler)
                        && !Self::is_comment_line(line_current + 1, &mut styler)
                    {
                        level_next -= 1;
                    }
                }
                if self.options.fold_comment && (style == SCE_V_COMMENTLINE) {
                    if (ch == b'/') && (ch_next == b'/') {
                        let ch_next2 = styler.safe_get_char_at(i + 2, b' ');
                        if ch_next2 == b'{' {
                            level_next += 1;
                        } else if ch_next2 == b'}' {
                            level_next -= 1;
                        }
                    }
                }
            }
            if ch == b'`' {
                let mut j = i + 1;
                while (j < end_pos) && is_space_or_tab(i32::from(styler.safe_get_char_at(j, b' ')))
                {
                    j += 1;
                }
                if styler.matches(j, b"protected") {
                    state_current |= PROTECTED_FLAG;
                    level_next += 1;
                } else if styler.matches(j, b"endprotected") {
                    state_current &= !PROTECTED_FLAG;
                    level_next -= 1;
                } else if (state_current & PROTECTED_FLAG) == 0
                    && self.options.fold_preprocessor
                    && (style == SCE_V_PREPROCESSOR)
                {
                    if styler.matches(j, b"if") {
                        if self.options.fold_preprocessor_else {
                            // Measure the minimum before a begin to allow
                            // folding on "end else begin"
                            if level_min_current > level_next {
                                level_min_current = level_next;
                            }
                        }
                        level_next += 1;
                    } else if self.options.fold_preprocessor_else && styler.matches(j, b"else") {
                        level_next -= 1;
                        if level_min_current > level_next {
                            level_min_current = level_next;
                        }
                        level_next += 1;
                    } else if self.options.fold_preprocessor_else && styler.matches(j, b"elsif") {
                        level_next -= 1;
                        // Measure the minimum before a begin to allow
                        // folding on "end else begin"
                        if level_min_current > level_next {
                            level_min_current = level_next;
                        }
                        level_next += 1;
                    } else if styler.matches(j, b"endif") {
                        level_next -= 1;
                    }
                }
            }
            if style == SCE_V_OPERATOR {
                if fold_at_parenthese {
                    if ch == b'(' {
                        level_next += 1;
                    } else if ch == b')' {
                        level_next -= 1;
                    }
                }
                // semicolons terminate external declarations
                if ch == b';' {
                    // extern and pure virtual declarations terminated by semicolon
                    if (state_current & FOLD_EXTERN_FLAG) != 0 {
                        level_next -= 1;
                        state_current &= !FOLD_EXTERN_FLAG;
                    }
                    // wait and disable statements terminated by semicolon
                    if (state_current & FOLD_WAIT_DISABLE_FLAG) != 0 {
                        state_current &= !FOLD_WAIT_DISABLE_FLAG;
                    }
                    // typedef statements terminated by semicolon
                    if (state_current & TYPEDEF_FLAG) != 0 {
                        state_current &= !TYPEDEF_FLAG;
                    }
                }
                // wait and disable statements containing '(' will not contain "fork" keyword, special processing is not needed
                if ch == b'(' && (state_current & FOLD_WAIT_DISABLE_FLAG) != 0 {
                    state_current &= !FOLD_WAIT_DISABLE_FLAG;
                }
            }
            if style == SCE_V_OPERATOR && fold_at_brace {
                if ch == b'{' {
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            }
            if style == SCE_V_WORD && style_prev != SCE_V_WORD {
                let j = i;
                if styler.matches(j, b"case")
                    || styler.matches(j, b"casex")
                    || styler.matches(j, b"casez")
                    || styler.matches(j, b"covergroup")
                    || styler.matches(j, b"function")
                    || styler.matches(j, b"generate")
                    || styler.matches(j, b"interface")
                    || styler.matches(j, b"package")
                    || styler.matches(j, b"primitive")
                    || styler.matches(j, b"program")
                    || styler.matches(j, b"sequence")
                    || styler.matches(j, b"specify")
                    || styler.matches(j, b"table")
                    || styler.matches(j, b"task")
                    || (styler.matches(j, b"module") && self.options.fold_at_module)
                {
                    level_next += 1;
                } else if styler.matches(j, b"begin") {
                    // Measure the minimum before a begin to allow
                    // folding on "end else begin"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if styler.matches(j, b"class") {
                    // class does not introduce a block when used in a typedef statement
                    if (state_current & TYPEDEF_FLAG) == 0 {
                        level_next += 1;
                    }
                } else if styler.matches(j, b"fork") {
                    // fork does not introduce a block when used in a wait or disable statement
                    if (state_current & FOLD_WAIT_DISABLE_FLAG) != 0 {
                        state_current &= !FOLD_WAIT_DISABLE_FLAG;
                    } else {
                        level_next += 1;
                    }
                } else if styler.matches(j, b"endcase")
                    || styler.matches(j, b"endclass")
                    || styler.matches(j, b"endfunction")
                    || styler.matches(j, b"endgenerate")
                    || styler.matches(j, b"endgroup")
                    || styler.matches(j, b"endinterface")
                    || styler.matches(j, b"endpackage")
                    || styler.matches(j, b"endprimitive")
                    || styler.matches(j, b"endprogram")
                    || styler.matches(j, b"endsequence")
                    || styler.matches(j, b"endspecify")
                    || styler.matches(j, b"endtable")
                    || styler.matches(j, b"endtask")
                    || styler.matches(j, b"join")
                    || styler.matches(j, b"join_any")
                    || styler.matches(j, b"join_none")
                    || (styler.matches(j, b"endmodule") && self.options.fold_at_module)
                    || (styler.matches(j, b"end")
                        && !is_a_word_char(i32::from(styler.safe_get_char_at(j + 3, b' '))))
                {
                    level_next -= 1;
                } else if styler.matches(j, b"extern") || styler.matches(j, b"pure") {
                    // extern and pure virtual functions/tasks are terminated by ';' not endfunction/endtask
                    state_current |= FOLD_EXTERN_FLAG;
                } else if styler.matches(j, b"disable") || styler.matches(j, b"wait") {
                    // fork does not introduce a block when used in a wait or disable statement
                    state_current |= FOLD_WAIT_DISABLE_FLAG;
                } else if styler.matches(j, b"typedef") {
                    state_current |= TYPEDEF_FLAG;
                }
            }
            if at_eol {
                let mut level_use = level_current;
                if self.options.fold_at_else || self.options.fold_preprocessor_else {
                    level_use = level_min_current;
                }
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if state_current != 0 {
                    self.fold_state.insert(line_current, state_current);
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current = level_current;
                visible_chars = 0;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }
        styler.flush();
    }
}

impl Lexer5 for LexerVerilog {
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
        join_word_list_descriptions(VERILOG_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification: isize = -1;
        if (n as usize) < self.keywords.len() {
            if self.keywords[n as usize].set(wl, false) {
                first_modification = 0;
                if n == 5 {
                    // Rebuild preprocessorDefinitions
                    self.rebuild_definitions();
                }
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

    fn line_end_types_supported(&mut self) -> i32 {
        SC_LINE_END_TYPE_UNICODE
    }

    fn distance_to_secondary_styles(&mut self) -> i32 {
        ACTIVE_FLAG
    }

    /// Upstream `LexerVerilog::PrimaryStyleFromStyle` masks the
    /// `activeFlag` bit off any style: verilog's secondary styles are
    /// the inactive (+0x40) variants of the primary styles, so the
    /// primary of `style` is `style & ~0x40` for every style, not just
    /// for allocated sub-styles.
    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        mask_active(style)
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == mask_active(style))
            .map(|c| c.name.to_string())
            .unwrap_or_default()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == mask_active(style))
            .map(|c| c.tags.to_string())
            .unwrap_or_default()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        LEXICAL_CLASSES
            .iter()
            .find(|c| c.value == mask_active(style))
            .map(|c| c.description.to_string())
            .unwrap_or_default()
    }

    fn get_name(&mut self) -> String {
        "verilog".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_VERILOG
    }
}

/// Module descriptor for the `verilog` lexer.
pub static LM_VERILOG: LexerModule = LexerModule {
    language: SCLEX_VERILOG,
    language_name: "verilog",
    word_list_descriptions: Some(VERILOG_WORD_LISTS),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerVerilog::new()),
};

#[cfg(test)]
mod tests {
    use super::*;

    /// The reference's sub-style surface is vestigial, and this port
    /// reproduces it exactly: upstream constructs `SubStyles` with
    /// `styleSubable[] = {0}` (dead data — the C-string view of
    /// `GetSubStyleBases()` is empty), yet the compiled reference still
    /// refuses every allocation (`AllocateSubStyles(0, 2) == -1`,
    /// `SubStylesStart(0) == -1`, verified by probe against the 5.6.0
    /// sources). The default trait surface is therefore correct, not an
    /// omission; these assertions keep it that way.
    #[test]
    fn substyle_surface_matches_the_reference_probe() {
        let mut lexer = LexerVerilog::new();
        assert!(lexer.get_sub_style_bases().is_empty());
        assert_eq!(lexer.allocate_sub_styles(0, 2), -1);
        assert_eq!(lexer.sub_styles_start(0), -1);
        assert_eq!(lexer.sub_styles_length(0), 0);
        // DistanceToSecondaryStyles is activeFlag (0x40); the inactive
        // bit is masked off by PrimaryStyleFromStyle for any style
        // (upstream `MaskActive`), and unallocated sub-styles echo
        // through StyleFromSubStyle byte-for-byte (upstream `BaseStyle`
        // echoes unknown styles and the active-bit recombination
        // restores the input).
        assert_eq!(lexer.distance_to_secondary_styles(), 0x40);
        assert_eq!(
            lexer.primary_style_from_style(SCE_V_COMMENT | 0x40),
            SCE_V_COMMENT
        );
        assert_eq!(lexer.primary_style_from_style(SCE_V_DEFAULT), SCE_V_DEFAULT);
        assert_eq!(lexer.style_from_sub_style(0x80), 0x80);
        assert_eq!(lexer.style_from_sub_style(0x80 | 0x40), 0x80 | 0x40);
    }
}
