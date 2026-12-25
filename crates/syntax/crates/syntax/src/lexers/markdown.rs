//! Lexer for Markdown (with Pandoc extensions).
//!
//! Port of Lexilla's `lexers/LexMarkdown.cxx` (Jon Strait): ATX headers,
//! emphasis/strong/strikeout regions, links, inline and delimited code,
//! block quotes, list items, horizontal rules, and YAML/TOML/JSON front
//! matter.
//!
//! Limitations kept from the reference: standard indented code blocks are
//! not highlighted, and embedded HTML is not highlighted.

use crate::AnyOf;
use crate::alloc_compat::*;
use crate::character_set::{is_a_digit, is_a_space_or_tab, isspacechar};
use crate::constants::*;

use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::{StyleContext, Transform};

fn is_newline(ch: i32) -> bool {
    // sc.GetRelative(i) returns '\0' if out of range
    ch == i32::from(b'\n') || ch == i32::from(b'\r') || ch == 0
}

/// True if can follow `ch` down to the end with possibly trailing whitespace.
///
/// Does not set the state SCE_MARKDOWN_LINE_BEGIN as to allow further
/// processing.
fn follow_to_line_end(ch: u8, state: i32, end_pos: usize, sc: &mut StyleContext<'_>) -> bool {
    let mut i: isize = 0;
    loop {
        i += 1;
        if sc.get_relative(i, b'\0') != i32::from(ch) {
            break;
        }
    }
    // Skip over whitespace
    while is_a_space_or_tab(sc.get_relative(i, b'\0'))
        && (sc.current_pos as isize + i) < end_pos as isize
    {
        i += 1;
    }
    if is_newline(sc.get_relative(i, b'\0')) || sc.current_pos as isize + i == end_pos as isize {
        sc.set_state(state);
        sc.forward_by(i);
        true
    } else {
        false
    }
}

/// Set the state on text section from current to `length` characters, then
/// set the rest until the newline to default, except for any characters
/// matching `token`.
fn set_state_and_zoom(state: i32, length: isize, token: u8, sc: &mut StyleContext<'_>) {
    sc.set_state(state);
    sc.forward_by(length);
    sc.set_state(SCE_MARKDOWN_DEFAULT);
    sc.forward();
    let mut started = false;
    while sc.more() && !is_newline(sc.ch) {
        if sc.ch == i32::from(token) && !started {
            sc.set_state(state);
            started = true;
        } else if sc.ch != i32::from(token) {
            sc.set_state(SCE_MARKDOWN_DEFAULT);
            started = false;
        }
        sc.forward();
    }
    sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
}

/// Does the previous line have more than spaces and tabs?
fn has_prev_line_content(sc: &mut StyleContext<'_>) -> bool {
    let mut i: isize = 0;
    let current_pos = sc.current_pos as isize;
    // Go back to the previous newline
    loop {
        i -= 1;
        if i + current_pos < 0 || is_newline(sc.get_relative(i, b'\0')) {
            break;
        }
    }
    loop {
        i -= 1;
        if i + current_pos < 0 {
            break;
        }
        let ch = sc.get_relative(i, b'\0');
        if ch == i32::from(b'\n') {
            break;
        }
        if !AnyOf!(ch, i32::from(b'\r'), i32::from(b' '), i32::from(b'\t')) {
            return true;
        }
    }
    false
}

fn at_term_start(sc: &StyleContext<'_>) -> bool {
    sc.current_pos == 0 || sc.ch_prev == 0 || isspacechar(sc.ch_prev)
}

fn is_complete_style_region(sc: &mut StyleContext<'_>, token: &[u8]) -> bool {
    let mut found = false;
    let start = token.len();
    let mut i: isize = start as isize;
    while !is_newline(sc.get_relative(i, b'\0')) {
        // make sure an empty pair of single-char tokens doesn't match
        // with a longer token: {*}{*} != {**}
        if sc.get_relative(i, b'\0') == i32::from(token[0])
            && sc.get_relative(i - 1, b'\0') != i32::from(token[0])
        {
            found = if start > 1 {
                sc.get_relative(i + 1, b'\0') == i32::from(token[1])
            } else {
                true
            };
            break;
        }
        i += 1;
    }
    at_term_start(sc) && found
}

fn is_valid_hrule(end_pos: usize, sc: &mut StyleContext<'_>) -> bool {
    let mut count = 1;
    let mut i: isize = 0;
    loop {
        i += 1;
        let c = sc.get_relative(i, b'\0');
        if c == sc.ch {
            count += 1;
            // hit a terminating character
        } else if !is_a_space_or_tab(c) || sc.current_pos as isize + i == end_pos as isize {
            // Are we a valid HRULE
            if (is_newline(c) || sc.current_pos as isize + i == end_pos as isize)
                && count >= 3
                && !has_prev_line_content(sc)
            {
                sc.set_state(SCE_MARKDOWN_HRULE);
                sc.forward_by(i);
                sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                return true;
            }
            sc.set_state(SCE_MARKDOWN_DEFAULT);
            return false;
        }
    }
}

/// Front matter flavour of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FrontMatter {
    #[default]
    None,
    Yaml,
    Toml,
    Json,
}

const MARK_YAML: &[u8] = b"---";
const MARK_TOML: &[u8] = b"+++";
const MARK_JSON: &[u8] = b";;;";

fn front_matter_from_string(value: &[u8]) -> FrontMatter {
    if value == MARK_YAML {
        FrontMatter::Yaml
    } else if value == MARK_TOML {
        FrontMatter::Toml
    } else if value == MARK_JSON {
        FrontMatter::Json
    } else {
        FrontMatter::None
    }
}

fn detect_front_matter(styler: &mut LexAccessor<'_>) -> FrontMatter {
    front_matter_from_string(styler.range_view(0, 3))
}

const HEADER5: &[u8] = b"#####";
const HEADER6: &[u8] = b"######";

#[derive(Default)]
struct OptionsMarkdown {
    header_eol_fill: bool,
}

fn make_option_set() -> OptionSet<OptionsMarkdown> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.markdown.header.eolfill",
        |o: &mut OptionsMarkdown, v| set_option_value_bool(&mut o.header_eol_fill, v),
        "Set to 1 to highlight all ATX header text.",
    );
    os
}

// Using "default" for tags as have not defined tags for text roles.
const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer markdown SCLEX_MARKDOWN SCE_MARKDOWN_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_MARKDOWN_DEFAULT",
        tags: "default",
        description: "Regular text",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_MARKDOWN_LINE_BEGIN",
        tags: "default",
        description: "Special",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_MARKDOWN_STRONG1",
        tags: "default",
        description: "Strong emphasis (bold)",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_MARKDOWN_STRONG2",
        tags: "default",
        description: "Strong emphasis (bold)",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_MARKDOWN_EM1",
        tags: "default",
        description: "Emphasis (italic)",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_MARKDOWN_EM2",
        tags: "default",
        description: "Emphasis (italic)",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_MARKDOWN_HEADER1",
        tags: "default",
        description: "Level-one header",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_MARKDOWN_HEADER2",
        tags: "default",
        description: "Level-two header",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_MARKDOWN_HEADER3",
        tags: "default",
        description: "Level-three header",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_MARKDOWN_HEADER4",
        tags: "default",
        description: "Level-four header",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_MARKDOWN_HEADER5",
        tags: "default",
        description: "Level-five header",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_MARKDOWN_HEADER6",
        tags: "default",
        description: "Level-six header",
    },
    crate::character_category::LexicalClass {
        value: 12,
        name: "SCE_MARKDOWN_PRECHAR",
        tags: "default",
        description: "Prechar (up to three indent spaces)",
    },
    crate::character_category::LexicalClass {
        value: 13,
        name: "SCE_MARKDOWN_ULIST_ITEM",
        tags: "default",
        description: "Unordered list item",
    },
    crate::character_category::LexicalClass {
        value: 14,
        name: "SCE_MARKDOWN_OLIST_ITEM",
        tags: "default",
        description: "Ordered list item",
    },
    crate::character_category::LexicalClass {
        value: 15,
        name: "SCE_MARKDOWN_BLOCKQUOTE",
        tags: "default",
        description: "Block quote",
    },
    crate::character_category::LexicalClass {
        value: 16,
        name: "SCE_MARKDOWN_STRIKEOUT",
        tags: "default",
        description: "Strikeout",
    },
    crate::character_category::LexicalClass {
        value: 17,
        name: "SCE_MARKDOWN_HRULE",
        tags: "default",
        description: "Horizontal rule",
    },
    crate::character_category::LexicalClass {
        value: 18,
        name: "SCE_MARKDOWN_LINK",
        tags: "default",
        description: "Link or image",
    },
    crate::character_category::LexicalClass {
        value: 19,
        name: "SCE_MARKDOWN_CODE",
        tags: "default",
        description: "Inline code",
    },
    crate::character_category::LexicalClass {
        value: 20,
        name: "SCE_MARKDOWN_CODE2",
        tags: "default",
        description: "Inline code (quotes code containing a single backtick)",
    },
    crate::character_category::LexicalClass {
        value: 21,
        name: "SCE_MARKDOWN_CODEBK",
        tags: "default",
        description: "Code block",
    },
    crate::character_category::LexicalClass {
        value: 22,
        name: "SCE_MARKDOWN_FRONT_MARK",
        tags: "default",
        description: "Front matter marker",
    },
    crate::character_category::LexicalClass {
        value: 23,
        name: "SCE_MARKDOWN_FRONT",
        tags: "default",
        description: "Front matter",
    },
    crate::character_category::LexicalClass {
        value: 24,
        name: "SCE_MARKDOWN_FRONT_KEY",
        tags: "default",
        description: "Front matter key",
    },
];

/// The Markdown lexer (`LexerMarkdown`).
pub struct LexerMarkdown {
    options: OptionsMarkdown,
    option_set: OptionSet<OptionsMarkdown>,
    front_matter: FrontMatter,
}

impl Default for LexerMarkdown {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMarkdown {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsMarkdown::default(),
            option_set: make_option_set(),
            front_matter: FrontMatter::None,
        }
    }
}

impl Lexer5 for LexerMarkdown {
    // The reference LexerMarkdown has no folder: DefaultLexer::Fold is a no-op.
    fn fold(
        &mut self,
        _start_pos: usize,
        _length: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
    }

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

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
    }

    fn lex(&mut self, start_pos: usize, length: isize, init_style: i32, doc: &mut dyn Document) {
        let styler = LexAccessor::new(doc);

        let end_pos = start_pos + length as usize;
        let mut prechar_count = 0;
        let mut is_link_name_detecting = false;
        // Don't advance on a new loop iteration and retry at the same position.
        // Useful in the corner case of having to start at the beginning file position
        // in the default state.
        let mut freeze_cursor = false;

        let header_eol_fill = self.options.header_eol_fill;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        if start_pos == 0 {
            self.front_matter = detect_front_matter(&mut sc.styler);
            if self.front_matter != FrontMatter::None {
                sc.set_state(SCE_MARKDOWN_FRONT_MARK);
            }
        }

        while sc.more() {
            // Skip past escaped characters
            if sc.ch == i32::from(b'\\') {
                sc.forward();
                continue;
            }

            // A blockquote resets the line semantics
            if sc.state == SCE_MARKDOWN_BLOCKQUOTE {
                sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
            }

            // Conditional state-based actions
            match sc.state {
                SCE_MARKDOWN_CODE2 => {
                    if sc.matches(b"``") {
                        let closing_span = if sc.get_relative(2, b'\0') == i32::from(b'`') {
                            3
                        } else {
                            2
                        };
                        sc.forward_by(closing_span);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }
                SCE_MARKDOWN_CODE => {
                    if sc.ch == i32::from(b'`') && sc.ch_prev != i32::from(b' ') {
                        sc.forward_set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }
                SCE_MARKDOWN_FRONT_MARK => {
                    if sc.at_line_start && sc.current_line > 0 {
                        if sc.current_line > 1 {
                            sc.set_state(SCE_MARKDOWN_DEFAULT);
                        } else if sc.ch == i32::from(b'{') {
                            sc.set_state(SCE_MARKDOWN_FRONT);
                        } else {
                            sc.set_state(SCE_MARKDOWN_FRONT_KEY);
                        }
                    }
                }
                SCE_MARKDOWN_FRONT => {
                    if sc.at_line_start {
                        let mark = {
                            let current = sc.current_pos as SciPosition;
                            let view = sc.styler.range_view(current, current + 3).to_vec();
                            front_matter_from_string(&view)
                        };
                        if mark == self.front_matter {
                            sc.set_state(SCE_MARKDOWN_FRONT_MARK);
                        } else if AnyOf!(sc.ch, i32::from(b'{'), i32::from(b'}')) {
                            sc.set_state(SCE_MARKDOWN_FRONT);
                        } else {
                            sc.set_state(SCE_MARKDOWN_FRONT_KEY);
                        }
                    }
                }
                SCE_MARKDOWN_FRONT_KEY => {
                    if sc.at_line_end {
                        sc.set_state(SCE_MARKDOWN_FRONT);
                    } else {
                        match self.front_matter {
                            FrontMatter::Yaml => {
                                if AnyOf!(sc.ch, i32::from(b':'), i32::from(b' ')) {
                                    sc.set_state(SCE_MARKDOWN_FRONT);
                                }
                            }
                            FrontMatter::Toml => {
                                if AnyOf!(sc.ch, i32::from(b'='), i32::from(b' ')) {
                                    sc.set_state(SCE_MARKDOWN_FRONT);
                                }
                            }
                            FrontMatter::Json => {
                                if AnyOf!(sc.ch, i32::from(b':'), i32::from(b'{')) {
                                    sc.set_state(SCE_MARKDOWN_FRONT);
                                }
                            }
                            FrontMatter::None => {}
                        }
                    }
                }

                // Strong
                SCE_MARKDOWN_STRONG1 => {
                    if (sc.matches(b"**") && sc.ch_prev != i32::from(b' '))
                        || is_newline(sc.get_relative(2, b'\0'))
                    {
                        sc.forward_by(2);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }
                SCE_MARKDOWN_STRONG2 => {
                    if (sc.matches(b"__") && sc.ch_prev != i32::from(b' '))
                        || is_newline(sc.get_relative(2, b'\0'))
                    {
                        sc.forward_by(2);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }

                // Emphasis
                SCE_MARKDOWN_EM1 => {
                    if (sc.ch == i32::from(b'*') && sc.ch_prev != i32::from(b' '))
                        || is_newline(sc.ch_next)
                    {
                        sc.forward_set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }
                SCE_MARKDOWN_EM2 => {
                    if (sc.ch == i32::from(b'_') && sc.ch_prev != i32::from(b' '))
                        || is_newline(sc.ch_next)
                    {
                        sc.forward_set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }

                SCE_MARKDOWN_CODEBK => {
                    if sc.at_line_start && sc.matches(b"~~~") {
                        let mut i: isize = 1;
                        while !is_newline(sc.get_relative(i, b'\0'))
                            && (sc.current_pos as isize + i) < end_pos as isize
                        {
                            i += 1;
                        }
                        sc.forward_by(i);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }

                SCE_MARKDOWN_STRIKEOUT => {
                    if (sc.matches(b"~~") && sc.ch_prev != i32::from(b' '))
                        || is_newline(sc.get_relative(2, b'\0'))
                    {
                        sc.forward_by(2);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }

                SCE_MARKDOWN_LINE_BEGIN => {
                    // Header
                    if sc.matches(HEADER6) {
                        if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER6);
                        } else {
                            set_state_and_zoom(
                                SCE_MARKDOWN_HEADER6,
                                HEADER6.len() as isize,
                                b'#',
                                &mut sc,
                            );
                        }
                    } else if sc.matches(HEADER5) {
                        if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER5);
                        } else {
                            set_state_and_zoom(
                                SCE_MARKDOWN_HEADER5,
                                HEADER5.len() as isize,
                                b'#',
                                &mut sc,
                            );
                        }
                    } else if sc.matches(b"####") {
                        if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER4);
                        } else {
                            set_state_and_zoom(SCE_MARKDOWN_HEADER4, 4, b'#', &mut sc);
                        }
                    } else if sc.matches(b"###") {
                        if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER3);
                        } else {
                            set_state_and_zoom(SCE_MARKDOWN_HEADER3, 3, b'#', &mut sc);
                        }
                    } else if sc.matches(b"##") {
                        if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER2);
                        } else {
                            set_state_and_zoom(SCE_MARKDOWN_HEADER2, 2, b'#', &mut sc);
                        }
                    } else if sc.matches(b"#") {
                        // Catch the special case of an unordered list
                        if sc.ch_next == i32::from(b'.')
                            && is_a_space_or_tab(sc.get_relative(2, b'\0'))
                        {
                            prechar_count = 0;
                            sc.set_state(SCE_MARKDOWN_PRECHAR);
                        } else if header_eol_fill {
                            sc.set_state(SCE_MARKDOWN_HEADER1);
                        } else {
                            set_state_and_zoom(SCE_MARKDOWN_HEADER1, 1, b'#', &mut sc);
                        }
                    }
                    // Code block
                    else if sc.matches(b"~~~") {
                        if !has_prev_line_content(&mut sc) {
                            sc.set_state(SCE_MARKDOWN_CODEBK);
                        } else {
                            sc.set_state(SCE_MARKDOWN_DEFAULT);
                        }
                    } else if sc.ch == i32::from(b'=') {
                        if has_prev_line_content(&mut sc)
                            && follow_to_line_end(b'=', SCE_MARKDOWN_HEADER1, end_pos, &mut sc)
                        {
                            if !header_eol_fill {
                                sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                            }
                        } else {
                            sc.set_state(SCE_MARKDOWN_DEFAULT);
                        }
                    } else if sc.ch == i32::from(b'-') {
                        if has_prev_line_content(&mut sc)
                            && follow_to_line_end(b'-', SCE_MARKDOWN_HEADER2, end_pos, &mut sc)
                        {
                            if !header_eol_fill {
                                sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                            }
                        } else {
                            prechar_count = 0;
                            sc.set_state(SCE_MARKDOWN_PRECHAR);
                        }
                    } else if is_newline(sc.ch) {
                        sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                    } else {
                        prechar_count = 0;
                        sc.set_state(SCE_MARKDOWN_PRECHAR);
                    }
                }

                // The header lasts until the newline
                SCE_MARKDOWN_HEADER1 | SCE_MARKDOWN_HEADER2 | SCE_MARKDOWN_HEADER3
                | SCE_MARKDOWN_HEADER4 | SCE_MARKDOWN_HEADER5 | SCE_MARKDOWN_HEADER6 => {
                    if header_eol_fill {
                        if sc.at_line_start {
                            sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                            freeze_cursor = true;
                        }
                    } else if is_newline(sc.ch) {
                        sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                    }
                }
                _ => {}
            }

            // New state only within the initial whitespace
            if sc.state == SCE_MARKDOWN_PRECHAR {
                // Blockquote
                if sc.ch == i32::from(b'>') && prechar_count <= 4 {
                    sc.set_state(SCE_MARKDOWN_BLOCKQUOTE);
                }
                // HRule - Total of three or more hyphens, asterisks, or underscores
                // on a line by themselves
                else if (sc.ch == i32::from(b'-')
                    || sc.ch == i32::from(b'*')
                    || sc.ch == i32::from(b'_'))
                    && is_valid_hrule(end_pos, &mut sc)
                {
                    // handled inside is_valid_hrule
                }
                // Unordered list
                else if (sc.ch == i32::from(b'-')
                    || sc.ch == i32::from(b'*')
                    || sc.ch == i32::from(b'+'))
                    && is_a_space_or_tab(sc.ch_next)
                {
                    sc.set_state(SCE_MARKDOWN_ULIST_ITEM);
                    sc.forward_set_state(SCE_MARKDOWN_DEFAULT);
                }
                // Ordered list
                else if is_a_digit(sc.ch) {
                    let mut digit_count = 0isize;
                    loop {
                        digit_count += 1;
                        if !is_a_digit(sc.get_relative(digit_count, b'\0')) {
                            break;
                        }
                    }
                    if sc.get_relative(digit_count, b'\0') == i32::from(b'.')
                        && is_a_space_or_tab(sc.get_relative(digit_count + 1, b'\0'))
                    {
                        sc.set_state(SCE_MARKDOWN_OLIST_ITEM);
                        sc.forward_by(digit_count + 1);
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    } else {
                        // a textual number at the margin should be plain text
                        sc.set_state(SCE_MARKDOWN_DEFAULT);
                    }
                }
                // Alternate Ordered list
                else if sc.ch == i32::from(b'#')
                    && sc.ch_next == i32::from(b'.')
                    && is_a_space_or_tab(sc.get_relative(2, b'\0'))
                {
                    sc.set_state(SCE_MARKDOWN_OLIST_ITEM);
                    sc.forward_by(2);
                    sc.set_state(SCE_MARKDOWN_DEFAULT);
                } else if sc.ch != i32::from(b' ') || prechar_count > 2 {
                    sc.set_state(SCE_MARKDOWN_DEFAULT);
                } else {
                    prechar_count += 1;
                }
            }

            // Any link
            if sc.state == SCE_MARKDOWN_LINK {
                if sc.matches(b"](") && sc.get_relative(-1, b'\0') != i32::from(b'\\') {
                    sc.forward_by(2);
                    is_link_name_detecting = true;
                } else if sc.matches(b"]:") && sc.get_relative(-1, b'\0') != i32::from(b'\\') {
                    sc.forward_by(2);
                    sc.set_state(SCE_MARKDOWN_DEFAULT);
                } else if !is_link_name_detecting
                    && sc.ch == i32::from(b']')
                    && sc.get_relative(-1, b'\0') != i32::from(b'\\')
                {
                    sc.forward();
                    sc.set_state(SCE_MARKDOWN_DEFAULT);
                } else if is_link_name_detecting
                    && sc.ch == i32::from(b')')
                    && sc.get_relative(-1, b'\0') != i32::from(b'\\')
                {
                    sc.forward();
                    sc.set_state(SCE_MARKDOWN_DEFAULT);
                    is_link_name_detecting = false;
                }
            }

            // New state anywhere in doc
            if sc.state == SCE_MARKDOWN_DEFAULT {
                if sc.at_line_start && sc.ch == i32::from(b'#') {
                    sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                    freeze_cursor = true;
                }
                // Links and Images
                if sc.matches(b"![") {
                    sc.set_state(SCE_MARKDOWN_LINK);
                    sc.forward_by(1);
                } else if sc.ch == i32::from(b'[') && sc.get_relative(-1, b'\0') != i32::from(b'\\')
                {
                    sc.set_state(SCE_MARKDOWN_LINK);
                }
                // Code - also a special case for alternate inside spacing
                else if sc.matches(b"``")
                    && sc.get_relative(3, b'\0') != i32::from(b' ')
                    && at_term_start(&sc)
                {
                    let opening_span = if sc.get_relative(2, b'\0') == i32::from(b'`') {
                        2
                    } else {
                        1
                    };
                    sc.set_state(SCE_MARKDOWN_CODE2);
                    sc.forward_by(opening_span);
                } else if sc.ch == i32::from(b'`')
                    && sc.ch_next != i32::from(b' ')
                    && is_complete_style_region(&mut sc, b"`")
                {
                    sc.set_state(SCE_MARKDOWN_CODE);
                }
                // Strong
                else if sc.matches(b"**")
                    && sc.get_relative(2, b'\0') != i32::from(b' ')
                    && is_complete_style_region(&mut sc, b"**")
                {
                    sc.set_state(SCE_MARKDOWN_STRONG1);
                    sc.forward();
                } else if sc.matches(b"__")
                    && sc.get_relative(2, b'\0') != i32::from(b' ')
                    && is_complete_style_region(&mut sc, b"__")
                {
                    sc.set_state(SCE_MARKDOWN_STRONG2);
                    sc.forward();
                }
                // Emphasis
                else if sc.ch == i32::from(b'*')
                    && sc.ch_next != i32::from(b' ')
                    && is_complete_style_region(&mut sc, b"*")
                {
                    sc.set_state(SCE_MARKDOWN_EM1);
                } else if sc.ch == i32::from(b'_')
                    && sc.ch_next != i32::from(b' ')
                    && is_complete_style_region(&mut sc, b"_")
                {
                    sc.set_state(SCE_MARKDOWN_EM2);
                }
                // Strikeout
                else if sc.matches(b"~~")
                    && !AnyOf!(sc.get_relative(2, b'\0'), i32::from(b'~'), i32::from(b' '))
                    && is_complete_style_region(&mut sc, b"~~")
                {
                    sc.set_state(SCE_MARKDOWN_STRIKEOUT);
                    sc.forward();
                }
                // Beginning of line
                else if is_newline(sc.ch) {
                    sc.set_state(SCE_MARKDOWN_LINE_BEGIN);
                }
            }
            // Advance if not holding back the cursor for this iteration.
            if !freeze_cursor {
                sc.forward();
            }
            freeze_cursor = false;
        }
        sc.complete();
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
        "markdown".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MARKDOWN
    }
}

// The Transform import mirrors the reference's StyleContext usage surface.
const _: Option<Transform> = None;

/// Module descriptor for the `markdown` lexer.
pub static LM_MARKDOWN: LexerModule = LexerModule {
    language: SCLEX_MARKDOWN,
    language_name: "markdown",
    word_list_descriptions: None,
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerMarkdown::new()),
};
