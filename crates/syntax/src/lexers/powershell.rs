//! Lexer for PowerShell scripts.
//!
//! Port of Lexilla's `lexers/LexPowerShell.cxx` (Tim Gerundt): `#` comments,
//! `<# #>` stream comments with `.KEYWORD` doc keywords, `"..."` and `'...'`
//! strings with backtick escapes, `@"..."@` / `@'...'@` here-strings,
//! `$variables`, numeric literals with multipliers and suffixes, and a brace
//! folding function driven by the `fold.comment`, `fold.compact` and
//! `fold.at.else` properties.
//!
//! The reference implements this language with the function-style
//! `LexerSimple` plumbing: any property is accepted into a `PropSetSimple`,
//! `PropertyNames` is empty, and the folder reads its options from that
//! property store; this port mirrors that behaviour.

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
use crate::character_set::{
    is_a_digit, is_a_space_or_tab, is_alpha_numeric, isspacechar, make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

// Extended to accept accented characters
fn is_a_word_char(ch: i32) -> bool {
    ch >= 0x80 || is_alpha_numeric(ch) || ch == i32::from(b'-') || ch == i32::from(b'_')
}

fn is_numeric_literal(ch_prev: i32, ch: i32, ch_next: i32) -> bool {
    // integers
    if ch >= i32::from(b'0') && ch <= i32::from(b'9') {
        return true;
    }
    // hex 0x or a-f
    if (ch == i32::from(b'x') && ch_prev == i32::from(b'0'))
        || (ch >= i32::from(b'a') && ch <= i32::from(b'f'))
    {
        return true;
    }
    // decimal point
    if ch == i32::from(b'.') && ch_next != i32::from(b'.') {
        return true;
    }
    // optional -/+ sign after exponent
    if (ch == i32::from(b'+') || ch == i32::from(b'-')) && ch_prev == i32::from(b'e') {
        return true;
    }
    // suffix
    match ch {
        //case 'b': see hex
        c if c == i32::from(b'g')
            || c == i32::from(b'k')
            || c == i32::from(b'l')
            || c == i32::from(b'm')
            || c == i32::from(b'n')
            || c == i32::from(b'p')
            || c == i32::from(b's')
            || c == i32::from(b't')
            || c == i32::from(b'u')
            || c == i32::from(b'y') =>
        {
            return true;
        }
        _ => {}
    }
    false
}

const POWERSHELL_WORD_LIST_DESCRIPTION: [&str; 6] = [
    "Commands",
    "Cmdlets",
    "Aliases",
    "Functions",
    "User1",
    "DocComment",
];

/// The PowerShell lexer (`LexerSimple` over `ColourisePowerShellDoc` /
/// `FoldPowerShellDoc`).
pub struct LexerPowerShell {
    keywords: WordList,
    keywords2: WordList,
    keywords3: WordList,
    keywords4: WordList,
    keywords5: WordList,
    keywords6: WordList,
    props: PropSet,
}

impl Default for LexerPowerShell {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerPowerShell {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            keywords: WordList::new(false),
            keywords2: WordList::new(false),
            keywords3: WordList::new(false),
            keywords4: WordList::new(false),
            keywords5: WordList::new(false),
            keywords6: WordList::new(false),
            props: PropSet::new(),
        }
    }

    fn colourise_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            if sc.state == SCE_POWERSHELL_COMMENT {
                if sc.match_line_end() {
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_COMMENTSTREAM {
                if sc.at_line_start {
                    while is_a_space_or_tab(sc.ch) {
                        sc.forward();
                    }
                    if sc.ch == i32::from(b'.') && is_a_word_char(sc.ch_next) {
                        sc.set_state(SCE_POWERSHELL_COMMENTDOCKEYWORD);
                    }
                }
                if sc.ch == i32::from(b'>') && sc.ch_prev == i32::from(b'#') {
                    sc.forward_set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_COMMENTDOCKEYWORD {
                if !is_a_word_char(sc.ch) {
                    let mut s = sc.get_current_string(crate::style_context::Transform::Lower);
                    s.truncate(99);
                    if !self.keywords6.in_list(&s[1..]) {
                        sc.change_state(SCE_POWERSHELL_COMMENTSTREAM);
                    }
                    sc.set_state(SCE_POWERSHELL_COMMENTSTREAM);
                }
            } else if sc.state == SCE_POWERSHELL_STRING {
                // This is a doubles quotes string
                if sc.ch == i32::from(b'"') {
                    sc.forward_set_state(SCE_POWERSHELL_DEFAULT);
                } else if sc.ch == i32::from(b'`') {
                    sc.forward(); // skip next escaped character
                }
            } else if sc.state == SCE_POWERSHELL_CHARACTER {
                // This is a single quote string
                if sc.ch == i32::from(b'\'') {
                    sc.forward_set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_HERE_STRING {
                // This is a doubles quotes here-string
                if sc.at_line_start && sc.ch == i32::from(b'"') && sc.ch_next == i32::from(b'@') {
                    sc.forward_by(2);
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_HERE_CHARACTER {
                // This is a single quote here-string
                if sc.at_line_start && sc.ch == i32::from(b'\'') && sc.ch_next == i32::from(b'@') {
                    sc.forward_by(2);
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_NUMBER {
                if !is_numeric_literal(
                    make_lower_case(sc.ch_prev),
                    make_lower_case(sc.ch),
                    make_lower_case(sc.ch_next),
                ) {
                    if sc.match_line_end()
                        || is_a_space_or_tab(sc.ch)
                        || crate::character_set::isoperator(sc.ch)
                    {
                        sc.set_state(SCE_POWERSHELL_DEFAULT);
                    } else {
                        sc.change_state(SCE_POWERSHELL_IDENTIFIER);
                    }
                }
            } else if sc.state == SCE_POWERSHELL_VARIABLE {
                if !is_a_word_char(sc.ch) {
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_OPERATOR {
                if !crate::character_set::isoperator(sc.ch) {
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            } else if sc.state == SCE_POWERSHELL_IDENTIFIER {
                if !is_a_word_char(sc.ch) {
                    let mut s = sc.get_current_string(crate::style_context::Transform::Lower);
                    s.truncate(99);

                    if self.keywords.in_list(&s) {
                        sc.change_state(SCE_POWERSHELL_KEYWORD);
                    } else if self.keywords2.in_list(&s) {
                        sc.change_state(SCE_POWERSHELL_CMDLET);
                    } else if self.keywords3.in_list(&s) {
                        sc.change_state(SCE_POWERSHELL_ALIAS);
                    } else if self.keywords4.in_list(&s) {
                        sc.change_state(SCE_POWERSHELL_FUNCTION);
                    } else if self.keywords5.in_list(&s) {
                        sc.change_state(SCE_POWERSHELL_USER1);
                    }
                    sc.set_state(SCE_POWERSHELL_DEFAULT);
                }
            }

            // Determine if a new state should be entered.
            if sc.state == SCE_POWERSHELL_DEFAULT {
                if sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_POWERSHELL_COMMENT);
                } else if sc.ch == i32::from(b'<') && sc.ch_next == i32::from(b'#') {
                    sc.set_state(SCE_POWERSHELL_COMMENTSTREAM);
                } else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_POWERSHELL_STRING);
                } else if sc.ch == i32::from(b'\'') {
                    sc.set_state(SCE_POWERSHELL_CHARACTER);
                } else if sc.ch == i32::from(b'@') && sc.ch_next == i32::from(b'"') {
                    sc.set_state(SCE_POWERSHELL_HERE_STRING);
                } else if sc.ch == i32::from(b'@') && sc.ch_next == i32::from(b'\'') {
                    sc.set_state(SCE_POWERSHELL_HERE_CHARACTER);
                } else if sc.ch == i32::from(b'$') {
                    sc.set_state(SCE_POWERSHELL_VARIABLE);
                } else if is_a_digit(sc.ch)
                    || (sc.ch_prev != i32::from(b'.')
                        && sc.ch == i32::from(b'.')
                        && is_a_digit(sc.ch_next))
                {
                    sc.set_state(SCE_POWERSHELL_NUMBER);
                } else if crate::character_set::isoperator(sc.ch) {
                    sc.set_state(SCE_POWERSHELL_OPERATOR);
                } else if is_a_word_char(sc.ch) {
                    sc.set_state(SCE_POWERSHELL_IDENTIFIER);
                } else if sc.ch == i32::from(b'`') {
                    sc.forward(); // skip next escaped character
                }
            }
            sc.forward();
        }
        sc.complete();
    }

    fn fold_doc(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_at_else = self.props.get_int("fold.at.else", 0) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as SciPosition + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1) >> 16;
        }
        let mut level_min_current = level_current;
        let mut level_next = level_current;
        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut style_next = styler.style_at(start_pos as SciPosition) as i32;
        let mut style = init_style;
        let mut i = start_pos as SciPosition;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let style_prev = style;
            style = style_next;
            style_next = styler.style_at(i + 1) as i32;
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';
            if style == SCE_POWERSHELL_OPERATOR {
                if ch == b'{' {
                    // Measure the minimum before a '{' to allow
                    // folding on "} else {"
                    if level_min_current > level_next {
                        level_min_current = level_next;
                    }
                    level_next += 1;
                } else if ch == b'}' {
                    level_next -= 1;
                }
            } else if fold_comment && style == SCE_POWERSHELL_COMMENTSTREAM {
                if style_prev != SCE_POWERSHELL_COMMENTSTREAM
                    && style_prev != SCE_POWERSHELL_COMMENTDOCKEYWORD
                {
                    level_next += 1;
                } else if style_next != SCE_POWERSHELL_COMMENTSTREAM
                    && style_next != SCE_POWERSHELL_COMMENTDOCKEYWORD
                {
                    level_next -= 1;
                }
            } else if fold_comment && style == SCE_POWERSHELL_COMMENT {
                if ch == b'#' {
                    let mut j = i + 1;
                    while j < end_pos
                        && is_a_space_or_tab(i32::from(styler.safe_get_char_at(j, b' ')))
                    {
                        j += 1;
                    }
                    if styler.matches(j, b"region") {
                        level_next += 1;
                    } else if styler.matches(j, b"endregion") {
                        level_next -= 1;
                    }
                }
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            if at_eol || i == end_pos - 1 {
                let mut level_use = level_current;
                if fold_at_else {
                    level_use = level_min_current;
                }
                let mut lev = level_use | (level_next << 16);
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_use < level_next {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_current = level_next;
                level_min_current = level_current;
                visible_chars = 0;
            }
            i += 1;
        }
    }
}

impl Lexer5 for LexerPowerShell {
    fn property_names(&mut self) -> String {
        // LexerBase::PropertyNames returns the empty string.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        // LexerBase::PropertyType reports SC_TYPE_BOOLEAN.
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        // LexerBase::DescribeProperty returns the empty string.
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(&POWERSHELL_WORD_LIST_DESCRIPTION)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.keywords2),
            2 => Some(&mut self.keywords3),
            3 => Some(&mut self.keywords4),
            4 => Some(&mut self.keywords5),
            5 => Some(&mut self.keywords6),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, true) {
                first_modification = 0;
            }
        }
        first_modification
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        self.colourise_doc(start_pos, length, init_style, doc);
    }

    fn fold(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        // LexerSimple::Fold gates on the "fold" property from the prop set.
        if self.props.get_int("fold", 0) != 0 {
            let (start_pos, length, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
                doc, start_pos, length, init_style,
            );
            self.fold_doc(start_pos, length, init_style, doc);
        }
    }

    fn get_name(&mut self) -> String {
        "powershell".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_POWERSHELL
    }
}

/// Module descriptor for the `powershell` lexer.
pub static LM_POWERSHELL: LexerModule = LexerModule {
    language: SCLEX_POWERSHELL,
    language_name: "powershell",
    word_list_descriptions: Some(&POWERSHELL_WORD_LIST_DESCRIPTION),
    lex_classes: &[],
    factory: || Box::new(LexerPowerShell::new()),
};
