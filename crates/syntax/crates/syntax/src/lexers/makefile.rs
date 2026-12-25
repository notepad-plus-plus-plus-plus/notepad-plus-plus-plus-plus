//! Lexer for make files.
//!
//! Port of Lexilla's `lexers/LexMake.cxx`: targets, assignments, `$(VAR)`
//! references, `#` comments, `!` special directives, and command lines
//! (tab prefixed). Directive words come from word list 0.

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else
)]

use crate::AnyOf;
use crate::alloc_compat::*;

use crate::character_set::{is_upper_or_lower_case, isspacechar};
use crate::constants::*;

use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::OptionSet;
use crate::word_list::WordList;

#[derive(Default)]
struct OptionsMake {}

const MAKE_WORD_LIST_DESCRIPTION: [&str; 1] = ["Directives"];

fn make_option_set() -> OptionSet<OptionsMake> {
    let mut os = OptionSet::new();
    os.define_word_list_sets(&MAKE_WORD_LIST_DESCRIPTION);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer makefile SCLEX_MAKEFILE SCE_MAKE_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_MAKE_DEFAULT",
        tags: "default",
        description: "White space",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_MAKE_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_MAKE_PREPROCESSOR",
        tags: "preprocessor",
        description: "Preprocessor",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_MAKE_IDENTIFIER",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_MAKE_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_MAKE_TARGET",
        tags: "identifier",
        description: "Identifiers",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "",
        tags: "unused",
        description: "",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_MAKE_IDEOL",
        tags: "error identifier",
        description: "Incomplete identifier reference",
    },
];

/// The makefile lexer (`LexerMakeFile`).
pub struct LexerMakeFile {
    directives: WordList,
    options: OptionsMake,
    option_set: OptionSet<OptionsMake>,
}

impl Default for LexerMakeFile {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerMakeFile {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            directives: WordList::new(false),
            options: OptionsMake::default(),
            option_set: make_option_set(),
        }
    }

    fn colourise_make_line(
        &mut self,
        line_buffer: &[u8],
        start_line: usize,
        end_pos: usize,
        styler: &mut LexAccessor<'_>,
    ) {
        let length_line = line_buffer.len();
        let mut i = 0usize;
        let mut last_non_space: isize = -1;
        let mut state = SCE_MAKE_DEFAULT;
        let mut b_special = false;

        // check for a tab character in column 0 indicating a command
        let b_command = !line_buffer.is_empty() && line_buffer[0] == b'\t';

        // Skip initial spaces
        while i < length_line && isspacechar(i32::from(line_buffer[i])) {
            i += 1;
        }
        if i < length_line {
            if line_buffer[i] == b'#' {
                // Comment
                styler.colour_to(end_pos, SCE_MAKE_COMMENT);
                return;
            }
            if line_buffer[i] == b'!' {
                // Special directive
                styler.colour_to(end_pos, SCE_MAKE_PREPROCESSOR);
                return;
            }
            if is_upper_or_lower_case(i32::from(line_buffer[i]))
                && !line_buffer.iter().any(|c| *c == b':' || *c == b'=')
            {
                let first_word = &line_buffer[i..];
                let mut end_word = 0usize;
                while end_word < first_word.len()
                    && is_upper_or_lower_case(i32::from(first_word[end_word]))
                {
                    end_word += 1;
                }
                if self.directives.in_list(&first_word[..end_word]) {
                    styler.colour_to(start_line + i + end_word - 1, SCE_MAKE_PREPROCESSOR);
                    i += end_word;
                }
            }
        }
        let mut var_count = 0i32;
        let mut previous = 0u8;
        while i < length_line {
            if line_buffer[i] == b'#' && !b_command && var_count == 0 && previous != b'\\' {
                styler.colour_to(start_line + i - 1, state);
                styler.colour_to(end_pos, SCE_MAKE_COMMENT);
                return;
            }
            if i + 1 < length_line && line_buffer[i] == b'$' && line_buffer[i + 1] == b'(' {
                styler.colour_to(start_line + i - 1, state);
                state = SCE_MAKE_IDENTIFIER;
                var_count += 1;
            } else if state == SCE_MAKE_IDENTIFIER && line_buffer[i] == b')' {
                var_count -= 1;
                if var_count == 0 {
                    styler.colour_to(start_line + i, state);
                    state = SCE_MAKE_DEFAULT;
                }
            }

            // skip identifier and target styling if this is a command line
            if !b_special
                && !b_command
                && AnyOf!(i32::from(line_buffer[i]), i32::from(b':'), i32::from(b'='))
            {
                // Three cases:
                // : target
                // := immediate assignment
                // = lazy assignment
                let colon = line_buffer[i] == b':';
                let immediate = colon && ((i + 1) < length_line) && (line_buffer[i + 1] == b'=');
                let length_operator = if immediate { 1usize } else { 0 };
                if last_non_space >= 0 {
                    let attribute = if colon && !immediate {
                        SCE_MAKE_TARGET
                    } else {
                        SCE_MAKE_IDENTIFIER
                    };
                    styler.colour_to(start_line + last_non_space as usize, attribute);
                }
                // `start_line + i - 1` underflows when the very first
                // byte of the document is the operator (the reference's
                // Sci_PositionU arithmetic wraps to -1 and its buffered
                // ColourTo then takes the empty-range no-op; colour_to
                // models that wrap via wrapping_add, so pass it through)
                styler.colour_to((start_line + i).wrapping_sub(1), SCE_MAKE_DEFAULT);
                styler.colour_to(start_line + i + length_operator, SCE_MAKE_OPERATOR);
                b_special = true; // Only react to the first ':' or '=' of the line
                state = SCE_MAKE_DEFAULT;
            }
            if !isspacechar(i32::from(line_buffer[i])) {
                last_non_space = i as isize;
            }
            previous = line_buffer[i];
            i += 1;
        }
        if state == SCE_MAKE_IDENTIFIER {
            styler.colour_to(end_pos, SCE_MAKE_IDEOL); // Error, variable reference not ended
        } else {
            styler.colour_to(end_pos, SCE_MAKE_DEFAULT);
        }
    }
}

impl Lexer5 for LexerMakeFile {
    // The reference LexerMakeFile has no folder: DefaultLexer::Fold is a no-op.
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

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let word_list_n = if n == 0 {
            Some(&mut self.directives)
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
            self.colourise_make_line(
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
        "makefile".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MAKEFILE
    }
}

/// Module descriptor for the `makefile` lexer.
pub static LM_MAKE: LexerModule = LexerModule {
    language: SCLEX_MAKEFILE,
    language_name: "makefile",
    word_list_descriptions: Some(&MAKE_WORD_LIST_DESCRIPTION),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerMakeFile::new()),
};
