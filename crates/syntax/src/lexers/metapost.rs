//! Lexer for MetaPost / MetaFun.
//!
//! Port of Lexilla's `lexers/LexMetapost.cxx`: Hans Hagen's context-
//! conformant scheme with `%` comments, `"strings"`, `btex`/`etex` and
//! `verbatimtex` TeX passages, `:=` clauses, specials/groups/symbols,
//! keyword lists per `interface=...` selection, and folding from keyword
//! lists 3 (start) and 4 (stop) via the word parser.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else
)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const METAPOST_WORD_LIST_DESC: &[&str] = &["MetaPost", "MetaFun"];

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer Metapost SCLEX_METAPOST SCE_METAPOST_:
    LexicalClass {
        value: 0,
        name: "SCE_METAPOST_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_METAPOST_SPECIAL",
        tags: "literal special",
        description: "Special",
    },
    LexicalClass {
        value: 2,
        name: "SCE_METAPOST_GROUP",
        tags: "operator group",
        description: "Group",
    },
    LexicalClass {
        value: 3,
        name: "SCE_METAPOST_SYMBOL",
        tags: "operator symbol",
        description: "Symbol",
    },
    LexicalClass {
        value: 4,
        name: "SCE_METAPOST_COMMAND",
        tags: "keyword command",
        description: "Command",
    },
    LexicalClass {
        value: 5,
        name: "SCE_METAPOST_TEXT",
        tags: "identifier",
        description: "Text",
    },
    LexicalClass {
        value: 6,
        name: "SCE_METAPOST_EXTRA",
        tags: "keyword",
        description: "Extra",
    },
];

/// `endOfLine`.
fn end_of_line(styler: &mut LexAccessor<'_>, i: isize) -> bool {
    i32::from(styler.safe_get_char_at(i, b' ')) == i32::from(b'\n')
        || (i32::from(styler.safe_get_char_at(i, b' ')) == i32::from(b'\r')
            && i32::from(styler.safe_get_char_at(i + 1, b' ')) != i32::from(b'\n'))
}

fn is_metapost_comment(ch: i32) -> bool {
    ch == i32::from(b'%')
}

fn is_metapost_one(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'['),
        i32::from(b']'),
        i32::from(b'('),
        i32::from(b')'),
        i32::from(b':'),
        i32::from(b'='),
        i32::from(b'<'),
        i32::from(b'>'),
        i32::from(b'{'),
        i32::from(b'}'),
        i32::from(b'\''),
        i32::from(b'"')
    )
}

fn is_metapost_two(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b';'),
        i32::from(b'$'),
        i32::from(b'@'),
        i32::from(b'#')
    )
}

fn is_metapost_three(ch: i32) -> bool {
    crate::AnyOf!(
        ch,
        i32::from(b'.'),
        i32::from(b'-'),
        i32::from(b'+'),
        i32::from(b'/'),
        i32::from(b'*'),
        i32::from(b','),
        i32::from(b'|'),
        i32::from(b'`'),
        i32::from(b'!'),
        i32::from(b'?'),
        i32::from(b'^'),
        i32::from(b'&'),
        i32::from(b'%')
    )
}

fn is_metapost_identifier(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
        || ch == i32::from(b'_')
}

fn is_metapost_number(ch: i32) -> bool {
    (ch >= i32::from(b'0')) && (ch <= i32::from(b'9'))
}

fn is_metapost_string(ch: i32) -> bool {
    ch == i32::from(b'"')
}

fn is_metapost_colon(ch: i32) -> bool {
    ch == i32::from(b':')
}

fn is_metapost_equal(ch: i32) -> bool {
    ch == i32::from(b'=')
}

/// `CheckMETAPOSTInterface`.
fn check_metapost_interface(
    start_pos: usize,
    length: isize,
    styler: &mut LexAccessor<'_>,
    default_interface: i32,
    refined: bool,
) -> i32 {
    let mut line_buffer = [0u8; 1024];
    // Refined mode grows the detection line (same 1,024-byte stack
    // buffer and cut-off behaviour as the tex lexer; pinned by
    // `metapost_interface_boundary`).
    let mut line_vec: Vec<u8> = Vec::new();
    let mut line_pos = 0usize;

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
                if find_substring(text, b"interface=none") {
                    return 0;
                } else if find_substring(text, b"interface=metapost")
                    || find_substring(text, b"interface=mp")
                {
                    return 1;
                } else if find_substring(text, b"interface=metafun") {
                    return 2;
                } else if i32::from(styler.safe_get_char_at(1, b' ')) == i32::from(b'D')
                    && find_substring(text, b"%D \\module")
                {
                    // better would be to limit the search to just one line
                    return 2;
                } else {
                    return default_interface;
                }
            }
            i += 1;
        }
    }

    default_interface
}

/// Byte `strstr` over the buffered head text.
fn find_substring(text: &[u8], needle: &[u8]) -> bool {
    for i in 0..text.len().saturating_sub(needle.len() - 1) {
        if &text[i..i + needle.len()] == needle {
            return true;
        }
    }
    false
}

pub struct LexerMetapost {
    keywords: Vec<WordList>,
    props: PropSet,
    /// Behavioural mode (roadmap Phase 3); see `docs/compatibility.md`.
    /// Refined mode grows the interface-detection line past 1,024
    /// bytes.
    mode: crate::lexer_module::Mode,
}

impl Default for LexerMetapost {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMetapost {
    pub fn new() -> Self {
        Self {
            // LexerBase keeps 38 keyword slots; the folder reads slots 3 and 4.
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

        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let process_comment = self.props.get_int("lexer.metapost.comment.process", 0) == 1;
        let default_interface = self.props.get_int("lexer.metapost.interface.default", 1);

        let current_interface = check_metapost_interface(
            start_pos,
            length,
            &mut styler,
            default_interface,
            self.mode == crate::lexer_module::Mode::Refined,
        );

        // 0  no keyword highlighting
        // 1  metapost keyword hightlighting
        // 2+ metafun keyword hightlighting

        let extra_interface = if current_interface != 0 {
            current_interface
        } else {
            0
        };

        // The reference keeps the primary list active and uses an empty
        // WordList for the secondary when no interface is selected
        // (`kwEmpty`, LexMetapost.cxx) - `interface=none` therefore never
        // indexes with -1.
        let kw_empty = WordList::new(false);
        let keywords2: &WordList = if extra_interface > 0 {
            &self.keywords[(extra_interface - 1) as usize]
        } else {
            &kw_empty
        };

        let mut sc = StyleContext::new(start_pos, length, SCE_METAPOST_TEXT, styler);

        let mut in_tex = false;
        let mut in_comment = false;
        let mut in_string = false;
        let mut in_clause = false;

        let mut going = sc.more(); // needed because of a fuzzy end of file state

        while going {
            if !sc.more() {
                going = false; // we need to go one behind the end of text
            }

            if in_clause {
                sc.set_state(SCE_METAPOST_TEXT);
                in_clause = false;
            }

            if in_comment {
                if sc.at_line_end {
                    sc.set_state(SCE_METAPOST_TEXT);
                    in_tex = false;
                    in_comment = false;
                    in_clause = false;
                    in_string = false; // not correct but we want to stimulate one-lines
                }
            } else if in_string {
                if is_metapost_string(sc.ch) {
                    sc.set_state(SCE_METAPOST_SPECIAL);
                    sc.forward_set_state(SCE_METAPOST_TEXT);
                    in_string = false;
                } else if sc.at_line_end {
                    sc.set_state(SCE_METAPOST_TEXT);
                    in_tex = false;
                    in_comment = false;
                    in_clause = false;
                    in_string = false; // not correct but we want to stimulate one-lines
                }
            } else {
                if !is_metapost_identifier(sc.ch) && sc.length_current() > 0 {
                    if sc.state == SCE_METAPOST_COMMAND {
                        let key = sc.current_view().to_vec();
                        if key == b"btex" || key == b"verbatimtex" {
                            sc.change_state(SCE_METAPOST_GROUP);
                            in_tex = true;
                        } else if in_tex {
                            if key == b"etex" {
                                sc.change_state(SCE_METAPOST_GROUP);
                                in_tex = false;
                            } else {
                                sc.change_state(SCE_METAPOST_TEXT);
                            }
                        } else if self.keywords[0].exists() && self.keywords[0].in_list(&key) {
                            sc.change_state(SCE_METAPOST_COMMAND);
                        } else if keywords2.exists() && keywords2.in_list(&key) {
                            sc.change_state(SCE_METAPOST_EXTRA);
                        } else {
                            sc.change_state(SCE_METAPOST_TEXT);
                        }
                    }
                }
                if is_metapost_comment(sc.ch) {
                    if !in_tex {
                        sc.set_state(SCE_METAPOST_SYMBOL);
                        sc.forward_set_state(SCE_METAPOST_DEFAULT);
                        in_comment = !process_comment;
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_string(sc.ch) {
                    if !in_tex {
                        sc.set_state(SCE_METAPOST_SPECIAL);
                        if !is_metapost_string(sc.ch_next) {
                            sc.forward_set_state(SCE_METAPOST_TEXT);
                        }
                        in_string = true;
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_colon(sc.ch) {
                    if !in_tex {
                        if !is_metapost_equal(sc.ch_next) {
                            sc.set_state(SCE_METAPOST_COMMAND);
                            in_clause = true;
                        } else {
                            sc.set_state(SCE_METAPOST_SPECIAL);
                        }
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_one(sc.ch) {
                    if !in_tex {
                        sc.set_state(SCE_METAPOST_SPECIAL);
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_two(sc.ch) {
                    if !in_tex {
                        sc.set_state(SCE_METAPOST_GROUP);
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_three(sc.ch) {
                    if !in_tex {
                        sc.set_state(SCE_METAPOST_SYMBOL);
                    } else {
                        sc.set_state(SCE_METAPOST_TEXT);
                    }
                } else if is_metapost_identifier(sc.ch) {
                    if sc.state != SCE_METAPOST_COMMAND {
                        sc.set_state(SCE_METAPOST_TEXT);
                        sc.change_state(SCE_METAPOST_COMMAND);
                    }
                } else if is_metapost_number(sc.ch) {
                    // rather redundant since for the moment we don't handle numbers
                    sc.set_state(SCE_METAPOST_TEXT);
                } else if sc.at_line_end {
                    sc.set_state(SCE_METAPOST_TEXT);
                    in_tex = false;
                    in_comment = false;
                    in_clause = false;
                    in_string = false;
                } else {
                    sc.set_state(SCE_METAPOST_TEXT);
                }
            }

            sc.forward();
        }

        sc.complete();
        sc.styler.flush();
    }

    /// `classifyFoldPointMetapost`.
    fn classify_fold_point_metapost(&self, s: &[u8]) -> i32 {
        if self.keywords[3].in_list(s) {
            1
        } else if self.keywords[4].in_list(s) {
            -1
        } else {
            0
        }
    }

    /// `ParseMetapostWord`.
    fn parse_metapost_word(pos: isize, styler: &mut LexAccessor<'_>) -> Vec<u8> {
        let mut word = Vec::new();
        let mut ch = styler.safe_get_char_at(pos, b' ');

        while is_metapost_identifier(i32::from(ch))
            && crate::character_set::is_upper_or_lower_case(i32::from(ch))
            && word.len() < 100
        {
            word.push(ch);
            let length = word.len();
            ch = styler.safe_get_char_at(pos + length as isize, b' ');
        }
        word
    }

    /// `FoldMetapostDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0isize;
        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_prev = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut level_current = level_prev;
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b' ');

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b' ');
            let ch_prev = styler.safe_get_char_at(i - 1, b' ');
            let at_eol = (ch == b'\r' && ch_next != b'\n') || ch == b'\n';

            if i == 0
                || ch_prev == b'\r'
                || ch_prev == b'\n'
                || ch_prev == b' '
                || ch_prev == b'('
                || ch_prev == b'$'
            {
                let word = Self::parse_metapost_word(i, &mut styler);
                level_current += self.classify_fold_point_metapost(&word);
            }

            if at_eol {
                let mut lev = level_prev;
                if visible_chars == 0 && fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if (level_current > level_prev) && (visible_chars > 0) {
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
        // Fill in the real level of the next line, keeping the current flags as they will be filled in later
        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, level_prev | flags_next);
        styler.flush();
    }
}

impl Lexer5 for LexerMetapost {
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
        crate::option_set::join_word_list_descriptions(METAPOST_WORD_LIST_DESC)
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
        let (start_pos, length_doc, _init_style) =
            crate::lexers::shared::fold_rewind_span_with_init(
                doc,
                start_pos,
                length_doc,
                _init_style,
            );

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
        "metapost".to_string()
    }

    fn set_mode(&mut self, mode: crate::lexer_module::Mode) {
        self.mode = mode;
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_METAPOST
    }
}

/// Module descriptor for the `metapost` lexer.
pub static LM_METAPOST: LexerModule = LexerModule {
    language: SCLEX_METAPOST,
    language_name: "metapost",
    word_list_descriptions: Some(METAPOST_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerMetapost::new()),
};

// ---------------------------------------------------------------------------
// MPT LOT (lmLot, also registered by the reference LexMPT.cxx)
// ---------------------------------------------------------------------------

/// `GetLotLineState`.
fn get_lot_line_state(line: &[u8]) -> i32 {
    if !line.is_empty() {
        // Most of the time the first non-blank character in line determines
        // that line's type.
        let mut i = 0usize;
        while i < line.len() {
            if !(crate::character_set::is_ascii_char(i32::from(line[i]))
                && crate::character_set::is_a_space(i32::from(line[i])))
            {
                break;
            }
            i += 1;
        }

        // Checks if it was a blank line
        if i == line.len() {
            return SCE_LOT_DEFAULT;
        }

        match line[i] {
            b'*' => SCE_LOT_FAIL,
            b'+' | b'|' => SCE_LOT_HEADER,
            b':' => SCE_LOT_SET,
            b'-' => SCE_LOT_BREAK,
            _ => {
                // Checks for message at the end of lot file
                if find_sub(line, b"PASSED") {
                    SCE_LOT_PASS
                } else if find_sub(line, b"FAILED") {
                    SCE_LOT_FAIL
                } else if find_sub(line, b"ABORTED") {
                    SCE_LOT_ABORT
                } else if i != 0 {
                    SCE_LOT_PASS
                } else {
                    SCE_LOT_DEFAULT
                }
            }
        }
    } else {
        SCE_LOT_DEFAULT
    }
}

/// `std::string::find(...) != npos`.
fn find_sub(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.len() > haystack.len() {
        return false;
    }
    let first = needle[0];
    let last = haystack.len() - needle.len();
    let mut i = 0;
    while i <= last {
        let p = match haystack[i..=last].iter().position(|&b| b == first) {
            Some(p) => p,
            None => return false,
        };
        i += p;
        if haystack[i..].starts_with(needle) {
            return true;
        }
        i += 1;
    }
    false
}

/// The MPT LOT test-result lexer (`lot`).
pub struct LexerLot {
    props: crate::prop_set::PropSet,
}

impl Default for LexerLot {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerLot {
    pub fn new() -> Self {
        Self {
            props: crate::prop_set::PropSet::new(),
        }
    }

    /// `ColourizeLotDoc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        styler.start_segment(start_pos);
        let mut at_line_start = true; // Arms the 'at line start' flag
        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b'\0');
        let mut line: Vec<u8> = Vec::with_capacity(256);

        // Styles LOT document
        let end = start_pos as isize + length;
        let mut i = start_pos as isize;
        while i < end {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');
            line.push(ch);
            at_line_start = false;

            // LOT files are only used on the Win32 platform, thus EOL == CR+LF
            if ch == b'\r' && ch_next == b'\n' {
                line.push(ch_next); // Gets the '\n'
                i += 1; // Advances past the '\n'
                ch_next = styler.safe_get_char_at(i + 1, b'\0');
                let state = get_lot_line_state(&line);
                styler.colour_to(i as usize, state);
                line.clear();
                at_line_start = true; // Arms flag for next line
            }
            i += 1;
        }

        // Last line may not have a line ending
        if !at_line_start {
            let state = get_lot_line_state(&line);
            styler.colour_to((i - 1) as usize, state);
        }
        styler.flush();
    }

    /// `FoldLotDoc`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case
        // deletion wrecked the current line's fold state — without the
        // rewind, a per-line re-fold of a document whose last line has no
        // terminator leaves that line at the base level while the
        // whole-file run leaves it one level deep (the campaign's
        // lot:20 case; probe-verified against the compiled reference,
        // whose per-line protocol is stable exactly because of the
        // wrapper's rewind).
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);

        let mut styler = LexAccessor::new(doc);
        let fold_compact = self.props.get_int("fold.compact", 0) != 0;
        let end_pos = start_pos as isize + length;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as isize);

        let mut ch_next = styler.safe_get_char_at(start_pos as isize, b'\0');
        let mut style = SCE_LOT_DEFAULT;
        let mut style_next = i32::from(styler.style_at(start_pos as isize));
        let mut lev = SC_FOLDLEVELBASE;

        // Gets style of previous line if not at the beginning of the document
        if start_pos > 1 {
            style = i32::from(styler.style_at(start_pos as isize - 2));
        }

        let mut i = start_pos as isize;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.safe_get_char_at(i + 1, b'\0');

            if ch == b'\r' && ch_next == b'\n' {
                let style_prev = style;
                style = style_next;
                style_next = i32::from(styler.style_at(i + 2));

                match style {
                    SCE_LOT_FAIL => {
                        lev = SC_FOLDLEVELBASE;
                    }
                    _ => {
                        if line_current == 0 || style_prev == SCE_LOT_FAIL {
                            lev = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                        } else {
                            lev = SC_FOLDLEVELBASE + 1;
                        }

                        if visible_chars == 0 && fold_compact {
                            lev |= SC_FOLDLEVELWHITEFLAG;
                        }
                    }
                }

                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                visible_chars = 0;
            }

            if !crate::character_set::isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        let flags_next = styler.level_at(line_current) & !SC_FOLDLEVELNUMBERMASK;
        styler.set_level(line_current, lev | flags_next);
    }
}

impl Lexer5 for LexerLot {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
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
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        // The reference module declares no word list descriptions.
        String::new()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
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
        "lot".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_LOT
    }
}

/// Module descriptor for the `lot` lexer.
pub static LM_LOT: LexerModule = LexerModule {
    language: SCLEX_LOT,
    language_name: "lot",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerLot::new()),
};
