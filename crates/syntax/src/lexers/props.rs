//! Lexer for properties files.
//!
//! Port of Lexilla's `lexers/LexProps.cxx`: Java properties, INI sections,
//! comments with `#`, `!` or `;`, and default values with `@`.

use crate::alloc_compat::*;
use crate::character_set::{is_a_space_or_tab, isspacechar};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};

#[derive(Default)]
struct OptionsProps {
    allow_initial_spaces: bool,
    fold: bool,
    fold_compact: bool,
}

impl OptionsProps {
    fn new() -> Self {
        Self {
            allow_initial_spaces: true,
            fold: false,
            fold_compact: true,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsProps> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.props.allow.initial.spaces",
        |o: &mut OptionsProps, v| set_option_value_bool(&mut o.allow_initial_spaces, v),
        "For properties files, set to 0 to style all lines that start with whitespace in the default style. \
         This is not suitable for SciTE .properties files which use indentation for flow control but \
         can be used for RFC2822 text where indentation is used for continuation lines.",
    );
    os.define_property_bool(
        "fold",
        |o: &mut OptionsProps, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o: &mut OptionsProps, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer props SCLEX_PROPERTIES SCE_PROPS_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_PROPS_DEFAULT",
        tags: "default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_PROPS_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_PROPS_SECTION",
        tags: "keyword",
        description: "Section",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_PROPS_ASSIGNMENT",
        tags: "operator",
        description: "Assignment operator",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_PROPS_DEFVAL",
        tags: "literal string",
        description: "Default value (@)",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_PROPS_KEY",
        tags: "identifier",
        description: "Key",
    },
];

fn is_assign_char(ch: u8) -> bool {
    ch == b'=' || ch == b':'
}

/// The properties lexer (`LexerProps`).
pub struct LexerProps {
    options: OptionsProps,
    option_set: OptionSet<OptionsProps>,
}

impl Default for LexerProps {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerProps {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsProps::new(),
            option_set: make_option_set(),
        }
    }

    fn colourise_line(
        &self,
        line_buffer: &[u8],
        start_line: usize,
        end_pos: usize,
        styler: &mut LexAccessor<'_>,
    ) {
        let length_line = line_buffer.len();
        let mut i = 0usize;
        if self.options.allow_initial_spaces {
            // Skip initial spaces
            while i < length_line && isspacechar(i32::from(line_buffer[i])) {
                i += 1;
            }
        } else if isspacechar(i32::from(line_buffer[0])) {
            // don't allow initial spaces
            i = length_line;
        }

        if i < length_line {
            if line_buffer[i] == b'#' || line_buffer[i] == b'!' || line_buffer[i] == b';' {
                styler.colour_to(end_pos, SCE_PROPS_COMMENT);
            } else if line_buffer[i] == b'[' {
                styler.colour_to(end_pos, SCE_PROPS_SECTION);
            } else if line_buffer[i] == b'@' {
                styler.colour_to(start_line + i, SCE_PROPS_DEFVAL);
                let is_assign = is_assign_char(line_buffer[i]);
                i += 1;
                if is_assign {
                    styler.colour_to(start_line + i, SCE_PROPS_ASSIGNMENT);
                }
                styler.colour_to(end_pos, SCE_PROPS_DEFAULT);
            } else {
                // Search for the '=' character
                while i < length_line && !is_assign_char(line_buffer[i]) {
                    i += 1;
                }
                if i < length_line && is_assign_char(line_buffer[i]) {
                    styler.colour_to(start_line + i - 1, SCE_PROPS_KEY);
                    styler.colour_to(start_line + i, SCE_PROPS_ASSIGNMENT);
                    styler.colour_to(end_pos, SCE_PROPS_DEFAULT);
                } else {
                    styler.colour_to(end_pos, SCE_PROPS_DEFAULT);
                }
            }
        } else {
            styler.colour_to(end_pos, SCE_PROPS_DEFAULT);
        }
    }
}

impl Lexer5 for LexerProps {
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

    fn lex(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let end_pos = start_pos as SciPosition + length;
        let mut line = styler.get_line(start_pos as SciPosition);
        let mut start_of_line = styler.line_start(line);
        // One buffer reused across lines, like the reference's
        // fixed stack array; `get_range` would allocate per line.
        let mut line_buffer: Vec<u8> = Vec::new();
        while start_of_line < end_pos {
            let end_line = styler.line_start(line + 1);
            styler.get_range_into_vec(&mut line_buffer, start_of_line, end_line);
            self.colourise_line(
                &line_buffer,
                start_of_line as usize,
                (end_line - 1) as usize,
                &mut styler,
            );
            line += 1;
            start_of_line = end_line;
        }

        styler.flush();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos + length as usize;
        let mut visible_chars = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);

        let mut ch_next = styler.char_at(start_pos as SciPosition);
        let mut header_point = false;
        let mut level_previous = if line_current > 0 {
            styler.level_at(line_current - 1)
        } else {
            SC_FOLDLEVELBASE
        };

        let mut i = start_pos;
        while i < end_pos {
            let ch = ch_next;
            ch_next = styler.char_at(i as SciPosition + 1);

            let style = styler.style_index_at(i as SciPosition);
            let at_eol = (ch == b'\r' && ch_next != b'\n') || (ch == b'\n');

            if style == SCE_PROPS_SECTION {
                header_point = true;
            }

            if at_eol {
                let mut lev = level_previous & SC_FOLDLEVELNUMBERMASK;
                if header_point {
                    lev = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                    if (level_previous & SC_FOLDLEVELHEADERFLAG) != 0 {
                        // previous section is empty
                        styler.set_level(line_current - 1, SC_FOLDLEVELBASE);
                    }
                } else if (level_previous & SC_FOLDLEVELHEADERFLAG) != 0 {
                    lev += 1;
                }

                if visible_chars == 0 && self.options.fold_compact {
                    lev |= SC_FOLDLEVELWHITEFLAG;
                }
                if lev != styler.level_at(line_current) {
                    styler.set_level(line_current, lev);
                }

                line_current += 1;
                visible_chars = 0;
                header_point = false;
                level_previous = lev;
            }
            if !isspacechar(i32::from(ch)) {
                visible_chars += 1;
            }
            i += 1;
        }

        let mut level = level_previous & SC_FOLDLEVELNUMBERMASK;
        if (level_previous & SC_FOLDLEVELHEADERFLAG) != 0 {
            level += 1;
        }
        let flags_next = styler.level_at(line_current);
        styler.set_level(line_current, level | (flags_next & !SC_FOLDLEVELNUMBERMASK));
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
        "props".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_PROPERTIES
    }
}

// Keep the helper import parity with the reference (uses IsASpaceOrTab in
// related code paths of sibling lexers).
const _: fn(i32) -> bool = is_a_space_or_tab;

/// Module descriptor for the `props` lexer.
pub static LM_PROPS: LexerModule = LexerModule {
    language: SCLEX_PROPERTIES,
    language_name: "props",
    word_list_descriptions: Some(&[]),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerProps::new()),
};
