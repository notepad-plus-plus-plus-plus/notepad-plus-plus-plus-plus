//! The bridge to the notepadrust-syntax lexical analysis engine.
//!
//! The application consumes the first-party engine through this module:
//! a host document the engine's lexers style through, the language
//! configurations for the languages served by the engine so far, and a
//! whole-document pass that turns the engine's style bytes into styled
//! runs tagged with semantic style names the editor resolves through its
//! theme.

use std::ops::Range;

use notepadrust_syntax::constants::DV_RELEASE_4;
use notepadrust_syntax::document::{Document, SciPosition};
use notepadrust_syntax::{catalogue, create_lexer};

/// The Rust language's primary keywords, from the language reference.
const RUST_KEYWORDS: &str = "as async await break const continue crate dyn else enum extern \
                             false fn for if impl in let loop match mod move mut pub ref return \
                             self static struct super trait true type union unsafe use where while";
/// The Rust language's built-in types, from the language reference.
const RUST_TYPES: &str = "bool char f32 f64 i8 i16 i32 i64 i128 isize str u8 u16 u32 u64 u128 \
                         usize";
/// The Rust language's self types, the lexer's third keyword slot.
const RUST_SELF_TYPES: &str = "Self";

/// The Python language's keywords, from the language reference.
const PYTHON_KEYWORDS: &str = "False None True and as assert async await break class continue def \
                              del elif else except finally for from global if import in is \
                              lambda nonlocal not or pass raise return try while with yield";

/// The C++ language's keywords, from the language reference.
const CPP_KEYWORDS: &str = "alignas alignof and and_eq asm auto bitand bitor bool break case catch \
                            char char8_t char16_t char32_t class compl concept const consteval \
                            constexpr constinit const_cast continue co_await co_return co_yield \
                            decltype default delete do double dynamic_cast else enum explicit \
                            export extern false float for friend goto if inline int long mutable \
                            namespace new noexcept not not_eq nullptr operator or or_eq private \
                            protected public register reinterpret_cast requires return short \
                            signed sizeof static static_assert static_cast struct switch \
                            template this thread_local throw true try typedef typeid typename \
                            union unsigned using virtual void volatile wchar_t while xor xor_eq";

/// The JavaScript language's keywords, from the language reference.
const JAVASCRIPT_KEYWORDS: &str = "async await break case catch class const continue debugger \
                                   default delete do else export extends false finally for \
                                   function if import in instanceof let new null of return static \
                                   super switch this throw true try typeof var void while with";

/// The TypeScript language's keywords and reserved words, from the
/// language reference.
const TYPESCRIPT_KEYWORDS: &str = "abstract any as asserts async await boolean break case catch \
                                   class const constructor continue declare default delete do \
                                   else enum export extends false finally for from function get \
                                   if implements import in infer instanceof interface is keyof \
                                   let module namespace never new null number of private \
                                   protected public readonly return satisfies set static string \
                                   super switch symbol this throw true try type typeof undefined \
                                   unknown var void while with yield";

/// A language the first-party engine serves: the lexer's catalogue name,
/// the word lists its slots take, and the lexer properties its
/// configuration sets.
pub struct LexLanguage {
    /// The lexer's name in the engine's catalogue.
    pub lexer: &'static str,
    /// The word lists, one space-separated list per slot from slot 0.
    pub word_lists: &'static [&'static str],
    /// The lexer properties, applied as (name, value) pairs.
    pub props: &'static [(&'static str, &'static str)],
}

/// Folding on, the one property every served language wants.
const FOLD_ON: [(&str, &str); 1] = [("fold", "1")];

impl LexLanguage {
    /// The configuration for a highlighter name, `None` when the
    /// first-party engine does not serve the name.
    pub fn for_highlighter(highlighter: &str) -> Option<LexLanguage> {
        match highlighter {
            "rust" => Some(LexLanguage {
                lexer: "rust",
                word_lists: &[RUST_KEYWORDS, RUST_TYPES, RUST_SELF_TYPES],
                props: &[("fold", "1"), ("fold.comment", "1")],
            }),
            "python" => Some(LexLanguage {
                lexer: "python",
                word_lists: &[PYTHON_KEYWORDS, ""],
                props: &[("fold", "1"), ("fold.comment", "1")],
            }),
            "cpp" => Some(LexLanguage {
                lexer: "cpp",
                word_lists: &[CPP_KEYWORDS, "", "", "", "", ""],
                props: &[("fold", "1"), ("fold.comment", "1")],
            }),
            // The classic C++ lexer serves the C-family script languages,
            // one keyword set each, exactly the arrangement the mature
            // editors use.
            "javascript" => Some(LexLanguage {
                lexer: "cpp",
                word_lists: &[JAVASCRIPT_KEYWORDS, "", "", "", "", ""],
                props: &[("fold", "1"), ("fold.comment", "1")],
            }),
            "typescript" => Some(LexLanguage {
                lexer: "cpp",
                word_lists: &[TYPESCRIPT_KEYWORDS, "", "", "", "", ""],
                props: &[("fold", "1"), ("fold.comment", "1")],
            }),
            "toml" => Some(LexLanguage {
                lexer: "toml",
                word_lists: &[""],
                props: &FOLD_ON,
            }),
            "yaml" => Some(LexLanguage {
                lexer: "yaml",
                word_lists: &[""],
                props: &FOLD_ON,
            }),
            _ => None,
        }
    }
}

/// One styled run: a byte range and the semantic style name the editor's
/// theme resolves (`None` for the editor's default style).
pub type StyleRun = (Range<usize>, Option<&'static str>);

/// The first-party engine's analysis of one document: the styled runs and
/// the foldable line ranges.
pub struct Analysis {
    /// The styled runs, in document order.
    pub styles: Vec<StyleRun>,
    /// The foldable line ranges, in document order. A range's start line
    /// is the fold header and its end line the last line the fold hides.
    pub folds: Vec<Range<usize>>,
}

/// Lexes a whole document through the first-party engine: creates the
/// configured lexer, supplies its word lists, styles and folds the text,
/// and merges the style bytes into runs mapped through the lexer's
/// style-tag metadata. Returns `None` when the lexer's name is not in the
/// engine's catalogue.
pub fn analyse(text: &str, language: &LexLanguage) -> Option<Analysis> {
    let module = catalogue().find_by_name(language.lexer)?;
    let classes = module.lex_classes;
    let mut lexer = create_lexer(language.lexer)?;
    for (slot, words) in language.word_lists.iter().enumerate() {
        lexer.word_list_set(slot as i32, words.as_bytes());
    }
    for (name, value) in language.props {
        lexer.property_set(name, value.as_bytes());
    }
    let mut host = LexHost::new(text);
    let length = host.length();
    lexer.lex(0, length, 0, &mut host);
    lexer.fold(0, length, 0, &mut host);

    // The style bytes walk the text in order, so consecutive bytes with
    // one style form one run; each boundary closes the previous run.
    let mut styles: Vec<StyleRun> = Vec::new();
    let mut run_start = 0usize;
    let mut run_name: Option<Option<&'static str>> = None;
    for (offset, style) in host.styles().iter().enumerate() {
        let name = style_name(classes, i32::from(*style));
        if run_name != Some(name) {
            if offset > run_start
                && let Some(name) = run_name
            {
                styles.push((run_start..offset, name));
            }
            run_start = offset;
            run_name = Some(name);
        }
    }
    let end = host.styles().len();
    if end > run_start
        && let Some(name) = run_name
    {
        styles.push((run_start..end, name));
    }
    let folds = fold_ranges(&host.line_levels);
    Some(Analysis { styles, folds })
}

/// The fold conventions the engine's fold levels follow: the base level
/// every unindented line carries, the header flag a fold's first line
/// carries, and the mask that leaves a line's numeric level.
const FOLD_HEADER: i32 = 0x2000;
const FOLD_NUMBER: i32 = 0xfff;

/// Converts the engine's fold levels into foldable line ranges: a header
/// line opens a range that runs through the deeper lines that follow it.
fn fold_ranges(levels: &[i32]) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    for (line, level) in levels.iter().enumerate() {
        if level & FOLD_HEADER == 0 {
            continue;
        }
        let header = level & FOLD_NUMBER;
        let mut end = line;
        while levels
            .get(end + 1)
            .is_some_and(|next| next & FOLD_NUMBER > header)
        {
            end += 1;
        }
        if end > line {
            ranges.push(line..end);
        }
    }
    ranges
}

/// Maps a style number to the semantic style name its class tags carry,
/// `None` for the default style or a style the lexer's metadata does not
/// describe. The engine's tag vocabulary follows the classic
/// lexer-library conventions; the names are the editor's semantic style
/// names.
fn style_name(
    classes: &[notepadrust_syntax::character_category::LexicalClass],
    style: i32,
) -> Option<&'static str> {
    let class = classes.iter().find(|class| class.value == style)?;
    let tags = class.tags;
    if tags.contains("comment") {
        return Some(if tags.contains("documentation") {
            "comment.doc"
        } else {
            "comment"
        });
    }
    for (tag, name) in [
        ("keyword", "keyword"),
        ("string", "string"),
        ("numeric", "number"),
        ("number", "number"),
        ("operator", "operator"),
        ("preprocessor", "preproc"),
        ("macro", "preproc"),
        ("annotation", "attribute"),
        ("boolean", "boolean"),
        ("constant", "constant"),
        ("function", "function"),
        ("type", "type"),
        ("class", "type"),
        ("variable", "variable"),
        ("label", "label"),
        ("tag", "tag"),
        ("property", "property"),
        ("attribute", "attribute"),
    ] {
        if tags.contains(tag) {
            return Some(name);
        }
    }
    None
}

/// The engine's host document: the text bytes with a parallel style-byte
/// array, the interface the engine's lexers style through. The semantics
/// follow the engine's document contract: line indexes from `\n`
/// positions, UTF-8 code page, styles written from `start_styling`.
struct LexHost {
    text: Vec<u8>,
    styles: Vec<u8>,
    line_starts: Vec<SciPosition>,
    line_states: Vec<i32>,
    line_levels: Vec<i32>,
    end_styled: SciPosition,
}

impl LexHost {
    fn new(text: &str) -> LexHost {
        let bytes = text.as_bytes();
        let mut line_starts = vec![0];
        for (position, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' {
                line_starts.push(position as SciPosition + 1);
            }
        }
        if line_starts.last().copied() != Some(bytes.len() as SciPosition) {
            line_starts.push(bytes.len() as SciPosition);
        }
        let line_count = line_starts.len();
        LexHost {
            styles: vec![0; bytes.len()],
            text: bytes.to_vec(),
            line_starts,
            line_states: vec![0; line_count + 1],
            line_levels: vec![0x400; line_count],
            end_styled: 0,
        }
    }

    /// The style bytes, one per text byte.
    fn styles(&self) -> &[u8] {
        &self.styles
    }

    fn max_line(&self) -> SciPosition {
        self.line_starts.len() as SciPosition - 1
    }
}

impl Document for LexHost {
    fn version(&self) -> i32 {
        DV_RELEASE_4
    }

    fn set_error_status(&mut self, _status: i32) {}

    fn length(&self) -> SciPosition {
        self.text.len() as SciPosition
    }

    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition) {
        let position = position.max(0) as usize;
        let take = buffer.len().min(self.text.len().saturating_sub(position));
        buffer[..take].copy_from_slice(&self.text[position..position + take]);
    }

    fn style_at(&self, position: SciPosition) -> u8 {
        if position < 0 {
            return 0;
        }
        self.styles.get(position as usize).copied().unwrap_or(0)
    }

    fn line_from_position(&self, position: SciPosition) -> SciPosition {
        if position >= self.length() {
            return self.max_line();
        }
        let index = self.line_starts.partition_point(|start| *start < position);
        let mut line = index as SciPosition;
        if self.line_starts[index] > position {
            line -= 1;
        }
        line
    }

    fn line_start(&self, line: SciPosition) -> SciPosition {
        if line < 0 {
            return 0;
        }
        if line >= self.line_starts.len() as SciPosition {
            return self.length();
        }
        self.line_starts[line as usize]
    }

    fn line_end(&self, line: SciPosition) -> SciPosition {
        if line < 0 || line >= self.max_line() {
            return self.length();
        }
        self.line_starts[line as usize + 1] - 1
    }

    fn get_level(&self, line: SciPosition) -> i32 {
        self.line_levels
            .get(line.max(0) as usize)
            .copied()
            .unwrap_or(0x400)
    }

    fn set_level(&mut self, line: SciPosition, level: i32) -> i32 {
        match self.line_levels.get_mut(line.max(0) as usize) {
            Some(slot) => {
                *slot = level;
                level
            }
            None => 0x400,
        }
    }

    fn get_line_state(&self, line: SciPosition) -> i32 {
        self.line_states
            .get(line.max(0) as usize)
            .copied()
            .unwrap_or(0)
    }

    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        match self.line_states.get_mut(line.max(0) as usize) {
            Some(slot) => {
                *slot = state;
                state
            }
            None => 0,
        }
    }

    fn start_styling(&mut self, position: SciPosition) {
        self.end_styled = position;
    }

    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool {
        let start = self.end_styled.max(0) as usize;
        let length = length.max(0) as usize;
        if start + length > self.styles.len() {
            return false;
        }
        self.styles[start..start + length].fill(style);
        self.end_styled += length as SciPosition;
        true
    }

    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool {
        let start = self.end_styled.max(0) as usize;
        let length = length.max(0) as usize;
        if start + length > self.styles.len() || length > styles.len() {
            return false;
        }
        self.styles[start..start + length].copy_from_slice(&styles[..length]);
        self.end_styled += length as SciPosition;
        true
    }

    fn decoration_set_current_indicator(&mut self, _indicator: i32) {}

    fn decoration_fill_range(
        &mut self,
        _position: SciPosition,
        _value: i32,
        _fill_length: SciPosition,
    ) {
    }

    fn change_lexer_state(&mut self, _start: SciPosition, _end: SciPosition) {}

    fn code_page(&self) -> i32 {
        65001
    }

    fn is_dbcs_lead_byte(&self, _ch: u8) -> bool {
        false
    }

    fn get_line_indentation(&mut self, line: SciPosition) -> i32 {
        let start = self.line_start(line);
        let end = self.line_end(line);
        let mut indentation = 0;
        let mut position = start.max(0);
        while position < end && position < self.length() {
            match self.text.get(position as usize) {
                Some(b' ') => indentation += 1,
                Some(b'\t') => indentation += 4,
                _ => break,
            }
            position += 1;
        }
        indentation
    }

    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        if character_offset == 0 {
            return position_start;
        }
        let length = self.length();
        let mut position = position_start;
        let step = character_offset.signum();
        let mut remaining = character_offset.abs();
        while remaining > 0 {
            if step > 0 {
                if position >= length {
                    return -1;
                }
                let Some(byte) = self.text.get(position as usize) else {
                    return -1;
                };
                position += 1;
                // Walk over a UTF-8 continuation sequence.
                if (0xc0..0xf8).contains(byte) {
                    while position < length
                        && self
                            .text
                            .get(position as usize)
                            .is_some_and(|next| (0x80..0xc0).contains(next))
                    {
                        position += 1;
                    }
                }
            } else {
                if position <= 0 {
                    return -1;
                }
                position -= 1;
                while position > 0
                    && self
                        .text
                        .get(position as usize)
                        .is_some_and(|next| (0x80..0xc0).contains(next))
                {
                    position -= 1;
                }
            }
            remaining -= 1;
        }
        position
    }

    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        if position < 0 || position >= self.length() {
            if let Some(width) = width {
                *width = 1;
            }
            return 0;
        }
        let first = self.text[position as usize];
        let sequence = if first < 0x80 {
            1
        } else if first < 0xe0 {
            2
        } else if first < 0xf0 {
            3
        } else {
            4
        };
        if let Some(width) = width {
            *width = sequence;
        }
        let mut value = i32::from(first);
        if sequence == 1 {
            return value;
        }
        for index in 1..sequence {
            match self.text.get(position as usize + index as usize) {
                Some(byte) => {
                    value = (value << 6) + (i32::from(*byte) & 0x3f);
                }
                None => return i32::from(first),
            }
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs_for(text: &str, highlighter: &str) -> Vec<StyleRun> {
        let language = LexLanguage::for_highlighter(highlighter).expect("served language");
        analyse(text, &language)
            .expect("the catalogue holds the lexer")
            .styles
    }

    /// The semantic name of the run that fully contains `needle`, or
    /// `None` when no run does (an out-of-bounds probe in tests).
    fn name_at<'a>(text: &'a str, runs: &[StyleRun], needle: &str) -> Option<Option<&'a str>> {
        let start = text.find(needle).expect("the needle is in the text");
        let end = start + needle.len();
        runs.iter()
            .find(|(range, _)| range.start <= start && end <= range.end)
            .map(|(_, name)| *name)
    }

    #[test]
    fn rust_keywords_strings_and_comments_map_to_semantic_names() {
        let text = "// a comment\nlet text = \"a string\";\nfn main() {}\n";
        let runs = runs_for(text, "rust");
        assert_eq!(name_at(text, &runs, "//"), Some(Some("comment")));
        assert_eq!(name_at(text, &runs, "let"), Some(Some("keyword")));
        assert_eq!(
            name_at(text, &runs, "text"),
            Some(None),
            "an identifier sits in an unstyled run"
        );
        assert_eq!(name_at(text, &runs, "\"a string\""), Some(Some("string")));
        assert_eq!(name_at(text, &runs, "fn"), Some(Some("keyword")));
    }

    #[test]
    fn python_keywords_map_to_semantic_names() {
        let text = "def main():\n    pass\n";
        let runs = runs_for(text, "python");
        assert_eq!(name_at(text, &runs, "def"), Some(Some("keyword")));
        assert_eq!(name_at(text, &runs, "main"), Some(None));
        assert_eq!(name_at(text, &runs, "pass"), Some(Some("keyword")));
    }

    #[test]
    fn unserved_languages_answer_none() {
        assert!(LexLanguage::for_highlighter("markdown").is_none());
        assert!(LexLanguage::for_highlighter("plaintext").is_none());
    }

    #[test]
    fn brace_folds_follow_the_engine_levels() {
        let text = "fn a() {\n    let x = {\n        1\n    };\n}\n";
        let language = LexLanguage::for_highlighter("rust").expect("rust");
        let analysis = analyse(text, &language).expect("the catalogue holds the lexer");
        // The outer function fold hides lines 0..=4 and the inner block
        // lines 1..=3, both as inclusive line ranges.
        assert!(analysis.folds.contains(&(0..4)));
        assert!(analysis.folds.contains(&(1..3)));
    }

    #[test]
    fn runs_cover_the_whole_document_in_order() {
        let text = "let x = 1; // set\n";
        let runs = runs_for(text, "rust");
        let mut covered = 0usize;
        for (range, _) in &runs {
            assert_eq!(range.start, covered, "runs are ordered and gapless");
            covered = range.end;
        }
        assert_eq!(covered, text.len(), "runs cover the document exactly");
    }
}
