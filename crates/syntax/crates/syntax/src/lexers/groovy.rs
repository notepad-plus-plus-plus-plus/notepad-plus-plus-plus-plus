//! First-party `groovy` lexer — the Groovy language — Phase 5,
//! beyond the reference catalogue (behind the `extended` feature).
//!
//! There is no Lexilla `groovy` module, so this implementation IS
//! the specification; the evidence bar is the one the roadmap sets
//! for first-party lexers: hand-verified fixtures (whole document,
//! per-line restart, CRLF/LF — the unit tests here and the
//! differential manifest), folding, metadata and full property-
//! campaign coverage under the feature. The design choices:
//!
//! - **Comments**: `//` runs to the line end; `/* ... */` spans
//!   lines and NESTS per the Groovy grammar — the forward scan
//!   tracks depth (each `/*` +1, each `*/` -1, exit at zero,
//!   delimiters consumed atomically so the `/*/` overlap favours
//!   the opener exactly like the Kotlin parser). A restart inside
//!   a block comment reconstructs the EXACT depth by scanning back
//!   with the same atomic-pair rule (`comment_depth_at`) — a pure
//!   function of the document bytes. `#!` at the document start is
//!   a shebang comment line.
//! - **Single-quoted strings** `'...'` process backslash escapes
//!   (consumed atomically, so `\'` never closes) and have NO
//!   interpolation — `$` is literal content. **Double-quoted
//!   GStrings** `"..."` add the templates. Both are single-line
//!   with the dockerfile/hcl line-end discipline: an unterminated
//!   string styles to the line end and leaves the newline DEFAULT,
//!   so no single-line string ever spans a restart boundary.
//! - **Templates** in the interpolation-active forms: `$name`
//!   consumes the identifier PLUS a dotted chain (`$a.b.c` — the
//!   Groovy grammar templates the qualified name, unlike Kotlin
//!   where dots stay content) and `${ ... }` is brace-depth aware,
//!   line-local — an unterminated `${` runs to the line end and
//!   the next line resumes as plain content. `\$` suppresses a
//!   template.
//! - **Triple-quoted strings** `'''...'''` (no templates) and
//!   `"""..."""` (templates active) are the multi-line forms.
//!   Escapes ARE processed inside them (the Groovy semantics,
//!   unlike Kotlin raw strings), the closer may sit anywhere
//!   (mid-line closers and mid-line re-openers are legal), and an
//!   unterminated body covers the rest of the document. The
//!   opener token styles OPERATOR (the hcl/Swift heredoc-opener
//!   discipline); content, newlines and the closing triple style
//!   STRING, so every content line's newline is a STRING restart
//!   marker and closer lines end DEFAULT.
//! - **Restart reconstruction** is a KIND-SEPARATED BALANCED
//!   BACK-SCAN (`locate_triple_string`): walking back over
//!   `'''`/`"""` windows (three same-quote bytes), a window styled
//!   OPERATOR is an opener — arriving with the kind's pending
//!   count at zero means its string CONTAINS the position; a
//!   window styled STRING is a closer and bumps the kind's pending
//!   count (matched by the next opener going back). Per-kind
//!   counters keep `"""` windows inside `'''` content (and vice
//!   versa) from cross-matching, escaped windows (`\"""`) are
//!   skipped by the odd-backslash test, and the nesting case a
//!   NEAREST-triple rule cannot see — a triple string opened
//!   inside a `${ ... }` template of an enclosing triple, the
//!   inner string closed, the restart sits in the OUTER string's
//!   content — resolves exactly through the pairing. Styling
//!   stays a pure function of (document, styles, position) — the
//!   campaign's invariant. Windows inside `${ ... }` templates
//!   style INTERPOLATION (the template span is byte-scanned
//!   wholesale) and are transparent to the walk, which is what
//!   makes the nesting case exact: the enclosing opener arrives
//!   with its kind's pending at zero. (The same rewrite fixes
//!   `kotlin`'s nearest-triple rule, which mis-lexes that nesting
//!   case.) Mid-line host restarts resume the nearest plausible
//!   single-line form (the documented host-restart approximation
//!   shared with `kotlin`); the campaign's line-start protocol is
//!   exact by construction.
//! - **Slashy strings** `/.../` (Groovy's regex literals) are
//!   LINE-LOCAL here — a documented first-party contract choice:
//!   content styles STRING, `\/` is the only escape (any other
//!   backslash is literal content), templates are ACTIVE, an
//!   unterminated body styles to the line end leaving the newline
//!   DEFAULT. Opening is expression-position gated by a
//!   PREVIOUS-SIGNIFICANT-BYTE TRACKER recomputed within each
//!   line (line-bounded, so per-line restarts re-derive every
//!   decision from the line's own bytes — pure): after `)`, `]`,
//!   `}`, an identifier, a number or a string closer the `/` is a
//!   DIVISION operator, as it is after the byte pairs `++`, `--`;
//!   after every other operator byte — the `->` arrow included
//!   (Groovy 4 arrow-case bodies take a leading slashy) — after
//!   one of the expression-continuation keywords (`return`,
//!   `case`, `else`, `throw`), at a line start and at the
//!   document start it opens a slashy string (block comments are
//!   transparent — the byte before the opener decides).
//!   Dollar-slashy strings `$/.../$` have no dedicated token: the
//!   `$` styles OPERATOR and the `/` then opens a slashy string
//!   (identical content highlighting; the delimiter bytes
//!   differ).
//! - **Hard keywords** (word list 0: the Groovy hard keyword set,
//!   case-sensitive) and **modifiers, primitive types and soft
//!   keywords** (word list 1: `public`/`static`/`final`/…, the
//!   primitive type names, `it`/`owner`/`delegate`) are word
//!   matches — except directly after a `.`, where a word is
//!   always a member name (`x.intValue` never colours `int`).
//! - **Annotations** (`@SuppressWarnings`) style `@name` as one
//!   ATTRIBUTE token; a lone `@` is an operator. Labels and label
//!   references have no dedicated style (`outer:`, `break outer`
//!   style as identifier/keyword plus operator).
//! - **Numbers** follow the cpp convention (the house rule):
//!   digit-leading runs of alphanumerics, underscores and dots
//!   (`1_000`, `0xFF`, `0b1010`, `1.5e-3`), with a `+`/`-`
//!   accepted only directly after an exponent letter.
//! - **Folding** is brace-based and style-gated: only braces
//!   styled as operators count (string content of every form and
//!   comments never do), and each line's level derives from the
//!   previous line's *stored* level word plus its own open/close
//!   delta — whole-file, per-line restart and sliding-window
//!   folds agree by construction. `fold.compact` (default on)
//!   flags blank lines.
//!
//! Structure parity note: like `bib`, `dockerfile`, `hcl`, `swift`
//! and `kotlin`, this module defines behaviour first-party rather
//! than porting a reference; it is written in the crate's house
//! style.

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
const GROOVY_WORD_LISTS: [&str; 2] = [
    "Hard keywords",
    "Modifiers, primitive types and soft keywords",
];

/// Lexical classes.
const GROOVY_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: SCE_GROOVY_DEFAULT,
        name: "SCE_GROOVY_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: SCE_GROOVY_COMMENT,
        name: "SCE_GROOVY_COMMENT",
        tags: "comment",
        description: "Comment (//, nested /* */, #! shebang)",
    },
    LexicalClass {
        value: SCE_GROOVY_KEYWORD,
        name: "SCE_GROOVY_KEYWORD",
        tags: "keyword",
        description: "Hard keyword (word list 0)",
    },
    LexicalClass {
        value: SCE_GROOVY_IDENTIFIER,
        name: "SCE_GROOVY_IDENTIFIER",
        tags: "identifier",
        description: "Identifier",
    },
    LexicalClass {
        value: SCE_GROOVY_SOFTKEYWORD,
        name: "SCE_GROOVY_SOFTKEYWORD",
        tags: "keyword type",
        description: "Modifier, primitive type or soft keyword (word list 1)",
    },
    LexicalClass {
        value: SCE_GROOVY_NUMBER,
        name: "SCE_GROOVY_NUMBER",
        tags: "number",
        description: "Number",
    },
    LexicalClass {
        value: SCE_GROOVY_STRING,
        name: "SCE_GROOVY_STRING",
        tags: "string",
        description: "String ('...', \"...\", '''...''', \"\"\"...\"\"\", /slashy/)",
    },
    LexicalClass {
        value: SCE_GROOVY_OPERATOR,
        name: "SCE_GROOVY_OPERATOR",
        tags: "operator",
        description: "Operator or delimiter (incl. the '''/\"\"\" opener tokens)",
    },
    LexicalClass {
        value: SCE_GROOVY_INTERPOLATION,
        name: "SCE_GROOVY_INTERPOLATION",
        tags: "variable interpolation",
        description: "$name / ${ ... } GString interpolation",
    },
    LexicalClass {
        value: SCE_GROOVY_ATTRIBUTE,
        name: "SCE_GROOVY_ATTRIBUTE",
        tags: "attribute",
        description: "Annotation (@SuppressWarnings)",
    },
];

/// The default hard-keyword set — the Groovy hard keywords
/// (case-sensitively). A host can override or extend it through
/// word list 0.
const DEFAULT_HARD_KEYWORDS: &[u8] =
    b"as assert break case catch class const continue def default \
do else enum extends false finally for goto if implements import in instanceof interface new null \
package return super switch this throw throws trait true try while";

/// The default modifier, primitive-type and soft-keyword starter
/// set (word list 1).
const DEFAULT_SOFT_KEYWORDS: &[u8] = b"abstract boolean byte char delegate double final float int \
it long owner private protected public short static strictfp synchronized transient volatile void";

/// The keywords after which a `/` at expression position opens a
/// slashy string (`return /re/`, `case [/a/, /b/]:`).
const SLASHY_KEYWORDS: [&[u8]; 4] = [b"return", b"case", b"else", b"throw"];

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
    )
}

/// The block-comment depth open at `pos`: scanning back with the
/// same atomic-pair rule the forward scan uses (a `/*` consumes
/// both bytes; a `*/` whose `*` is the tail of an opener — the
/// `/*/` overlap — resolves in favour of the opener), the depth is
/// the number of unmatched openers in `[0, pos)`. A pure function
/// of the document bytes; `> 0` means a block comment is open at
/// `pos`, and the value is the exact depth the forward
/// continuation needs to know when the nesting closes.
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

/// Reconstruct the triple-quoted string in effect at `pos`, as a
/// KIND-SEPARATED BALANCED BACK-SCAN over the delimiters: walking
/// back over `'''` and `"""` windows (three same-quote bytes, the
/// window fully before `pos`),
///
/// - a window styled OPERATOR is an OPENER — these are exact by
///   construction (no other construct styles three consecutive
///   quote bytes as operators); arriving at one with its kind's
///   pending count at ZERO means no closer of that kind lies
///   between it and `pos`, so its string CONTAINS `pos` — return
///   the kind (the quote byte);
/// - a window styled STRING is a closer and bumps its kind's
///   pending count, which the next opener of the same kind going
///   back consumes. A `"""` window inside `'''` content (or vice
///   versa) only ever inflates the OTHER kind's counter, so
///   foreign-kind content cannot shadow a real opener; escaped
///   windows (`\"""`) are skipped by the odd-backslash test.
///
/// This resolves the nesting a NEAREST-triple rule cannot see: a
/// triple opened inside a `${ ... }` template of an enclosing
/// triple whose closer was passed on the way back pairs with its
/// own opener, and the walk then reaches the ENCLOSING opener with
/// pending zero. A pure function of the document bytes and the
/// already-written styles — the restart discipline. Returns the
/// opening quote byte (`b'\''` for `'''`, `b'"'` for `"""`).
fn locate_triple_string(styler: &mut LexAccessor<'_>, pos: SciPosition) -> Option<u8> {
    let len = styler.length();
    let mut pending_sq = 0i32; // unmatched `'''` closers going back
    let mut pending_dq = 0i32; // unmatched `"""` closers going back
    let mut i = (pos - 3).min(len - 3);
    while i >= 0 {
        let q = styler.char_at(i);
        if (q == b'\'' || q == b'"') && styler.char_at(i + 1) == q && styler.char_at(i + 2) == q {
            let style = i32::from(styler.style_at(i));
            let escaped = style != SCE_GROOVY_OPERATOR && i >= 1 && {
                // The odd-backslash test: an escaped window is
                // string content (`\"""`), never a closer.
                let mut bs = 0;
                let mut j = i - 1;
                while j >= 0 && styler.char_at(j) == b'\\' {
                    bs += 1;
                    j -= 1;
                }
                bs % 2 == 1
            };
            if !escaped {
                let pending = if q == b'\'' {
                    &mut pending_sq
                } else {
                    &mut pending_dq
                };
                if style == SCE_GROOVY_OPERATOR {
                    if *pending == 0 {
                        // No closer of this kind between the opener
                        // and pos: its string contains pos.
                        return Some(q);
                    }
                    *pending -= 1;
                } else if style == SCE_GROOVY_STRING {
                    *pending += 1;
                }
                // COMMENT/INTERPOLATION-styled windows (comment
                // text, template bodies) are content of another
                // construct — keep scanning.
            }
        }
        i -= 1;
    }
    None
}

/// The `groovy` lexer.
pub struct LexerGroovy {
    hard_keywords: WordList,
    soft_keywords: WordList,
    props: PropSet,
    lex_classes: &'static [LexicalClass],
}

impl Default for LexerGroovy {
    /// The default configuration: the built-in hard-keyword and
    /// modifier/soft-keyword word lists and no properties set.
    fn default() -> Self {
        Self::new()
    }
}

/// The string form a STRING state run is inside. All cross-line
/// forms (the triples) reconstruct through `locate_triple_string`;
/// the single-line forms are line-local by the line-end
/// discipline.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StringKind {
    /// `'...'` — escapes, no templates.
    SingleSq,
    /// `"..."` — escapes, templates.
    SingleDq,
    /// `'''...'''` — escapes, no templates, multi-line.
    TripleSq,
    /// `"""..."""` — escapes, templates, multi-line.
    TripleDq,
    /// `/.../` — `\/` escape only, templates, line-local.
    Slashy,
}

impl LexerGroovy {
    pub fn new() -> Self {
        let mut hard_keywords = WordList::new(false);
        hard_keywords.set(DEFAULT_HARD_KEYWORDS, false);
        let mut soft_keywords = WordList::new(false);
        soft_keywords.set(DEFAULT_SOFT_KEYWORDS, false);
        Self {
            hard_keywords,
            soft_keywords,
            props: PropSet::new(),
            lex_classes: GROOVY_LEXICAL_CLASSES,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Cross-line state, all reconstructable: the string form
        // (the triple forms via the balanced back-scan, the
        // single-line forms line-local) and the block-comment
        // continuation with its exact nesting depth.
        let mut kind: Option<StringKind> = None;
        let mut block_comment = false;
        let mut comment_depth = 0i32;
        let at_line_start;
        {
            let mut styler = LexAccessor::new(doc);
            at_line_start = styler.line_start(styler.get_line(start_pos as SciPosition))
                == start_pos as SciPosition;
            if init_style == SCE_GROOVY_COMMENT {
                let depth = comment_depth_at(&mut styler, start_pos as SciPosition);
                if depth > 0 {
                    block_comment = true;
                    comment_depth = depth;
                }
            }
            if init_style == SCE_GROOVY_STRING {
                kind = match locate_triple_string(&mut styler, start_pos as SciPosition) {
                    Some(b'\'') => Some(StringKind::TripleSq),
                    Some(_) => Some(StringKind::TripleDq),
                    None => None,
                };
            }
        }
        let start_state = match init_style {
            SCE_GROOVY_COMMENT if block_comment => SCE_GROOVY_COMMENT,
            SCE_GROOVY_COMMENT => SCE_GROOVY_DEFAULT,
            // A triple-string line: reconstruct and continue as
            // content. A None verdict at a line start means the
            // degenerate seed (a closer line's newline styles
            // DEFAULT, so real content always reconstructs): fall
            // to DEFAULT defensively; mid-line it resumes the
            // nearest plausible single-line form — the documented
            // host-restart approximation.
            SCE_GROOVY_STRING if kind.is_some() => SCE_GROOVY_STRING,
            SCE_GROOVY_STRING if at_line_start => SCE_GROOVY_DEFAULT,
            SCE_GROOVY_STRING => SCE_GROOVY_STRING,
            // INTERPOLATION only occurs mid-line (it is
            // line-local): resume the enclosing string.
            SCE_GROOVY_INTERPOLATION => SCE_GROOVY_STRING,
            other => other,
        };
        let mut sc = StyleContext::new(
            start_pos as SciPositionU,
            length_doc,
            start_state,
            LexAccessor::new(doc),
        );

        // The slashy-expression-position tracker: the previous
        // significant byte (and the byte before it, for the
        // `->`/`++`/`--` pairs), recomputed within each line —
        // every line starts fresh (0 = line start), so per-line
        // restarts re-derive each decision from the line's own
        // bytes and the decisions stay pure. Block comments are
        // transparent (their bytes never update the tracker);
        // string closers set it to their closer byte (a division
        // context).
        let mut prev_byte = 0i32;
        let mut prev2_byte = 0i32;
        let mut prev_slashy_kw = false;

        'outer: while sc.more() {
            let ch = sc.ch;
            let ch_prev = sc.ch_prev;
            match sc.state {
                SCE_GROOVY_COMMENT => {
                    if block_comment {
                        if ch == i32::from(b'*') && sc.ch_next == i32::from(b'/') {
                            // Nested closer: both bytes stay in the
                            // comment segment; DEFAULT resumes once
                            // the nesting closes.
                            comment_depth -= 1;
                            sc.forward_by(2);
                            if comment_depth == 0 {
                                block_comment = false;
                                sc.set_state(SCE_GROOVY_DEFAULT);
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
                        sc.set_state(SCE_GROOVY_DEFAULT);
                    }
                }
                SCE_GROOVY_STRING => {
                    let k = kind.unwrap_or(StringKind::SingleDq);
                    if let StringKind::TripleSq | StringKind::TripleDq = k {
                        // Triple-quoted content: escapes processed,
                        // newlines are content (the restart
                        // marker), the closer may sit anywhere.
                        let triple = if k == StringKind::TripleSq {
                            b'\''
                        } else {
                            b'"'
                        };
                        if ch == i32::from(triple)
                            && sc.get_relative_char(1, b' ') == triple
                            && sc.get_relative_char(2, b' ') == triple
                        {
                            kind = None;
                            prev2_byte = prev_byte;
                            prev_byte = i32::from(triple);
                            prev_slashy_kw = false;
                            sc.forward_by(3);
                            sc.set_state(SCE_GROOVY_DEFAULT);
                            continue 'outer;
                        }
                        if ch == i32::from(b'\\') && !is_line_end(sc.ch_next) {
                            // An escaped byte is consumed atomically:
                            // `\"""` never opens a closer.
                            sc.forward_by(2);
                            continue 'outer;
                        }
                        #[allow(clippy::collapsible_if)]
                        // the collapsed form is a let-chain (Rust 1.88); MSRV is 1.85
                        if k == StringKind::TripleDq && ch == i32::from(b'$') {
                            // Rust 1.85 has no let-chains, so the
                            // template probe nests inside the guard
                            // (the probe must not run unless the
                            // earlier conditions matched).
                            if let Some(span) = template_span(&mut sc) {
                                sc.set_state(SCE_GROOVY_INTERPOLATION);
                                sc.forward_by(span);
                                sc.set_state(SCE_GROOVY_STRING);
                                continue 'outer;
                            }
                        }
                        // Any other content byte (including quotes
                        // that are not a triple, lone `$` and the
                        // newlines) styles STRING through the
                        // fall-through advance.
                    } else {
                        // Line-local forms: single-quoted,
                        // double-quoted GString, slashy.
                        if is_line_end(ch) {
                            // Unterminated: styles to the line end;
                            // the newline stays DEFAULT so the next
                            // line's restart sees a clean init style.
                            kind = None;
                            sc.set_state(SCE_GROOVY_DEFAULT);
                        } else if k == StringKind::Slashy {
                            if ch == i32::from(b'/') {
                                // The slashy closer.
                                kind = None;
                                prev2_byte = prev_byte;
                                prev_byte = ch;
                                prev_slashy_kw = false;
                                sc.forward_set_state(SCE_GROOVY_DEFAULT);
                                continue 'outer;
                            }
                            if ch == i32::from(b'\\') && sc.ch_next == i32::from(b'/') {
                                // The ONE slashy escape: `\/` is
                                // content and never closes.
                                sc.forward_by(2);
                                continue 'outer;
                            }
                            #[allow(clippy::collapsible_if)]
                            // the collapsed form is a let-chain (Rust 1.88); MSRV is 1.85
                            if ch == i32::from(b'$') {
                                if let Some(span) = template_span(&mut sc) {
                                    sc.set_state(SCE_GROOVY_INTERPOLATION);
                                    sc.forward_by(span);
                                    sc.set_state(SCE_GROOVY_STRING);
                                    continue 'outer;
                                }
                            }
                            // Any other backslash is literal content
                            // (one advance, not a pair).
                        } else if (k == StringKind::SingleDq && ch == i32::from(b'"'))
                            || (k == StringKind::SingleSq && ch == i32::from(b'\''))
                        {
                            kind = None;
                            prev2_byte = prev_byte;
                            prev_byte = ch;
                            prev_slashy_kw = false;
                            sc.forward_set_state(SCE_GROOVY_DEFAULT);
                            continue 'outer;
                        } else if k == StringKind::SingleDq && ch == i32::from(b'$') {
                            // A lone `$` (no template span following) is
                            // literal content: the fall-through advance
                            // below styles it. The nested form keeps the
                            // engine on Rust 1.85 (no let-chains).
                            #[allow(clippy::collapsible_if)]
                            // the collapsed form is a let-chain (Rust 1.88); MSRV is 1.85
                            if let Some(span) = template_span(&mut sc) {
                                sc.set_state(SCE_GROOVY_INTERPOLATION);
                                sc.forward_by(span);
                                sc.set_state(SCE_GROOVY_STRING);
                                continue 'outer;
                            }
                        } else if ch == i32::from(b'\\') && !is_line_end(sc.ch_next) {
                            // An escaped byte is consumed atomically:
                            // `\'`/`\"` never closes and `\$`
                            // suppresses a template.
                            sc.forward_by(2);
                            continue 'outer;
                        }
                        // Lone `$` in a non-template form (or before
                        // a non-template byte) is literal content.
                    }
                }
                _ => {
                    if ch == i32::from(b'/') && sc.ch_next == i32::from(b'/') {
                        // Line comment to EOL.
                        sc.set_state(SCE_GROOVY_COMMENT);
                    } else if ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                        // Block comment opener: `/*` painted COMMENT
                        // and consumed ATOMICALLY (state COMMENT +
                        // depth 1, nested from here — the `/*/`
                        // overlap resolves in favour of the opener).
                        block_comment = true;
                        comment_depth = 1;
                        sc.set_state(SCE_GROOVY_COMMENT);
                        sc.forward_by(2);
                        continue 'outer;
                    } else if ch == i32::from(b'#')
                        && sc.current_pos == 0
                        && sc.ch_next == i32::from(b'!')
                    {
                        // Shebang line at the document start.
                        sc.set_state(SCE_GROOVY_COMMENT);
                    } else if ch == i32::from(b'"') || ch == i32::from(b'\'') {
                        let is_dq = ch == i32::from(b'"');
                        let q = if is_dq { b'"' } else { b'\'' };
                        if sc.get_relative_char(1, b' ') == q && sc.get_relative_char(2, b' ') == q
                        {
                            // Triple opener `'''`/`"""` — styled
                            // OPERATOR (the heredoc-opener
                            // discipline) so the balanced back-scan
                            // always finds openers by style; the
                            // content (which may start on this very
                            // line) runs in the STRING state.
                            sc.set_state(SCE_GROOVY_OPERATOR);
                            sc.forward_by(3);
                            kind = Some(if is_dq {
                                StringKind::TripleDq
                            } else {
                                StringKind::TripleSq
                            });
                            sc.set_state(SCE_GROOVY_STRING);
                            continue 'outer;
                        }
                        // A plain single-line string; the opener
                        // byte styles STRING with the state.
                        kind = Some(if is_dq {
                            StringKind::SingleDq
                        } else {
                            StringKind::SingleSq
                        });
                        sc.set_state(SCE_GROOVY_STRING);
                    } else if ch == i32::from(b'/') {
                        // Slashy string or division: gated on the
                        // expression-position tracker. Division
                        // contexts: the closing delimiters `)`/`]`/
                        // `}` and any string closer (`"`, `'`, the
                        // slashy `/` itself), the pairs `++`/`--`,
                        // and an identifier, number or annotation
                        // byte that is not one of the
                        // expression-continuation keywords. The `->`
                        // arrow is an expression position (Groovy 4
                        // arrow-case bodies take a leading slashy).
                        let opens = prev_byte == 0
                            || !(prev_byte == i32::from(b')')
                                || prev_byte == i32::from(b']')
                                || prev_byte == i32::from(b'}')
                                || prev_byte == i32::from(b'"')
                                || prev_byte == i32::from(b'\'')
                                || prev_byte == i32::from(b'/')
                                || ((prev_byte == i32::from(b'+')
                                    || prev_byte == i32::from(b'-'))
                                    && prev2_byte == prev_byte)
                                || (is_ident_char(prev_byte) && !prev_slashy_kw));
                        if opens {
                            kind = Some(StringKind::Slashy);
                            sc.set_state(SCE_GROOVY_STRING);
                            sc.forward();
                            continue 'outer;
                        }
                        sc.set_state(SCE_GROOVY_OPERATOR);
                        sc.forward_set_state(SCE_GROOVY_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'@')
                        && is_ident_char(i32::from(sc.get_relative_char(1, b' ')))
                    {
                        // Annotation `@name`.
                        let mut n = 1;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            n += 1;
                        }
                        prev2_byte = prev_byte;
                        prev_byte = i32::from(sc.get_relative_char(n - 1, b' '));
                        prev_slashy_kw = false;
                        sc.set_state(SCE_GROOVY_ATTRIBUTE);
                        sc.forward_by(n);
                        sc.set_state(SCE_GROOVY_DEFAULT);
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
                        sc.set_state(SCE_GROOVY_NUMBER);
                        prev2_byte = prev_byte;
                        prev_byte = i32::from(sc.get_relative_char(n - 1, b' '));
                        prev_slashy_kw = false;
                        sc.forward_by(n);
                        sc.set_state(SCE_GROOVY_DEFAULT);
                        continue 'outer;
                    } else if is_ident_char(ch) && !is_ident_char(ch_prev) {
                        // A word token: hard keyword, modifier or
                        // identifier by the word lists — except
                        // directly after a `.`, where a word is
                        // always a member name.
                        let mut word = Vec::new();
                        let mut n = 0;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            word.push(sc.get_relative_char(n, b' '));
                            n += 1;
                        }
                        prev2_byte = prev_byte;
                        prev_byte = i32::from(sc.get_relative_char(n - 1, b' '));
                        if ch_prev != i32::from(b'.') {
                            if self.hard_keywords.in_list(&word) {
                                prev_slashy_kw = SLASHY_KEYWORDS.iter().any(|kw| word == *kw);
                                sc.set_state(SCE_GROOVY_KEYWORD);
                                sc.forward_by(n);
                                sc.set_state(SCE_GROOVY_DEFAULT);
                                continue 'outer;
                            }
                            if self.soft_keywords.in_list(&word) {
                                prev_slashy_kw = false;
                                sc.set_state(SCE_GROOVY_SOFTKEYWORD);
                                sc.forward_by(n);
                                sc.set_state(SCE_GROOVY_DEFAULT);
                                continue 'outer;
                            }
                        }
                        prev_slashy_kw = false;
                        sc.set_state(SCE_GROOVY_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_GROOVY_DEFAULT);
                        continue 'outer;
                    } else if is_operator_char(ch) {
                        sc.set_state(SCE_GROOVY_OPERATOR);
                        prev2_byte = prev_byte;
                        prev_byte = ch;
                        prev_slashy_kw = false;
                        sc.forward_set_state(SCE_GROOVY_DEFAULT);
                        continue 'outer;
                    }
                }
            }
            // A newline in the DEFAULT state (bare, or the reset
            // of a line comment / unterminated single-line form)
            // restarts the expression-position tracker: the next
            // line's first `/` is at a line start.
            if sc.state == SCE_GROOVY_DEFAULT && is_line_end(ch) {
                prev_byte = 0;
                prev2_byte = 0;
                prev_slashy_kw = false;
            }
            sc.forward();
        }
        sc.complete();
    }
}

/// The template span at the current `$` byte: None when the `$`
/// does not start a template (`\$` is handled by the caller's
/// escape pair; a lone `$` stays content), the byte length of
/// `$name` (with the dotted chain — the Groovy grammar templates
/// the qualified name) or `${ ... }` (brace-depth aware, always
/// line-local: an unterminated `${` runs to the line end) when it
/// does.
fn template_span(sc: &mut StyleContext<'_>) -> Option<isize> {
    let after = i32::from(sc.get_relative_char(1, b' '));
    if after == i32::from(b'{') {
        // Byte-counted scan, character-counted advance:
        // `forward_by` moves by CHARACTERS in multi-byte
        // documents, so count the character starts in the scanned
        // span (trail bytes 0x80-0xBF are continuations) or the
        // advance would overshoot the token end.
        let mut n = 0; // bytes scanned past `${`
        let mut chars = 0isize; // characters to advance past `${`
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
        // `${` plus the scanned characters.
        Some(2 + chars)
    } else if is_alpha(after) || after == i32::from(b'_') {
        // `$name` with a dotted chain: identifier, then
        // (`.` identifier)*, never a trailing dot.
        let mut n = 1isize;
        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
            n += 1;
        }
        loop {
            if i32::from(sc.get_relative_char(n, b' ')) == i32::from(b'.') && {
                let c = i32::from(sc.get_relative_char(n + 1, b' '));
                is_alpha(c) || c == i32::from(b'_')
            } {
                n += 2;
                while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                    n += 1;
                }
            } else {
                break;
            }
        }
        Some(n)
    } else {
        None
    }
}

fn is_alpha(ch: i32) -> bool {
    (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
        || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
}

impl Lexer5 for LexerGroovy {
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
        // hard-keyword set, slot 1 the modifiers, primitive types
        // and soft keywords.
        let mut out = String::new();
        for desc in GROOVY_WORD_LISTS {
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
        // Level bookkeeping, brace-based and style-gated: only
        // braces styled OPERATOR count (string content of every
        // form and comments are excluded by their styles). Each
        // line's level derives from the PREVIOUS line's stored
        // level word plus its own delta — restart- and window-safe
        // by construction.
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
                if i32::from(styler.style_at(p)) == SCE_GROOVY_OPERATOR {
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
        "groovy".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_GROOVY
    }
}

/// Module descriptor for the `groovy` lexer.
pub static LM_GROOVY: LexerModule = LexerModule {
    language: SCLEX_GROOVY,
    language_name: "groovy",
    word_list_descriptions: Some(&GROOVY_WORD_LISTS),
    lex_classes: GROOVY_LEXICAL_CLASSES,
    factory: || Box::new(LexerGroovy::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDocument;

    /// Style (and fold) the document whole-file with `fold=1`.
    fn styled_doc(text: &[u8]) -> TestDocument {
        let mut lexer = LM_GROOVY.create();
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
        let mut lexer = LM_GROOVY.create();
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

    /// The CRLF twin: every `\n` gains a `\r` prefix; the twin must
    /// style identically on the original's bytes (the campaign's
    /// CRLF-content comparison).
    fn crlf_twin_equal(text: &[u8]) {
        let whole = styles_of(text);
        let mut crlf = Vec::new();
        for &b in text {
            if b == b'\n' {
                crlf.push(b'\r');
            }
            crlf.push(b);
        }
        let crlf_styles = styles_of(&crlf);
        let mut ci = 0usize;
        for (pos, &b) in text.iter().enumerate() {
            while crlf.get(ci) == Some(&b'\r') {
                ci += 1;
            }
            assert_eq!(
                crlf_styles[ci],
                whole[pos],
                "style mismatch at twin byte {ci} (orig {pos}, byte {:?})",
                char::from(b)
            );
            ci += 1;
        }
    }

    #[test]
    fn hard_and_soft_keywords() {
        let text = b"public int count = 0\ndef x = this.class\n";
        let s = styles_of(text);
        // Modifiers and primitive types (word list 1).
        assert_eq!(s[at(text, b"public")], SCE_GROOVY_SOFTKEYWORD as u8);
        assert_eq!(s[at(text, b"int")], SCE_GROOVY_SOFTKEYWORD as u8);
        // Hard keywords (word list 0).
        assert_eq!(s[at(text, b"def")], SCE_GROOVY_KEYWORD as u8);
        assert_eq!(s[at(text, b"this")], SCE_GROOVY_KEYWORD as u8);
        // Plain identifiers.
        assert_eq!(s[at(text, b"count")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"x =")], SCE_GROOVY_IDENTIFIER as u8);
        // After a `.`, a word is a member name, never a keyword.
        assert_eq!(s[at(text, b".class") + 1], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b".class")], SCE_GROOVY_OPERATOR as u8);
        // Numbers and operators.
        assert_eq!(s[at(text, b"= 0")], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[at(text, b"= 0") + 2], SCE_GROOVY_NUMBER as u8);
    }

    #[test]
    fn it_is_a_soft_keyword_in_closures() {
        let text = b"list.each { it -> it * 2 }\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"it ->")], SCE_GROOVY_SOFTKEYWORD as u8);
        assert_eq!(s[at(text, b"it *")], SCE_GROOVY_SOFTKEYWORD as u8);
        assert_eq!(s[at(text, b"list.each")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"each {") + 5], SCE_GROOVY_OPERATOR as u8);
    }

    #[test]
    fn comments_nested_with_restart() {
        let text = b"/* outer /* inner */ still outer */ code = 1\n// tail\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"outer")], SCE_GROOVY_COMMENT as u8);
        assert_eq!(s[at(text, b"inner")], SCE_GROOVY_COMMENT as u8);
        assert_eq!(s[at(text, b"still")], SCE_GROOVY_COMMENT as u8);
        assert_eq!(s[at(text, b"code =")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"tail")], SCE_GROOVY_COMMENT as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn comment_overlap_slash_star_slash() {
        // `/*/` opens (the forward scan consumes `/*` atomically; the
        // back-scan resolves the overlap in favour of the opener).
        let text = b"a = 1 /*/ still comment */ b = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"still")], SCE_GROOVY_COMMENT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn single_quoted_strings_have_no_templates() {
        let text = b"def a = 'lit $x tail'\ndef b = 'it\\'s'\n";
        let s = styles_of(text);
        let q = at(text, b"'lit");
        assert_eq!(s[q], SCE_GROOVY_STRING as u8);
        // `$x` is literal content in a single-quoted string.
        assert_eq!(s[at(text, b"$x tail")], SCE_GROOVY_STRING as u8);
        // The escaped quote never closes; the last quote does.
        let esc = at(text, b"'it\\'s");
        assert_eq!(s[esc + 3], SCE_GROOVY_STRING as u8);
        let closing = text.iter().rposition(|&b| b == b'\'').expect("close");
        assert_eq!(s[closing], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closing + 1], SCE_GROOVY_DEFAULT as u8);
    }

    #[test]
    fn gstring_templates_with_dotted_chains() {
        let text = b"def s = \"a $user.name.b and ${count + 1} \\$lit \\\"q\\\"\"\n";
        let s = styles_of(text);
        let q = at(text, b"\"a $user");
        assert_eq!(s[q], SCE_GROOVY_STRING as u8);
        // `$user.name.b` templates the QUALIFIED name (the Groovy
        // grammar, unlike Kotlin's simple `$name`).
        let t1 = at(text, b"$user.name.b");
        assert_eq!(s[t1], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[t1 + 5], SCE_GROOVY_INTERPOLATION as u8); // the `.` chain
        assert_eq!(s[t1 + 11], SCE_GROOVY_INTERPOLATION as u8); // the final `b`
        assert_eq!(s[t1 + 12], SCE_GROOVY_STRING as u8); // the space after
        // `${count + 1}` through the closing brace.
        let t2 = at(text, b"${count");
        assert_eq!(s[t2], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"1}") + 1], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"1}") + 2], SCE_GROOVY_STRING as u8);
        // `\$` suppresses the template: `lit` stays string.
        let sup = at(text, b"\\$lit");
        assert_eq!(s[sup], SCE_GROOVY_STRING as u8);
        assert_eq!(s[sup + 1], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"lit \\\"")], SCE_GROOVY_STRING as u8);
        // The escaped quotes never close; the last quote does.
        let closing = text.iter().rposition(|&b| b == b'"').expect("close");
        assert_eq!(s[closing], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closing + 1], SCE_GROOVY_DEFAULT as u8);
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        let text = b"a = \"dangling\nb = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"dangling") + 7], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"dangling") + 8], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"2\n")], SCE_GROOVY_NUMBER as u8);
    }

    #[test]
    fn slashy_strings_vs_division() {
        let text =
            b"def re = /a+b/\ng = f(x) / 2\nreturn /x/\nh = s.size() / total\ni++ / 2\nk = 1 -> /q/\n";
        let s = styles_of(text);
        // After `=`: a slashy string; opener, content and closer
        // style STRING.
        let re = at(text, b"/a+b/");
        assert_eq!(s[re], SCE_GROOVY_STRING as u8);
        assert_eq!(s[re + 4], SCE_GROOVY_STRING as u8);
        assert_eq!(s[re + 5], SCE_GROOVY_DEFAULT as u8);
        // After `)`: division.
        assert_eq!(s[at(text, b") / 2") + 2], SCE_GROOVY_OPERATOR as u8);
        // After the `return` keyword: a slashy string.
        assert_eq!(s[at(text, b"/x/")], SCE_GROOVY_STRING as u8);
        // After `)`: division again.
        assert_eq!(s[at(text, b"size() /") + 7], SCE_GROOVY_OPERATOR as u8);
        // After the `++` pair: division (postfix).
        assert_eq!(s[at(text, b"i++ /") + 4], SCE_GROOVY_OPERATOR as u8);
        // After the `->` arrow: expression position — a slashy
        // string (Groovy 4 arrow-case bodies).
        let arrow = at(text, b"-> /q/");
        assert_eq!(s[arrow + 3], SCE_GROOVY_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn slashy_escapes_and_templates() {
        let text = b"def u = /a\\/b ${id} c/\n";
        let s = styles_of(text);
        let u = at(text, b"/a\\/b");
        assert_eq!(s[u], SCE_GROOVY_STRING as u8);
        // `\/` never closes; the real closer is the final `/`.
        assert_eq!(s[u + 3], SCE_GROOVY_STRING as u8);
        // Templates are ACTIVE in slashy strings.
        assert_eq!(s[at(text, b"${id}")], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"c/")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"c/") + 2], SCE_GROOVY_DEFAULT as u8);
        // Unterminated: styles to the line end, newline DEFAULT.
        let text2 = b"def w = /dangling\nb = 2\n";
        let s2 = styles_of(text2);
        assert_eq!(s2[at(text2, b"dangling") + 7], SCE_GROOVY_STRING as u8);
        assert_eq!(s2[at(text2, b"dangling") + 8], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(s2[at(text2, b"b =")], SCE_GROOVY_IDENTIFIER as u8);
    }

    #[test]
    fn triple_single_quoted_has_no_templates() {
        let text = b"def a = '''no $templ here'''\nb = 2\n";
        let s = styles_of(text);
        // The opener token styles OPERATOR; content and closer
        // STRING.
        let op = at(text, b"'''no");
        assert_eq!(s[op], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[op + 2], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[op + 3], SCE_GROOVY_STRING as u8);
        // `$templ` is literal content in a triple-single string.
        assert_eq!(s[at(text, b"$templ")], SCE_GROOVY_STRING as u8);
        let closer = at(text, b"here'''");
        assert_eq!(s[closer + 4], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closer + 6], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closer + 7], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_GROOVY_IDENTIFIER as u8);
    }

    #[test]
    fn triple_double_quoted_templates() {
        let text = b"def s = \"\"\"x ${1 + 2} y $z w\"\"\" + q\n";
        let s = styles_of(text);
        let op = at(text, b"\"\"\"x");
        assert_eq!(s[op + 2], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[op + 3], SCE_GROOVY_STRING as u8);
        // Both template forms inside the content.
        assert_eq!(s[at(text, b"${1")], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"$z")], SCE_GROOVY_INTERPOLATION as u8);
        // The closer may sit mid-line; the rest of the line is code.
        let closer = at(text, b"w\"\"\" +");
        assert_eq!(s[closer + 2], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closer + 4], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(s[at(text, b"+ q")], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[at(text, b"q\n")], SCE_GROOVY_IDENTIFIER as u8);
    }

    #[test]
    fn triple_multiline_restart_with_foreign_triples() {
        // A `'''` window inside `"""` content: the kind-separated
        // balanced walk must not let it shadow the real opener.
        let text = b"def doc = \"\"\"first\nline $x tail\n''' inside\n\"\"\" + y\nafter = 1\n";
        let s = styles_of(text);
        let op = at(text, b"\"\"\"first");
        assert_eq!(s[op + 2], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[op + 3], SCE_GROOVY_STRING as u8);
        // Content on the opener line, and its newline (the restart
        // marker), style STRING.
        assert_eq!(s[op + 8], SCE_GROOVY_STRING as u8);
        // Templates inside the content.
        assert_eq!(s[at(text, b"$x tail")], SCE_GROOVY_INTERPOLATION as u8);
        // `'''` inside `"""` content styles STRING (content of the
        // other kind, never an opener).
        let foreign = at(text, b"''' inside");
        assert_eq!(s[foreign], SCE_GROOVY_STRING as u8);
        assert_eq!(s[foreign + 2], SCE_GROOVY_STRING as u8);
        // The closer can sit mid-line; the rest of the line is code.
        let closer = at(text, b"\"\"\" + y");
        assert_eq!(s[closer + 2], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closer + 3], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(s[at(text, b"after =")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn triple_reopener_mid_line() {
        // The reconstruction must pick the SECOND opener when the
        // first triple string closed before the restart point.
        let text = b"def a = \"\"\"x\"\"\" + \"\"\"y\nstill open\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"still open")], SCE_GROOVY_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn triple_nested_in_template_restart() {
        // A triple string opened INSIDE a `${ ... }` template of an
        // enclosing triple: the restart after the inner string
        // closed sits in the OUTER string's content. The template
        // span styles INTERPOLATION wholesale (transparent to the
        // balanced walk), which is what makes this exact.
        let text = b"def s = \"\"\"a ${\"\"\"b\"\"\"} c\nstill content\n\"\"\" + x\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"a ${")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"${\"\"\"b")], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"b\"\"\"}") + 4], SCE_GROOVY_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"still content")], SCE_GROOVY_STRING as u8);
        let closer = at(text, b"\"\"\" + x");
        assert_eq!(s[closer + 2], SCE_GROOVY_STRING as u8);
        assert_eq!(s[closer + 3], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn triple_escaped_windows_do_not_close() {
        // `\"""` is an escaped quote plus two content quotes: the
        // string continues. The balanced walk skips the escaped
        // window by the odd-backslash test.
        let text = b"def s = \"\"\"a\\\"\"\"b\nc\n\"\"\" + 1\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"a\\\"\"\"b")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"b\nc") + 2], SCE_GROOVY_STRING as u8);
        // `c` on line 1 is still content; line 2 carries the closer.
        assert_eq!(s[at(text, b"c\n\"\"\"")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"\"\"\" +") + 3], SCE_GROOVY_DEFAULT as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn triple_unterminated_covers_document() {
        let text = b"def s = '''body\nno closer";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"body")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"closer")], SCE_GROOVY_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn dollar_slashy_fallback() {
        // No dedicated token: the `$` styles OPERATOR and the `/`
        // then opens a slashy string (identical content
        // highlighting; the delimiter bytes differ).
        let text = b"def p = $/ab*c/$\n";
        let s = styles_of(text);
        let dollar = at(text, b"$/ab");
        assert_eq!(s[dollar], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[dollar + 1], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"ab*c")], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"c/$") + 1], SCE_GROOVY_STRING as u8);
        assert_eq!(s[at(text, b"c/$") + 2], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn numbers() {
        let text = b"a = 1_000 + 0xFF + 0b1010 + 1.5e-3 + .5\n";
        let s = styles_of(text);
        for needle in [&b"1_000"[..], b"0xFF", b"0b1010", b"1.5e-3", b".5"] {
            assert_eq!(s[at(text, needle)], SCE_GROOVY_NUMBER as u8);
        }
        assert_eq!(s[at(text, b"1.5e-3") + 5], SCE_GROOVY_NUMBER as u8);
    }

    #[test]
    fn annotations_shebang_labels() {
        let text = b"#!/usr/bin/env groovy\n@Deprecated\nouter: for (i in 1..2) break outer\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_GROOVY_COMMENT as u8);
        assert_eq!(s[at(text, b"usr")], SCE_GROOVY_COMMENT as u8);
        // Annotation.
        let dep = at(text, b"@Deprecated");
        assert_eq!(s[dep], SCE_GROOVY_ATTRIBUTE as u8);
        assert_eq!(s[dep + 10], SCE_GROOVY_ATTRIBUTE as u8);
        // Labels have no dedicated style: identifier plus operator.
        assert_eq!(s[at(text, b"outer:")], SCE_GROOVY_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"outer:") + 5], SCE_GROOVY_OPERATOR as u8);
        assert_eq!(s[at(text, b"break")], SCE_GROOVY_KEYWORD as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn per_line_restart_convergence() {
        // The restart battery on one page: nesting, single-line
        // strings with templates, slashy strings and division, both
        // triple forms, foreign triples inside content, closures.
        let text = b"package demo\n\n@Deprecated\nclass Repo {\n    /* block\n       /* nested */ still */\n    def load(int n) { n / 2 }\n    def s = 'lit $x'\n    def g = \"a ${n + 1} \\\"q\\\" b\"\n    def re = /a\\/b/\n    def doc = \"\"\"line $g\ncontinued ''' x\n\"\"\" + 'z'\n    def t = '''plain\nno $tmpl\n'''\n    return doc + re\n}\n";
        let whole = styles_of(text);
        assert_eq!(per_line_styles(text), whole);
        crlf_twin_equal(text);
    }

    #[test]
    fn brace_folding() {
        let text =
            b"class Repo {\n    def a() {\n        return 1\n    }\n    var x = 1\n}\ndef b() {\n}\n";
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
        let text = b"s = \"{{{ x\"\nt = \"\"\"\n{{{\n\"\"\" + /y/\nlet u = 1\n";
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
        let mut lexer = LM_GROOVY.create();
        lexer.word_list_set(0, b"customword");
        let mut doc = TestDocument::new();
        doc.set(text);
        lexer.lex(0, doc.length(), 0, &mut doc);
        let s = doc.styles_text().to_vec();
        assert_eq!(s[0], SCE_GROOVY_KEYWORD as u8);
        // The defaults are gone once slot 0 is overridden.
        let mut lexer2 = LM_GROOVY.create();
        lexer2.word_list_set(0, b"customword");
        let mut doc2 = TestDocument::new();
        doc2.set(b"def x = 1\n");
        lexer2.lex(0, doc2.length(), 0, &mut doc2);
        let s2 = doc2.styles_text().to_vec();
        assert_eq!(s2[0], SCE_GROOVY_IDENTIFIER as u8);
    }
}
