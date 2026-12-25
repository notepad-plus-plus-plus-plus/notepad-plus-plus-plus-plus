//! First-party `kotlin` lexer — the Kotlin language — Phase 5,
//! beyond the reference catalogue (behind the `extended` feature).
//!
//! There is no Lexilla `kotlin` module, so this implementation IS the
//! specification; the evidence bar is the one the roadmap sets for
//! first-party lexers: hand-verified fixtures (whole document,
//! per-line restart, CRLF/LF — the unit tests here and the
//! differential manifest), folding, metadata and full property-
//! campaign coverage under the feature. The design choices:
//!
//! - **Comments**: `//` runs to the line end; `/* ... */` spans lines
//!   and NESTS per the Kotlin grammar — the forward scan tracks depth
//!   (each `/*` +1, each `*/` -1, exit at zero, delimiters consumed
//!   atomically so the `/*/` overlap favours the opener exactly like
//!   the Kotlin parser). A restart inside a block comment reconstructs
//!   the EXACT depth by scanning back with the same atomic-pair rule
//!   (`comment_depth_at`) — a pure function of the document bytes.
//!   `#!` at the document start is a shebang comment line.
//! - **Escaped strings** `"..."` are single-line with backslash
//!   escapes consumed atomically (so `\"` never closes and `\$`
//!   suppresses a template) and string templates: `$name` (an
//!   identifier run — dots are outside the template, per the Kotlin
//!   grammar `"a $x.y b"` templates only `x`) and `${ ... }`
//!   (brace-depth aware), both line-local — an unterminated `${` runs
//!   to the line end. An unterminated quote styles to the line end
//!   and leaves the newline DEFAULT — the dockerfile/hcl discipline,
//!   so no single-line string ever spans a restart boundary.
//! - **Raw strings** `""" ... """` are Kotlin's multi-line form: NO
//!   escape processing (`\` is literal content), templates STILL
//!   active (`$name`, `${...}`, line-local inside the content, and
//!   `\$` does NOT suppress — there are no escapes in raw strings),
//!   and the string ends at the next `"""` ANYWHERE (not
//!   alone-on-a-line like Swift's). The opener token styles
//!   OPERATOR — the hcl/Swift heredoc-opener discipline — so the
//!   bare-opener line is never mistaken for content by the styled
//!   back-scan; the content and the closing `"""` style STRING.
//!   A restart inside a raw string reconstructs it by a BALANCED
//!   BACK-SCAN over the `"""` windows: a window styled OPERATOR is
//!   an opener (exact by construction — nothing else styles three
//!   consecutive quote bytes as operators), and arriving at one
//!   with no unmatched closer in between means its string contains
//!   the restart position; a window styled STRING is a closer that
//!   the next opener going back pairs with; INTERPOLATION and
//!   COMMENT windows (template bodies, comments) are transparent.
//!   Styling stays a pure function of (document, styles,
//!   position), the campaign's invariant, and the pairing sees
//!   what a NEAREST-triple rule cannot: a raw string opened inside
//!   a `${ ... }` template of an enclosing raw string that has
//!   since closed — the walk reaches the ENCLOSING opener with
//!   pending zero — and re-openers sitting mid-line inside an
//!   earlier string's content lines. The opener line's newline
//!   styles STRING as the reconstructable restart marker.
//! - **Char literals** `'c'` (with `'\n'`, `'\u0041'` forms) scan to
//!   the next `'` or the line end, whichever comes first — line-local
//!   like every single-line construct.
//! - **Hard keywords** (word list 0: the Kotlin hard keyword set,
//!   case-sensitive) and **soft keywords and modifiers** (word list
//!   1: the contextual/modifier set, a starter list, overridable) are
//!   word matches — except directly after a `.`, where a word is
//!   always a member name (`x.out` never colours `out`). Backtick-
//!   quoted identifiers (`` `if` ``) style IDENTIFIER through the
//!   closing backtick.
//! - **Annotations and label references** (`@Inject`, `break@loop`)
//!   style `@name` as one ATTRIBUTE token; a lone `@` (the trailing
//!   `@` of `loop@`) is an operator.
//! - **Numbers** follow the cpp convention (the Swift/dockerfile
//!   house rule): digit-leading runs of alphanumerics, underscores
//!   and dots (`1_000L`, `0xFF`, `0b1010`, `1.5e-3f`), with a `+`/`-`
//!   accepted only directly after an exponent letter. Kotlin has no
//!   octal literals; `0o17`-like runs still style as numbers under
//!   the convention.
//! - **Folding** is brace-based and style-gated: only braces styled
//!   as operators count (strings, raw-string content and comments
//!   never do), and each line's level derives from the previous
//!   line's *stored* level word plus its own open/close delta —
//!   whole-file, per-line restart and sliding-window folds agree by
//!   construction. `fold.compact` (default on) flags blank lines.
//!
//! Structure parity note: like `bib`, `dockerfile`, `hcl` and
//! `swift`, this module defines behaviour first-party rather than
//! porting a reference; it is written in the crate's house style.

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
const KOTLIN_WORD_LISTS: [&str; 2] = ["Hard keywords", "Soft keywords and modifiers"];

/// Lexical classes.
const KOTLIN_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: SCE_KOTLIN_DEFAULT,
        name: "SCE_KOTLIN_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: SCE_KOTLIN_COMMENT,
        name: "SCE_KOTLIN_COMMENT",
        tags: "comment",
        description: "Comment (//, nested /* */, #! shebang)",
    },
    LexicalClass {
        value: SCE_KOTLIN_KEYWORD,
        name: "SCE_KOTLIN_KEYWORD",
        tags: "keyword",
        description: "Hard keyword (word list 0)",
    },
    LexicalClass {
        value: SCE_KOTLIN_IDENTIFIER,
        name: "SCE_KOTLIN_IDENTIFIER",
        tags: "identifier",
        description: "Identifier (incl. backtick-quoted)",
    },
    LexicalClass {
        value: SCE_KOTLIN_SOFTKEYWORD,
        name: "SCE_KOTLIN_SOFTKEYWORD",
        tags: "keyword modifier",
        description: "Soft keyword or modifier (word list 1)",
    },
    LexicalClass {
        value: SCE_KOTLIN_NUMBER,
        name: "SCE_KOTLIN_NUMBER",
        tags: "number",
        description: "Number",
    },
    LexicalClass {
        value: SCE_KOTLIN_STRING,
        name: "SCE_KOTLIN_STRING",
        tags: "string",
        description: "String (escaped single-line, raw \"\"\" content)",
    },
    LexicalClass {
        value: SCE_KOTLIN_OPERATOR,
        name: "SCE_KOTLIN_OPERATOR",
        tags: "operator",
        description: "Operator or delimiter (incl. the \"\"\" opener token)",
    },
    LexicalClass {
        value: SCE_KOTLIN_INTERPOLATION,
        name: "SCE_KOTLIN_INTERPOLATION",
        tags: "variable interpolation",
        description: "$name / ${ ... } string template",
    },
    LexicalClass {
        value: SCE_KOTLIN_CHAR,
        name: "SCE_KOTLIN_CHAR",
        tags: "string char",
        description: "Character literal ('c', '\\n', '\\u0041')",
    },
    LexicalClass {
        value: SCE_KOTLIN_ATTRIBUTE,
        name: "SCE_KOTLIN_ATTRIBUTE",
        tags: "attribute",
        description: "Annotation or label reference (@Inject, break@loop)",
    },
];

/// The default hard-keyword set — the Kotlin hard keywords
/// (case-sensitively). A host can override or extend it through word
/// list 0.
const DEFAULT_HARD_KEYWORDS: &[u8] = b"as break class continue do else false for fun if in \
interface is null object package return super this throw true try typealias typeof val var \
when while";

/// The default soft-keyword and modifier starter set (word list 1).
const DEFAULT_SOFT_KEYWORDS: &[u8] = b"abstract actual annotation by companion const \
constructor crossinline data delegate dynamic enum expect external field file final finally get \
import infix inline inner internal lateinit noinline open operator out override param private \
protected public reified receiver sealed set setparam suspend tailrec value vararg where";

fn is_ident_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
}

fn is_line_end(ch: i32) -> bool {
    ch == i32::from(b'\r') || ch == i32::from(b'\n')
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
            || c == i32::from(b',')
            || c == i32::from(b';')
            || c == i32::from(b':')
            || c == i32::from(b'.')
            || c == i32::from(b'=')
            || c == i32::from(b'+')
            || c == i32::from(b'-')
            || c == i32::from(b'*')
            || c == i32::from(b'/')
            || c == i32::from(b'%')
            || c == i32::from(b'<')
            || c == i32::from(b'>')
            || c == i32::from(b'!')
            || c == i32::from(b'&')
            || c == i32::from(b'|')
            || c == i32::from(b'^')
            || c == i32::from(b'~')
            || c == i32::from(b'?')
            || c == i32::from(b'@')
            || c == i32::from(b'#')
            || c == i32::from(b'$')
            || c == i32::from(b'\\')
            || c == i32::from(b'`')
    )
}

/// The block-comment depth open at `pos`: scanning back with the same
/// atomic-pair rule the forward scan uses (a `/*` consumes both
/// bytes; a `*/` whose `*` is the tail of an opener — the `/*/`
/// overlap — resolves in favour of the opener), the depth is the
/// number of unmatched openers in `[0, pos)`. A pure function of the
/// document bytes; `> 0` means a block comment is open at `pos`, and
/// the value is the exact depth the forward continuation needs to
/// know when the nesting closes.
fn comment_depth_at(styler: &mut LexAccessor<'_>, pos: SciPosition) -> i32 {
    let mut depth = 0i32;
    let mut i = pos - 1;
    while i >= 0 {
        let c0 = i32::from(styler.char_at(i));
        let c1 = i32::from(if i + 1 < styler.length() {
            styler.char_at(i + 1)
        } else {
            0
        });
        if c0 == i32::from(b'*') && c1 == i32::from(b'/') {
            if i >= 1 && styler.char_at(i - 1) == b'/' {
                // The `*` is the tail of an opener `/*`: the forward
                // scan consumed the pair, so this is an opener.
                depth += 1;
                i -= 2;
            } else {
                depth -= 1;
                i -= 2;
            }
        } else if c0 == i32::from(b'/') && c1 == i32::from(b'*') {
            depth += 1;
            i -= 2;
        } else {
            i -= 1;
        }
    }
    depth
}

/// Reconstruct whether `pos` lies inside a raw string: a BALANCED
/// BACK-SCAN over the `"""` delimiters. Walking back from `pos`,
/// a window styled OPERATOR is an OPENER — exact by construction,
/// since no other construct styles three consecutive quote bytes
/// as operators; arriving at one with the pending count at ZERO
/// means no closer lies between it and `pos`, so its string
/// CONTAINS `pos`. A window styled STRING is a closer and bumps
/// the pending count, which the next opener going back consumes.
/// Windows styled INTERPOLATION (inside `${ ... }` templates,
/// which are byte-scanned wholesale) and COMMENT are content of
/// another construct and are skipped — which is what makes the
/// nesting case exact: a raw string opened inside a template of an
/// enclosing raw string is transparent to the walk, and the
/// ENCLOSING opener arrives with pending zero. The pairing also
/// handles re-openers sitting mid-line inside an earlier string's
/// content lines, which the previous nearest-triple rule (return
/// "outside" at the first STRING-styled window) could not see.
/// A pure function of the document bytes and the already-written
/// styles — the restart discipline.
fn locate_raw_string(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let len = styler.length();
    let mut pending = 0i32; // unmatched closers going back
    let mut i = (pos - 3).min(len - 3);
    while i >= 0 {
        if styler.char_at(i) == b'"'
            && styler.char_at(i + 1) == b'"'
            && styler.char_at(i + 2) == b'"'
        {
            let style = i32::from(styler.style_at(i));
            if style == SCE_KOTLIN_OPERATOR {
                if pending == 0 {
                    // No closer between this opener and pos: its
                    // string contains pos.
                    return true;
                }
                pending -= 1;
            } else if style == SCE_KOTLIN_STRING {
                pending += 1;
            }
            // CHAR/COMMENT/INTERPOLATION-styled windows are content
            // of another construct — keep scanning.
        }
        i -= 1;
    }
    false
}

/// The `kotlin` lexer.
pub struct LexerKotlin {
    hard_keywords: WordList,
    soft_keywords: WordList,
    props: PropSet,
    lex_classes: &'static [LexicalClass],
}

impl Default for LexerKotlin {
    /// The default configuration: the built-in hard-keyword and
    /// soft-keyword word lists and no properties set.
    fn default() -> Self {
        Self::new()
    }
}

impl LexerKotlin {
    pub fn new() -> Self {
        let mut hard_keywords = WordList::new(false);
        hard_keywords.set(DEFAULT_HARD_KEYWORDS, false);
        let mut soft_keywords = WordList::new(false);
        soft_keywords.set(DEFAULT_SOFT_KEYWORDS, false);
        Self {
            hard_keywords,
            soft_keywords,
            props: PropSet::new(),
            lex_classes: KOTLIN_LEXICAL_CLASSES,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Cross-line state, all reconstructable: the raw string (a
        // flag — the closer is a pure byte pattern, no line-start
        // bookkeeping) and the block-comment continuation with its
        // exact nesting depth.
        let mut raw_active = false;
        let mut block_comment = false;
        let mut comment_depth = 0i32;
        let at_line_start;
        {
            let mut styler = LexAccessor::new(doc);
            at_line_start = styler.line_start(styler.get_line(start_pos as SciPosition))
                == start_pos as SciPosition;
            if init_style == SCE_KOTLIN_COMMENT {
                let depth = comment_depth_at(&mut styler, start_pos as SciPosition);
                if depth > 0 {
                    block_comment = true;
                    comment_depth = depth;
                }
            }
            if init_style == SCE_KOTLIN_STRING
                && locate_raw_string(&mut styler, start_pos as SciPosition)
            {
                // The init style's line is raw-string content; a None
                // verdict means the plain single-line continuation —
                // which resumes directly.
                raw_active = true;
            }
        }
        let start_state = match init_style {
            SCE_KOTLIN_COMMENT if block_comment => SCE_KOTLIN_COMMENT,
            SCE_KOTLIN_COMMENT => SCE_KOTLIN_DEFAULT,
            // A raw-string line: reconstruct and continue as content.
            SCE_KOTLIN_STRING if raw_active => SCE_KOTLIN_STRING,
            // STRING at a line start with no reconstructed raw
            // string is a degenerate seed (a closer line's newline
            // styles DEFAULT, so real raw content always
            // reconstructs): fall to DEFAULT defensively.
            SCE_KOTLIN_STRING if at_line_start => SCE_KOTLIN_DEFAULT,
            // Mid-line STRING (a host restart inside a single-line
            // string) resumes the string directly.
            SCE_KOTLIN_STRING => SCE_KOTLIN_STRING,
            // INTERPOLATION only occurs mid-line (it is line-local):
            // resume the enclosing string.
            SCE_KOTLIN_INTERPOLATION => SCE_KOTLIN_STRING,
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
                SCE_KOTLIN_COMMENT => {
                    if block_comment {
                        if ch == i32::from(b'*') && sc.ch_next == i32::from(b'/') {
                            // Nested closer: both bytes stay in the
                            // comment segment; DEFAULT resumes once
                            // the nesting closes.
                            comment_depth -= 1;
                            sc.forward_by(2);
                            if comment_depth == 0 {
                                block_comment = false;
                                sc.set_state(SCE_KOTLIN_DEFAULT);
                            }
                            continue 'outer;
                        }
                        if ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                            // Nested opener — consumed atomically so
                            // the `/*/` overlap can never fire as a
                            // closer on the opener's own `*`.
                            comment_depth += 1;
                            sc.forward_by(2);
                            continue 'outer;
                        }
                    } else if is_line_end(ch) {
                        // Line comment (`//`, or the `#!` shebang):
                        // ends at EOL.
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                    }
                }
                SCE_KOTLIN_STRING => {
                    if raw_active {
                        // Raw string: no escapes, templates active,
                        // closes on `"""` anywhere. The flag MUST
                        // reset here — a stale `raw_active` would
                        // make the NEXT single-line string lex as raw
                        // (no escapes, templates active), a
                        // whole-run-only divergence the campaign
                        // caught (kotlin:12, language soup).
                        if ch == i32::from(b'"')
                            && sc.get_relative_char(1, b' ') == b'"'
                            && sc.get_relative_char(2, b' ') == b'"'
                        {
                            raw_active = false;
                            sc.forward_by(3);
                            sc.set_state(SCE_KOTLIN_DEFAULT);
                            continue 'outer;
                        }
                        if ch == i32::from(b'$') {
                            // Template inside raw content.
                            if sc.get_relative_char(1, b' ') == b'{' {
                                // Byte-counted scan, character-counted
                                // advance: `forward_by` moves by
                                // CHARACTERS in multi-byte documents,
                                // so count the character starts in the
                                // scanned span (trail bytes 0x80-0xBF
                                // are continuations) or the advance
                                // would overshoot the token end.
                                let mut n = 0; // bytes scanned past `${`
                                let mut chars = 0; // characters to advance
                                let mut depth = 1i32;
                                loop {
                                    let c = i32::from(sc.get_relative_char(n + 2, b'\n'));
                                    if c == 0 || is_line_end(c) {
                                        break;
                                    }
                                    n += 1;
                                    if !(0x80..=0xBF).contains(&c) {
                                        chars += 1;
                                    }
                                    if c == i32::from(b'{') {
                                        depth += 1;
                                    } else if c == i32::from(b'}') {
                                        depth -= 1;
                                        if depth == 0 {
                                            break;
                                        }
                                    }
                                }
                                sc.set_state(SCE_KOTLIN_INTERPOLATION);
                                sc.forward_by(2 + chars);
                                sc.set_state(SCE_KOTLIN_STRING);
                                continue 'outer;
                            }
                            if is_ident_char(i32::from(sc.get_relative_char(1, b' '))) {
                                let mut n = 1;
                                while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                                    n += 1;
                                }
                                sc.set_state(SCE_KOTLIN_INTERPOLATION);
                                sc.forward_by(n);
                                sc.set_state(SCE_KOTLIN_STRING);
                                continue 'outer;
                            }
                        }
                        // Any other content byte (including quotes
                        // that are not a triple and the newlines)
                        // styles STRING through the fall-through
                        // advance.
                    } else {
                        // Single-line escaped string.
                        if is_line_end(ch) {
                            // Unterminated: styles to the line end;
                            // the newline stays DEFAULT so the next
                            // line's restart sees a clean init style.
                            sc.set_state(SCE_KOTLIN_DEFAULT);
                        } else if ch == i32::from(b'"') {
                            sc.forward_set_state(SCE_KOTLIN_DEFAULT);
                            continue 'outer;
                        } else if ch == i32::from(b'$') {
                            if sc.get_relative_char(1, b' ') == b'{' {
                                // Byte-counted scan, character-counted
                                // advance: `forward_by` moves by
                                // CHARACTERS in multi-byte documents,
                                // so count the character starts in the
                                // scanned span (trail bytes 0x80-0xBF
                                // are continuations) or the advance
                                // would overshoot the token end.
                                let mut n = 0; // bytes scanned past `${`
                                let mut chars = 0; // characters to advance
                                let mut depth = 1i32;
                                loop {
                                    let c = i32::from(sc.get_relative_char(n + 2, b'\n'));
                                    if c == 0 || is_line_end(c) {
                                        break;
                                    }
                                    n += 1;
                                    if !(0x80..=0xBF).contains(&c) {
                                        chars += 1;
                                    }
                                    if c == i32::from(b'{') {
                                        depth += 1;
                                    } else if c == i32::from(b'}') {
                                        depth -= 1;
                                        if depth == 0 {
                                            break;
                                        }
                                    }
                                }
                                sc.set_state(SCE_KOTLIN_INTERPOLATION);
                                sc.forward_by(2 + chars);
                                sc.set_state(SCE_KOTLIN_STRING);
                                continue 'outer;
                            }
                            if is_ident_char(i32::from(sc.get_relative_char(1, b' '))) {
                                let mut n = 1;
                                while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                                    n += 1;
                                }
                                sc.set_state(SCE_KOTLIN_INTERPOLATION);
                                sc.forward_by(n);
                                sc.set_state(SCE_KOTLIN_STRING);
                                continue 'outer;
                            }
                        } else if ch == i32::from(b'\\') && !is_line_end(sc.ch_next) {
                            // An escaped byte is consumed atomically:
                            // `\"` never closes and `\$` suppresses a
                            // template.
                            sc.forward_by(2);
                            continue 'outer;
                        }
                    }
                }
                _ => {
                    if ch == i32::from(b'/') && sc.ch_next == i32::from(b'/') {
                        // Line comment to EOL.
                        sc.set_state(SCE_KOTLIN_COMMENT);
                    } else if ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                        // Block comment opener: `/*` painted COMMENT
                        // and consumed ATOMICALLY (state COMMENT +
                        // depth 1, nested from here — the `/*/`
                        // overlap resolves in favour of the opener,
                        // exactly like the Kotlin parser).
                        block_comment = true;
                        comment_depth = 1;
                        sc.set_state(SCE_KOTLIN_COMMENT);
                        sc.forward_by(2);
                        continue 'outer;
                    } else if ch == i32::from(b'#')
                        && sc.current_pos == 0
                        && sc.ch_next == i32::from(b'!')
                    {
                        // Shebang line at the document start.
                        sc.set_state(SCE_KOTLIN_COMMENT);
                    } else if ch == i32::from(b'"') {
                        if sc.get_relative_char(1, b' ') == b'"'
                            && sc.get_relative_char(2, b' ') == b'"'
                        {
                            // Raw string opener `"""` — styled
                            // OPERATOR (the heredoc-opener
                            // discipline) so the styled back-scan
                            // always finds the opener line; the
                            // content (which may start on this very
                            // line — the Kotlin grammar allows
                            // content after the opener) runs in the
                            // STRING state from here.
                            sc.set_state(SCE_KOTLIN_OPERATOR);
                            sc.forward_by(3);
                            raw_active = true;
                            sc.set_state(SCE_KOTLIN_STRING);
                            continue 'outer;
                        }
                        // A plain single-line escaped string.
                        sc.set_state(SCE_KOTLIN_STRING);
                    } else if ch == i32::from(b'\'') {
                        // Char literal: to the next `'` or the line
                        // end, whichever comes first (line-local).
                        // Byte-counted scan, character-counted
                        // advance (the trail-byte rule) so the
                        // advance lands exactly on the token end in
                        // multi-byte documents too.
                        let mut n = 0; // bytes scanned past the `'`
                        let mut chars = 0; // characters to advance
                        loop {
                            let c = i32::from(sc.get_relative_char(n + 1, b'\n'));
                            if c == 0 || is_line_end(c) {
                                break;
                            }
                            n += 1;
                            if !(0x80..=0xBF).contains(&c) {
                                chars += 1;
                            }
                            if c == i32::from(b'\'') {
                                break;
                            }
                        }
                        sc.set_state(SCE_KOTLIN_CHAR);
                        sc.forward_by(1 + chars);
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'`') {
                        // Backtick-quoted identifier: through the
                        // closing backtick when present, else the
                        // word run (line-local either way).
                        let mut n = 1;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b'`'))) {
                            n += 1;
                        }
                        if sc.get_relative_char(n, b'`') == b'`' {
                            n += 1;
                        }
                        sc.set_state(SCE_KOTLIN_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'@')
                        && is_ident_char(i32::from(sc.get_relative_char(1, b' ')))
                    {
                        // Annotation or label reference `@name`.
                        let mut n = 1;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            n += 1;
                        }
                        sc.set_state(SCE_KOTLIN_ATTRIBUTE);
                        sc.forward_by(n);
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    } else if (is_a_digit_in_base(ch, 10)
                        && !is_alpha_numeric(ch_prev)
                        && ch_prev != i32::from(b'_'))
                        || (ch == i32::from(b'.')
                            && is_a_digit_in_base(i32::from(sc.get_relative_char(1, b' ')), 10)
                            && !is_alpha_numeric(ch_prev)
                            && ch_prev != i32::from(b'_'))
                    {
                        // A numeric-leading token: digits, letters,
                        // underscores and dots (the cpp convention),
                        // with a `+`/`-` only directly after an
                        // exponent letter.
                        let mut n = 0;
                        let mut last = 0i32;
                        loop {
                            let c = i32::from(sc.get_relative_char(n, b' '));
                            if is_alpha_numeric(c) || c == i32::from(b'_') || c == i32::from(b'.') {
                                last = c;
                                n += 1;
                            } else if (c == i32::from(b'+') || c == i32::from(b'-'))
                                && matches!(
                                    last,
                                    c if c == i32::from(b'e')
                                        || c == i32::from(b'E')
                                        || c == i32::from(b'p')
                                        || c == i32::from(b'P')
                                )
                            {
                                last = 0;
                                n += 1;
                            } else {
                                break;
                            }
                        }
                        sc.set_state(SCE_KOTLIN_NUMBER);
                        sc.forward_by(n);
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    } else if is_ident_char(ch) && !is_ident_char(ch_prev) {
                        // A word token: hard or soft keyword by the
                        // word lists — except directly after a `.`,
                        // where a word is always a member name.
                        let mut word = Vec::new();
                        let mut n = 0;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            word.push(sc.get_relative_char(n, b' '));
                            n += 1;
                        }
                        if ch_prev != i32::from(b'.') {
                            if self.hard_keywords.in_list(&word) {
                                sc.set_state(SCE_KOTLIN_KEYWORD);
                                sc.forward_by(n);
                                sc.set_state(SCE_KOTLIN_DEFAULT);
                                continue 'outer;
                            }
                            if self.soft_keywords.in_list(&word) {
                                sc.set_state(SCE_KOTLIN_SOFTKEYWORD);
                                sc.forward_by(n);
                                sc.set_state(SCE_KOTLIN_DEFAULT);
                                continue 'outer;
                            }
                        }
                        sc.set_state(SCE_KOTLIN_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    } else if is_operator_char(ch) {
                        sc.set_state(SCE_KOTLIN_OPERATOR);
                        sc.forward_set_state(SCE_KOTLIN_DEFAULT);
                        continue 'outer;
                    }
                }
            }
            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerKotlin {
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
        // hard-keyword set, slot 1 the soft keywords and modifiers.
        let mut out = String::new();
        for desc in KOTLIN_WORD_LISTS {
            out.push_str(desc);
            out.push('\n');
        }
        out
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let slot = match n {
            0 => Some(&mut self.hard_keywords),
            1 => Some(&mut self.soft_keywords),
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
        // styled OPERATOR count (strings, raw content and comments
        // are excluded by their styles). Each line's level derives
        // from the PREVIOUS line's stored level word plus its own
        // delta — restart- and window-safe by construction.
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
                if i32::from(styler.style_at(p)) == SCE_KOTLIN_OPERATOR {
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
        "kotlin".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_KOTLIN
    }
}

/// Module descriptor for the `kotlin` lexer.
pub static LM_KOTLIN: LexerModule = LexerModule {
    language: SCLEX_KOTLIN,
    language_name: "kotlin",
    word_list_descriptions: Some(&KOTLIN_WORD_LISTS),
    lex_classes: KOTLIN_LEXICAL_CLASSES,
    factory: || Box::new(LexerKotlin::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDocument;

    /// Style (and fold) the document whole-file with `fold=1`.
    fn styled_doc(text: &[u8]) -> TestDocument {
        let mut lexer = LM_KOTLIN.create();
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
        let mut lexer = LM_KOTLIN.create();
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
    fn hard_and_soft_keywords() {
        let text =
            b"internal data class Repo(val `in`: String) {\n    fun load(): Int = x.out + 0\n}\n";
        let s = styles_of(text);
        // Hard keywords.
        assert_eq!(s[at(text, b"class")], SCE_KOTLIN_KEYWORD as u8);
        assert_eq!(s[at(text, b"val")], SCE_KOTLIN_KEYWORD as u8);
        assert_eq!(s[at(text, b"fun")], SCE_KOTLIN_KEYWORD as u8);
        // Soft keywords and modifiers (word list 1).
        assert_eq!(s[at(text, b"internal")], SCE_KOTLIN_SOFTKEYWORD as u8);
        assert_eq!(s[at(text, b"data")], SCE_KOTLIN_SOFTKEYWORD as u8);
        // Plain identifiers.
        assert_eq!(s[at(text, b"Repo")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"load")], SCE_KOTLIN_IDENTIFIER as u8);
        // Backtick-quoted hard keyword stays an identifier.
        let bt = at(text, b"`in`");
        assert_eq!(s[bt], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[bt + 3], SCE_KOTLIN_IDENTIFIER as u8);
        // After a `.`, a word is a member name, never a soft keyword.
        assert_eq!(s[at(text, b"x.out")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b".out") + 1], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b".out")], SCE_KOTLIN_OPERATOR as u8);
    }

    #[test]
    fn comments_nested_with_restart() {
        let text = b"/* outer /* inner */ still outer */ code = 1\n// tail\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"outer")], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(s[at(text, b"inner")], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(s[at(text, b"still")], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(s[at(text, b"code")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"tail")], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn comment_overlap_slash_star_slash() {
        // `/*/` opens (the forward scan consumes `/*` atomically; the
        // back-scan resolves the overlap in favour of the opener).
        let text = b"a = 1 /*/ still comment */ b = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"still")], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn strings_escapes_templates() {
        let text = b"val s = \"a $name.b and ${count + 1} \\$lit \\\"q\\\"\"\n";
        let s = styles_of(text);
        let q = at(text, b"\"a $name");
        assert_eq!(s[q], SCE_KOTLIN_STRING as u8);
        // `$name` templates; `.b` is literal string content per the
        // grammar (dots are outside a simple template).
        let t1 = at(text, b"$name.b");
        assert_eq!(s[t1], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[t1 + 4], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[t1 + 5], SCE_KOTLIN_STRING as u8);
        // `${count + 1}` through the closing brace.
        let t2 = at(text, b"${count");
        assert_eq!(s[t2], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"1}") + 1], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"1}") + 2], SCE_KOTLIN_STRING as u8);
        // `\$` suppresses the template: `lit` stays string.
        let sup = at(text, b"\\$lit");
        assert_eq!(s[sup], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[sup + 1], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"lit \\\"")], SCE_KOTLIN_STRING as u8);
        // The escaped quotes never close; the last quote does.
        let closing = text.iter().rposition(|&b| b == b'"').expect("close");
        assert_eq!(s[closing], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[closing + 1], SCE_KOTLIN_DEFAULT as u8);
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        let text = b"a = \"dangling\nb = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"dangling") + 7], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"dangling") + 8], SCE_KOTLIN_DEFAULT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"2\n")], SCE_KOTLIN_NUMBER as u8);
    }

    #[test]
    fn raw_string_same_line() {
        let text = b"val r = \"\"\"abc\"\"\" + 1\n";
        let s = styles_of(text);
        // The opener token styles OPERATOR (the heredoc discipline);
        // content and closer style STRING.
        let op = at(text, b"\"\"\"abc");
        assert_eq!(s[op], SCE_KOTLIN_OPERATOR as u8);
        assert_eq!(s[op + 2], SCE_KOTLIN_OPERATOR as u8);
        assert_eq!(s[op + 3], SCE_KOTLIN_STRING as u8);
        let close = at(text, b"\"\"\" +");
        assert_eq!(s[close], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[close + 2], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[close + 3], SCE_KOTLIN_DEFAULT as u8);
        assert_eq!(s[at(text, b"+ 1")], SCE_KOTLIN_OPERATOR as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn raw_string_multiline_and_restart() {
        let text = b"val s = \"\"\"first\nline $x tail\n\"\"\" + y\nafter = 1\n";
        let doc = styled_doc(text);
        let s = doc.styles_text().to_vec();
        let op = at(text, b"\"\"\"first");
        assert_eq!(s[op + 2], SCE_KOTLIN_OPERATOR as u8);
        // Content on the opener line, and its newline (the restart
        // marker), style STRING.
        assert_eq!(s[op + 3], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[op + 8], SCE_KOTLIN_STRING as u8);
        // Templates inside raw content; no escape suppression there.
        assert_eq!(s[at(text, b"line $x")], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"$x tail")], SCE_KOTLIN_INTERPOLATION as u8);
        // The closer can sit mid-line; the rest of the line is code.
        let closer = at(text, b"\"\"\" + y");
        assert_eq!(s[closer + 2], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[closer + 3], SCE_KOTLIN_DEFAULT as u8);
        assert_eq!(s[at(text, b"y\nafter")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"after =")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn raw_string_bare_opener() {
        // The walk-back edge: an opener line that IS the document's
        // first line must still be found (its first byte styles
        // OPERATOR, never STRING).
        let text = b"\"\"\"\ncontent line\n\"\"\"\ndone = 1\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_KOTLIN_OPERATOR as u8);
        assert_eq!(s[at(text, b"content")], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"done")], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn raw_string_unterminated_covers_document() {
        let text = b"val s = \"\"\"body\nno closer";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"body")], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"closer")], SCE_KOTLIN_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn raw_string_two_openers_on_one_line() {
        // The reconstruction's byte-scan must pick the SECOND opener
        // when the first raw string closed before the restart point.
        let text = b"val a = \"\"\"x\"\"\" + \"\"\"y\nstill open\n";
        let s = styles_of(text);
        // The first raw string is complete on line 0; the second
        // opener's content runs to the document end.
        assert_eq!(s[at(text, b"still open")], SCE_KOTLIN_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn raw_string_nested_in_template_restart() {
        // A raw string opened INSIDE a `${ ... }` template of an
        // enclosing raw string: the restart after the inner string
        // closed sits in the OUTER string's content. The balanced
        // back-scan must reach the enclosing opener (the previous
        // nearest-triple rule returned "outside" at the forward
        // verification and mis-lexed the content line as code).
        let text = b"val s = \"\"\"a ${\"\"\"b\"\"\"} c\nstill content\n\"\"\" + x\n";
        let s = styles_of(text);
        // The outer raw string's content spans both lines; the
        // template — including the nested raw string — styles
        // INTERPOLATION (the template span is byte-scanned).
        assert_eq!(s[at(text, b"a ${")], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[at(text, b"${\"\"\"b")], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"b\"\"\"}") + 4], SCE_KOTLIN_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"still content")], SCE_KOTLIN_STRING as u8);
        let closer = at(text, b"\"\"\" + x");
        assert_eq!(s[closer + 2], SCE_KOTLIN_STRING as u8);
        assert_eq!(s[closer + 3], SCE_KOTLIN_DEFAULT as u8);
        // Per-line restart converges — the reconstruction case.
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn char_literals() {
        let text = b"val c = 'a'\nval n = '\\n'\nval u = '\\u0041'\nval d = 'dangling\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"'a'")], SCE_KOTLIN_CHAR as u8);
        assert_eq!(s[at(text, b"'a'") + 2], SCE_KOTLIN_CHAR as u8);
        assert_eq!(s[at(text, b"'\\n'") + 3], SCE_KOTLIN_CHAR as u8);
        assert_eq!(s[at(text, b"'\\u0041'") + 7], SCE_KOTLIN_CHAR as u8);
        // Unterminated: styles to the line end; the newline itself
        // stays DEFAULT (the line-end discipline).
        assert_eq!(s[at(text, b"'dangling")], SCE_KOTLIN_CHAR as u8);
        assert_eq!(s[text.len() - 2], SCE_KOTLIN_CHAR as u8);
        assert_eq!(s[text.len() - 1], SCE_KOTLIN_DEFAULT as u8);
    }

    #[test]
    fn numbers() {
        let text = b"a = 1_000L + 0xFF + 0b1010 + 1.5e-3f + .5\n";
        let s = styles_of(text);
        for needle in [&b"1_000L"[..], b"0xFF", b"0b1010", b"1.5e-3f", b".5"] {
            assert_eq!(s[at(text, needle)], SCE_KOTLIN_NUMBER as u8);
        }
        assert_eq!(s[at(text, b"1.5e-3f") + 6], SCE_KOTLIN_NUMBER as u8);
    }

    #[test]
    fn annotations_labels_shebang() {
        let text = b"#!/usr/bin/env kotlin\n@Inject lateinit var x: Int\nloop@ for (i in 1..2) break@loop\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_KOTLIN_COMMENT as u8);
        assert_eq!(s[at(text, b"usr")], SCE_KOTLIN_COMMENT as u8);
        // Annotation.
        let inj = at(text, b"@Inject");
        assert_eq!(s[inj], SCE_KOTLIN_ATTRIBUTE as u8);
        assert_eq!(s[inj + 6], SCE_KOTLIN_ATTRIBUTE as u8);
        // The trailing `@` of a label definition is an operator.
        let def = at(text, b"loop@ for");
        assert_eq!(s[def], SCE_KOTLIN_IDENTIFIER as u8);
        assert_eq!(s[def + 4], SCE_KOTLIN_OPERATOR as u8);
        // A label reference styles `@name` as ATTRIBUTE.
        let ref_pos = at(text, b"break@loop");
        assert_eq!(s[ref_pos], SCE_KOTLIN_KEYWORD as u8);
        assert_eq!(s[ref_pos + 5], SCE_KOTLIN_ATTRIBUTE as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn per_line_restart_convergence() {
        // The restart battery on one page: nesting, escaped strings
        // with templates, raw strings, char literals, annotations,
        // numbers.
        let text = b"package demo\n\n@Throws(Error::class)\nfun render(items: List<String>): String {\n    /* block\n       /* nested */ still */\n    val name = \"a ${items.size} \\\"q\\\" b\"\n    val c = '\\u0041'\n    val doc = \"\"\"line $name\ncontinued \"\"\" + 'z'\n    val n = 0b1010 + 1.5e-3f\n    return doc + c + n\n}\n";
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
        let mut ci = 0usize;
        for (pos, _) in text.iter().enumerate() {
            while crlf[ci] == b'\r' {
                ci += 1;
            }
            assert_eq!(
                crlf_styles[ci], whole[pos],
                "style mismatch at twin byte {ci} (orig {pos})"
            );
            ci += 1;
        }
    }

    #[test]
    fn brace_folding() {
        let text = b"class Outer {\n    fun a(): Int {\n        return 1\n    }\n    var x = 1\n}\nfun b() {\n}\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
        assert_eq!(levels[0], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[1], (SC_FOLDLEVELBASE + 1) | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[2], SC_FOLDLEVELBASE + 2);
        assert_eq!(levels[3], SC_FOLDLEVELBASE + 2);
        assert_eq!(levels[4], SC_FOLDLEVELBASE + 1);
        assert_eq!(levels[5], SC_FOLDLEVELBASE + 1);
        assert_eq!(levels[6], SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG);
        assert_eq!(levels[7], SC_FOLDLEVELBASE + 1);
    }

    #[test]
    fn braces_in_strings_do_not_fold() {
        let text = b"s = \"{{{ x\"\nt = \"\"\"\n{{{\n\"\"\" + 'c'\nlet u = 1\n";
        let doc = styled_doc(text);
        let levels: Vec<i32> = (0..=doc.max_line()).map(|l| doc.get_level(l)).collect();
        for (i, &lev) in levels.iter().enumerate() {
            assert_eq!(lev & SC_FOLDLEVELNUMBERMASK, SC_FOLDLEVELBASE, "line {i}");
            assert_eq!(lev & SC_FOLDLEVELHEADERFLAG, 0, "line {i}");
        }
    }

    #[test]
    fn word_list_override() {
        let text = b"customword x = 1\n";
        let mut lexer = LM_KOTLIN.create();
        lexer.word_list_set(0, b"customword");
        let mut doc = TestDocument::new();
        doc.set(text);
        lexer.lex(0, doc.length(), 0, &mut doc);
        let s = doc.styles_text().to_vec();
        assert_eq!(s[0], SCE_KOTLIN_KEYWORD as u8);
        // The defaults are gone once slot 0 is overridden.
        let mut lexer2 = LM_KOTLIN.create();
        lexer2.word_list_set(0, b"customword");
        let mut doc2 = TestDocument::new();
        doc2.set(b"val x = 1\n");
        lexer2.lex(0, doc2.length(), 0, &mut doc2);
        let s2 = doc2.styles_text().to_vec();
        assert_eq!(s2[0], SCE_KOTLIN_IDENTIFIER as u8);
    }
}
