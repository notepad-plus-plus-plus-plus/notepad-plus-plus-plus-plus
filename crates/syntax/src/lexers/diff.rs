//! Lexer for diff results.
//!
//! Port of Lexilla's `lexers/LexDiff.cxx`: whole-line styling of diff, patch,
//! context diff, subversion, p4 and difflib output.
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
use crate::character_set::is_a_space_or_tab;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::prop_set::atoi;

#[derive(Default)]
struct OptionsDiff {
    fold: bool,
}

fn make_option_set() -> OptionSet<OptionsDiff> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsDiff, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer diff SCLEX_DIFF SCE_DIFF_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_DIFF_DEFAULT",
        tags: "default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_DIFF_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_DIFF_COMMAND",
        tags: "literal string",
        description: "Command",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_DIFF_HEADER",
        tags: "literal string",
        description: "Source and destination file",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_DIFF_POSITION",
        tags: "literal string",
        description: "Position",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_DIFF_DELETED",
        tags: "default",
        description: "Line removal",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_DIFF_ADDED",
        tags: "default",
        description: "Line addition",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_DIFF_CHANGED",
        tags: "default",
        description: "Line changed",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_DIFF_PATCH_ADD",
        tags: "default",
        description: "Patch add",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_DIFF_PATCH_DELETE",
        tags: "default",
        description: "Patch delete",
    },
    crate::character_category::LexicalClass {
        value: 10,
        name: "SCE_DIFF_REMOVED_PATCH_ADD",
        tags: "default",
        description: "Removed patch add",
    },
    crate::character_category::LexicalClass {
        value: 11,
        name: "SCE_DIFF_REMOVED_PATCH_DELETE",
        tags: "default",
        description: "Removed patch delete",
    },
];

/// Byte at `index` of `line`, 0 past the end (the reference reads the NUL
/// terminator of `std::string` here).
fn at(line: &[u8], index: usize) -> u8 {
    line.get(index).copied().unwrap_or(0)
}

fn starts_with(line: &[u8], prefix: &[u8]) -> bool {
    line.starts_with(prefix)
}

/// The style for a whole line, from its leading markers.
fn style_for_line(line: &[u8]) -> i32 {
    // It is needed to remember the current state to recognize starting
    // comment lines before the first "diff " or "--- ". If a real
    // difference starts then each line starting with ' ' is a whitespace
    // otherwise it is considered a comment (Only in..., Binary file...)
    if starts_with(line, b"diff ") {
        SCE_DIFF_COMMAND
    } else if starts_with(line, b"Index: ") {
        // For subversion's diff
        SCE_DIFF_COMMAND
    } else if starts_with(line, b"---") && at(line, 3) != b'-' {
        // In a context diff, --- appears in both the header and the position markers
        if at(line, 3) == b' ' && atoi(&line[4..]) != 0 && !line.contains(&b'/') {
            SCE_DIFF_POSITION
        } else if at(line, 3) == b'\r' || at(line, 3) == b'\n' {
            SCE_DIFF_POSITION
        } else if at(line, 3) == b' ' {
            SCE_DIFF_HEADER
        } else {
            SCE_DIFF_DELETED
        }
    } else if starts_with(line, b"+++ ") {
        // I don't know of any diff where "+++ " is a position marker, but for
        // consistency, do the same as with "--- " and "*** ".
        if atoi(&line[4..]) != 0 && !line.contains(&b'/') {
            SCE_DIFF_POSITION
        } else {
            SCE_DIFF_HEADER
        }
    } else if starts_with(line, b"====") {
        // For p4's diff
        SCE_DIFF_HEADER
    } else if starts_with(line, b"***") {
        // In a context diff, *** appears in both the header and the position markers.
        // Also ******** is a chunk header, but here it's treated as part of the
        // position marker since there is no separate style for a chunk header.
        if at(line, 3) == b' ' && atoi(&line[4..]) != 0 && !line.contains(&b'/') {
            SCE_DIFF_POSITION
        } else if at(line, 3) == b'*' {
            SCE_DIFF_POSITION
        } else {
            SCE_DIFF_HEADER
        }
    } else if starts_with(line, b"? ") {
        // For difflib
        SCE_DIFF_HEADER
    } else if at(line, 0) == b'@' {
        SCE_DIFF_POSITION
    } else if at(line, 0) >= b'0' && at(line, 0) <= b'9' {
        SCE_DIFF_POSITION
    } else if starts_with(line, b"++") {
        SCE_DIFF_PATCH_ADD
    } else if starts_with(line, b"+-") {
        SCE_DIFF_PATCH_DELETE
    } else if starts_with(line, b"-+") {
        SCE_DIFF_REMOVED_PATCH_ADD
    } else if starts_with(line, b"--") {
        SCE_DIFF_REMOVED_PATCH_DELETE
    } else if at(line, 0) == b'-' || at(line, 0) == b'<' {
        SCE_DIFF_DELETED
    } else if at(line, 0) == b'+' || at(line, 0) == b'>' {
        SCE_DIFF_ADDED
    } else if at(line, 0) == b'!' {
        SCE_DIFF_CHANGED
    } else if at(line, 0) != b' ' {
        SCE_DIFF_COMMENT
    } else {
        SCE_DIFF_DEFAULT
    }
}

/// The diff lexer (`LexerDiff`).
pub struct LexerDiff {
    options: OptionsDiff,
    option_set: OptionSet<OptionsDiff>,
}

impl Default for LexerDiff {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDiff {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsDiff::default(),
            option_set: make_option_set(),
        }
    }
}

impl Lexer5 for LexerDiff {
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
        let mut styler = LexAccessor::new(doc);
        let mut init_style = init_style;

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
            let line_type = style_for_line(&line_buffer);
            if line_type != init_style {
                styler.colour_to((start_of_line - 1) as usize, init_style);
                init_style = line_type;
            }
            line += 1;
            start_of_line = end_line;
        }

        styler.colour_to((end_pos - 1) as usize, init_style);
        styler.flush();
    }

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let end_pos = start_pos as SciPosition + length;

        let mut cur_line = styler.get_line(start_pos as SciPosition);
        // Backtrack to previous line in case need to fix its fold status
        if start_pos > 0 && cur_line > 0 {
            cur_line -= 1;
        }
        let mut cur_line_start = styler.line_start(cur_line);

        let mut prev_level = if cur_line > 0 {
            styler.level_at(cur_line - 1)
        } else {
            SC_FOLDLEVELBASE
        };

        loop {
            let line_type = styler.style_at(cur_line_start) as i32;
            let next_level = if line_type == SCE_DIFF_COMMAND {
                SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG
            } else if line_type == SCE_DIFF_HEADER {
                (SC_FOLDLEVELBASE + 1) | SC_FOLDLEVELHEADERFLAG
            } else if line_type == SCE_DIFF_POSITION && styler.char_at(cur_line_start) != b'-' {
                (SC_FOLDLEVELBASE + 2) | SC_FOLDLEVELHEADERFLAG
            } else if (prev_level & SC_FOLDLEVELHEADERFLAG) != 0 {
                (prev_level & SC_FOLDLEVELNUMBERMASK) + 1
            } else {
                prev_level
            };

            if (next_level & SC_FOLDLEVELHEADERFLAG) != 0 && next_level == prev_level {
                styler.set_level(cur_line - 1, prev_level & !SC_FOLDLEVELHEADERFLAG);
            }

            styler.set_level(cur_line, next_level);
            prev_level = next_level;

            cur_line += 1;
            cur_line_start = styler.line_start(cur_line);
            if cur_line_start >= end_pos {
                break;
            }
            let _ = is_a_space_or_tab(0); // keep import parity with reference helpers
        }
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
        "diff".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DIFF
    }
}

/// Module descriptor for the `diff` lexer.
pub static LM_DIFF: LexerModule = LexerModule {
    language: SCLEX_DIFF,
    language_name: "diff",
    word_list_descriptions: Some(&[]),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerDiff::new()),
};
