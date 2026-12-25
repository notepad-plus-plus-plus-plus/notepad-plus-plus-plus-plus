//! First-party `hcl` lexer — HashiCorp Configuration Language
//! (Terraform) — Phase 5, beyond the reference catalogue (behind the
//! `extended` feature).
//!
//! There is no Lexilla `hcl` module, so this implementation IS the
//! specification; the evidence bar is the one the roadmap sets for
//! first-party lexers: hand-verified fixtures (whole document,
//! per-line restart, CRLF/LF — the unit tests here and the
//! differential manifest), folding, metadata and full property-
//! campaign coverage under the feature. The design choices:
//!
//! - **Block types** (word list 0: `resource`, `variable`, `output`,
//!   `module`, `provider`, `data`, `terraform`, `locals` by default,
//!   case-sensitively — HCL keywords are lowercase) are recognised at
//!   a *statement position*: the first non-whitespace token of a
//!   line, or a word whose previous non-whitespace byte is `{` or
//!   `}`. Attribute names (`tags = ...`) never sit in that position,
//!   so they stay identifiers unless a host deliberately widens the
//!   list. **Value keywords** (word list 1: `true`, `false`, `null`)
//!   are recognised anywhere a word starts.
//! - **Comments**: `#` and `//` run to the line end; `/* ... */`
//!   spans lines. A restart inside a block comment reconstructs it by
//!   scanning back for the nearest `/*` not yet closed by a `*/` — a
//!   pure function of the document bytes, no cross-line state.
//! - **Strings** are single-line by spec (`"..."` with `\"` escapes):
//!   an unterminated quote styles to the line end, never into the
//!   next line — so no string ever spans a restart boundary. HCL's
//!   multi-line quoted strings are deliberately not modelled; the
//!   heredoc form covers that idiom and is restart-safe by
//!   construction (below).
//! - **Interpolation** `${...}` styles as one run inside strings and
//!   heredocs, closing at the first `}` and never spanning a line
//!   (an unterminated `${` runs to the line end, then the enclosing
//!   string/heredoc discipline resumes on the next line).
//! - **Heredocs** (`<<EOT`, `<<-EOT` with the dash form trimming the
//!   terminator comparison): content lines through the terminator
//!   line are styled heredoc, the one multi-line construct, and it
//!   is restart-safe exactly like `dockerfile`'s: a restart inside a
//!   heredoc reconstructs the delimiter by scanning back over
//!   already-styled lines to the opener line (the first line going
//!   back whose first byte is not heredoc-styled), then verifies
//!   forward that the restart position lies at or before the
//!   terminator — styling stays a pure function of (document,
//!   styles, position), the campaign's invariant.
//! - **Numbers** are digit-leading tokens of digits and dots; a
//!   leading `-` stays an operator (unary sign), so restarts need no
//!   look-across-line state.
//! - **Folding** is brace-based and style-gated: only braces styled
//!   as operators count (braces inside strings, heredocs and
//!   comments never do), and each line's level derives from the
//!   previous line's *stored* level word plus its own open/close
//!   delta — whole-file, per-line restart and sliding-window folds
//!   agree by construction. `fold.compact` (default on) flags blank
//!   lines.
//!
//! Structure parity note: like `bib` and `dockerfile`, this module
//! defines behaviour first-party rather than porting a reference; it
//! is written in the crate's house style.

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::character_set::{is_a_digit_in_base, is_a_space_or_tab, is_alpha_numeric};
use crate::constants::*;
use crate::document::{Document, SciPositionU};
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// Word-list slots.
const HCL_WORD_LISTS: [&str; 2] = ["Block types", "Value keywords"];

/// Lexical classes.
const HCL_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: SCE_HCL_DEFAULT,
        name: "SCE_HCL_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: SCE_HCL_COMMENT,
        name: "SCE_HCL_COMMENT",
        tags: "comment",
        description: "Comment (#, // and /* */)",
    },
    LexicalClass {
        value: SCE_HCL_IDENTIFIER,
        name: "SCE_HCL_IDENTIFIER",
        tags: "identifier",
        description: "Identifier or attribute name",
    },
    LexicalClass {
        value: SCE_HCL_BLOCK,
        name: "SCE_HCL_BLOCK",
        tags: "keyword block",
        description: "Block type keyword (word list 0)",
    },
    LexicalClass {
        value: SCE_HCL_KEYWORD,
        name: "SCE_HCL_KEYWORD",
        tags: "keyword",
        description: "Value keyword (word list 1)",
    },
    LexicalClass {
        value: SCE_HCL_STRING,
        name: "SCE_HCL_STRING",
        tags: "string",
        description: "Quoted string (single-line)",
    },
    LexicalClass {
        value: SCE_HCL_NUMBER,
        name: "SCE_HCL_NUMBER",
        tags: "number",
        description: "Number",
    },
    LexicalClass {
        value: SCE_HCL_OPERATOR,
        name: "SCE_HCL_OPERATOR",
        tags: "operator",
        description: "Operator or delimiter (incl. <<[-]DELIM openers)",
    },
    LexicalClass {
        value: SCE_HCL_HEREDOC,
        name: "SCE_HCL_HEREDOC",
        tags: "string heredoc",
        description: "Heredoc content",
    },
    LexicalClass {
        value: SCE_HCL_INTERPOLATION,
        name: "SCE_HCL_INTERPOLATION",
        tags: "variable interpolation",
        description: "${...} interpolation inside strings and heredocs",
    },
];

/// The default block-type set — the statement keywords of the
/// Terraform language. A host can override or extend it through word
/// list 0 (case-sensitive).
const DEFAULT_BLOCK_TYPES: &[u8] =
    b"resource variable output module provider data terraform locals";

/// The default value-keyword set.
const DEFAULT_VALUE_KEYWORDS: &[u8] = b"true false null";

fn is_ident_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'-')
}

fn is_number_char(ch: i32) -> bool {
    is_a_digit_in_base(ch, 10) || ch == i32::from(b'.')
}

fn is_line_end(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

/// The content end of a line: the byte before its line end, with a
/// CRLF pair's `\r` excluded (so CRLF twins compare content, not
/// terminators — the LF/CRLF style-equality discipline).
fn line_content_end(styler: &mut LexAccessor<'_>, line: SciPosition) -> SciPosition {
    let start = styler.line_start(line);
    let mut end = (styler.line_start(line + 1) - 1).max(start);
    if end > start && styler.char_at(end - 1) == b'\r' {
        end -= 1;
    }
    end
}

fn is_operator_char(ch: i32) -> bool {
    matches!(
        ch,
        c if c == i32::from(b'{')
            || c == i32::from(b'}')
            || c == i32::from(b'[')
            || c == i32::from(b']')
            || c == i32::from(b'(')
            || c == i32::from(b')')
            || c == i32::from(b'=')
            || c == i32::from(b',')
            || c == i32::from(b':')
            || c == i32::from(b'.')
            || c == i32::from(b'?')
            || c == i32::from(b'!')
            || c == i32::from(b'*')
            || c == i32::from(b'+')
            || c == i32::from(b'-')
            || c == i32::from(b'/')
            || c == i32::from(b'%')
            || c == i32::from(b'&')
            || c == i32::from(b'|')
            || c == i32::from(b'~')
            || c == i32::from(b'>')
            || c == i32::from(b'<')
    )
}

/// Whether the word at `pos` sits at a statement position: only
/// whitespace between the line start and the word, or the previous
/// non-whitespace byte is `{` or `}`. A pure function of the bytes
/// before `pos` on its own line — restart-safe.
fn is_statement_position(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let mut p = pos - 1;
    while p >= 0 {
        let ch = i32::from(styler.char_at(p));
        if is_a_space_or_tab(ch) {
            p -= 1;
            continue;
        }
        if is_line_end(ch) {
            // Only whitespace back to the line start.
            return true;
        }
        return ch == i32::from(b'{') || ch == i32::from(b'}');
    }
    true // start of document
}

/// Whether a block comment is open at `pos`: scanning back, the
/// nearest comment delimiter going back is a `/*` opener (not a `*/`
/// closer). A pure function of the document bytes.
fn inside_block_comment(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let mut p = pos - 1;
    while p >= 0 {
        let ch = styler.char_at(p);
        if ch == b'*' && styler.char_at(p + 1) == b'/' {
            // A `*/` closer lies between `pos` and any earlier
            // opener: the comment closed.
            return false;
        }
        if ch == b'/' && styler.char_at(p + 1) == b'*' {
            // An unmatched `/*` opener: still open at `pos`.
            return true;
        }
        p -= 1;
    }
    false
}

/// Reconstruct the heredoc in effect at `pos`, whose line start is
/// styled heredoc: walk back while the previous line's first byte is
/// heredoc-styled, parse `<<[-]DELIM` off the opener line, then
/// verify forward that `pos` lies at or before the terminator line.
/// Returns the delimiter and the dash form. A pure function of the
/// document bytes and the already-written styles — the restart
/// discipline, mirrored from `dockerfile`.
fn locate_heredoc(styler: &mut LexAccessor<'_>, pos: SciPosition) -> Option<(Vec<u8>, bool)> {
    let mut line = styler.get_line(pos);
    if line <= 0 {
        return None;
    }
    line -= 1;
    loop {
        if line < 0 {
            return None;
        }
        if i32::from(styler.style_at(styler.line_start(line))) == SCE_HCL_HEREDOC {
            // A heredoc body line: keep walking back to the opener.
            line -= 1;
            continue;
        }
        // The first non-heredoc-styled line going back is the opener
        // candidate (if it is not one, the parse below returns None).
        return parse_opener_and_verify(styler, line, pos);
    }
}

/// The opener half of [`locate_heredoc`]: find `<<[-]DELIM` on the
/// opener line and verify `pos` lies inside the heredoc (at or before
/// the terminator line's end; an unterminated heredoc covers the rest
/// of the document).
fn parse_opener_and_verify(
    styler: &mut LexAccessor<'_>,
    opener_line: SciPosition,
    pos: SciPosition,
) -> Option<(Vec<u8>, bool)> {
    let start = styler.line_start(opener_line);
    let end = line_content_end(styler, opener_line);
    let mut i = start;
    while i + 1 < end {
        if styler.char_at(i) == b'<'
            && styler.char_at(i + 1) == b'<'
            && i32::from(styler.char_at(i + 2)) != i32::from(b'<')
            && !is_a_space_or_tab(i32::from(styler.char_at(i + 2)))
            && !is_line_end(i32::from(styler.char_at(i + 2)))
        {
            let dashed = styler.char_at(i + 2) == b'-';
            let delim_start = if dashed { i + 3 } else { i + 2 };
            let mut k = delim_start;
            while k < styler.length()
                && !is_a_space_or_tab(i32::from(styler.char_at(k)))
                && !is_line_end(i32::from(styler.char_at(k)))
            {
                k += 1;
            }
            if k == delim_start {
                return None; // `<<` with no delimiter: not a heredoc.
            }
            let delimiter: Vec<u8> = (delim_start..k).map(|b| styler.char_at(b)).collect();
            let mut body = opener_line + 1;
            loop {
                let bstart = styler.line_start(body);
                if bstart >= styler.length() {
                    return Some((delimiter, dashed)); // Unterminated.
                }
                let bend = line_content_end(styler, body);
                let mut t = bstart;
                if dashed {
                    while t < bend && is_a_space_or_tab(i32::from(styler.char_at(t))) {
                        t += 1;
                    }
                }
                let len = bend - t;
                let terminator = len == delimiter.len() as SciPosition
                    && (0..delimiter.len() as SciPosition)
                        .all(|o| styler.char_at(t + o) == delimiter[o as usize]);
                if terminator {
                    return if pos <= bend {
                        Some((delimiter, dashed))
                    } else {
                        None // `pos` lies after the heredoc ended.
                    };
                }
                if pos <= bend {
                    return Some((delimiter, dashed));
                }
                body += 1;
            }
        }
        i += 1;
    }
    None
}

/// The `hcl` lexer.
pub struct LexerHcl {
    block_types: WordList,
    value_keywords: WordList,
    props: PropSet,
    lex_classes: &'static [LexicalClass],
}

impl Default for LexerHcl {
    /// The default configuration: the built-in block-type and
    /// value-keyword word lists and no properties set.
    fn default() -> Self {
        Self::new()
    }
}

impl LexerHcl {
    pub fn new() -> Self {
        let mut block_types = WordList::new(false);
        block_types.set(DEFAULT_BLOCK_TYPES, false);
        let mut value_keywords = WordList::new(false);
        value_keywords.set(DEFAULT_VALUE_KEYWORDS, false);
        Self {
            block_types,
            value_keywords,
            props: PropSet::new(),
            lex_classes: HCL_LEXICAL_CLASSES,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Cross-line state, all reconstructable: the active heredoc as
        // (delimiter, dashed form, terminator line seen) and the
        // block-comment continuation.
        let mut heredoc: Option<(Vec<u8>, bool, bool)> = None;
        let mut block_comment = false;
        {
            let mut styler = LexAccessor::new(doc);
            if init_style == SCE_HCL_HEREDOC || init_style == SCE_HCL_INTERPOLATION {
                // An interpolation at a line start can only belong to
                // a heredoc (strings and interpolations are
                // single-line by spec).
                heredoc = locate_heredoc(&mut styler, start_pos as SciPosition)
                    .map(|(delimiter, dashed)| (delimiter, dashed, false));
            }
            if init_style == SCE_HCL_COMMENT
                && inside_block_comment(&mut styler, start_pos as SciPosition)
            {
                block_comment = true;
            }
        }
        let start_state = match init_style {
            SCE_HCL_HEREDOC if heredoc.is_some() => SCE_HCL_HEREDOC,
            SCE_HCL_INTERPOLATION if heredoc.is_some() => SCE_HCL_HEREDOC,
            SCE_HCL_COMMENT if block_comment => SCE_HCL_COMMENT,
            SCE_HCL_COMMENT | SCE_HCL_HEREDOC | SCE_HCL_INTERPOLATION => SCE_HCL_DEFAULT,
            other => other,
        };
        let mut sc = StyleContext::new(
            start_pos as SciPositionU,
            length_doc,
            start_state,
            LexAccessor::new(doc),
        );

        'outer: while sc.more() {
            let ch = sc.ch;
            let ch_prev = sc.ch_prev;
            match sc.state {
                SCE_HCL_COMMENT => {
                    if block_comment {
                        if ch == i32::from(b'*') && sc.ch_next == i32::from(b'/') {
                            // Forward past the closing `*/`, both
                            // painted COMMENT: the first advance
                            // paints the `*`, the second the `/`,
                            // leaving DEFAULT after it.
                            block_comment = false;
                            sc.forward_set_state(SCE_HCL_COMMENT);
                            sc.forward_set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                    } else if is_line_end(ch) {
                        // Line comment (`#` or `//`): ends at EOL.
                        sc.set_state(SCE_HCL_DEFAULT);
                    }
                }
                SCE_HCL_STRING => {
                    if ch == i32::from(b'"') && ch_prev != i32::from(b'\\') {
                        sc.forward_set_state(SCE_HCL_DEFAULT);
                        continue 'outer;
                    }
                    if ch == i32::from(b'$') && sc.ch_next == i32::from(b'{') {
                        // Interpolation: `${` through the first `}`,
                        // never past the line end.
                        // Byte-counted scan, character-counted
                        // advance: `forward_by` moves by CHARACTERS
                        // in multi-byte documents, so count the
                        // character starts in the scanned span (trail
                        // bytes 0x80-0xBF are continuations) or the
                        // advance would overshoot the token end.
                        let mut n = 0; // bytes probed past `${`
                        let mut chars = 0; // characters to advance
                        loop {
                            let c = i32::from(sc.get_relative_char(n + 2, b'\n'));
                            if c == 0 || is_line_end(c) {
                                break;
                            }
                            n += 1;
                            if !(0x80..=0xBF).contains(&c) {
                                chars += 1;
                            }
                            if c == i32::from(b'}') {
                                break;
                            }
                        }
                        sc.set_state(SCE_HCL_INTERPOLATION);
                        sc.forward_by(2 + chars);
                        sc.set_state(SCE_HCL_STRING);
                        continue 'outer;
                    }
                    if is_line_end(ch) {
                        // Unterminated: styles to the line end; the
                        // newline stays DEFAULT so the next line's
                        // restart sees a clean init style.
                        sc.set_state(SCE_HCL_DEFAULT);
                    }
                }
                SCE_HCL_HEREDOC => {
                    if sc.at_line_start {
                        let (delimiter, dashed, mut seen) = match heredoc.take() {
                            Some(state) => state,
                            None => {
                                sc.set_state(SCE_HCL_DEFAULT);
                                continue 'outer;
                            }
                        };
                        if seen {
                            // The previous line was the terminator: the
                            // heredoc ends at this line start.
                            sc.set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                        // Is this line the terminator? Trim leading
                        // whitespace for the dashed form and compare
                        // the line content with the delimiter.
                        let line = sc.current_line;
                        let lstart = sc.styler.line_start(line);
                        let lend = line_content_end(&mut sc.styler, line);
                        let mut t = lstart;
                        if dashed {
                            while t < lend && is_a_space_or_tab(i32::from(sc.styler.char_at(t))) {
                                t += 1;
                            }
                        }
                        let len = lend - t;
                        if len == delimiter.len() as SciPosition
                            && (0..delimiter.len() as SciPosition)
                                .all(|o| sc.styler.char_at(t + o) == delimiter[o as usize])
                        {
                            seen = true;
                        }
                        heredoc = Some((delimiter, dashed, seen));
                    } else if ch == i32::from(b'$') && sc.ch_next == i32::from(b'{') {
                        // Interpolation inside the heredoc body: same
                        // line-local discipline as in strings.
                        // Byte-counted scan, character-counted
                        // advance: `forward_by` moves by CHARACTERS
                        // in multi-byte documents, so count the
                        // character starts in the scanned span (trail
                        // bytes 0x80-0xBF are continuations) or the
                        // advance would overshoot the token end.
                        let mut n = 0; // bytes probed past `${`
                        let mut chars = 0; // characters to advance
                        loop {
                            let c = i32::from(sc.get_relative_char(n + 2, b'\n'));
                            if c == 0 || is_line_end(c) {
                                break;
                            }
                            n += 1;
                            if !(0x80..=0xBF).contains(&c) {
                                chars += 1;
                            }
                            if c == i32::from(b'}') {
                                break;
                            }
                        }
                        sc.set_state(SCE_HCL_INTERPOLATION);
                        sc.forward_by(2 + chars);
                        sc.set_state(SCE_HCL_HEREDOC);
                        continue 'outer;
                    }
                }
                _ => {
                    if is_line_end(ch) {
                        // The opener line's terminator byte starts the
                        // heredoc: styling it HEREDOC makes every line
                        // start inside the heredoc carry the heredoc
                        // init style, so a restart reconstructs it.
                        if heredoc.is_some() {
                            sc.set_state(SCE_HCL_HEREDOC);
                        }
                    } else if ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                        // Block comment opener: `/*` painted COMMENT,
                        // state COMMENT + block flag.
                        block_comment = true;
                        sc.set_state(SCE_HCL_COMMENT);
                        sc.forward();
                        continue 'outer;
                    }
                    if ch == i32::from(b'#')
                        || (ch == i32::from(b'/') && sc.ch_next == i32::from(b'/'))
                    {
                        // Line comment to EOL.
                        sc.set_state(SCE_HCL_COMMENT);
                    } else if ch == i32::from(b'"') {
                        sc.set_state(SCE_HCL_STRING);
                    } else if ch == i32::from(b'<')
                        && sc.ch_next == i32::from(b'<')
                        && is_ident_char(i32::from(sc.get_relative_char(2, b' ')))
                        && ch_prev != i32::from(b'<')
                    {
                        // Heredoc opener `<<[-]DELIM` (a preceding `<`
                        // makes it `<<<`, not a heredoc). The whole
                        // opener token styles OPERATOR.
                        let dashed = sc.get_relative_char(2, b' ') == b'-';
                        let mut delim = Vec::new();
                        // Byte-counted scan, character-counted
                        // advance (the trail-byte rule) so the
                        // advance lands exactly on the token end in
                        // multi-byte documents too; the `<<[-]`
                        // prefix is ASCII.
                        let prefix = if dashed { 3 } else { 2 };
                        let mut n = 0; // bytes probed past the prefix
                        let mut chars = 0; // characters to advance
                        loop {
                            let c = i32::from(sc.get_relative_char(n + prefix, b'\n'));
                            if c == 0 || is_line_end(c) || is_a_space_or_tab(c) {
                                break;
                            }
                            delim.push(c as u8);
                            n += 1;
                            if !(0x80..=0xBF).contains(&c) {
                                chars += 1;
                            }
                        }
                        if delim.is_empty() {
                            sc.set_state(SCE_HCL_OPERATOR);
                            sc.forward_by(2);
                            sc.set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                        heredoc = Some((delim, dashed, false));
                        sc.set_state(SCE_HCL_OPERATOR);
                        sc.forward_by(prefix + chars);
                        sc.set_state(SCE_HCL_DEFAULT);
                        continue 'outer;
                    } else if is_number_char(ch)
                        && !is_alpha_numeric(ch_prev)
                        && ch_prev != i32::from(b'.')
                        && ch_prev != i32::from(b'-')
                    {
                        // A numeric-leading token: digits and dots (a
                        // leading `-` was already styled OPERATOR).
                        let mut n = 0;
                        let mut has_digit = false;
                        loop {
                            let c = i32::from(sc.get_relative_char(n, b' '));
                            if !is_number_char(c) {
                                break;
                            }
                            if is_a_digit_in_base(c, 10) {
                                has_digit = true;
                            }
                            n += 1;
                        }
                        if has_digit {
                            sc.set_state(SCE_HCL_NUMBER);
                            sc.forward_by(n);
                            sc.set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                    } else if is_ident_char(ch) && !is_ident_char(ch_prev) {
                        // A word token: block type at statement
                        // position, value keyword anywhere, else a
                        // plain identifier.
                        let mut word = Vec::new();
                        let mut n = 0;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            word.push(sc.get_relative_char(n, b' '));
                            n += 1;
                        }
                        if self.block_types.in_list(&word)
                            && is_statement_position(&mut sc.styler, sc.current_pos as SciPosition)
                        {
                            sc.set_state(SCE_HCL_BLOCK);
                            sc.forward_by(n);
                            sc.set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                        if self.value_keywords.in_list(&word) {
                            sc.set_state(SCE_HCL_KEYWORD);
                            sc.forward_by(n);
                            sc.set_state(SCE_HCL_DEFAULT);
                            continue 'outer;
                        }
                        sc.set_state(SCE_HCL_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_HCL_DEFAULT);
                        continue 'outer;
                    } else if is_operator_char(ch) {
                        sc.set_state(SCE_HCL_OPERATOR);
                        sc.forward_set_state(SCE_HCL_DEFAULT);
                        continue 'outer;
                    }
                }
            }
            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerHcl {
    fn property_names(&mut self) -> String {
        "fold\nfold.compact\n".to_string()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, name: &str) -> String {
        match name {
            "fold" => "Set this property to 0 to disable block folding.".to_string(),
            "fold.compact" => {
                "Set this property to 1 to mark blank lines as fold points.".to_string()
            }
            _ => String::new(),
        }
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        // Mirrors the reference contract: the same strings the word
        // list descriptions array (and the metadata) carry. Both
        // lists match case-sensitively; slot 0 is the overridable
        // block-type set (the built-in default covers the Terraform
        // statement keywords), slot 1 the value keywords.
        let mut out = String::new();
        for desc in HCL_WORD_LISTS {
            out.push_str(desc);
            out.push('\n');
        }
        out
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let slot = match n {
            0 => Some(&mut self.block_types),
            1 => Some(&mut self.value_keywords),
            _ => None,
        };
        match slot {
            Some(list) => {
                if list.set(wl, false) {
                    0
                } else {
                    -1
                }
            }
            None => -1,
        }
    }

    fn named_styles(&mut self) -> i32 {
        self.lex_classes.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        self.lex_classes
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.name.to_string())
            .unwrap_or_default()
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        self.lex_classes
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.tags.to_string())
            .unwrap_or_default()
    }

    fn description_of_style(&mut self, style: i32) -> String {
        self.lex_classes
            .iter()
            .find(|c| c.value == style)
            .map(|c| c.description.to_string())
            .unwrap_or_default()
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

    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        // Upstream `LexerSimple::Fold` is gated on the `fold`
        // property; `LexerModule::Fold` moves the span back one line.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let fold_compact = self.props.get_int("fold.compact", 1) != 0;
        let (start_pos, length) = crate::lexers::shared::fold_rewind_span(doc, start_pos, length);
        let mut styler = LexAccessor::new(doc);
        let end_pos = (start_pos as isize + length).min(styler.length());
        let mut line_current = styler.get_line(start_pos as SciPosition);
        if line_current > 0 {
            line_current -= 1;
        }
        // Level bookkeeping, brace-based and style-gated: only braces
        // styled OPERATOR count (strings, heredocs and comments are
        // excluded by their styles). Each line's level derives from
        // the PREVIOUS line's stored level word plus its own delta —
        // restart- and window-safe by construction.
        let mut level_current = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut i = styler.line_start(line_current);
        while i < end_pos {
            let line_start_pos = styler.line_start(line_current);
            let line_end_pos = (styler.line_start(line_current + 1) - 1).max(line_start_pos);
            let mut opens = 0i32;
            let mut closes = 0i32;
            let mut visible = false;
            for p in line_start_pos..line_end_pos.min(styler.length()) {
                let b = i32::from(styler.char_at(p));
                if !is_a_space_or_tab(b) && !is_line_end(b) {
                    visible = true;
                }
                if i32::from(styler.style_at(p)) == SCE_HCL_OPERATOR {
                    if b == i32::from(b'{') {
                        opens += 1;
                    } else if b == i32::from(b'}') {
                        closes += 1;
                    }
                }
            }
            let delta = opens - closes;
            let mut lev = level_current;
            if delta > 0 {
                lev |= SC_FOLDLEVELHEADERFLAG;
            }
            if !visible && fold_compact {
                lev |= SC_FOLDLEVELWHITEFLAG;
            }
            styler.set_level_if_different(line_current, lev);
            line_current += 1;
            level_current = (lev & SC_FOLDLEVELNUMBERMASK) + delta;
            level_current = level_current.clamp(SC_FOLDLEVELBASE, SC_FOLDLEVELNUMBERMASK);
            i = line_end_pos + 1;
        }
        styler.flush();
    }

    fn get_name(&mut self) -> String {
        "hcl".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_HCL
    }
}

/// Module descriptor for the `hcl` lexer.
pub static LM_HCL: LexerModule = LexerModule {
    language: SCLEX_HCL,
    language_name: "hcl",
    word_list_descriptions: Some(&HCL_WORD_LISTS),
    lex_classes: HCL_LEXICAL_CLASSES,
    factory: || Box::new(LexerHcl::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDocument;

    /// Style (and fold) the document whole-file with `fold=1`.
    fn styled_doc(text: &[u8]) -> TestDocument {
        let mut lexer = LM_HCL.create();
        lexer.property_set("fold", b"1");
        let mut doc = TestDocument::new();
        doc.set(text);
        lexer.lex(0, doc.length(), 0, &mut doc);
        lexer.fold(0, doc.length(), 0, &mut doc);
        doc
    }

    fn styles_of(text: &[u8]) -> Vec<u8> {
        styled_doc(text).styles_text().to_vec()
    }

    /// Byte index of the first occurrence of `needle` in `haystack`.
    fn at(haystack: &[u8], needle: &[u8]) -> usize {
        haystack
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap_or_else(|| panic!("{:?} not found", needle))
    }

    /// The whole file styled line by line (fresh document, style
    /// seeded from the byte before each line) must equal the
    /// whole-file run — the campaign's per-line restart protocol.
    fn per_line_styles(text: &[u8]) -> Vec<u8> {
        let mut lexer = LM_HCL.create();
        lexer.property_set("fold", b"1");
        let mut doc = TestDocument::new();
        doc.set(text);
        let lines = doc.line_from_position(doc.length());
        let mut start_line: isize = 0;
        for line in 0..=lines {
            let end_line = doc.line_start(line + 1);
            let mut style_start = 0;
            if start_line > 0 {
                style_start = i32::from(doc.style_at(start_line - 1));
            }
            lexer.lex(
                start_line as usize,
                end_line - start_line,
                style_start,
                &mut doc,
            );
            lexer.fold(
                start_line as usize,
                end_line - start_line,
                style_start,
                &mut doc,
            );
            start_line = end_line;
        }
        doc.styles_text().to_vec()
    }

    #[test]
    fn blocks_identifiers_values() {
        let text = b"resource \"aws_instance\" \"web\" {\n  ami = \"ami-123\"\n  count = 2\n  enabled = true\n  tags = {\n    Name = \"web\"\n  }\n}\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"resource")], SCE_HCL_BLOCK as u8);
        assert_eq!(s[at(text, b"aws_instance") - 1], SCE_HCL_STRING as u8);
        assert_eq!(s[at(text, b"ami")], SCE_HCL_IDENTIFIER as u8);
        // `=` and `{` are operators.
        assert_eq!(s[at(text, b"= \"ami")], SCE_HCL_OPERATOR as u8);
        assert_eq!(s[at(text, b"2\n")], SCE_HCL_NUMBER as u8);
        assert_eq!(s[at(text, b"true")], SCE_HCL_KEYWORD as u8);
        // `tags` is an attribute, not a block type: statement position
        // requires line start or a preceding `{`/`}`.
        assert_eq!(s[at(text, b"tags")], SCE_HCL_IDENTIFIER as u8);
        // Nested `Name` after `{`: statement position, but not in the
        // block-type list, so identifier.
        assert_eq!(s[at(text, b"Name")], SCE_HCL_IDENTIFIER as u8);
        // Closing braces are operators.
        assert_eq!(
            s[text.iter().rposition(|&b| b == b'}').expect("}")],
            SCE_HCL_OPERATOR as u8
        );
    }

    #[test]
    fn comments_line_and_block() {
        let text = b"# line comment\n// also a line comment\n/* block\ncomment */ x = 1\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_HCL_COMMENT as u8);
        assert_eq!(s[at(text, b"//")], SCE_HCL_COMMENT as u8);
        let block = at(text, b"/*");
        assert_eq!(s[block], SCE_HCL_COMMENT as u8);
        assert_eq!(s[at(text, b"comment")], SCE_HCL_COMMENT as u8);
        assert_eq!(s[at(text, b"*/") + 1], SCE_HCL_COMMENT as u8);
        assert_eq!(s[at(text, b"x =")], SCE_HCL_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"1\n")], SCE_HCL_NUMBER as u8);
    }

    #[test]
    fn strings_and_interpolation() {
        let text = b"a = \"hello ${var.name} end\\\"quote\"\n";
        let s = styles_of(text);
        let q = at(text, b"\"hello");
        assert_eq!(s[q], SCE_HCL_STRING as u8);
        assert_eq!(s[q + 6], SCE_HCL_STRING as u8); // space inside
        let interp = at(text, b"${var");
        assert_eq!(s[interp], SCE_HCL_INTERPOLATION as u8);
        assert_eq!(s[interp + 9], SCE_HCL_INTERPOLATION as u8); // }
        // Back in the string after the interpolation.
        assert_eq!(s[interp + 11], SCE_HCL_STRING as u8);
        // The escaped quote stays string, and the real closing quote
        // is the last one.
        let closing = text.iter().rposition(|&b| b == b'"').expect("close");
        assert_eq!(s[closing], SCE_HCL_STRING as u8);
        assert_eq!(s[closing + 1], SCE_HCL_DEFAULT as u8);
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        let text = b"a = \"unterminated\nb = 1\n";
        let s = styles_of(text);
        // The string styles through the line's last content byte...
        assert_eq!(s[at(text, b"unterminated") + 11], SCE_HCL_STRING as u8);
        // ...the newline is DEFAULT (the restart-clean discipline),
        // and the next line lexes fresh.
        assert_eq!(s[at(text, b"unterminated") + 12], SCE_HCL_DEFAULT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_HCL_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"1\n")], SCE_HCL_NUMBER as u8);
    }

    #[test]
    fn heredoc_styling_and_restart() {
        let text = b"user_data = <<EOT\nline one ${var.x}\nEOT\nnext = 2\n";
        let doc = styled_doc(text);
        let s = doc.styles_text().to_vec();
        // The opener token `<<EOT` is OPERATOR.
        assert_eq!(s[at(text, b"<<EOT")], SCE_HCL_OPERATOR as u8);
        assert_eq!(s[at(text, b"<<EOT") + 4], SCE_HCL_OPERATOR as u8);
        // The opener line's newline is heredoc: the restart init style.
        assert_eq!(s[at(text, b"<<EOT") + 5], SCE_HCL_HEREDOC as u8);
        // Body line heredoc, interpolation styled inside it.
        assert_eq!(s[at(text, b"line one")], SCE_HCL_HEREDOC as u8);
        assert_eq!(s[at(text, b"${var.x")], SCE_HCL_INTERPOLATION as u8);
        // The terminator line heredoc, then fresh code.
        assert_eq!(s[at(text, b"EOT\nnext")], SCE_HCL_HEREDOC as u8);
        assert_eq!(s[at(text, b"next")], SCE_HCL_IDENTIFIER as u8);
        // Per-line restart reproduces the whole-file run.
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn dashed_heredoc_trims_terminator() {
        let text = b"x = <<-EOF\n  indented body\n  EOF\ny = 3\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"indented")], SCE_HCL_HEREDOC as u8);
        // The indented `  EOF` terminates the dashed form.
        assert_eq!(s[at(text, b"  EOF\ny") + 2], SCE_HCL_HEREDOC as u8);
        assert_eq!(s[at(text, b"y =")], SCE_HCL_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn unterminated_heredoc_covers_document() {
        let text = b"x = <<EOF\nbody\nno terminator";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"body")], SCE_HCL_HEREDOC as u8);
        assert_eq!(s[at(text, b"terminator")], SCE_HCL_HEREDOC as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn block_comment_restart() {
        let text = b"/* open\nstill comment\n*/ code = 1\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"still")], SCE_HCL_COMMENT as u8);
        assert_eq!(s[at(text, b"code")], SCE_HCL_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn per_line_restart_convergence() {
        // A mixed document: blocks, comments, strings, heredoc,
        // numbers — the restart battery on one page.
        let text = b"# top comment\nterraform {\n  required_version = \"~> 1.5\"\n}\n\nresource \"null_resource\" \"x\" {\n  triggers = {\n    v = 42\n  }\n  /* multi\n     line */\n  script = <<EOT\necho ${var.name}\nEOT\n  flag = false\n}\n";
        let whole = styles_of(text);
        assert_eq!(per_line_styles(text), whole);
        // And the CRLF twin styles identically (LF bytes aside).
        let mut crlf = Vec::new();
        for &b in text {
            if b == b'\n' {
                crlf.push(b'\r');
            }
            crlf.push(b);
        }
        let crlf_styles = styles_of(&crlf);
        let mut lf_positions = 0usize;
        let mut ci = 0usize;
        for (pos, &b) in text.iter().enumerate() {
            while crlf[ci] == b'\r' {
                ci += 1;
            }
            assert_eq!(
                crlf_styles[ci], whole[pos],
                "style mismatch at twin byte {ci} (orig {pos})"
            );
            ci += 1;
            lf_positions += usize::from(b == b'\n');
        }
        assert_eq!(lf_positions, 16);
    }

    #[test]
    fn brace_folding() {
        let text = b"resource \"x\" \"y\" {\n  a = 1\n  inner {\n    b = 2\n  }\n  c = 3\n}\nvariable \"z\" {\n  default = 1\n}\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
        // Line 0 opens the resource block: header at base.
        assert_eq!(levels[0], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        // Body at base+1; line 2 opens inner: header at base+1.
        assert_eq!(levels[1], SC_FOLDLEVELBASE + 1);
        assert_eq!(levels[2], (SC_FOLDLEVELBASE + 1) | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[3], SC_FOLDLEVELBASE + 2);
        // Line 4 `}` closes inner: it sits at base+1... the Scintilla
        // convention keeps the closing line at the inner level and
        // contracts after it.
        assert_eq!(levels[4], SC_FOLDLEVELBASE + 2);
        assert_eq!(levels[5], SC_FOLDLEVELBASE + 1);
        // Line 6 `}` closes the block.
        assert_eq!(levels[6], SC_FOLDLEVELBASE + 1);
        // Line 7 opens the variable block at base again.
        assert_eq!(levels[7], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[8], SC_FOLDLEVELBASE + 1);
    }

    #[test]
    fn braces_in_strings_do_not_fold() {
        let text = b"a = \"{{{ not a fold\"\nb = 1\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
        assert_eq!(levels[0] & SC_FOLDLEVELNUMBERMASK, SC_FOLDLEVELBASE);
        assert_eq!(levels[1] & SC_FOLDLEVELNUMBERMASK, SC_FOLDLEVELBASE);
        assert_eq!(levels[0] & SC_FOLDLEVELHEADERFLAG, 0);
    }

    #[test]
    fn word_list_override() {
        let text = b"custom_block \"a\" {\n}\n";
        let mut lexer = LM_HCL.create();
        lexer.word_list_set(0, b"custom_block");
        let mut doc = TestDocument::new();
        doc.set(text);
        lexer.lex(0, doc.length(), 0, &mut doc);
        let s = doc.styles_text().to_vec();
        assert_eq!(s[at(text, b"custom_block")], SCE_HCL_BLOCK as u8);
        // The defaults are gone once slot 0 is overridden.
        let mut lexer2 = LM_HCL.create();
        lexer2.word_list_set(0, b"custom_block");
        let mut doc2 = TestDocument::new();
        doc2.set(b"resource \"a\" {\n}\n");
        lexer2.lex(0, doc2.length(), 0, &mut doc2);
        let s2 = doc2.styles_text().to_vec();
        assert_eq!(s2[0], SCE_HCL_IDENTIFIER as u8);
    }
}
