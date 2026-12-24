//! Lexer for Asciidoc.
//!
//! Port of Lexilla's `lexers/LexAsciidoc.cxx` (based on LexMarkdown): six
//! heading levels, `*`/`.` list markers, blockquotes, single/double strong
//! and emphasis spans, `+literal+`, links, attribute lines, block comments
//! and `----`/`++++`/`////`/`....` blocks that survive newlines, escaped
//! characters, and the directive/macro/admonition keyword table.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::too_many_lines
)]

use crate::alloc_compat::*;
use crate::character_set::isspacechar;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// `MacroItem`.
struct MacroItem {
    start: bool,
    len1: i32,
    len2: i32,
    name: &'static [u8],
}

/// `MacroList`.
const MACRO_LIST: &[MacroItem] = &[
    // Directives
    MacroItem {
        start: true,
        len1: 5,
        len2: 2,
        name: b"ifdef::",
    },
    MacroItem {
        start: true,
        len1: 6,
        len2: 2,
        name: b"ifeval::",
    },
    MacroItem {
        start: true,
        len1: 6,
        len2: 2,
        name: b"ifndef::",
    },
    MacroItem {
        start: true,
        len1: 5,
        len2: 2,
        name: b"endif::",
    },
    // Macros
    MacroItem {
        start: true,
        len1: 5,
        len2: 2,
        name: b"audio::",
    },
    MacroItem {
        start: true,
        len1: 7,
        len2: 2,
        name: b"include::",
    },
    MacroItem {
        start: true,
        len1: 5,
        len2: 2,
        name: b"image::",
    },
    MacroItem {
        start: true,
        len1: 5,
        len2: 2,
        name: b"video::",
    },
    MacroItem {
        start: false,
        len1: 8,
        len2: 1,
        name: b"asciimath:",
    },
    MacroItem {
        start: false,
        len1: 3,
        len2: 1,
        name: b"btn:",
    },
    MacroItem {
        start: false,
        len1: 5,
        len2: 1,
        name: b"image:",
    },
    MacroItem {
        start: false,
        len1: 3,
        len2: 1,
        name: b"kbd:",
    },
    MacroItem {
        start: false,
        len1: 9,
        len2: 1,
        name: b"latexmath:",
    },
    MacroItem {
        start: false,
        len1: 4,
        len2: 1,
        name: b"link:",
    },
    MacroItem {
        start: false,
        len1: 6,
        len2: 1,
        name: b"mailto:",
    },
    MacroItem {
        start: false,
        len1: 4,
        len2: 1,
        name: b"menu:",
    },
    MacroItem {
        start: false,
        len1: 4,
        len2: 1,
        name: b"pass:",
    },
    MacroItem {
        start: false,
        len1: 4,
        len2: 1,
        name: b"stem:",
    },
    MacroItem {
        start: false,
        len1: 4,
        len2: 1,
        name: b"xref:",
    },
    // Admonitions
    MacroItem {
        start: true,
        len1: 7,
        len2: 1,
        name: b"CAUTION:",
    },
    MacroItem {
        start: true,
        len1: 9,
        len2: 1,
        name: b"IMPORTANT:",
    },
    MacroItem {
        start: true,
        len1: 4,
        len2: 1,
        name: b"NOTE:",
    },
    MacroItem {
        start: true,
        len1: 3,
        len2: 1,
        name: b"TIP:",
    },
    MacroItem {
        start: true,
        len1: 7,
        len2: 1,
        name: b"WARNING:",
    },
];

/// `IsNewline`: sc.GetRelative(i) returns `'\0'` if out of range.
fn is_newline(ch: i32) -> bool {
    (ch == i32::from(b'\n')) || (ch == i32::from(b'\r')) || (ch == 0)
}

/// `AtTermStart`.
fn at_term_start(sc: &StyleContext<'_>) -> bool {
    sc.current_pos == 0 || sc.ch_prev == 0 || isspacechar(sc.ch_prev)
}

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots even though the
/// module declares no descriptions; the colouriser ignores them all.
const NUM_ASCIIDOC_WORD_LISTS: usize = 9;

pub struct LexerAsciidoc {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAsciidoc {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAsciidoc {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_ASCIIDOC_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColorizeAsciidocDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);
        let mut freeze_cursor = false;

        while sc.more() {
            // Skip past escaped characters
            if sc.ch == i32::from(b'\\') {
                sc.forward();
                continue;
            }

            // Skip newline.
            if is_newline(sc.ch) {
                // Newline doesn't end blocks
                if sc.state != SCE_ASCIIDOC_CODEBK
                    && sc.state != SCE_ASCIIDOC_PASSBK
                    && sc.state != SCE_ASCIIDOC_COMMENTBK
                    && sc.state != SCE_ASCIIDOC_LITERALBK
                {
                    sc.set_state(SCE_ASCIIDOC_DEFAULT);
                }
                sc.forward();
                continue;
            }

            // Conditional state-based actions
            match sc.state {
                // Strong
                SCE_ASCIIDOC_STRONG1 => {
                    if sc.ch == i32::from(b'*') && sc.ch_prev != i32::from(b' ') {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                        freeze_cursor = true;
                    }
                }
                SCE_ASCIIDOC_STRONG2 => {
                    if sc.matches2(b'*', b'*') && sc.ch_prev != i32::from(b' ') {
                        sc.forward_by(2);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                        freeze_cursor = true;
                    }
                }

                // Emphasis
                SCE_ASCIIDOC_EM1 => {
                    if sc.ch == i32::from(b'_') && sc.ch_prev != i32::from(b' ') {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                        freeze_cursor = true;
                    }
                }
                SCE_ASCIIDOC_EM2 => {
                    if sc.matches2(b'_', b'_') && sc.ch_prev != i32::from(b' ') {
                        sc.forward_by(2);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                        freeze_cursor = true;
                    }
                }

                // Link
                SCE_ASCIIDOC_LINK => {
                    if sc.ch == i32::from(b']') && sc.ch_prev != i32::from(b'\\') {
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Code block
                SCE_ASCIIDOC_CODEBK => {
                    if sc.at_line_start && sc.matches(b"----") && is_newline(sc.get_relative(4, 0))
                    {
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Passthrough block
                SCE_ASCIIDOC_PASSBK => {
                    if sc.at_line_start && sc.matches(b"++++") && is_newline(sc.get_relative(4, 0))
                    {
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Comment block
                SCE_ASCIIDOC_COMMENTBK => {
                    if sc.at_line_start && sc.matches(b"////") && is_newline(sc.get_relative(4, 0))
                    {
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Literal
                SCE_ASCIIDOC_LITERAL => {
                    if sc.ch == i32::from(b'+') && sc.ch_prev != i32::from(b'\\') {
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Literal block
                SCE_ASCIIDOC_LITERALBK => {
                    if sc.at_line_start && sc.matches(b"....") && is_newline(sc.get_relative(4, 0))
                    {
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Attribute
                SCE_ASCIIDOC_ATTRIB => {
                    if sc.ch == i32::from(b':')
                        && sc.ch_prev != i32::from(b' ')
                        && sc.ch_next == i32::from(b' ')
                    {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_ATTRIBVAL);
                    }
                }

                // Macro
                SCE_ASCIIDOC_MACRO => {
                    if sc.ch == i32::from(b']') && sc.ch_prev != i32::from(b'\\') {
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                }

                // Default
                SCE_ASCIIDOC_DEFAULT => {
                    // Headers
                    if sc.at_line_start && sc.matches(b"====== ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER6);
                        sc.forward_by(6);
                    } else if sc.at_line_start && sc.matches(b"===== ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER5);
                        sc.forward_by(5);
                    } else if sc.at_line_start && sc.matches(b"==== ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER4);
                        sc.forward_by(4);
                    } else if sc.at_line_start && sc.matches(b"=== ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER3);
                        sc.forward_by(3);
                    } else if sc.at_line_start && sc.matches(b"== ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER2);
                        sc.forward_by(2);
                    } else if sc.at_line_start && sc.matches(b"= ") {
                        sc.set_state(SCE_ASCIIDOC_HEADER1);
                        sc.forward_by(1);
                    }
                    // Unordered list item
                    else if sc.at_line_start && sc.matches(b"****** ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(6);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"***** ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(5);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"**** ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"*** ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(3);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"** ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(2);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"* ") {
                        sc.set_state(SCE_ASCIIDOC_ULIST_ITEM);
                        sc.forward_by(1);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                    // Ordered list item
                    else if sc.at_line_start && sc.matches(b"...... ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(6);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"..... ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(5);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b".... ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(4);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b"... ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(3);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b".. ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(2);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    } else if sc.at_line_start && sc.matches(b". ") {
                        sc.set_state(SCE_ASCIIDOC_OLIST_ITEM);
                        sc.forward_by(1);
                        sc.set_state(SCE_ASCIIDOC_DEFAULT);
                    }
                    // Blockquote
                    else if sc.at_line_start && sc.matches2(b'>', b' ') {
                        sc.set_state(SCE_ASCIIDOC_BLOCKQUOTE);
                        sc.forward();
                    }
                    // Link
                    else if !sc.at_line_start
                        && sc.ch == i32::from(b'[')
                        && sc.ch_prev != i32::from(b'\\')
                        && sc.ch_next != i32::from(b' ')
                    {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_LINK);
                        freeze_cursor = true;
                    }
                    // Code block
                    else if sc.at_line_start
                        && sc.matches(b"----")
                        && is_newline(sc.get_relative(4, 0))
                    {
                        sc.set_state(SCE_ASCIIDOC_CODEBK);
                        sc.forward_by(4);
                    }
                    // Passthrough block
                    else if sc.at_line_start
                        && sc.matches(b"++++")
                        && is_newline(sc.get_relative(4, 0))
                    {
                        sc.set_state(SCE_ASCIIDOC_PASSBK);
                        sc.forward_by(4);
                    }
                    // Comment block
                    else if sc.at_line_start
                        && sc.matches(b"////")
                        && is_newline(sc.get_relative(4, 0))
                    {
                        sc.set_state(SCE_ASCIIDOC_COMMENTBK);
                        sc.forward_by(4);
                    }
                    // Comment
                    else if sc.at_line_start && sc.matches(b"//") {
                        sc.set_state(SCE_ASCIIDOC_COMMENT);
                        sc.forward();
                    }
                    // Literal
                    else if sc.ch == i32::from(b'+')
                        && sc.ch_prev != i32::from(b'\\')
                        && sc.ch_next != i32::from(b' ')
                        && at_term_start(&sc)
                    {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_LITERAL);
                        freeze_cursor = true;
                    }
                    // Literal block
                    else if sc.at_line_start
                        && sc.matches(b"....")
                        && is_newline(sc.get_relative(4, 0))
                    {
                        sc.set_state(SCE_ASCIIDOC_LITERALBK);
                        sc.forward_by(4);
                    }
                    // Attribute
                    else if sc.at_line_start
                        && sc.ch == i32::from(b':')
                        && sc.ch_next != i32::from(b' ')
                    {
                        sc.set_state(SCE_ASCIIDOC_ATTRIB);
                    }
                    // Strong
                    else if sc.matches2(b'*', b'*') && sc.get_relative(2, 0) != i32::from(b' ') {
                        sc.set_state(SCE_ASCIIDOC_STRONG2);
                        sc.forward();
                    } else if sc.ch == i32::from(b'*')
                        && sc.ch_next != i32::from(b' ')
                        && at_term_start(&sc)
                    {
                        sc.set_state(SCE_ASCIIDOC_STRONG1);
                    }
                    // Emphasis
                    else if sc.matches2(b'_', b'_') && sc.get_relative(2, 0) != i32::from(b' ') {
                        sc.set_state(SCE_ASCIIDOC_EM2);
                        sc.forward();
                    } else if sc.ch == i32::from(b'_')
                        && sc.ch_next != i32::from(b' ')
                        && at_term_start(&sc)
                    {
                        sc.set_state(SCE_ASCIIDOC_EM1);
                    }
                    // Macro
                    else if sc.at_line_start
                        && sc.ch == i32::from(b'[')
                        && sc.ch_next != i32::from(b' ')
                    {
                        sc.forward();
                        sc.set_state(SCE_ASCIIDOC_MACRO);
                        freeze_cursor = true;
                    } else {
                        let mut i = 0;
                        let mut found = false;
                        while !found && i < MACRO_LIST.len() {
                            if MACRO_LIST[i].start {
                                found = sc.at_line_start && sc.matches(MACRO_LIST[i].name);
                            } else {
                                found = sc.matches(MACRO_LIST[i].name);
                            }
                            if found {
                                sc.set_state(SCE_ASCIIDOC_MACRO);
                                sc.forward_by(MACRO_LIST[i].len1 as isize);
                                sc.set_state(SCE_ASCIIDOC_DEFAULT);
                                if MACRO_LIST[i].len2 > 1 {
                                    sc.forward_by((MACRO_LIST[i].len2 - 1) as isize);
                                }
                            }
                            i += 1;
                        }
                    }
                }
                _ => {}
            }
            // Advance if not holding back the cursor for this iteration.
            if !freeze_cursor {
                sc.forward();
            }
            freeze_cursor = false;
        }
        sc.complete();
    }
}

impl Lexer5 for LexerAsciidoc {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer.
    }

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
        // The reference LexerBase stores every property.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        // The reference module declares no word list descriptions.
        String::new()
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_ASCIIDOC_WORD_LISTS {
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

    fn get_name(&mut self) -> String {
        "asciidoc".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ASCIIDOC
    }
}

/// Module descriptor for the `asciidoc` lexer.
pub static LM_ASCIIDOC: LexerModule = LexerModule {
    language: SCLEX_ASCIIDOC,
    language_name: "asciidoc",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerAsciidoc::new()),
};
