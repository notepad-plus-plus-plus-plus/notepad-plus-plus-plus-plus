//! Lexer for Modula-2/3.
//!
//! Port of Lexilla's `lexers/LexModula.cxx` (by Dariusz "DKnoto" Knociński):
//! six word lists (keywords, reserved words, operators, pragma keywords,
//! escape codes and doxygen keys), `(* *)` and `(**` doxygen comments with
//! `@key` doxygen words, `<* *>` pragmas with `KEYWORD` pragma keys, mixed
//! case identifiers kept in the default style, decimal/base-`N`-`_` based
//! numbers, floats with exponents, strings and character literals with octal
//! and listed escape codes (`SCE_MODULA_STRSPEC`/`SCE_MODULA_CHARSPEC`) and
//! the `SCE_MODULA_BADSTR` error style, plus keyword-driven folding with the
//! `END <ident> ;`/`END <ident> .` procedure-termination scan-back. The
//! reference registers a plain colouriser/folder pair through `LexerSimple`,
//! so folding is gated on the `fold` property. The based-number `BADSTR` state
//! changes are zero-length no-ops in the reference (the state is replaced
//! before any character is consumed) — ported faithfully.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::character_set::{
    is_a_digit, is_a_space, is_alpha_numeric, is_lower_case, is_upper_case, is_upper_or_lower_case,
};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

/// Word list descriptors (`modulaWordListDesc`, typos included).
const MODULA_WORD_LISTS: &[&str] = &[
    "Keywords",
    "ReservedKeywords",
    "Operators",
    "PragmaKeyswords",
    "EscapeCodes",
    "DoxygeneKeywords",
];

/// LexerBase accepts `KEYWORDSET_MAX + 1` word list slots; the colouriser
/// reads the first six.
const NUM_MODULA_WORD_LISTS: usize = 9;

/// Size of the reference scan buffer.
const BUFLEN: usize = 128;

/// `IsDigitOfBase`.
fn is_digit_of_base(ch: i32, base: u32) -> bool {
    if !(i32::from(b'0')..=i32::from(b'f')).contains(&ch) {
        return false;
    }
    if base <= 10 {
        if ch >= i32::from(b'0') + base as i32 {
            return false;
        }
    } else if ch > i32::from(b'9') {
        let nb = base as i32 - 10;
        if !(i32::from(b'A')..i32::from(b'A') + nb).contains(&ch)
            && !(i32::from(b'a')..i32::from(b'a') + nb).contains(&ch)
        {
            return false;
        }
    }
    true
}

/// `IsOperator` — one- or two-character operator match against the operator
/// word list; returns the operator length or 0.
fn is_operator(sc: &StyleContext<'_>, op: &WordList) -> u32 {
    let s0 = sc.ch as u8;
    let s1 = sc.ch_next as u8;
    for i in 0..op.len() {
        let word = op.word_at(i);
        if word.len() == 2 && s0 == word[0] && s1 == word[1] {
            return 2;
        }
    }
    for i in 0..op.len() {
        let word = op.word_at(i);
        if word.len() == 1 && s0 == word[0] {
            return 1;
        }
    }
    0
}

/// `IsEOL`.
fn is_eol(styler: &mut LexAccessor<'_>, cur_pos: SciPosition) -> bool {
    let ch = styler.safe_get_char_at(cur_pos, b' ');
    (ch == b'\r' && styler.safe_get_char_at(cur_pos + 1, b' ') == b'\n')
        || (ch == b'\n' && styler.safe_get_char_at(cur_pos - 1, b' ') != b'\r')
}

/// `checkStatement` — match `stt` at `curPos`; when `space_after` a space must
/// follow. On success `curPos` advances onto the last character of `stt`.
fn check_statement(
    styler: &mut LexAccessor<'_>,
    cur_pos: &mut SciPosition,
    stt: &[u8],
    space_after: bool,
) -> bool {
    let len = stt.len() as i32;
    for i in 0..len {
        if styler.safe_get_char_at(*cur_pos + i as SciPosition, b' ') != stt[i as usize] {
            return false;
        }
    }
    if space_after
        && !is_a_space(i32::from(
            styler.safe_get_char_at(*cur_pos + len as SciPosition, b' '),
        ))
    {
        return false;
    }
    *cur_pos += (len - 1) as SciPosition;
    true
}

/// `checkEndSemicolon` — match `END` followed by blanks and `;`.
fn check_end_semicolon(
    styler: &mut LexAccessor<'_>,
    cur_pos: &mut SciPosition,
    end_pos: SciPosition,
) -> bool {
    let stt: &[u8] = b"END";
    let len = stt.len() as i32;
    for i in 0..len {
        if styler.safe_get_char_at(*cur_pos + i as SciPosition, b' ') != stt[i as usize] {
            return false;
        }
    }
    let mut i = len;
    while is_a_space(i32::from(
        styler.safe_get_char_at(*cur_pos + i as SciPosition, b' '),
    )) {
        i += 1;
        if (*cur_pos + i as SciPosition) >= end_pos {
            return false;
        }
    }
    if styler.safe_get_char_at(*cur_pos + i as SciPosition, b' ') != b';' {
        return false;
    }
    *cur_pos += (i - 1) as SciPosition;
    true
}

/// `checkKeyIdentOper` — match `stt <ident> etk`.
fn check_key_ident_oper(
    styler: &mut LexAccessor<'_>,
    cur_pos: &mut SciPosition,
    end_pos: SciPosition,
    stt: &[u8],
    etk: u8,
) -> bool {
    let mut new_pos = *cur_pos;
    if !check_statement(styler, &mut new_pos, stt, true) {
        return false;
    }
    new_pos += 1;
    if new_pos >= end_pos {
        return false;
    }
    if !is_a_space(i32::from(styler.safe_get_char_at(new_pos, b' '))) {
        return false;
    }
    new_pos += 1;
    if new_pos >= end_pos {
        return false;
    }
    while is_a_space(i32::from(styler.safe_get_char_at(new_pos, b' '))) {
        new_pos += 1;
        if new_pos >= end_pos {
            return false;
        }
    }
    if !is_upper_or_lower_case(i32::from(styler.safe_get_char_at(new_pos, b' '))) {
        return false;
    }
    new_pos += 1;
    if new_pos >= end_pos {
        return false;
    }
    let mut ch = styler.safe_get_char_at(new_pos, b' ');
    while is_upper_or_lower_case(i32::from(ch)) || is_a_digit(i32::from(ch)) || ch == b'_' {
        new_pos += 1;
        if new_pos >= end_pos {
            return false;
        }
        ch = styler.safe_get_char_at(new_pos, b' ');
    }
    while is_a_space(i32::from(styler.safe_get_char_at(new_pos, b' '))) {
        new_pos += 1;
        if new_pos >= end_pos {
            return false;
        }
    }
    if styler.safe_get_char_at(new_pos, b' ') != etk {
        return false;
    }
    *cur_pos = new_pos;
    true
}

/// `skipWhiteSpaces`.
fn skip_white_spaces(sc: &mut StyleContext<'_>) -> bool {
    while is_a_space(sc.ch) {
        sc.set_state(SCE_MODULA_DEFAULT);
        if sc.more() {
            sc.forward();
        } else {
            return false;
        }
    }
    true
}

/// `atoi` of the base-digit prefix of `buf` (digits followed by NUL).
fn atoi_prefix(buf: &[u8]) -> i32 {
    let digits: Vec<u8> = buf
        .iter()
        .copied()
        .take_while(|&b| b.is_ascii_digit())
        .collect();
    if digits.is_empty() {
        return 0;
    }
    // Saturate like a defensive `atoi`; realistic bases are single digits.
    let mut value: i64 = 0;
    for &d in &digits {
        value = (value * 10 + i64::from(d - b'0')).min(i64::from(i32::MAX));
    }
    value as i32
}

pub struct LexerModula {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerModula {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerModula {
    pub fn new() -> Self {
        Self {
            keywords: (0..NUM_MODULA_WORD_LISTS)
                .map(|_| WordList::new(false))
                .collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseModulaDoc`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let key_words = &self.keywords[0];
        let reserved_words = &self.keywords[1];
        let operators = &self.keywords[2];
        let pragma_words = &self.keywords[3];
        let escape_codes = &self.keywords[4];
        let doxy_keys = &self.keywords[5];

        let mut buf = [0u8; BUFLEN];

        let mut char_pos: SciPosition = 0;

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            match sc.state {
                SCE_MODULA_DEFAULT => {
                    if !skip_white_spaces(&mut sc) {
                        // The reference breaks out of the switch here; the
                        // trailing Forward still runs.
                    } else if sc.ch == i32::from(b'(') && sc.ch_next == i32::from(b'*') {
                        if sc.get_relative(2, 0) == i32::from(b'*') {
                            sc.set_state(SCE_MODULA_DOXYCOMM);
                            sc.forward();
                        } else {
                            sc.set_state(SCE_MODULA_COMMENT);
                        }
                        sc.forward();
                    } else if is_upper_or_lower_case(sc.ch) {
                        if is_upper_case(sc.ch) && is_upper_case(sc.ch_next) {
                            let mut i = 0;
                            while i < BUFLEN - 1 {
                                buf[i] = sc.get_relative(i as isize, 0) as u8;
                                if !(is_alpha_numeric(i32::from(buf[i])) || buf[i] == b'_') {
                                    break;
                                }
                                i += 1;
                            }
                            let kl = i;
                            // kl can be 0 when `sc.ch` is a decoded
                            // (multi-byte) letter whose RAW byte is not
                            // ASCII — the reference then calls
                            // Forward(0) and spins forever (a genuine
                            // reference hang, verified with
                            // probe_per_line on the campaign's own
                            // `modula:17` document). We advance one
                            // character instead: defined, terminating,
                            // and identical on every input where the
                            // reference terminates.
                            let kl = kl.max(1);

                            if key_words.in_list(&buf[..kl]) {
                                sc.set_state(SCE_MODULA_KEYWORD);
                                sc.forward_by(kl as isize);
                                sc.set_state(SCE_MODULA_DEFAULT);
                                continue;
                            } else if reserved_words.in_list(&buf[..kl]) {
                                sc.set_state(SCE_MODULA_RESERVED);
                                sc.forward_by(kl as isize);
                                sc.set_state(SCE_MODULA_DEFAULT);
                                continue;
                            } else {
                                // check procedure identifier
                                sc.forward_by(kl as isize);
                                continue;
                            }
                        } else {
                            let mut i = 0;
                            while i < BUFLEN - 1 {
                                buf[i] = sc.get_relative(i as isize, 0) as u8;
                                if !is_upper_or_lower_case(i32::from(buf[i]))
                                    && !is_a_digit(i32::from(buf[i]))
                                    && !(buf[i] == b'_')
                                {
                                    break;
                                }
                                i += 1;
                            }
                            let kl = i.max(1); // see the upper-case branch

                            sc.set_state(SCE_MODULA_DEFAULT);
                            sc.forward_by(kl as isize);
                            continue;
                        }
                    } else if is_a_digit(sc.ch) {
                        sc.set_state(SCE_MODULA_NUMBER);
                        continue;
                    } else if sc.ch == i32::from(b'"') {
                        sc.set_state(SCE_MODULA_STRING);
                    } else if sc.ch == i32::from(b'\'') {
                        char_pos = sc.current_pos as SciPosition;
                        sc.set_state(SCE_MODULA_CHAR);
                    } else if sc.ch == i32::from(b'<') && sc.ch_next == i32::from(b'*') {
                        sc.set_state(SCE_MODULA_PRAGMA);
                        sc.forward();
                    } else {
                        let len = is_operator(&sc, operators);
                        if len > 0 {
                            sc.set_state(SCE_MODULA_OPERATOR);
                            sc.forward_by(len as isize);
                            sc.set_state(SCE_MODULA_DEFAULT);
                            continue;
                        } else {
                            // DEBUG_STATE: unknown state
                        }
                    }
                }

                SCE_MODULA_COMMENT => {
                    if sc.ch == i32::from(b'*') && sc.ch_next == i32::from(b')') {
                        sc.forward_by(2);
                        sc.set_state(SCE_MODULA_DEFAULT);
                        continue;
                    }
                }

                SCE_MODULA_DOXYCOMM => match sc.ch as u8 {
                    b'*' => {
                        if sc.ch_next == i32::from(b')') {
                            sc.forward_by(2);
                            sc.set_state(SCE_MODULA_DEFAULT);
                            continue;
                        }
                    }

                    b'@' => {
                        if is_lower_case(sc.ch_next) {
                            let mut i = 0;
                            while i < BUFLEN - 1 {
                                buf[i] = sc.get_relative(i as isize + 1, 0) as u8;
                                if is_a_space(i32::from(buf[i])) {
                                    break;
                                }
                                i += 1;
                            }
                            let kl = i;
                            buf[kl] = 0;

                            if doxy_keys.in_list(&buf[..kl]) {
                                sc.set_state(SCE_MODULA_DOXYKEY);
                                sc.forward_by((kl + 1) as isize);
                                sc.set_state(SCE_MODULA_DOXYCOMM);
                            }
                        }
                    }

                    _ => {}
                },

                SCE_MODULA_NUMBER => {
                    buf[0] = sc.ch as u8;
                    let mut i = 1;
                    while i < BUFLEN - 1 {
                        buf[i] = sc.get_relative(i as isize, 0) as u8;
                        if !is_a_digit(i32::from(buf[i])) {
                            break;
                        }
                        i += 1;
                    }
                    let mut kl = i;

                    match sc.get_relative(kl as isize, 0) as u8 {
                        b'_' => {
                            let base = atoi_prefix(&buf[..kl]);
                            if !(2..=16).contains(&base) {
                                sc.set_state(SCE_MODULA_BADSTR);
                            } else {
                                kl += 1;
                                let mut i = 0;
                                while i < BUFLEN - 1 {
                                    buf[i] = sc.get_relative(kl as isize + i as isize, 0) as u8;
                                    if !is_digit_of_base(i32::from(buf[i]), 16) {
                                        break;
                                    }
                                    i += 1;
                                }
                                let imax = i;
                                #[allow(clippy::needless_range_loop)]
                                for j in 0..imax {
                                    if !is_digit_of_base(i32::from(buf[j]), base as u32) {
                                        sc.set_state(SCE_MODULA_BADSTR);
                                        break;
                                    }
                                }
                                kl += imax;
                            }
                            sc.set_state(SCE_MODULA_BASENUM);
                            for _ in 0..kl {
                                sc.forward();
                            }
                            sc.set_state(SCE_MODULA_DEFAULT);
                            continue;
                        }

                        b'.' => {
                            if sc.get_relative(kl as isize + 1, 0) == i32::from(b'.') {
                                kl -= 1;
                                for _ in 0..kl {
                                    sc.forward();
                                }
                                sc.forward();
                                sc.set_state(SCE_MODULA_DEFAULT);
                                continue;
                            } else {
                                let mut do_next = false;

                                kl += 1;

                                buf[0] = sc.get_relative(kl as isize, 0) as u8;
                                if is_a_digit(i32::from(buf[0])) {
                                    let mut i = 0;
                                    loop {
                                        if !is_a_digit(sc.get_relative(kl as isize + i as isize, 0))
                                        {
                                            break;
                                        }
                                        i += 1;
                                    }
                                    kl += i;
                                    buf[0] = sc.get_relative(kl as isize, 0) as u8;

                                    match buf[0] {
                                        b'E' | b'e' | b'D' | b'd' | b'X' | b'x' => {
                                            kl += 1;
                                            buf[0] = sc.get_relative(kl as isize, 0) as u8;
                                            if buf[0] == b'-' || buf[0] == b'+' {
                                                kl += 1;
                                            }
                                            buf[0] = sc.get_relative(kl as isize, 0) as u8;
                                            if is_a_digit(i32::from(buf[0])) {
                                                let mut i = 0;
                                                loop {
                                                    if !is_a_digit(
                                                        sc.get_relative(
                                                            kl as isize + i as isize,
                                                            0,
                                                        ),
                                                    ) {
                                                        buf[0] = sc.get_relative(
                                                            kl as isize + i as isize,
                                                            0,
                                                        )
                                                            as u8;
                                                        break;
                                                    }
                                                    i += 1;
                                                }
                                                kl += i;
                                                do_next = true;
                                            } else {
                                                sc.set_state(SCE_MODULA_BADSTR);
                                            }
                                        }

                                        _ => {
                                            do_next = true;
                                        }
                                    }
                                } else {
                                    sc.set_state(SCE_MODULA_BADSTR);
                                }

                                if do_next {
                                    if !is_a_space(i32::from(buf[0]))
                                        && buf[0] != b')'
                                        && buf[0] != b'>'
                                        && buf[0] != b'<'
                                        && buf[0] != b'='
                                        && buf[0] != b'#'
                                        && buf[0] != b'+'
                                        && buf[0] != b'-'
                                        && buf[0] != b'*'
                                        && buf[0] != b'/'
                                        && buf[0] != b','
                                        && buf[0] != b';'
                                    {
                                        sc.set_state(SCE_MODULA_BADSTR);
                                    } else {
                                        kl -= 1;
                                    }
                                }
                            }
                            sc.set_state(SCE_MODULA_FLOAT);
                            for _ in 0..kl {
                                sc.forward();
                            }
                            sc.set_state(SCE_MODULA_DEFAULT);
                            continue;
                        }

                        _ => {
                            for _ in 0..kl {
                                sc.forward();
                            }
                        }
                    }
                    sc.set_state(SCE_MODULA_DEFAULT);
                    continue;
                }

                SCE_MODULA_STRING => {
                    if sc.ch == i32::from(b'"') {
                        sc.forward();
                        sc.set_state(SCE_MODULA_DEFAULT);
                        continue;
                    } else if sc.ch == i32::from(b'\\') {
                        let mut i = 1;
                        if is_digit_of_base(sc.ch_next, 8) {
                            while i < BUFLEN - 1 {
                                if !is_digit_of_base(sc.get_relative(i as isize + 1, 0), 8) {
                                    break;
                                }
                                i += 1;
                            }
                            if i == 3 {
                                sc.set_state(SCE_MODULA_STRSPEC);
                            } else {
                                sc.set_state(SCE_MODULA_BADSTR);
                            }
                        } else {
                            buf[0] = sc.ch_next as u8;
                            buf[1] = 0;

                            if escape_codes.in_list(&buf[..1]) {
                                sc.set_state(SCE_MODULA_STRSPEC);
                            } else {
                                sc.set_state(SCE_MODULA_BADSTR);
                            }
                        }
                        sc.forward_by((i + 1) as isize);
                        sc.set_state(SCE_MODULA_STRING);
                        continue;
                    }
                }

                SCE_MODULA_CHAR => {
                    if sc.ch == i32::from(b'\'') {
                        sc.forward();
                        sc.set_state(SCE_MODULA_DEFAULT);
                        continue;
                    } else if (sc.current_pos as SciPosition - char_pos) == 1 {
                        if sc.ch == i32::from(b'\\') {
                            let mut i = 1;
                            if is_digit_of_base(sc.ch_next, 8) {
                                while i < BUFLEN - 1 {
                                    if !is_digit_of_base(sc.get_relative(i as isize + 1, 0), 8) {
                                        break;
                                    }
                                    i += 1;
                                }
                                if i == 3 {
                                    sc.set_state(SCE_MODULA_CHARSPEC);
                                } else {
                                    sc.set_state(SCE_MODULA_BADSTR);
                                }
                            } else {
                                buf[0] = sc.ch_next as u8;
                                buf[1] = 0;

                                if escape_codes.in_list(&buf[..1]) {
                                    sc.set_state(SCE_MODULA_CHARSPEC);
                                } else {
                                    sc.set_state(SCE_MODULA_BADSTR);
                                }
                            }
                            sc.forward_by((i + 1) as isize);
                            sc.set_state(SCE_MODULA_CHAR);
                            continue;
                        }
                    } else {
                        sc.set_state(SCE_MODULA_BADSTR);
                        sc.forward();
                        sc.set_state(SCE_MODULA_CHAR);
                        continue;
                    }
                }

                SCE_MODULA_PRAGMA => {
                    if sc.ch == i32::from(b'*') && sc.ch_next == i32::from(b'>') {
                        sc.forward();
                        sc.forward();
                        sc.set_state(SCE_MODULA_DEFAULT);
                        continue;
                    } else if is_upper_case(sc.ch) && is_upper_case(sc.ch_next) {
                        buf[0] = sc.ch as u8;
                        buf[1] = sc.ch_next as u8;
                        let mut i = 2;
                        while i < BUFLEN - 1 {
                            buf[i] = sc.get_relative(i as isize, 0) as u8;
                            if !is_upper_case(i32::from(buf[i])) {
                                break;
                            }
                            i += 1;
                        }
                        let kl = i;
                        if pragma_words.in_list(&buf[..kl]) {
                            sc.set_state(SCE_MODULA_PRGKEY);
                            sc.forward_by(kl as isize);
                            sc.set_state(SCE_MODULA_PRAGMA);
                            continue;
                        }
                    }
                }

                _ => {}
            }
            sc.forward();
        }
        sc.complete();
    }

    /// `FoldModulaDoc`.
    fn fold_modula(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        let mut cur_line = styler.get_line(start_pos as SciPosition);
        let mut cur_level = SC_FOLDLEVELBASE;
        let end_pos = start_pos as SciPosition + length;
        if cur_line > 0 {
            cur_level = styler.level_at(cur_line - 1) >> 16;
        }
        let mut cur_pos = start_pos as SciPosition;
        let mut style = i32::from(styler.style_at(cur_pos));
        let mut vis_chars = 0;
        let mut next_level = cur_level;

        while cur_pos < end_pos {
            if !is_a_space(i32::from(styler.safe_get_char_at(cur_pos, b' '))) {
                vis_chars += 1;
            }

            match style {
                SCE_MODULA_COMMENT => {
                    if check_statement(&mut styler, &mut cur_pos, b"(*", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"*)", true) {
                        next_level -= 1;
                    }
                }

                SCE_MODULA_DOXYCOMM => {
                    if check_statement(&mut styler, &mut cur_pos, b"(**", false) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"*)", true) {
                        next_level -= 1;
                    }
                }

                SCE_MODULA_KEYWORD => {
                    if check_statement(&mut styler, &mut cur_pos, b"IF", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"BEGIN", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"TRY", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"LOOP", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"FOR", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"WHILE", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"REPEAT", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"UNTIL", true) {
                        next_level -= 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"WITH", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"CASE", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"TYPECASE", true) {
                        next_level += 1;
                    } else if check_statement(&mut styler, &mut cur_pos, b"LOCK", true) {
                        next_level += 1;
                    } else if check_key_ident_oper(
                        &mut styler,
                        &mut cur_pos,
                        end_pos,
                        b"PROCEDURE",
                        b'(',
                    ) {
                        next_level += 1;
                    } else if check_key_ident_oper(&mut styler, &mut cur_pos, end_pos, b"END", b';')
                    {
                        let mut cln = cur_line;
                        let mut clv_old = cur_level;
                        while cln > 0 {
                            let clv_new = styler.level_at(cln - 1) >> 16;
                            if clv_new < clv_old {
                                next_level -= 1;
                                let mut pos = styler.line_start(cln);
                                loop {
                                    let ch = styler.safe_get_char_at(pos, b'\n');
                                    if ch == b'\n' {
                                        break;
                                    }
                                    if ch == b'P' {
                                        if i32::from(styler.style_at(pos)) == SCE_MODULA_KEYWORD
                                            && check_key_ident_oper(
                                                &mut styler,
                                                &mut pos,
                                                end_pos,
                                                b"PROCEDURE",
                                                b'(',
                                            )
                                        {
                                            break;
                                        }
                                    }
                                    pos += 1;
                                }
                                clv_old = clv_new;
                            }
                            cln -= 1;
                        }
                    } else if check_key_ident_oper(&mut styler, &mut cur_pos, end_pos, b"END", b'.')
                    {
                        next_level -= 1;
                    } else if check_end_semicolon(&mut styler, &mut cur_pos, end_pos) {
                        next_level -= 1;
                    } else {
                        while i32::from(styler.style_at(cur_pos + 1)) == SCE_MODULA_KEYWORD {
                            cur_pos += 1;
                        }
                    }
                }

                _ => {}
            }

            if is_eol(&mut styler, cur_pos) || (cur_pos == end_pos - 1) {
                let mut effective_level = cur_level | next_level << 16;
                if vis_chars == 0 {
                    effective_level |= SC_FOLDLEVELWHITEFLAG;
                }
                if cur_level < next_level {
                    effective_level |= SC_FOLDLEVELHEADERFLAG;
                }
                if effective_level != styler.level_at(cur_line) {
                    styler.set_level(cur_line, effective_level);
                }
                cur_line += 1;
                cur_level = next_level;
                if is_eol(&mut styler, cur_pos) && (cur_pos == end_pos - 1) {
                    styler.set_level(
                        cur_line,
                        (cur_level | cur_level << 16) | SC_FOLDLEVELWHITEFLAG,
                    );
                }
                vis_chars = 0;
            }
            cur_pos += 1;
            style = i32::from(styler.style_at(cur_pos));
        }
        styler.flush();
    }
}

impl Lexer5 for LexerModula {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc, init_style) = crate::lexers::shared::fold_rewind_span_with_init(
            doc, start_pos, length_doc, init_style,
        );

        self.fold_modula(start_pos, length_doc, init_style, doc);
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
        crate::option_set::join_word_list_descriptions(MODULA_WORD_LISTS)
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let mut first_modification = -1;
        if n >= 0 && (n as usize) < NUM_MODULA_WORD_LISTS {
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

    fn get_name(&mut self) -> String {
        "modula".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_MODULA
    }
}

/// Module descriptor for the `modula` lexer.
pub static LM_MODULA: LexerModule = LexerModule {
    language: SCLEX_MODULA,
    language_name: "modula",
    word_list_descriptions: Some(MODULA_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerModula::new()),
};
