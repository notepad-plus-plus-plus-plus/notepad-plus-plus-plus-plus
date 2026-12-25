//! Lexer for TeX / ConTeXt.
//!
//! Port of Lexilla's `lexers/LexTeX.cxx`: the Hans Hagen context-conformant
//! colouring scheme — `%` comments, `[ ] = # ( ) < > "` specials, `{ } $`
//! groups, `~ ^ _ & - + " ` / | %` symbols, `\commands` classified against
//! the interface-selected keyword set with the `auto.if` machinery and the
//! `\^^xx` token form, interface detection from the `% interface=...` first
//! line, and folding driven by `\begin`/`\end`-style paired commands,
//! unpaired section commands, `%%--{{`/`%%}}--` markers, `\[`/`\]` and
//! comment runs.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::too_many_arguments
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::is_a_digit;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const TEX_WORD_LIST_DESC: &[&str] = &[
    "TeX, eTeX, pdfTeX, Omega",
    "ConTeXt Dutch",
    "ConTeXt English",
    "ConTeXt German",
    "ConTeXt Czech",
    "ConTeXt Italian",
    "ConTeXt Romanian",
];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer TeX SCLEX_TEX SCE_TEX_:
    LexicalClass {
        value: 0,
        name: "SCE_TEX_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_TEX_SPECIAL",
        tags: "literal special",
        description: "Special",
    },
    LexicalClass {
        value: 2,
        name: "SCE_TEX_GROUP",
        tags: "operator group",
        description: "Group",
    },
    LexicalClass {
        value: 3,
        name: "SCE_TEX_SYMBOL",
        tags: "operator symbol",
        description: "Symbol",
    },
    LexicalClass {
        value: 4,
        name: "SCE_TEX_COMMAND",
        tags: "keyword command",
        description: "Command",
    },
    LexicalClass {
        value: 5,
        name: "SCE_TEX_TEXT",
        tags: "identifier",
        description: "Text",
    },
];

/// `endOfLine`.
fn end_of_line(styler: &mut LexAccessor<'_>, i: isize) -> bool {
    i32::from(styler.safe_get_char_at(i, b' ')) == i32::from(b'\n')
        || (i32::from(styler.safe_get_char_at(i, b' ')) == i32::from(b'\r')
            && i32::from(styler.safe_get_char_at(i + 1, b' ')) != i32::from(b'\n'))
}

fn is_tex_zero(ch: i32) -> bool {
    ch == i32::from(b'%')
}

fn is_tex_one(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'='),
        i32::from(b'#'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'"')
    )
}

fn is_tex_two(ch: i32) -> bool {
    crate::AnyOf!(ch, i32::from(b'{'), i32::from(b'}'), i32::from(b'$'))
}

fn is_tex_three(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'~'),
        i32::from(b'^'),
        i32::from(b'_'),
        i32::from(b'&'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'"'),
        i32::from(b'`'),
        i32::from(b'/'),
        i32::from(b'|'),
        i32::from(b'%')
    )
}

fn is_tex_four(ch: i32) -> bool {
    ch == i32::from(b'\\')
}

fn is_tex_five(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
        || ch == i32::from(b'@')
        || ch == i32::from(b'!')
        || ch == i32::from(b'?')
}

fn is_tex_six(ch: i32) -> bool {
    ch == i32::from(b' ')
}

fn is_tex_seven(ch: i32) -> bool {
    ch == i32::from(b'^')
}

/// `CheckTeXInterface`: scan the document head for `interface=...`.
fn check_tex_interface(
    start_pos: usize,
    length: isize,
    styler: &mut LexAccessor<'_>,
    default_interface: i32,
    refined: bool,
) -> i32 {
    let mut line_buffer = [0u8; 1024];
    // Refined mode grows the detection line: the reference reads the
    // first line into a 1,024-byte stack buffer and a marker beyond
    // byte 1,022 is cut off, leaving the default (wrong) interface
    // active for the whole document (pinned by
    // `tex_interface_boundary`); refined reads the whole line.
    let mut line_vec: Vec<u8> = Vec::new();
    let mut line_pos = 0usize;

    // some day we can make something lexer.tex.mapping=(all,0)(nl,1)(en,2)...

    if i32::from(styler.safe_get_char_at(0, b' ')) == i32::from(b'%') {
        let mut i = 0isize;
        let bound = start_pos as isize + length;
        while i < bound {
            let ch = styler.safe_get_char_at(i, b' ');
            if refined {
                line_vec.push(ch);
            } else {
                line_buffer[line_pos] = ch;
            }
            line_pos += 1;
            if end_of_line(styler, i) || (!refined && line_pos >= line_buffer.len() - 1) {
                let text: &[u8] = if refined {
                    &line_vec
                } else {
                    line_buffer[line_pos] = 0;
                    &line_buffer[..line_pos + 1]
                };
                if find_substring(text, b"interface=all") {
                    return 0;
                } else if find_substring(text, b"interface=tex") {
                    return 1;
                } else if find_substring(text, b"interface=nl") {
                    return 2;
                } else if find_substring(text, b"interface=en") {
                    return 3;
                } else if find_substring(text, b"interface=de") {
                    return 4;
                } else if find_substring(text, b"interface=cz") {
                    return 5;
                } else if find_substring(text, b"interface=it") {
                    return 6;
                } else if find_substring(text, b"interface=ro") {
                    return 7;
                } else if find_substring(text, b"interface=latex") {
                    // we will move latex cum suis up to 91+ when more keyword lists are supported
                    return 8;
                } else if i32::from(styler.safe_get_char_at(1, b' ')) == i32::from(b'D')
                    && find_substring(text, b"%D \\module")
                {
                    // better would be to limit the search to just one line
                    return 3;
                } else {
                    return default_interface;
                }
            }
            i += 1;
        }
    }

    default_interface
}

/// Byte `strstr` over a NUL-terminated-style buffer (searches the first
/// `text.len()` bytes).
fn find_substring(text: &[u8], needle: &[u8]) -> bool {
    for i in 0..text.len().saturating_sub(needle.len() - 1) {
        if &text[i..i + needle.len()] == needle {
            return true;
        }
    }
    false
}

pub struct LexerTex {
    keywords: Vec<WordList>,
    props: PropSet,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    /// Refined mode grows the interface-detection line past 1,024
    /// bytes.
    mode: crate::lexer_module::Mode,
}

impl Default for LexerTex {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerTex {
    pub fn new() -> Self {
        Self {
            // `LexerBase` keeps 38 keyword slots (`NKWBASE`); the ConTeXt
            // `interface=latex` mode reads slot 8-1, past the 7 described
            // lists, which is an empty list there.
            keywords: (0..38).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
            mode: crate::lexer_module::Mode::Classic,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);

        let process_comment = self.props.get_int("lexer.tex.comment.process", 0) == 1;
        let mut use_keywords = self.props.get_int("lexer.tex.use.keywords", 1) == 1;
        let auto_if = self.props.get_int("lexer.tex.auto.if", 1) == 1;
        let default_interface = self.props.get_int("lexer.tex.interface.default", 1);

        let mut newif_done = false;
        let mut in_comment = false;

        let mut current_interface = check_tex_interface(
            start_pos,
            length,
            &mut styler,
            default_interface,
            self.mode == crate::lexer_module::Mode::Refined,
        );

        if current_interface == 0 {
            use_keywords = false;
            current_interface = 1;
        }

        let keyword_index = (current_interface - 1) as usize;

        let mut sc = StyleContext::new(start_pos, length, SCE_TEX_TEXT, styler);

        let mut going = sc.more(); // needed because of a fuzzy end of file state

        while going {
            if !sc.more() {
                going = false; // we need to go one behind the end of text
            }

            if in_comment {
                if sc.at_line_end {
                    sc.set_state(SCE_TEX_TEXT);
                    newif_done = false;
                    in_comment = false;
                }
            } else if !is_tex_five(sc.ch) {
                if sc.state == SCE_TEX_COMMAND {
                    if sc.length_current() == 1 {
                        // \<noncstoken>
                        if is_tex_seven(sc.ch) && is_tex_seven(sc.ch_next) {
                            sc.forward_by(2); // \^^ and \^^<token>
                        }
                        sc.forward_set_state(SCE_TEX_TEXT);
                    } else {
                        let mut key = [0u8; 100];
                        sc.get_current(&mut key);
                        let seg_len = key.iter().position(|&b| b == 0).unwrap_or(key.len());
                        // shift left over escape token
                        let k = seg_len.saturating_sub(1);
                        let command = String::from_utf8_lossy(&key[1..1 + k]).into_owned();

                        if !self.keywords[keyword_index].exists() || !use_keywords {
                            sc.set_state(SCE_TEX_COMMAND);
                            newif_done = false;
                        } else if k == 1 {
                            //\<cstoken>
                            sc.set_state(SCE_TEX_COMMAND);
                            newif_done = false;
                        } else if self.keywords[keyword_index].in_list_str(&command) {
                            sc.set_state(SCE_TEX_COMMAND);
                            newif_done = auto_if && command == "newif";
                        } else if auto_if
                            && !newif_done
                            && command.len() >= 2
                            && command.as_bytes()[0] == b'i'
                            && command.as_bytes()[1] == b'f'
                            && self.keywords[keyword_index].in_list_str("if")
                        {
                            sc.set_state(SCE_TEX_COMMAND);
                        } else {
                            sc.change_state(SCE_TEX_TEXT);
                            sc.set_state(SCE_TEX_TEXT);
                            newif_done = false;
                        }
                    }
                }
                if is_tex_zero(sc.ch) {
                    sc.set_state(SCE_TEX_SYMBOL);

                    if !end_of_line(&mut sc.styler, sc.current_pos as isize + 1) {
                        sc.forward_set_state(SCE_TEX_DEFAULT);
                    }

                    in_comment = !process_comment;
                    newif_done = false;
                } else if is_tex_seven(sc.ch) && is_tex_seven(sc.ch_next) {
                    sc.set_state(SCE_TEX_TEXT);
                    sc.forward_set_state(SCE_TEX_TEXT);
                } else if is_tex_one(sc.ch) {
                    sc.set_state(SCE_TEX_SPECIAL);
                    newif_done = false;
                } else if is_tex_two(sc.ch) {
                    sc.set_state(SCE_TEX_GROUP);
                    newif_done = false;
                } else if is_tex_three(sc.ch) {
                    sc.set_state(SCE_TEX_SYMBOL);
                    newif_done = false;
                } else if is_tex_four(sc.ch) {
                    sc.set_state(SCE_TEX_COMMAND);
                } else if is_tex_six(sc.ch) {
                    sc.set_state(SCE_TEX_TEXT);
                } else if sc.at_line_end {
                    sc.set_state(SCE_TEX_TEXT);
                    newif_done = false;
                    in_comment = false;
                } else {
                    sc.set_state(SCE_TEX_TEXT);
                }
            } else if sc.state != SCE_TEX_COMMAND {
                sc.set_state(SCE_TEX_TEXT);
            }

            sc.forward();
        }
        sc.change_state(SCE_TEX_TEXT);
        sc.complete();
    }

    /// `FoldTexDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let fold_comment = self.props.get_int("fold.comment", 0) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b' ');
        let mut buffer: Vec<u8> = Vec::new();

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if ch == b'\\' {
                parse_tex_command(i, &mut styler, &mut buffer);
                level_current += classify_fold_point_tex_paired(&buffer)
                    + classify_fold_point_tex_unpaired(&buffer);
            }

            if level_current > SC_FOLDLEVELBASE && (ch == b'\r' || ch == b'\n') && ch_next == b'\\'
            {
                parse_tex_command(i + 1, &mut styler, &mut buffer);
                level_current -= classify_fold_point_tex_unpaired(&buffer);
            }

            let ch_next2 = styler.safe_get_char_at(i + 2, b' ');
            let ch_next3 = styler.safe_get_char_at(i + 3, b' ');
            let ch_next4 = styler.safe_get_char_at(i + 4, b' ');
            let ch_next5 = styler.safe_get_char_at(i + 5, b' ');

            let at_eo_fold = ch == b'%'
                && ch_next == b'%'
                && ch_next2 == b'}'
                && ch_next3 == b'}'
                && ch_next4 == b'-'
                && ch_next5 == b'-';

            let at_bo_fold = ch == b'%'
                && ch_next == b'%'
                && ch_next2 == b'-'
                && ch_next3 == b'-'
                && ch_next4 == b'{'
                && ch_next5 == b'{';

            if at_bo_fold {
                level_current += 1;
            }

            if at_eo_fold {
                level_current -= 1;
            }

            if ch == b'\\' && ch_next == b'[' {
                level_current += 1;
            }

            if ch == b'\\' && ch_next == b']' {
                level_current -= 1;
            }

            if fold_comment && at_eol && is_tex_comment_line(line_current, &mut styler) {
                if line_current == 0 && is_tex_comment_line(line_current + 1, &mut styler) {
                    level_current += 1;
                } else if line_current != 0
                    && !is_tex_comment_line(line_current - 1, &mut styler)
                    && is_tex_comment_line(line_current + 1, &mut styler)
                {
                    level_current += 1;
                } else if line_current != 0
                    && is_tex_comment_line(line_current - 1, &mut styler)
                    && !is_tex_comment_line(line_current + 1, &mut styler)
                {
                    level_current -= 1;
                }
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if level_current > level_prev && visible_chars > 0 {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }
                line_current += 1;
                level_prev = level_current;
                visible_chars = 0;
            }

            if !crate::character_set::isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        // Fill in the real level of the next line, keeping the current flags
        // as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
    }
}

/// `isNumber`.
fn is_number(ch: i32) -> bool {
    (b'0' as i32..=b'9' as i32).contains(&ch)
}

/// `isWordChar`.
fn is_word_char(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
}

/// `ParseTeXCommand`: extract the command name after the backslash at
/// `pos`; appends to `command` (cleared first).
fn parse_tex_command(pos: isize, styler: &mut LexAccessor<'_>, command: &mut Vec<u8>) {
    command.clear();
    let mut ch = styler.safe_get_char_at(pos + 1, b' ');

    if ch == b',' || ch == b':' || ch == b';' || ch == b'%' {
        command.push(ch);
        return;
    }

    // find end
    let mut length = 0isize;
    while is_word_char(i32::from(ch))
        && !is_number(i32::from(ch))
        && ch != b'_'
        && ch != b'.'
        && length < 99
    {
        command.push(ch);
        length += 1;
        ch = styler.safe_get_char_at(pos + length + 1, b' ');
    }
}

/// `classifyFoldPointTeXPaired`.
fn classify_fold_point_tex_paired(s: &[u8]) -> i32 {
    let mut lev = 0;
    if !s.is_empty() && !(is_a_digit(i32::from(s[0])) || s[0] == b'.') {
        if s == b"begin"
            || s == b"FoldStart"
            || s == b"abstract"
            || s == b"unprotect"
            || s == b"title"
            || s.starts_with(b"start")
            || s.starts_with(b"Start")
            || s == b"documentclass"
            || s.starts_with(b"if")
        {
            lev = 1;
        }
        if s == b"end"
            || s == b"FoldStop"
            || s == b"maketitle"
            || s == b"protect"
            || s.starts_with(b"stop")
            || s.starts_with(b"Stop")
            || s == b"fi"
        {
            lev = -1;
        }
    }
    lev
}

/// `classifyFoldPointTeXUnpaired`.
fn classify_fold_point_tex_unpaired(s: &[u8]) -> i32 {
    let mut lev = 0;
    if !s.is_empty() && !(is_a_digit(i32::from(s[0])) || s[0] == b'.') {
        if s == b"part"
            || s == b"chapter"
            || s == b"section"
            || s == b"subsection"
            || s == b"subsubsection"
            || s == b"CJKfamily"
            || s == b"appendix"
            || s == b"Topic"
            || s == b"topic"
            || s == b"subject"
            || s == b"subsubject"
            || s == b"def"
            || s == b"gdef"
            || s == b"edef"
            || s == b"xdef"
            || s == b"framed"
            || s == b"frame"
            || s == b"foilhead"
            || s == b"overlays"
            || s == b"slide"
        {
            lev = 1;
        }
    }
    lev
}

/// `IsTeXCommentLine`.
fn is_tex_comment_line(line: isize, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;

    let mut startpos = pos;

    while startpos < eol_pos {
        let ch = styler.safe_get_char_at(startpos, b' ');
        if ch != b'%' && ch != b' ' {
            return false;
        } else if ch == b'%' {
            return true;
        }
        startpos += 1;
    }

    false
}

impl Lexer5 for LexerTex {
    fn property_names(&mut self) -> String {
        // The reference lexer reads raw properties without an OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        crate::option_set::join_word_list_descriptions(TEX_WORD_LIST_DESC)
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
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        self.fold(start_pos, length_doc, doc);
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
        "tex".to_string()
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_TEX
    }
}

/// Module descriptor for the `tex` lexer.
pub static LM_TEX: LexerModule = LexerModule {
    language: SCLEX_TEX,
    language_name: "tex",
    word_list_descriptions: Some(TEX_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerTex::new()),
};
