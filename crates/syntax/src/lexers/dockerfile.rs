//! First-party `dockerfile` lexer — Phase 5, beyond the reference
//! catalogue (behind the `extended` feature).
//!
//! There is no Lexilla `dockerfile` module, so this implementation IS
//! the specification; the evidence bar is the one the roadmap sets for
//! first-party lexers: hand-verified fixtures (whole document,
//! per-line restart, CRLF/LF — `tests/dockerfile.rs` and the
//! differential manifest), folding, metadata, a throughput case and
//! per-lexer docs. The design choices and their reasons:
//!
//! - **Instructions** are recognised only at the start of a *logical*
//!   line (first token, after optional whitespace), case-insensitively,
//!   against word list 0 — matching Docker's own parser, where a word
//!   is an instruction only in that position. A `#` likewise starts a
//!   comment only there; mid-value `#` is literal, exactly as Docker
//!   strips comments only between instructions.
//! - **Line continuations**: an odd run of `\` bytes directly before
//!   the line end joins the next physical line into the current
//!   logical one (an even run is an escaped backslash, no
//!   continuation). Continuation lines can therefore not start
//!   instructions or comments. The rule is derived from the document
//!   bytes alone, so a restart reconstructs it without cross-line
//!   state.
//! - **Strings** are single-line (`"..."` with `\"` escapes, `'...'`
//!   closing at the next `'`): an unterminated quote styles to the
//!   line end, never into the next line — so no string ever spans a
//!   restart boundary.
//! - **Variables** (`$name`, `${name}`, `${name:-default}`,
//!   `${name:+alt}`) are styled inside values.
//! - **Heredocs** (`RUN <<EOF ... EOF`, with the `<<-` dash form):
//!   content lines through the terminator line are styled heredoc.
//!   This is the one construct spanning lines, and it is restart-safe
//!   by construction: a restart inside a heredoc reconstructs the
//!   delimiter by scanning back over already-styled lines to the
//!   opener line (the first line going back whose first byte is not
//!   heredoc-styled), then verifies forward that the restart position
//!   lies at or before the terminator — styling stays a pure function
//!   of (document, styles, position), the campaign's invariant.
//! - **Folding** is stage-based: every `FROM` line is a fold header at
//!   the base level whose children run to the next `FROM` (one stage =
//!   one image step group). Each line's level derives from its own
//!   content plus the previous line's stored level word — no
//!   cross-line fold state, so whole-file, per-line restart and
//!   sliding-window folds agree by construction. `fold.compact`
//!   (default on) flags blank lines.
//!
//! Structure parity note: like `bib`, this module defines behaviour
//! first-party rather than porting a reference; it is written in the
//! crate's house style rather than mirroring a C++ original.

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

/// Word-list slots (`DockerfileWordLists`).
const DOCKERFILE_WORD_LISTS: [&str; 2] = ["Instructions", "Parameters"];

/// Lexical classes (`dockerfileLexicalStyles`).
const DOCKERFILE_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: SCE_DOCKERFILE_DEFAULT,
        name: "SCE_DOCKERFILE_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_COMMENT,
        name: "SCE_DOCKERFILE_COMMENT",
        tags: "comment",
        description: "Comment",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_INSTRUCTION,
        name: "SCE_DOCKERFILE_INSTRUCTION",
        tags: "keyword",
        description: "Build instruction",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_PARAMETER,
        name: "SCE_DOCKERFILE_PARAMETER",
        tags: "parameter",
        description: "Parameter: AS stage alias, --flag or heredoc opener",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_VARIABLE,
        name: "SCE_DOCKERFILE_VARIABLE",
        tags: "variable",
        description: "Variable substitution",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_STRING,
        name: "SCE_DOCKERFILE_STRING",
        tags: "string",
        description: "Quoted string",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_NUMBER,
        name: "SCE_DOCKERFILE_NUMBER",
        tags: "number",
        description: "Number",
    },
    LexicalClass {
        value: SCE_DOCKERFILE_HEREDOC,
        name: "SCE_DOCKERFILE_HEREDOC",
        tags: "string heredoc",
        description: "Heredoc content",
    },
];

/// The default instruction set — every instruction Docker documents
/// for its classic builder, plus the deprecated `MAINTAINER` still
/// present in real-world files. A host can override or extend the set
/// through word list 0 (case-insensitive).
const DEFAULT_INSTRUCTIONS: &[u8] = b"\
    add arg cmd copy entrypoint env expose from healthcheck label maintainer \
    onbuild run shell stopsignal user volume workdir";

/// The default parameter set: the `AS` stage alias of `FROM ... AS ...`.
const DEFAULT_PARAMETERS: &[u8] = b"as";

fn is_word_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'-')
}

fn is_variable_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

fn is_number_char(ch: i32) -> bool {
    is_a_digit_in_base(ch, 10) || ch == i32::from(b'.')
}

fn is_parameter_char(ch: i32) -> bool {
    is_alpha_numeric(ch)
        || ch == i32::from(b'-')
        || ch == i32::from(b'_')
        || ch == i32::from(b'=')
        || ch == i32::from(b'.')
}

fn is_line_end(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
}

/// Whether the line starting at `line_start` continues the previous
/// one: walk back over the terminator bytes to the previous line's
/// last content byte and apply the odd-trailing-backslash rule (an
/// even run is an escaped backslash, no continuation — Docker's own
/// trailing-backslash continuation semantics).
fn line_is_continuation(styler: &mut LexAccessor<'_>, line_start: SciPosition) -> bool {
    if line_start <= 0 {
        return false;
    }
    let mut p = line_start - 1;
    while p >= 0 && is_line_end(i32::from(styler.char_at(p))) {
        p -= 1;
    }
    if p < 0 {
        return false;
    }
    let mut run = 0;
    while p >= 0 && styler.char_at(p) == b'\\' {
        run += 1;
        p -= 1;
    }
    run % 2 == 1
}

/// Reconstruct the heredoc in effect at `pos`, whose line start is
/// styled heredoc: walk back while the previous line's first byte is
/// heredoc-styled, parse `<<[-]DELIM` off the opener line, then verify
/// forward that `pos` lies at or before the terminator line. Returns
/// the delimiter and the dash form. A pure function of the document
/// bytes and the already-written styles — the restart discipline.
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
        if i32::from(styler.style_at(styler.line_start(line))) == SCE_DOCKERFILE_HEREDOC {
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
    let end = (styler.line_start(opener_line + 1) - 1).max(start);
    let mut i = start;
    while i + 1 < end {
        if styler.char_at(i) == b'<'
            && styler.char_at(i + 1) == b'<'
            && i32::from(styler.char_at(i + 2)) != i32::from(b'<')
            && !is_a_space_or_tab(i32::from(styler.char_at(i + 2)))
            && !is_line_end(i32::from(styler.char_at(i + 2)))
            && (i == start || i32::from(styler.char_at(i - 1)) != i32::from(b'\\'))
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
                let bend = (styler.line_start(body + 1) - 1).max(bstart);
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

/// The `dockerfile` lexer.
pub struct LexerDockerfile {
    instructions: WordList,
    parameters: WordList,
    props: PropSet,
    lex_classes: &'static [LexicalClass],
}

impl Default for LexerDockerfile {
    /// The default configuration: the built-in instruction and
    /// parameter word lists and no properties set.
    fn default() -> Self {
        Self::new()
    }
}

impl LexerDockerfile {
    pub fn new() -> Self {
        let mut instructions = WordList::new(false);
        instructions.set(DEFAULT_INSTRUCTIONS, true);
        let mut parameters = WordList::new(false);
        parameters.set(DEFAULT_PARAMETERS, true);
        Self {
            instructions,
            parameters,
            props: PropSet::new(),
            lex_classes: DOCKERFILE_LEXICAL_CLASSES,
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
        // (delimiter, dashed form, terminator line seen).
        let mut heredoc: Option<(Vec<u8>, bool, bool)> = None;
        if init_style == SCE_DOCKERFILE_HEREDOC {
            let mut styler = LexAccessor::new(doc);
            heredoc = locate_heredoc(&mut styler, start_pos as SciPosition)
                .map(|(delimiter, dashed)| (delimiter, dashed, false));
        }
        let start_state = if init_style == SCE_DOCKERFILE_HEREDOC && heredoc.is_none() {
            // The init style was a terminator line's last byte: not
            // inside a heredoc after all.
            SCE_DOCKERFILE_DEFAULT
        } else {
            init_style
        };
        let mut sc = StyleContext::new(
            start_pos as SciPositionU,
            length_doc,
            start_state,
            LexAccessor::new(doc),
        );
        // Only whitespace seen on the current line so far (the
        // instruction/comment position); whether the current line
        // continues the previous one; the active string quote.
        let mut line_ws_only = true;
        let mut continuation_line = false;
        let mut quote: u8 = 0;

        'outer: while sc.more() {
            let ch = sc.ch;
            let ch_prev = sc.ch_prev;
            match sc.state {
                SCE_DOCKERFILE_COMMENT => {
                    if is_line_end(ch) {
                        sc.set_state(SCE_DOCKERFILE_DEFAULT);
                    }
                }
                SCE_DOCKERFILE_STRING => {
                    if ch == i32::from(quote)
                        && (quote == b'\'' || (quote == b'"' && ch_prev != i32::from(b'\\')))
                    {
                        // Forward past the closing quote, then flip:
                        // the quote itself is painted STRING.
                        quote = 0;
                        sc.forward_set_state(SCE_DOCKERFILE_DEFAULT);
                        continue 'outer;
                    }
                    if is_line_end(ch) {
                        // Unterminated: styles to the line end; the
                        // newline stays DEFAULT so the next line's
                        // restart sees a clean init style.
                        quote = 0;
                        sc.set_state(SCE_DOCKERFILE_DEFAULT);
                    }
                }
                SCE_DOCKERFILE_HEREDOC => {
                    if sc.at_line_start {
                        let (delimiter, dashed, mut seen) = match heredoc.take() {
                            Some(state) => state,
                            None => {
                                sc.set_state(SCE_DOCKERFILE_DEFAULT);
                                continue 'outer;
                            }
                        };
                        if seen {
                            // The previous line was the terminator: the
                            // heredoc ends at this line start.
                            sc.set_state(SCE_DOCKERFILE_DEFAULT);
                            continue 'outer;
                        }
                        // Is this line the terminator? Trim leading
                        // whitespace for the dashed form and compare
                        // the line content with the delimiter.
                        let line = sc.current_line;
                        let lstart = sc.styler.line_start(line);
                        let lend = (sc.styler.line_start(line + 1) - 1).max(lstart);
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
                    }
                }
                _ => {
                    if sc.at_line_start {
                        line_ws_only = true;
                        continuation_line =
                            line_is_continuation(&mut sc.styler, sc.current_pos as SciPosition);
                    }
                    if is_line_end(ch) {
                        // The opener line's terminator byte starts the
                        // heredoc: styling it HEREDOC makes every line
                        // start inside the heredoc carry the heredoc
                        // init style, so a restart reconstructs it.
                        if heredoc.is_some() {
                            sc.set_state(SCE_DOCKERFILE_HEREDOC);
                        }
                    } else if is_a_space_or_tab(ch) {
                        // Line boundaries and white space stay DEFAULT.
                    } else if ch == i32::from(b'#') && line_ws_only && !continuation_line {
                        sc.set_state(SCE_DOCKERFILE_COMMENT);
                    } else if ch == i32::from(b'"') || ch == i32::from(b'\'') {
                        quote = ch as u8;
                        sc.set_state(SCE_DOCKERFILE_STRING);
                    } else if ch == i32::from(b'$') {
                        // Variable: `$name` or `${...}` (the braces
                        // close at the first `}`; both `:-`/`:+`
                        // default forms are just content here).
                        let mut n = 1;
                        if sc.ch_next == i32::from(b'{') {
                            n = 2;
                            loop {
                                let c = i32::from(sc.get_relative_char(n, b'\n'));
                                if c == 0 || is_line_end(c) || (c == i32::from(b'}') && n > 1) {
                                    if c == i32::from(b'}') {
                                        n += 1;
                                    }
                                    break;
                                }
                                n += 1;
                            }
                        } else {
                            while is_variable_char(i32::from(sc.get_relative_char(n, b' '))) {
                                n += 1;
                            }
                        }
                        sc.set_state(SCE_DOCKERFILE_VARIABLE);
                        sc.forward_by(n);
                        sc.set_state(SCE_DOCKERFILE_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'-')
                        && sc.ch_next == i32::from(b'-')
                        && !is_parameter_char(ch_prev)
                    {
                        // `--flag[=value]`.
                        let mut n = 2;
                        while is_parameter_char(i32::from(sc.get_relative_char(n, b' '))) {
                            n += 1;
                        }
                        sc.set_state(SCE_DOCKERFILE_PARAMETER);
                        sc.forward_by(n);
                        sc.set_state(SCE_DOCKERFILE_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'<')
                        && sc.ch_next == i32::from(b'<')
                        && is_word_char(i32::from(sc.get_relative_char(2, b' ')))
                        && ch_prev != i32::from(b'<')
                    {
                        // Heredoc opener `<<[-]DELIM` (a preceding `<`
                        // makes it `<<<`, not a heredoc).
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
                        let n = prefix + chars;
                        line_ws_only = false;
                        if delim.is_empty() {
                            sc.set_state(SCE_DOCKERFILE_PARAMETER);
                            sc.forward_by(2);
                            sc.set_state(SCE_DOCKERFILE_DEFAULT);
                            continue 'outer;
                        }
                        heredoc = Some((delim, dashed, false));
                        sc.set_state(SCE_DOCKERFILE_PARAMETER);
                        sc.forward_by(n);
                        sc.set_state(SCE_DOCKERFILE_DEFAULT);
                        continue 'outer;
                    } else if is_number_char(ch)
                        && !is_alpha_numeric(ch_prev)
                        && ch_prev != i32::from(b'.')
                    {
                        // A numeric-leading token: digits and dots.
                        let mut n = 0;
                        let mut has_digit = false;
                        loop {
                            let c = sc.get_relative_char(n, b' ');
                            if !is_number_char(i32::from(c)) {
                                break;
                            }
                            if c.is_ascii_digit() {
                                has_digit = true;
                            }
                            n += 1;
                        }
                        line_ws_only = false;
                        if has_digit {
                            sc.set_state(SCE_DOCKERFILE_NUMBER);
                            sc.forward_by(n);
                            sc.set_state(SCE_DOCKERFILE_DEFAULT);
                            continue 'outer;
                        }
                    } else if is_word_char(ch) && !is_word_char(ch_prev) {
                        // A word token: instruction candidate at the
                        // first token of a logical line, else a
                        // parameter ("AS") or a plain value.
                        let mut word = Vec::new();
                        let mut n = 0;
                        while is_word_char(i32::from(sc.get_relative_char(n, b' '))) {
                            word.push(sc.get_relative_char(n, b' ').to_ascii_lowercase());
                            n += 1;
                        }
                        line_ws_only = false;
                        if !continuation_line
                            && self.instructions.in_list(&word)
                            && line_is_first_token(&mut sc.styler, sc.current_pos as SciPosition)
                        {
                            sc.set_state(SCE_DOCKERFILE_INSTRUCTION);
                            sc.forward_by(n);
                            sc.set_state(SCE_DOCKERFILE_DEFAULT);
                            continue 'outer;
                        }
                        if self.parameters.in_list(&word) {
                            sc.set_state(SCE_DOCKERFILE_PARAMETER);
                            sc.forward_by(n);
                            sc.set_state(SCE_DOCKERFILE_DEFAULT);
                            continue 'outer;
                        }
                        // Plain word: styled DEFAULT; walk its bytes.
                    } else {
                        line_ws_only = false;
                    }
                }
            }
            sc.forward();
        }
        sc.complete();
    }
}

/// Whether the token at `pos` is the first non-whitespace token of
/// its physical line (the instruction position).
fn line_is_first_token(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let line_start = styler.line_start(styler.get_line(pos));
    (line_start..pos).all(|p| is_a_space_or_tab(i32::from(styler.char_at(p))))
}

impl Lexer5 for LexerDockerfile {
    fn property_names(&mut self) -> String {
        "fold\nfold.compact\n".to_string()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, name: &str) -> String {
        match name {
            "fold" => "Set this property to 0 to disable stage folding.".to_string(),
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
        // list descriptions array (and the metadata) carry. Both lists
        // match case-insensitively; slot 0 is the overridable
        // instruction set (the built-in default covers every classic
        // builder instruction plus the deprecated MAINTAINER), slot 1
        // the parameters such as the AS stage alias.
        let mut out = String::new();
        for desc in DOCKERFILE_WORD_LISTS {
            out.push_str(desc);
            out.push('\n');
        }
        out
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let slot = match n {
            0 => Some(&mut self.instructions),
            1 => Some(&mut self.parameters),
            _ => None,
        };
        match slot {
            Some(list) => {
                if list.set(wl, true) {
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
        // Level bookkeeping: a FROM line writes base|header with the
        // next level base+1; every other line carries the previous
        // line's next level. All derivable per line: restart-safe.
        let mut level_current = styler.level_at(line_current) & SC_FOLDLEVELNUMBERMASK;
        let mut i = styler.line_start(line_current);
        while i < end_pos {
            let line_start_pos = styler.line_start(line_current);
            let line_end_pos = (styler.line_start(line_current + 1) - 1).max(line_start_pos);
            let mut j = line_start_pos;
            while j < line_end_pos && is_a_space_or_tab(i32::from(styler.char_at(j))) {
                j += 1;
            }
            let word_start = j;
            while j < line_end_pos && is_word_char(i32::from(styler.char_at(j))) {
                j += 1;
            }
            let word: Vec<u8> = (word_start..j)
                .map(|p| styler.char_at(p).to_ascii_lowercase())
                .collect();
            // A stage fold header: the line's first token is styled as
            // an INSTRUCTION and reads `from` (styles make comments,
            // heredocs and continuation lines ineligible by
            // construction).
            let is_from = word == b"from"
                && word_start < line_end_pos
                && i32::from(styler.style_at(word_start)) == SCE_DOCKERFILE_INSTRUCTION;
            let mut visible = false;
            for p in line_start_pos..line_end_pos.min(styler.length()) {
                let b = styler.char_at(p);
                if !is_a_space_or_tab(i32::from(b)) && !is_line_end(i32::from(b)) {
                    visible = true;
                    break;
                }
            }
            let mut lev = level_current;
            if is_from {
                lev = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
            }
            if !visible && fold_compact {
                lev |= SC_FOLDLEVELWHITEFLAG;
            }
            styler.set_level_if_different(line_current, lev);
            line_current += 1;
            // A FROM line's children are one level deep; anything
            // else carries the current level to the next line.
            level_current = (lev & SC_FOLDLEVELNUMBERMASK) + if is_from { 1 } else { 0 };
            level_current = level_current.clamp(SC_FOLDLEVELBASE, SC_FOLDLEVELNUMBERMASK);
            i = line_end_pos + 1;
        }
        styler.flush();
    }

    fn get_name(&mut self) -> String {
        "dockerfile".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_DOCKERFILE
    }
}

/// Module descriptor for the `dockerfile` lexer.
pub static LM_DOCKERFILE: LexerModule = LexerModule {
    language: SCLEX_DOCKERFILE,
    language_name: "dockerfile",
    word_list_descriptions: Some(&DOCKERFILE_WORD_LISTS),
    lex_classes: DOCKERFILE_LEXICAL_CLASSES,
    factory: || Box::new(LexerDockerfile::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDocument;

    /// Style (and fold) the document whole-file with `fold=1`.
    fn styled_doc(text: &[u8]) -> TestDocument {
        let mut lexer = LM_DOCKERFILE.create();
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

    #[test]
    fn instructions_comments_and_values() {
        // FROM, AS, comments at line start but not mid-value.
        let text = b"# comment\nFROM alpine:3.19 AS base\nRUN echo hi # not comment\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_DOCKERFILE_COMMENT as u8);
        assert_eq!(s[at(text, b"FROM")], SCE_DOCKERFILE_INSTRUCTION as u8);
        assert_eq!(s[at(text, b"3.19")], SCE_DOCKERFILE_NUMBER as u8);
        assert_eq!(s[at(text, b"3.19") + 3], SCE_DOCKERFILE_NUMBER as u8);
        assert_eq!(s[at(text, b"AS ")], SCE_DOCKERFILE_PARAMETER as u8);
        // `#` mid-value is literal: not a comment.
        assert_eq!(s[at(text, b"# not")], SCE_DOCKERFILE_DEFAULT as u8);
        // A word later in the value line is not an instruction.
        assert_eq!(s[at(text, b"echo")], SCE_DOCKERFILE_DEFAULT as u8);
    }

    #[test]
    fn strings_and_variables() {
        let text = b"ENV a=\"x\\\"y\" b=$HOME c=${V:-x}\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_DOCKERFILE_INSTRUCTION as u8);
        // The double-quoted string from the opening quote.
        let q = at(text, b"=\"");
        assert_eq!(s[q + 1], SCE_DOCKERFILE_STRING as u8);
        // The whole construct stays one string (the escaped quote too).
        let closing = text.iter().rposition(|&b| b == b'"').expect("close");
        assert_eq!(s[closing], SCE_DOCKERFILE_STRING as u8);
        assert_eq!(s[closing + 1], SCE_DOCKERFILE_DEFAULT as u8); // b
        // `$HOME` styles as one variable run.
        let dollar = at(text, b"$HOME");
        assert_eq!(s[dollar], SCE_DOCKERFILE_VARIABLE as u8);
        assert_eq!(s[dollar + 4], SCE_DOCKERFILE_VARIABLE as u8); // E
        assert_eq!(s[dollar + 5], SCE_DOCKERFILE_DEFAULT as u8); // space
        // `${V:-x}` styles from the dollar through the brace.
        let brace = at(text, b"${V");
        assert_eq!(s[brace], SCE_DOCKERFILE_VARIABLE as u8); // $
        assert_eq!(s[brace + 5], SCE_DOCKERFILE_VARIABLE as u8); // x
        assert_eq!(s[brace + 6], SCE_DOCKERFILE_VARIABLE as u8); // }
    }

    #[test]
    fn continuation_and_numbers_and_flags() {
        let text = b"RUN echo 1.5 --chmod=755 \\\n  next\nCOPY a b\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_DOCKERFILE_INSTRUCTION as u8);
        let one = at(text, b"1.5");
        assert_eq!(s[one], SCE_DOCKERFILE_NUMBER as u8);
        assert_eq!(s[one + 2], SCE_DOCKERFILE_NUMBER as u8);
        assert_eq!(s[one + 3], SCE_DOCKERFILE_DEFAULT as u8); // space after
        let dashes = at(text, b"--chmod");
        assert_eq!(s[dashes], SCE_DOCKERFILE_PARAMETER as u8);
        assert_eq!(s[dashes + 9], SCE_DOCKERFILE_PARAMETER as u8); // 5
        // `next` on the continuation line is a plain value, NOT an
        // instruction, and COPY after a non-continued line is one.
        assert_eq!(s[at(text, b"next")], SCE_DOCKERFILE_DEFAULT as u8);
        assert_eq!(s[at(text, b"COPY")], SCE_DOCKERFILE_INSTRUCTION as u8);
    }

    #[test]
    fn heredoc_styling_and_restart() {
        let text = b"RUN <<EOF\napt-get update\nEOF\nCOPY x y\n";
        let doc = styled_doc(text);
        let s = doc.styles_text().to_vec();
        // `<<EOF` parameter bytes.
        assert_eq!(s[at(text, b"<<EOF")], SCE_DOCKERFILE_PARAMETER as u8);
        assert_eq!(s[at(text, b"<<EOF") + 4], SCE_DOCKERFILE_PARAMETER as u8);
        // The opener line's newline is heredoc: the restart init style.
        assert_eq!(s[at(text, b"<<EOF") + 5], SCE_DOCKERFILE_HEREDOC as u8);
        // Body line and the terminator line heredoc.
        assert_eq!(s[at(text, b"apt-get")], SCE_DOCKERFILE_HEREDOC as u8);
        assert_eq!(s[at(text, b"EOF\nCOPY")], SCE_DOCKERFILE_HEREDOC as u8);
        // After the terminator: back to instructions.
        assert_eq!(s[at(text, b"COPY")], SCE_DOCKERFILE_INSTRUCTION as u8);

        // Per-line restart converges (the campaign protocol).
        let mut lexer = LM_DOCKERFILE.create();
        lexer.property_set("fold", b"1");
        let mut doc2 = TestDocument::new();
        doc2.set(text);
        let lines = doc2.line_from_position(doc2.length());
        let mut start_line: isize = 0;
        for line in 0..=lines {
            let end_line = doc2.line_start(line + 1);
            let mut style_start = 0;
            if start_line > 0 {
                style_start = i32::from(doc2.style_at(start_line - 1));
            }
            lexer.lex(
                start_line as usize,
                end_line - start_line,
                style_start,
                &mut doc2,
            );
            start_line = end_line;
        }
        assert_eq!(doc2.styles_text(), s);
    }

    #[test]
    fn stage_folding() {
        let text = b"FROM a AS one\nRUN a\nFROM b AS two\nCOPY x y\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.line_from_position(doc.length()))
            .map(|l| doc.get_level(l))
            .collect();
        assert_eq!(levels[0], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[1], (SC_FOLDLEVELBASE + 1));
        assert_eq!(levels[2], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[3], (SC_FOLDLEVELBASE + 1));
    }

    /// The roadmap's benchmark-case bar for first-party lexers: a
    /// throughput floor on a generated multi-stage document. Release
    /// builds only (debug is an order of magnitude slower by design).
    #[test]
    fn throughput_floor() {
        if cfg!(debug_assertions) {
            return;
        }
        let mut big = Vec::new();
        for stage in 0..40 {
            big.extend_from_slice(format!("FROM image:{stage} AS s{stage}\n").as_bytes());
            for i in 0..60 {
                big.extend_from_slice(
                    format!(
                        "RUN --mount=type=cache,target=/cache apt install pkg{i} \\\n  --version 1.{i}.0 && echo \"$HOME/{i}\"\n"
                    )
                    .as_bytes(),
                );
            }
            big.extend_from_slice(b"COPY <<EOF /etc/motd\nstage content\nEOF\n");
        }
        let mut lexer = LM_DOCKERFILE.create();
        lexer.property_set("fold", b"1");
        let mut doc = TestDocument::new();
        doc.set(&big);
        let start = std::time::Instant::now();
        lexer.lex(0, doc.length(), 0, &mut doc);
        lexer.fold(0, doc.length(), 0, &mut doc);
        let secs = start.elapsed().as_secs_f64();
        let mbps = big.len() as f64 / secs / 1_000_000.0;
        eprintln!(
            "dockerfile throughput: {mbps:.1} MB/s over {} bytes",
            big.len()
        );
        assert!(
            mbps >= 20.0,
            "dockerfile throughput regressed: {mbps:.1} MB/s (< 20 MB/s floor)"
        );
    }

    #[test]
    fn blank_line_compact_and_from_in_comment() {
        // A blank line gets the white flag; a `from` word inside a
        // comment is not a fold header.
        let text = b"# from the docs\n\nFROM a\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.line_from_position(doc.length()))
            .map(|l| doc.get_level(l))
            .collect();
        assert_eq!(levels[0] & SC_FOLDLEVELWHITEFLAG, 0); // comment line
        assert_eq!(levels[1] & SC_FOLDLEVELWHITEFLAG, SC_FOLDLEVELWHITEFLAG);
        assert_eq!(levels[2], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
    }
}
