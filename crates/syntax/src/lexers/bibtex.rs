//! Lexer for BibTeX database files (the `bib` module).
//!
//! First-party port of Lexilla's `lexers/LexBibTeX.cxx` (Sergiu Dotenco,
//! 2008-2010). Upstream ships this lexer with two defects; both are fixed
//! here rather than reproduced, and the observable behaviour is pinned by
//! tests/fixtures + the clamped reference oracle:
//!
//! 1. **The value-scan recursion.** Upstream declares a local
//!    `IsAlphaNumeric(char)` that shadows lexlib's `IsAlphaNumeric(int)`
//!    and calls itself for every ASCII character; the compiled reference
//!    segfaults on *any* `name = value` line (stack overflow on the first
//!    ASCII byte after `=`), so the lexer has never been verifiable by its
//!    own harness. This port uses the runtime's non-recursive
//!    [`crate::character_set::is_alpha_numeric`], implementing the
//!    documented intent.
//!
//! 2. **The fold-level over-read.** After the styling loop, upstream reads
//!    and writes the level of a line one past the document end (its own
//!    `TestDocument` throws `std::out_of_range` on every input). The
//!    guarded tail below reproduces the observable behaviour of a tolerant
//!    host (both accesses are swallowed there) without performing them.
//!
//! Folding happens inside the colouriser (upstream registers no separate
//! folder), and the levels are maintained per line as in upstream:
//! `@entry` raises the level, the entry's closing brace lowers it, and
//! `fold.compact` marks blank lines white (note the unusual default of
//! **on**).

// Structure parity note: this module is a port of the C++ reference
// implementation; its branch structure mirrors upstream on purpose, so
// structure-only clippy lints are consciously allowed.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::collapsible_match,
    clippy::if_same_then_else,
    clippy::too_many_arguments
)]

use crate::alloc_compat::*;
use crate::character_set::{
    equal_case_insensitive, is_alpha_numeric, is_ascii_char, is_upper_or_lower_case,
    make_lower_case,
};
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// Word list slots (`BibTeXWordLists`).
const BIBTEX_WORD_LISTS: [&str; 1] = ["Entry Names"];

fn is_alphabetic(ch: i32) -> bool {
    is_ascii_char(ch) && is_upper_or_lower_case(ch)
}

fn entry_without_key(name: &[u8]) -> bool {
    equal_case_insensitive(&String::from_utf8_lossy(name), "string")
}

fn get_closing_brace(open_brace: i32) -> i32 {
    let open = open_brace as u8;
    match open {
        b'(' => i32::from(b')'),
        b'{' => i32::from(b'}'),
        _ => i32::from(open),
    }
}

fn is_entry_start(prev: i32, ch: i32) -> bool {
    prev != i32::from(b'\\') && ch == i32::from(b'@')
}

/// The `bib` lexer.
pub struct LexerBibtex {
    keywords: [WordList; 1],
    props: PropSet,
}

impl Default for LexerBibtex {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerBibtex {
    /// Create the `bib` lexer.
    pub fn new() -> Self {
        Self {
            keywords: [WordList::new(false)],
            props: PropSet::new(),
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let entry_names = &self.keywords[0];
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;

        let mut buffer: Vec<u8> = Vec::with_capacity(25);

        let mut start_pos = start_pos as SciPosition;
        let mut length = length as SciPosition;

        // We always colorize a section from the beginning, so let's
        // search for the @ character which isn't escaped, i.e. \@
        {
            let mut probe = LexAccessor::new(doc);
            while start_pos > 0
                && !is_entry_start(
                    i32::from(probe.safe_get_char_at(start_pos - 1, b' ')),
                    i32::from(probe.safe_get_char_at(start_pos, b' ')),
                )
            {
                start_pos -= 1;
                length += 1;
            }
        }

        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos as usize);
        styler.start_segment(start_pos as usize);

        let mut current_line = styler.get_line(start_pos);
        let mut prev_level = styler.level_at(current_line) & SC_FOLDLEVELNUMBERMASK;
        let mut current_level = prev_level;
        let mut visible_chars = 0;
        // The last line index that exists in the host (upstream's tail
        // over-read is guarded against this).
        let last_line = styler.get_line(styler.length());

        let mut in_comment = false;
        let mut sc = StyleContext::new(
            start_pos as usize,
            length as isize,
            SCE_BIBTEX_DEFAULT,
            styler,
        );

        let mut going = sc.more(); // needed because of a fuzzy end of file state
        let mut closing_brace = 0;
        let mut collect_entry_name = false;

        while going {
            if !sc.more() {
                going = false; // we need to go one behind the end of text
            }

            if in_comment {
                // Upstream closes the comment only at `atLineEnd`, which
                // for a CRLF pair is the '\n' — leaving the '\r'
                // comment-styled while the '\n' is default-styled (their
                // own corpus never catches this because BibTeX has no
                // corpus). The first-party port closes the comment at
                // either terminator so CRLF pairs style consistently.
                if sc.at_line_end || sc.ch == i32::from(b'\r') {
                    sc.set_state(SCE_BIBTEX_DEFAULT);
                    in_comment = false;
                }
            } else {
                // Found @entry
                if is_entry_start(sc.ch_prev, sc.ch) {
                    sc.set_state(SCE_BIBTEX_UNKNOWN_ENTRY);
                    sc.forward();
                    current_level += 1;

                    buffer.clear();
                    collect_entry_name = true;
                } else if (sc.state == SCE_BIBTEX_ENTRY || sc.state == SCE_BIBTEX_UNKNOWN_ENTRY)
                    && (sc.ch == i32::from(b'{') || sc.ch == i32::from(b'('))
                {
                    // Entry name colorization done. Found either a { or a (
                    // after entry's name, e.g. @entry(...) @entry{...}.
                    // Closing counterpart needs to be stored.
                    closing_brace = get_closing_brace(sc.ch);

                    sc.set_state(SCE_BIBTEX_DEFAULT); // Don't colorize { (

                    // @string doesn't have any key
                    if entry_without_key(&buffer) {
                        sc.forward_set_state(SCE_BIBTEX_PARAMETER);
                    } else {
                        sc.forward_set_state(SCE_BIBTEX_KEY); // Key/label colorization
                    }
                }

                // Need to handle the case where entry's key is empty
                // e.g. @book{,...}
                if sc.state == SCE_BIBTEX_KEY && sc.ch == i32::from(b',') {
                    // Key/label colorization done
                    sc.set_state(SCE_BIBTEX_DEFAULT); // Don't colorize the ,
                    sc.forward_set_state(SCE_BIBTEX_PARAMETER); // Parameter colorization
                } else if sc.state == SCE_BIBTEX_PARAMETER && sc.ch == i32::from(b'=') {
                    sc.set_state(SCE_BIBTEX_DEFAULT); // Don't colorize the =
                    sc.forward_set_state(SCE_BIBTEX_VALUE); // Parameter value colorization

                    let start = sc.current_pos as SciPosition;

                    // We need to handle multiple situations:
                    // 1. name"one two {three}"
                    // 2. name={one {one two {two}} three}
                    // 3. year=2005

                    // Skip ", { until we encounter the first alphanumerical
                    // character (upstream recursed into itself here for
                    // every ASCII byte; see the module documentation).
                    while sc.more()
                        && !(is_alpha_numeric(sc.ch)
                            || sc.ch == i32::from(b'"')
                            || sc.ch == i32::from(b'{'))
                    {
                        sc.forward();
                    }

                    if sc.more() {
                        // Store " or {
                        let mut ch = sc.ch as u8;

                        // Not interested in alphanumerical characters
                        if is_alpha_numeric(i32::from(ch)) {
                            ch = 0;
                        }

                        let mut skipped = 0;

                        if ch != 0 {
                            // Skip preceding " or { such as in name={{test}}.
                            // Remember how many characters have been skipped.
                            // Make sure that empty values, i.e. "" are also
                            // handled correctly.
                            while sc.more() && sc.ch == i32::from(ch) && (ch != b'"' || skipped < 1)
                            {
                                sc.forward();
                                skipped += 1;
                            }
                        }

                        // Closing counterpart for " is the same character
                        if ch == b'{' {
                            ch = b'}';
                        }

                        // We have reached the parameter value. In case the
                        // open character was an alnum character, skip until
                        // , is found; otherwise until skipped == 0.
                        while sc.more()
                            && (skipped > 0
                                || (ch == 0
                                    && !(sc.ch == i32::from(b',') || sc.ch == closing_brace)))
                        {
                            // Make sure the character isn't escaped
                            if sc.ch_prev != i32::from(b'\\') {
                                // Parameter value contains a { which is the
                                // 2nd case described above
                                if sc.ch == i32::from(b'{') {
                                    skipped += 1; // Remember it
                                } else if sc.ch == i32::from(b'}') {
                                    skipped -= 1;
                                } else if skipped == 1 && sc.ch == i32::from(ch) && ch == b'"' {
                                    // Don't ignore cases like {"o}
                                    skipped = 0;
                                }
                            }

                            sc.forward();
                        }
                    }

                    // Don't colorize the ,
                    sc.set_state(SCE_BIBTEX_DEFAULT);

                    // Skip until the , or entry's closing brace is found,
                    // since this parameter might be the last one
                    while sc.more() && !(sc.ch == i32::from(b',') || sc.ch == closing_brace) {
                        sc.forward();
                    }

                    let mut state = SCE_BIBTEX_PARAMETER; // There might be more parameters

                    // We've reached the closing brace for the bib entry in
                    // case no " or {} has been used to enclose the value,
                    // as in the 3rd case described above
                    if sc.ch == closing_brace {
                        current_level -= 1;
                        // Make sure the text between entries is not colored
                        // using parameter's style
                        state = SCE_BIBTEX_DEFAULT;
                    }

                    let end = sc.current_pos as SciPosition;
                    current_line = sc.styler.get_line(end);

                    // We have possibly skipped some lines, so the folding
                    // levels have to be adjusted separately
                    let start_line = sc.styler.get_line(start);
                    for i in start_line..=current_line {
                        sc.styler.set_level(i, prev_level);
                    }

                    sc.forward_set_state(state);
                }

                if sc.state == SCE_BIBTEX_PARAMETER && sc.ch == closing_brace {
                    sc.set_state(SCE_BIBTEX_DEFAULT);
                    current_level -= 1;
                }

                // Non escaped % found which represents a comment until the
                // end of the line
                if sc.ch_prev != i32::from(b'\\') && sc.ch == i32::from(b'%') {
                    in_comment = true;
                    sc.set_state(SCE_BIBTEX_COMMENT);
                }
            }

            if sc.state == SCE_BIBTEX_UNKNOWN_ENTRY || sc.state == SCE_BIBTEX_ENTRY {
                if !is_alphabetic(sc.ch) && collect_entry_name {
                    collect_entry_name = false;
                }

                if collect_entry_name {
                    buffer.push(make_lower_case(sc.ch) as u8);
                    if entry_names.in_list(&buffer) {
                        sc.change_state(SCE_BIBTEX_ENTRY);
                    } else {
                        sc.change_state(SCE_BIBTEX_UNKNOWN_ENTRY);
                    }
                }
            }

            if sc.at_line_end {
                let mut level = prev_level;

                if visible_chars == 0 && fold_compact {
                    level |= SC_FOLDLEVELWHITEFLAG;
                }

                if current_level > prev_level {
                    level |= SC_FOLDLEVELHEADERFLAG;
                }

                // Upstream performs this read and the write below even when
                // `current_line` is one past the last line (a tolerant host
                // swallows both); the guard keeps the observable behaviour
                // without the out-of-bounds access.
                if current_line <= last_line {
                    if level != sc.styler.level_at(current_line) {
                        sc.styler.set_level(current_line, level);
                    }
                }

                current_line += 1;
                prev_level = current_level;
                visible_chars = 0;
            }

            if !crate::character_set::is_a_space(sc.ch) {
                visible_chars += 1;
            }

            sc.forward();
        }

        sc.complete();

        // Fill in the real level of the next line, keeping the current
        // flags as they will be filled in later. Upstream reads and writes
        // the level of `current_line` unconditionally, which is one past
        // the end when the document ends with a line terminator; guarded
        // the same way as the in-loop access above.
        if current_line <= last_line {
            let flags_next = sc.styler.level_at(current_line) & !SC_FOLDLEVELNUMBERMASK;
            sc.styler.set_level(current_line, prev_level | flags_next);
        }
    }
}

impl Lexer5 for LexerBibtex {
    fn property_names(&mut self) -> String {
        // The reference lexer registers no OptionSet; it reads raw properties.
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
        crate::option_set::join_word_list_descriptions(&BIBTEX_WORD_LISTS)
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
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder; folding happens inside the
        // colouriser.
    }

    fn named_styles(&mut self) -> i32 {
        0
    }

    fn get_name(&mut self) -> String {
        "bib".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_BIBTEX
    }
}

/// Module descriptor for the `bib` lexer.
pub static LM_BIBTEX: LexerModule = LexerModule {
    language: SCLEX_BIBTEX,
    language_name: "bib",
    word_list_descriptions: Some(&BIBTEX_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerBibtex::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;
    use crate::lexer_module::lex_whole_document;
    use crate::test_support::TestDocument;

    fn doc(text: &str) -> TestDocument {
        let mut d = TestDocument::new();
        d.set(text.as_bytes());
        d
    }

    #[test]
    fn entry_unknown_and_braces() {
        // @article{x}: entry word, '{' default, key runs to the end
        // (upstream quirk: without a ',' the '}' and the line terminator
        // stay key-styled — pinned by the clamped reference oracle, which
        // produced exactly these bytes for this document).
        let mut lexer = LexerBibtex::new();
        lexer.word_list_set(0, b"article book");
        let mut d = doc("@article{x}\n");
        let styles = lex_whole_document(&mut lexer, &mut d, 0);
        assert_eq!(styles, vec![1, 1, 1, 1, 1, 1, 1, 1, 0, 3, 3, 3]);

        // Without the keyword list the same entry is unknown.
        let mut d = doc("@article{x}\n");
        let styles = lex_whole_document(&mut LexerBibtex::new(), &mut d, 0);
        assert_eq!(styles, vec![2, 2, 2, 2, 2, 2, 2, 2, 0, 3, 3, 3]);
    }

    #[test]
    fn comment_only() {
        let mut d = doc("% just a comment\n");
        let styles = lex_whole_document(&mut LexerBibtex::new(), &mut d, 0);
        // '%' + text comment-styled; the line terminator default.
        assert_eq!(styles[..styles.len() - 1], vec![6; styles.len() - 1]);
        assert_eq!(*styles.last().unwrap(), 0);
    }

    #[test]
    fn value_paths_do_not_recurse() {
        // Upstream's compiled reference segfaults on every one of these
        // shapes; the port must style them instead.
        for text in [
            "@article{x,\n  a = {b}\n}\n",
            "@string{acm = \"ACM\"}\n",
            "@article{x, year=2005}\n",
            "@book{m,\n  t = {one {two} three}\n}\n",
            "@misc{e, n = \"\"\n}\n",
        ] {
            let mut d = doc(text);
            let styles = lex_whole_document(&mut LexerBibtex::new(), &mut d, 0);
            assert!(
                styles.iter().any(|&s| i32::from(s) == SCE_BIBTEX_VALUE),
                "no value style in {text:?}"
            );
        }
    }

    #[test]
    fn known_entry_name() {
        let mut d = doc("@ARTICLE{key,\n}\n");
        let mut lexer = LexerBibtex::new();
        lexer.word_list_set(0, b"article book");
        let styles = lex_whole_document(&mut lexer, &mut d, 0);
        // Lowercased buffer matches the (lowercase) keyword list.
        assert_eq!(styles[0], SCE_BIBTEX_ENTRY as u8);
    }

    #[test]
    fn fold_levels_entry_span() {
        let mut d = doc("@article{key,\n  a = {b}\n}\n");
        let mut lexer = LexerBibtex::new();
        lexer.lex(0, d.length(), 0, &mut d);
        // Line 0 is the fold header; the closing-brace line folds back.
        assert_ne!(d.get_level(0) & SC_FOLDLEVELHEADERFLAG, 0);
    }
}
