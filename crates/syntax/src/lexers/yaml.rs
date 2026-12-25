//! Lexer for YAML.
//!
//! Port of Lexilla's `lexers/LexYAML.cxx` (Sean O'Dell): line based colouring
//! with per-line lexer state tracking multi-line text blocks (`|`/`>`),
//! document markers, identifiers, keywords, numbers, references and
//! comments, plus comment/indentation aware folding.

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
use crate::character_set::{is_a_digit, isspacechar, make_lower_case};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::word_list::WordList;

#[derive(Default)]
struct OptionsYAML {
    fold: bool,
    fold_comment: bool,
}

const YAML_WORD_LIST_DESC: [&str; 1] = ["Keywords"];

fn make_option_set() -> OptionSet<OptionsYAML> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "fold",
        |o: &mut OptionsYAML, v| set_option_value_bool(&mut o.fold, v),
        "",
    );
    os.define_property_bool(
        "fold.comment.yaml",
        |o: &mut OptionsYAML, v| set_option_value_bool(&mut o.fold_comment, v),
        "Set to 1 to allow folding of comment blocks in YAML.",
    );
    os.define_word_list_sets(&YAML_WORD_LIST_DESC);
    os
}

const LEXICAL_CLASSES: &[crate::character_category::LexicalClass] = &[
    // Lexer yaml SCLEX_YAML SCE_YAML_
    crate::character_category::LexicalClass {
        value: 0,
        name: "SCE_YAML_DEFAULT",
        tags: "default",
        description: "Default",
    },
    crate::character_category::LexicalClass {
        value: 1,
        name: "SCE_YAML_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    crate::character_category::LexicalClass {
        value: 2,
        name: "SCE_YAML_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    crate::character_category::LexicalClass {
        value: 3,
        name: "SCE_YAML_KEYWORD",
        tags: "keyword",
        description: "Keyword",
    },
    crate::character_category::LexicalClass {
        value: 4,
        name: "SCE_YAML_NUMBER",
        tags: "number",
        description: "Number",
    },
    crate::character_category::LexicalClass {
        value: 5,
        name: "SCE_YAML_REFERENCE",
        tags: "identifier",
        description: "Reference/repeating value",
    },
    crate::character_category::LexicalClass {
        value: 6,
        name: "SCE_YAML_DOCUMENT",
        tags: "operator",
        description: "Document delimiting line",
    },
    crate::character_category::LexicalClass {
        value: 7,
        name: "SCE_YAML_TEXT",
        tags: "literal string",
        description: "Text",
    },
    crate::character_category::LexicalClass {
        value: 8,
        name: "SCE_YAML_ERROR",
        tags: "error",
        description: "Text",
    },
    crate::character_category::LexicalClass {
        value: 9,
        name: "SCE_YAML_OPERATOR",
        tags: "operator",
        description: "Operator",
    },
];

/// Check for space, tab, line feed, or carriage return.
/// See YAML 1.2 spec sections 5.4. Line Break Characters and 5.5. White Space
/// Characters.
fn is_white_space_or_eol(ch: u8) -> bool {
    ch == b' ' || ch == b'\t' || ch == b'\n' || ch == b'\r'
}

fn space_count(line_buffer: &[u8]) -> usize {
    let mut spaces = 0;
    while spaces < line_buffer.len() && line_buffer[spaces] == b' ' {
        spaces += 1;
    }
    spaces
}

fn empty_line(line: &[u8]) -> bool {
    line.iter().all(|c| *c == b'\n' || *c == b'\r')
}

const YAML_STATE_BITSIZE: i32 = 16;
const YAML_STATE_MASK: i32 = -65536; // 0xFFFF0000 as a 32 bit pattern
const YAML_STATE_DOCUMENT: i32 = 1 << YAML_STATE_BITSIZE;
const YAML_STATE_VALUE: i32 = 2 << YAML_STATE_BITSIZE;
const YAML_STATE_COMMENT: i32 = 3 << YAML_STATE_BITSIZE;
const YAML_STATE_TEXT_PARENT: i32 = 4 << YAML_STATE_BITSIZE;
const YAML_STATE_TEXT: i32 = 5 << YAML_STATE_BITSIZE;

/// The YAML lexer (`LexerYAML`).
pub struct LexerYAML {
    options: OptionsYAML,
    option_set: OptionSet<OptionsYAML>,
    keywords: WordList,
}

impl Default for LexerYAML {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerYAML {
    /// Create a lexer with default options.
    #[must_use]
    pub fn new() -> Self {
        Self {
            options: OptionsYAML::default(),
            option_set: make_option_set(),
            keywords: WordList::new(false),
        }
    }

    fn colourise_yaml_line(
        &mut self,
        line_buffer: &[u8],
        current_line: usize,
        start_line: usize,
        end_pos: usize,
        styler: &mut LexAccessor<'_>,
    ) {
        // The reference mutates the line buffer to NUL terminate values; the
        // port models that with a truncation length (reads past it yield 0).
        let mut effective_len = line_buffer.len();

        // Byte reader honouring effective_len so reads past the truncation
        // point behave like the reference's NUL terminated buffer.
        macro_rules! byte_at {
            ($index:expr) => {
                if $index > effective_len.saturating_sub(1) {
                    0
                } else {
                    line_buffer[$index]
                }
            };
        }

        let mut i = 0usize;
        let mut b_in_quotes = false;
        let indent_amount = space_count(line_buffer);

        if current_line > 0 {
            let parent_line_state = styler.get_line_state(current_line as SciPosition - 1);

            if (parent_line_state & YAML_STATE_MASK) == YAML_STATE_TEXT
                || (parent_line_state & YAML_STATE_MASK) == YAML_STATE_TEXT_PARENT
            {
                let parent_indent_amount = (parent_line_state & !YAML_STATE_MASK) as usize;
                if indent_amount > parent_indent_amount || empty_line(&line_buffer[..effective_len])
                {
                    styler.set_line_state(
                        current_line as SciPosition,
                        YAML_STATE_TEXT | parent_indent_amount as i32,
                    );
                    styler.colour_to(end_pos, SCE_YAML_TEXT);
                    return;
                }
            }
        }
        styler.set_line_state(current_line as SciPosition, 0);
        if effective_len >= 3 && (&line_buffer[..3] == b"---" || &line_buffer[..3] == b"...") {
            // Document marker
            styler.set_line_state(current_line as SciPosition, YAML_STATE_DOCUMENT);
            styler.colour_to(end_pos, SCE_YAML_DOCUMENT);
            return;
        }
        // Skip initial spaces
        while i < effective_len && byte_at!(i) == b' ' {
            // YAML always uses space, never TABS or anything else
            i += 1;
        }
        if byte_at!(i) == b'\t' {
            // if we skipped all spaces, and we are NOT inside a text block,
            // this is wrong
            styler.colour_to(end_pos, SCE_YAML_ERROR);
            return;
        }
        if byte_at!(i) == b'#' {
            // Comment
            styler.set_line_state(current_line as SciPosition, YAML_STATE_COMMENT);
            styler.colour_to(end_pos, SCE_YAML_COMMENT);
            return;
        }
        while i < effective_len {
            if byte_at!(i) == b'\'' || byte_at!(i) == b'\"' {
                b_in_quotes = !b_in_quotes;
            } else if byte_at!(i) == b'#'
                && i > 0
                && isspacechar(i32::from(byte_at!(i - 1)))
                && !b_in_quotes
            {
                styler.colour_to(start_line + i - 1, SCE_YAML_DEFAULT);
                styler.colour_to(end_pos, SCE_YAML_COMMENT);
                return;
            } else if byte_at!(i) == b':'
                && !b_in_quotes
                && (is_white_space_or_eol(byte_at!(i + 1)) || i == effective_len - 1)
            {
                styler.colour_to(start_line + i - 1, SCE_YAML_IDENTIFIER);
                styler.colour_to(start_line + i, SCE_YAML_OPERATOR);
                // Non-folding scalar
                i += 1;
                while i < effective_len && isspacechar(i32::from(byte_at!(i))) {
                    i += 1;
                }
                let mut end_value = effective_len as isize - 1;
                while end_value >= i as isize
                    && isspacechar(i32::from(byte_at!(end_value as usize)))
                {
                    end_value -= 1;
                }
                effective_len = (end_value + 1) as usize;
                if byte_at!(i) == b'|' || byte_at!(i) == b'>' {
                    i += 1;
                    if byte_at!(i) == b'+' || byte_at!(i) == b'-' {
                        i += 1;
                    }
                    while i < effective_len && isspacechar(i32::from(byte_at!(i))) {
                        i += 1;
                    }
                    if byte_at!(i) == 0 {
                        styler.set_line_state(
                            current_line as SciPosition,
                            YAML_STATE_TEXT_PARENT | indent_amount as i32,
                        );
                        styler.colour_to(end_pos, SCE_YAML_DEFAULT);
                        return;
                    } else if byte_at!(i) == b'#' {
                        styler.set_line_state(
                            current_line as SciPosition,
                            YAML_STATE_TEXT_PARENT | indent_amount as i32,
                        );
                        styler.colour_to(start_line + i - 1, SCE_YAML_DEFAULT);
                        styler.colour_to(end_pos, SCE_YAML_COMMENT);
                        return;
                    } else {
                        styler.colour_to(end_pos, SCE_YAML_ERROR);
                        return;
                    }
                } else if byte_at!(i) == b'#' {
                    styler.colour_to(start_line + i - 1, SCE_YAML_DEFAULT);
                    styler.colour_to(end_pos, SCE_YAML_COMMENT);
                    return;
                }
                // The reference scans to the original line length: reads past
                // the value truncation see NUL bytes, which never match '#'.
                let mut start_comment = i;
                b_in_quotes = false;
                while start_comment < line_buffer.len() {
                    // Comment must be space padded
                    if byte_at!(start_comment) == b'\'' || byte_at!(start_comment) == b'\"' {
                        b_in_quotes = !b_in_quotes;
                    }
                    if byte_at!(start_comment) == b'#'
                        && start_comment > 0
                        && isspacechar(i32::from(byte_at!(start_comment - 1)))
                        && !b_in_quotes
                    {
                        break;
                    }
                    start_comment += 1;
                }
                styler.set_line_state(current_line as SciPosition, YAML_STATE_VALUE);
                if byte_at!(i) == b'&' || byte_at!(i) == b'*' {
                    styler.colour_to(start_line + start_comment - 1, SCE_YAML_REFERENCE);
                    if start_comment < effective_len {
                        styler.colour_to(end_pos, SCE_YAML_COMMENT);
                    }
                    return;
                }
                let keyword_candidate: Vec<u8> = (i..i + (start_comment - i).min(99))
                    .map(|index| byte_at!(index))
                    .take_while(|b| *b != 0)
                    .collect();
                if self.keywords.in_list(&keyword_candidate) {
                    // Convertible value (true/false, etc.)
                    styler.colour_to(start_line + start_comment - 1, SCE_YAML_KEYWORD);
                    if start_comment < effective_len {
                        styler.colour_to(end_pos, SCE_YAML_COMMENT);
                    }
                    return;
                }
                let i2 = i;
                while i < start_comment && byte_at!(i) != 0 {
                    let ch = byte_at!(i);
                    if (!(is_a_digit(i32::from(ch)))
                        && ch != b'-'
                        && ch != b'.'
                        && ch != b','
                        && ch != b' ')
                        || ch >= 0x80
                    {
                        styler.colour_to(start_line + start_comment - 1, SCE_YAML_DEFAULT);
                        if start_comment < effective_len {
                            styler.colour_to(end_pos, SCE_YAML_COMMENT);
                        }
                        return;
                    }
                    i += 1;
                }
                if i > i2 {
                    styler.colour_to(start_line + start_comment - 1, SCE_YAML_NUMBER);
                    if start_comment < effective_len {
                        styler.colour_to(end_pos, SCE_YAML_COMMENT);
                    }
                    return;
                }
                break; // shouldn't get here, but just in case, the rest of the line is coloured the default
            }
            i += 1;
        }
        styler.colour_to(end_pos, SCE_YAML_DEFAULT);
    }
}

impl Lexer5 for LexerYAML {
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
            self.colourise_yaml_line(
                &line_buffer,
                line as usize,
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

        let max_pos = start_pos as SciPosition + length;
        // Requested last line
        let max_lines = styler.get_line(max_pos - 1);
        // Available last line
        let doc_lines = styler.get_line(styler.length() - 1);

        // Backtrack to previous non-blank line so we can determine indent level
        // for any white space lines
        // and so we can fix any preceding fold level (which is why we go back
        // at least one line in all cases)
        let mut space_flags = 0;
        let mut line_current = styler.get_line(start_pos as SciPosition);
        let mut indent_current = styler.indent_amount(line_current, &mut space_flags, None);
        while line_current > 0 {
            line_current -= 1;
            indent_current = styler.indent_amount(line_current, &mut space_flags, None);
            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0
                && !is_comment_line(line_current, &mut styler)
            {
                break;
            }
        }
        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;

        // Set up initial loop state
        let mut prev_comment = false;
        if line_current >= 1 {
            prev_comment =
                self.options.fold_comment && is_comment_line(line_current - 1, &mut styler);
        }

        // Process all characters to end of requested range
        // or comment that hangs over the end of the range.  Cap processing in all cases
        // to end of document (in case of unclosed comment at end).
        while (line_current <= doc_lines) && ((line_current <= max_lines) || prev_comment) {
            // Gather info
            let mut lev = indent_current;
            let mut line_next = line_current + 1;
            let mut indent_next = indent_current;
            if line_next <= doc_lines {
                // Information about next line is only available if not at end of document
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }
            let comment = self.options.fold_comment && is_comment_line(line_current, &mut styler);
            let comment_start = comment
                && !prev_comment
                && (line_next <= doc_lines)
                && is_comment_line(line_next, &mut styler)
                && (lev > SC_FOLDLEVELBASE);
            let comment_continue = comment && prev_comment;
            if !comment {
                indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;
            }
            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            if comment_start {
                // Place fold point at start of a block of comments
                lev |= SC_FOLDLEVELHEADERFLAG;
            } else if comment_continue {
                // Add level to rest of lines in the block
                lev += 1;
            }

            // Skip past any blank lines for next indent level info; we skip also
            // comments (all comments, not just those starting in column 0)
            // which effectively folds them into surrounding code rather
            // than screwing up folding.

            while (line_next < doc_lines)
                && ((indent_next & SC_FOLDLEVELWHITEFLAG) != 0
                    || is_comment_line(line_next, &mut styler))
            {
                line_next += 1;
                indent_next = styler.indent_amount(line_next, &mut space_flags, None);
            }

            let level_after_comments = indent_next & SC_FOLDLEVELNUMBERMASK;
            let level_before_comments = indent_current_level.max(level_after_comments);

            // Now set all the indent levels on the lines we skipped
            // Do this from end to start.  Once we encounter one line
            // which is indented more than the line after the end of
            // the comment-block, use the level of the block before

            let mut skip_line = line_next;
            let mut skip_level = level_after_comments;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = styler.indent_amount(skip_line, &mut space_flags, None);

                if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > level_after_comments {
                    skip_level = level_before_comments;
                }

                let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;

                styler.set_level(skip_line, skip_level | white_flag);
            }

            // Set fold header on non-comment line
            if !comment && (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            // Keep track of block comment state of previous line
            prev_comment = comment_start || comment_continue;

            // Set fold level for this line and move to next line
            styler.set_level(line_current, lev);
            indent_current = indent_next;
            line_current = line_next;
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
        "yaml".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_YAML
    }
}

fn is_comment_line(line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
    let pos = styler.line_start(line);
    styler.char_at(pos) == b'#'
}

// Unused-import parity keeps (the reference uses MakeLowerCase/IsASCII over
// the number scan).
const _: fn(i32) -> i32 = make_lower_case;

/// Module descriptor for the `yaml` lexer.
pub static LM_YAML: LexerModule = LexerModule {
    language: SCLEX_YAML,
    language_name: "yaml",
    word_list_descriptions: Some(&YAML_WORD_LIST_DESC),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerYAML::new()),
};
