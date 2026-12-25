//! First-party `swift` lexer — the Swift language — Phase 5, beyond
//! the reference catalogue (behind the `extended` feature).
//!
//! There is no Lexilla `swift` module, so this implementation IS the
//! specification; the evidence bar is the one the roadmap sets for
//! first-party lexers: hand-verified fixtures (whole document,
//! per-line restart, CRLF/LF — the unit tests here and the
//! differential manifest), folding, metadata and full property-
//! campaign coverage under the feature. The design choices:
//!
//! - **Comments**: `//` runs to the line end; `/* ... */` spans lines
//!   and NESTS per the Swift grammar — the forward scan tracks depth
//!   (each `/*` +1, each `*/` -1, exit at zero, delimiters consumed
//!   atomically so the `/*/` overlap favours the opener exactly like
//!   the Swift parser). A restart inside a block comment reconstructs
//!   the EXACT depth by scanning back with the same atomic-pair rule
//!   (`comment_depth_at`) — a pure function of the document bytes.
//!   `#!` at the document start is a shebang comment line.
//! - **Strings** come in three line-disciplined forms. Single-line
//!   `"..."` with escapes (an escaped byte is skipped atomically, so
//!   `"a\\("` keeps the paren literal) and `\( ... )` interpolation,
//!   paren-depth aware and never past the line end; an unterminated
//!   quote styles to the line end and leaves the newline DEFAULT —
//!   the dockerfile/hcl discipline, so no single-line string ever
//!   spans a restart boundary. Raw strings `#"..."#` (any number of
//!   pounds) close only on a quote followed by that many pounds, and
//!   interpolate through `\#( ... )`; they are single-line too. Both
//!   styles share `SCE_SWIFT_STRING`.
//! - **Multi-line strings** `""" ... """` are the one multi-line
//!   construct: the opener token (`"""` followed by only whitespace
//!   to the line end — the Swift grammar's own shape) styles
//!   OPERATOR, exactly the hcl heredoc-opener discipline, and the
//!   opener line's newline styles STRING so every following line
//!   start carries the reconstructable init style; the content lines
//!   and the closing delimiter line (a line whose content is
//!   whitespace, `"""` and nothing else, per the grammar's
//!   indentation rules) style STRING through their newlines. A
//!   restart inside a multi-line string reconstructs it by scanning
//!   back over already-styled lines to the opener line (the first
//!   going back whose first byte is not STRING-styled — the styled
//!   back-scan, mirrored from `dockerfile`/`hcl`), then verifies
//!   forward that the restart position lies at or before the closing
//!   delimiter; styling stays a pure function of (document, styles,
//!   position), the campaign's invariant. Interpolation `\(...)` is
//!   line-local inside the content, as in single-line strings.
//! - **Numbers** are digit-leading runs of alphanumerics,
//!   underscores and dots (the cpp convention: `1_000`, `0x1Fp2`,
//!   `1.5e-3`, `0o17`, `0b1010`), with a `+`/`-` accepted only
//!   directly after an exponent letter; `.5` counts when a digit
//!   follows the dot and no word byte precedes it.
//! - **Attributes** (`@available`, `@objc`) style `@name` as one
//!   ATTRIBUTE token; **directives** (`#if`, `#selector(...)` style
//!   `#name` as DIRECTIVE, and `#!` only at the document start is
//!   the shebang comment).
//! - **Keywords** (word list 0: the Swift reserved words,
//!   case-sensitive) and **type names** (word list 1: a starter set
//!   of the built-in and protocol types, overridable) are word
//!   matches — except directly after a `.`, where a word is always a
//!   member name (`x.default` never colours `default`). Backtick-
//!   quoted identifiers (`` `if` ``) style IDENTIFIER through the
//!   closing backtick.
//! - **Folding** is brace-based and style-gated: only braces styled
//!   as operators count (strings, multi-line content and comments
//!   never do), and each line's level derives from the previous
//!   line's *stored* level word plus its own open/close delta —
//!   whole-file, per-line restart and sliding-window folds agree by
//!   construction. `fold.compact` (default on) flags blank lines.
//!
//! Structure parity note: like `bib`, `dockerfile` and `hcl`, this
//! module defines behaviour first-party rather than porting a
//! reference; it is written in the crate's house style.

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
const SWIFT_WORD_LISTS: [&str; 2] = ["Keywords", "Type names"];

/// Lexical classes.
const SWIFT_LEXICAL_CLASSES: &[LexicalClass] = &[
    LexicalClass {
        value: SCE_SWIFT_DEFAULT,
        name: "SCE_SWIFT_DEFAULT",
        tags: "default",
        description: "White space",
    },
    LexicalClass {
        value: SCE_SWIFT_COMMENT,
        name: "SCE_SWIFT_COMMENT",
        tags: "comment",
        description: "Comment (//, nested /* */, #! shebang)",
    },
    LexicalClass {
        value: SCE_SWIFT_KEYWORD,
        name: "SCE_SWIFT_KEYWORD",
        tags: "keyword",
        description: "Keyword (word list 0)",
    },
    LexicalClass {
        value: SCE_SWIFT_IDENTIFIER,
        name: "SCE_SWIFT_IDENTIFIER",
        tags: "identifier",
        description: "Identifier (incl. backtick-quoted)",
    },
    LexicalClass {
        value: SCE_SWIFT_TYPE,
        name: "SCE_SWIFT_TYPE",
        tags: "type",
        description: "Type name (word list 1)",
    },
    LexicalClass {
        value: SCE_SWIFT_NUMBER,
        name: "SCE_SWIFT_NUMBER",
        tags: "number",
        description: "Number",
    },
    LexicalClass {
        value: SCE_SWIFT_STRING,
        name: "SCE_SWIFT_STRING",
        tags: "string",
        description: "String (single-line, raw #\"...\"#, multi-line content)",
    },
    LexicalClass {
        value: SCE_SWIFT_OPERATOR,
        name: "SCE_SWIFT_OPERATOR",
        tags: "operator",
        description: "Operator or delimiter (incl. the \"\"\" opener token)",
    },
    LexicalClass {
        value: SCE_SWIFT_INTERPOLATION,
        name: "SCE_SWIFT_INTERPOLATION",
        tags: "variable interpolation",
        description: "\\( ... ) interpolation inside a string",
    },
    LexicalClass {
        value: SCE_SWIFT_ATTRIBUTE,
        name: "SCE_SWIFT_ATTRIBUTE",
        tags: "attribute",
        description: "Attribute (@available, @objc, ...)",
    },
    LexicalClass {
        value: SCE_SWIFT_DIRECTIVE,
        name: "SCE_SWIFT_DIRECTIVE",
        tags: "preprocessor directive",
        description: "Compiler directive (#if, #selector, ...)",
    },
];

/// The default keyword set — the Swift reserved words
/// (case-sensitively; `self`/`Self` are distinct). A host can
/// override or extend it through word list 0.
const DEFAULT_KEYWORDS: &[u8] = b"associatedtype class deinit enum extension \
fallthrough fileprivate func import init inout internal let open operator private \
precedencegroup protocol public rethrows static struct subscript typealias var \
break case catch continue default defer do else for guard if in repeat return \
throw switch where while as any false is nil self Self super throws true try \
await each some";

/// The default type-name starter set (word list 1): the built-in
/// value types and the most common protocols.
const DEFAULT_TYPES: &[u8] = b"Any AnyObject Array Bool Character Codable \
Comparable Dictionary Double Equatable Error Float Hashable Identifiable Int \
Int16 Int32 Int64 Int8 Optional Range ClosedRange Sendable Set String Substring \
UInt UInt16 UInt32 UInt64 UInt8 Void";

fn is_ident_char(ch: i32) -> bool {
    is_alpha_numeric(ch) || ch == i32::from(b'_')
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
                // A genuine closer.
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

/// Whether the line `line` is a multi-line-string CLOSING delimiter:
/// whitespace, then `"""`, then nothing but whitespace — the Swift
/// grammar's closing shape (indentation allowed, content forbidden).
fn is_ml_closer_line(styler: &mut LexAccessor<'_>, line: SciPosition) -> bool {
    let start = styler.line_start(line);
    let end = line_content_end(styler, line);
    let mut t = start;
    while t < end && is_a_space_or_tab(i32::from(styler.char_at(t))) {
        t += 1;
    }
    if end - t < 3 {
        return false;
    }
    styler.char_at(t) == b'"'
        && styler.char_at(t + 1) == b'"'
        && styler.char_at(t + 2) == b'"'
        && (t + 3..end).all(|p| is_a_space_or_tab(i32::from(styler.char_at(p))))
}

/// Whether the line `line` carries a multi-line-string OPENER: a
/// `"""` whose first quote is not STRING-styled (a `"""` inside a
/// string on that line is content of the string, never an opener)
/// and whose remainder to the line end is whitespace only — the
/// grammar's opening shape (nothing may follow the opening
/// delimiter). Returns the opener's byte position.
fn ml_opener_on_line(styler: &mut LexAccessor<'_>, line: SciPosition) -> Option<SciPosition> {
    let start = styler.line_start(line);
    let end = line_content_end(styler, line);
    let mut i = start;
    while i + 3 <= end {
        if styler.char_at(i) == b'"'
            && styler.char_at(i + 1) == b'"'
            && styler.char_at(i + 2) == b'"'
            && i32::from(styler.style_at(i)) != SCE_SWIFT_STRING
            && (i + 3..end).all(|p| is_a_space_or_tab(i32::from(styler.char_at(p))))
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Reconstruct the multi-line string in effect at `pos`: walk back
/// while the previous line's first byte is STRING-styled (content and
/// closing-delimiter lines; the opener's first byte is code- or
/// OPERATOR-styled precisely because the opener token styles
/// OPERATOR), find the `"""` opener on the first non-STRING-styled
/// line going back, then verify forward that `pos` lies at or before
/// the closing delimiter line (an unterminated multi-line string
/// covers the rest of the document). A pure function of the document
/// bytes and the already-written styles — the restart discipline,
/// mirrored from `dockerfile`/`hcl`.
fn locate_ml_string(styler: &mut LexAccessor<'_>, pos: SciPosition) -> bool {
    let mut line = styler.get_line(pos);
    if line <= 0 {
        return false;
    }
    line -= 1;
    let opener_line = loop {
        if line < 0 {
            return false;
        }
        if i32::from(styler.style_at(styler.line_start(line))) == SCE_SWIFT_STRING {
            // A content or closing-delimiter line: keep walking back
            // to the opener.
            line -= 1;
            continue;
        }
        // The first non-STRING-styled line going back carries the
        // opener (if it is not one, this is not a multi-line
        // string at `pos`).
        break line;
    };
    if ml_opener_on_line(styler, opener_line).is_none() {
        return false;
    }
    // Verify forward: `pos` must lie at or before the closing
    // delimiter line's end (or inside an unterminated body).
    let mut body = opener_line + 1;
    loop {
        let bstart = styler.line_start(body);
        if bstart >= styler.length() {
            return true; // Unterminated: covers the document.
        }
        let bend = line_content_end(styler, body);
        if is_ml_closer_line(styler, body) {
            return pos <= bend;
        }
        if pos <= bend {
            return true;
        }
        body += 1;
    }
}

/// The `swift` lexer.
pub struct LexerSwift {
    keywords: WordList,
    types: WordList,
    props: PropSet,
    lex_classes: &'static [LexicalClass],
}

impl Default for LexerSwift {
    /// The default configuration: the built-in keyword and type-name
    /// word lists and no properties set.
    fn default() -> Self {
        Self::new()
    }
}

impl LexerSwift {
    pub fn new() -> Self {
        let mut keywords = WordList::new(false);
        keywords.set(DEFAULT_KEYWORDS, false);
        let mut types = WordList::new(false);
        types.set(DEFAULT_TYPES, false);
        Self {
            keywords,
            types,
            props: PropSet::new(),
            lex_classes: SWIFT_LEXICAL_CLASSES,
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Cross-line state, all reconstructable: the multi-line
        // string (active, and whether the previous line was the
        // closing delimiter) and the block-comment continuation with
        // its exact nesting depth.
        let mut ml_active = false;
        let mut ml_seen = false;
        let mut block_comment = false;
        let mut comment_depth = 0i32;
        let at_line_start;
        {
            let mut styler = LexAccessor::new(doc);
            at_line_start = styler.line_start(styler.get_line(start_pos as SciPosition))
                == start_pos as SciPosition;
            if init_style == SCE_SWIFT_COMMENT {
                let depth = comment_depth_at(&mut styler, start_pos as SciPosition);
                if depth > 0 {
                    block_comment = true;
                    comment_depth = depth;
                }
            }
            if init_style == SCE_SWIFT_STRING
                && locate_ml_string(&mut styler, start_pos as SciPosition)
            {
                // The init style's line is multi-line-string content
                // (or the delimiter); a None verdict means the plain
                // single-line continuation — which resumes directly.
                ml_active = true;
            }
        }
        let start_state = match init_style {
            SCE_SWIFT_COMMENT if block_comment => SCE_SWIFT_COMMENT,
            SCE_SWIFT_COMMENT => SCE_SWIFT_DEFAULT,
            // A multi-line-string line: reconstruct and continue as
            // content.
            SCE_SWIFT_STRING if ml_active => SCE_SWIFT_STRING,
            // STRING at a line start with no reconstructed
            // multi-line string is the line AFTER the closing
            // delimiter (whose newline styles STRING): the string is
            // over — the hcl terminator discipline.
            SCE_SWIFT_STRING if at_line_start => SCE_SWIFT_DEFAULT,
            // Mid-line STRING (a host restart inside a single-line
            // string) resumes the string directly.
            SCE_SWIFT_STRING => SCE_SWIFT_STRING,
            // INTERPOLATION only occurs mid-line (it is line-local):
            // resume the enclosing string.
            SCE_SWIFT_INTERPOLATION => SCE_SWIFT_STRING,
            other => other,
        };
        let mut sc = StyleContext::new(
            start_pos as SciPositionU,
            length_doc,
            start_state,
            LexAccessor::new(doc),
        );
        // Raw-string state is line-local: the pound count of the
        // open raw string (0 = not raw). `ml_pending` bridges the
        // opener token to the opener line's newline.
        let mut raw_pounds = 0usize;
        let mut ml_pending = false;

        'outer: while sc.more() {
            let ch = sc.ch;
            let ch_prev = sc.ch_prev;
            match sc.state {
                SCE_SWIFT_COMMENT => {
                    if block_comment {
                        if ch == i32::from(b'*') && sc.ch_next == i32::from(b'/') {
                            // Nested closer: both bytes stay in the
                            // comment segment; DEFAULT resumes once
                            // the nesting closes.
                            comment_depth -= 1;
                            sc.forward_by(2);
                            if comment_depth == 0 {
                                block_comment = false;
                                sc.set_state(SCE_SWIFT_DEFAULT);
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
                        sc.set_state(SCE_SWIFT_DEFAULT);
                    }
                }
                SCE_SWIFT_STRING => {
                    if ml_active {
                        if sc.at_line_start {
                            if ml_seen {
                                // The previous line was the closing
                                // delimiter: the string ends here.
                                sc.set_state(SCE_SWIFT_DEFAULT);
                                ml_active = false;
                                continue 'outer;
                            }
                            // Is this line the closing delimiter?
                            let line = sc.current_line;
                            ml_seen = is_ml_closer_line(&mut sc.styler, line);
                        } else if ch == i32::from(b'\\')
                            && sc.ch_next == i32::from(b'(')
                            && !is_line_end(sc.ch_next)
                        {
                            // Interpolation `\( ... )` inside the
                            // content: paren-depth aware, never past
                            // the line end.
                            // Byte-counted scan, character-counted
                            // advance: `forward_by` moves by
                            // CHARACTERS in multi-byte documents, so
                            // count the character starts in the
                            // scanned span (trail bytes 0x80-0xBF are
                            // multi-byte continuations) or the
                            // advance would overshoot the token end.
                            let mut n = 0; // bytes probed past `\(`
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
                                if c == i32::from(b'(') {
                                    depth += 1;
                                } else if c == i32::from(b')') {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                            }
                            sc.set_state(SCE_SWIFT_INTERPOLATION);
                            sc.forward_by(2 + chars);
                            sc.set_state(SCE_SWIFT_STRING);
                            continue 'outer;
                        }
                        // Any other content byte (including quotes
                        // and the newlines) styles STRING through
                        // the fall-through advance.
                    } else if raw_pounds > 0 {
                        // Raw string: no escapes; closes only on a
                        // quote followed by the opener's pound count.
                        if ch == i32::from(b'"') {
                            let closes = (1..=raw_pounds as SciPosition)
                                .all(|o| sc.get_relative_char(o, b'\n') == b'#');
                            if closes {
                                sc.forward_by(1 + raw_pounds as SciPosition);
                                raw_pounds = 0;
                                sc.set_state(SCE_SWIFT_DEFAULT);
                                continue 'outer;
                            }
                        } else if ch == i32::from(b'\\') {
                            // Raw interpolation: `\` + pounds + `(`.
                            let pounds_ok = (1..=raw_pounds as SciPosition)
                                .all(|o| sc.get_relative_char(o, b'\n') == b'#');
                            let opens = pounds_ok
                                && sc.get_relative_char(raw_pounds as SciPosition + 1, b'\n')
                                    == b'(';
                            if opens {
                                // Byte-counted scan, character-counted
                                // advance (the trail-byte rule), with
                                // the `\#(` prefix's characters
                                // counted in the base advance.
                                let base = raw_pounds as SciPosition + 2;
                                let mut n = 0; // bytes probed past the prefix
                                let mut chars = 0; // characters to advance
                                let mut depth = 1i32;
                                loop {
                                    let c = i32::from(sc.get_relative_char(n + base, b'\n'));
                                    if c == 0 || is_line_end(c) {
                                        break;
                                    }
                                    n += 1;
                                    if !(0x80..=0xBF).contains(&c) {
                                        chars += 1;
                                    }
                                    if c == i32::from(b'(') {
                                        depth += 1;
                                    } else if c == i32::from(b')') {
                                        depth -= 1;
                                        if depth == 0 {
                                            break;
                                        }
                                    }
                                }
                                sc.set_state(SCE_SWIFT_INTERPOLATION);
                                sc.forward_by(base + chars);
                                sc.set_state(SCE_SWIFT_STRING);
                                continue 'outer;
                            }
                        }
                        if is_line_end(ch) {
                            // Unterminated raw string: the line-end
                            // discipline, like every single-line
                            // construct.
                            raw_pounds = 0;
                            sc.set_state(SCE_SWIFT_DEFAULT);
                        }
                    } else {
                        // Single-line string.
                        if is_line_end(ch) {
                            // Unterminated: styles to the line end;
                            // the newline stays DEFAULT so the next
                            // line's restart sees a clean init style.
                            sc.set_state(SCE_SWIFT_DEFAULT);
                        } else if ch == i32::from(b'"') {
                            sc.forward_set_state(SCE_SWIFT_DEFAULT);
                            continue 'outer;
                        } else if ch == i32::from(b'\\') && sc.ch_next == i32::from(b'(') {
                            // Interpolation: `\( ... )`.
                            // Byte-counted scan, character-counted
                            // advance: `forward_by` moves by
                            // CHARACTERS in multi-byte documents, so
                            // count the character starts in the
                            // scanned span (trail bytes 0x80-0xBF are
                            // multi-byte continuations) or the
                            // advance would overshoot the token end.
                            let mut n = 0; // bytes probed past `\(`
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
                                if c == i32::from(b'(') {
                                    depth += 1;
                                } else if c == i32::from(b')') {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                            }
                            sc.set_state(SCE_SWIFT_INTERPOLATION);
                            sc.forward_by(2 + chars);
                            sc.set_state(SCE_SWIFT_STRING);
                            continue 'outer;
                        } else if ch == i32::from(b'\\') && !is_line_end(sc.ch_next) {
                            // An escaped byte is consumed
                            // atomically: `\"` never closes and
                            // `\\(` keeps the paren literal.
                            sc.forward_by(2);
                            continue 'outer;
                        }
                    }
                }
                _ => {
                    if is_line_end(ch) {
                        // The opener line's terminator byte starts
                        // the multi-line string: styling it STRING
                        // makes every line start inside the string
                        // carry the reconstructable init style.
                        if ml_pending {
                            ml_pending = false;
                            ml_active = true;
                            ml_seen = false;
                            sc.set_state(SCE_SWIFT_STRING);
                        }
                    } else if ch == i32::from(b'/') && sc.ch_next == i32::from(b'/') {
                        // Line comment to EOL.
                        sc.set_state(SCE_SWIFT_COMMENT);
                    } else if ch == i32::from(b'/') && sc.ch_next == i32::from(b'*') {
                        // Block comment opener: `/*` painted COMMENT
                        // and consumed ATOMICALLY (state COMMENT +
                        // depth 1, nested from here — the `/*/`
                        // overlap resolves in favour of the opener,
                        // exactly like the Swift parser).
                        block_comment = true;
                        comment_depth = 1;
                        sc.set_state(SCE_SWIFT_COMMENT);
                        sc.forward_by(2);
                        continue 'outer;
                    } else if ch == i32::from(b'#')
                        && sc.current_pos == 0
                        && sc.ch_next == i32::from(b'!')
                    {
                        // Shebang line at the document start.
                        sc.set_state(SCE_SWIFT_COMMENT);
                    } else if ch == i32::from(b'"') {
                        // Multi-line opener? `"""` whose remainder to
                        // the line end is whitespace only.
                        if sc.get_relative_char(1, b' ') == b'"'
                            && sc.get_relative_char(2, b' ') == b'"'
                        {
                            let mut tail_ws = true;
                            let mut k = 3;
                            loop {
                                let c = i32::from(sc.get_relative_char(k, b'\n'));
                                if c == 0 || is_line_end(c) {
                                    break;
                                }
                                if !is_a_space_or_tab(c) {
                                    tail_ws = false;
                                    break;
                                }
                                k += 1;
                            }
                            if tail_ws {
                                // The opener token styles OPERATOR —
                                // the hcl heredoc-opener discipline, so
                                // the bare-opener line is never
                                // mistaken for content by the styled
                                // back-scan.
                                ml_pending = true;
                                sc.set_state(SCE_SWIFT_OPERATOR);
                                sc.forward_by(3);
                                sc.set_state(SCE_SWIFT_DEFAULT);
                                continue 'outer;
                            }
                        }
                        // A plain single-line string.
                        sc.set_state(SCE_SWIFT_STRING);
                    } else if ch == i32::from(b'#') {
                        // Raw string `#"..."#` (any pound count), or a
                        // compiler directive `#name`, or a lone `#`
                        // operator — in that order.
                        let mut pounds = 0;
                        while sc.get_relative_char(pounds, b' ') == b'#' {
                            pounds += 1;
                        }
                        if sc.get_relative_char(pounds, b' ') == b'"' {
                            // Raw string opener: the pounds and the
                            // quote style STRING.
                            sc.set_state(SCE_SWIFT_STRING);
                            sc.forward_by(pounds + 1);
                            raw_pounds = pounds as usize;
                            continue 'outer;
                        }
                        if is_ident_char(i32::from(sc.get_relative_char(pounds, b' '))) {
                            // Compiler directive `#name` (a `##name`
                            // form does not exist in the language; the
                            // scan stays deterministic — the whole
                            // pound prefix styles DIRECTIVE).
                            let mut n = pounds;
                            while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                                n += 1;
                            }
                            sc.set_state(SCE_SWIFT_DIRECTIVE);
                            sc.forward_by(n);
                            sc.set_state(SCE_SWIFT_DEFAULT);
                            continue 'outer;
                        }
                        // A lone `#` is an operator.
                        sc.set_state(SCE_SWIFT_OPERATOR);
                        sc.forward_set_state(SCE_SWIFT_DEFAULT);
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
                        sc.set_state(SCE_SWIFT_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_SWIFT_DEFAULT);
                        continue 'outer;
                    } else if ch == i32::from(b'@')
                        && is_ident_char(i32::from(sc.get_relative_char(1, b' ')))
                    {
                        // Attribute `@name`.
                        let mut n = 1;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            n += 1;
                        }
                        sc.set_state(SCE_SWIFT_ATTRIBUTE);
                        sc.forward_by(n);
                        sc.set_state(SCE_SWIFT_DEFAULT);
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
                        sc.set_state(SCE_SWIFT_NUMBER);
                        sc.forward_by(n);
                        sc.set_state(SCE_SWIFT_DEFAULT);
                        continue 'outer;
                    } else if is_ident_char(ch) && !is_ident_char(ch_prev) {
                        // A word token: keyword or type by the word
                        // lists — except directly after a `.`, where
                        // a word is always a member name.
                        let mut word = Vec::new();
                        let mut n = 0;
                        while is_ident_char(i32::from(sc.get_relative_char(n, b' '))) {
                            word.push(sc.get_relative_char(n, b' '));
                            n += 1;
                        }
                        if ch_prev != i32::from(b'.') {
                            if self.keywords.in_list(&word) {
                                sc.set_state(SCE_SWIFT_KEYWORD);
                                sc.forward_by(n);
                                sc.set_state(SCE_SWIFT_DEFAULT);
                                continue 'outer;
                            }
                            if self.types.in_list(&word) {
                                sc.set_state(SCE_SWIFT_TYPE);
                                sc.forward_by(n);
                                sc.set_state(SCE_SWIFT_DEFAULT);
                                continue 'outer;
                            }
                        }
                        sc.set_state(SCE_SWIFT_IDENTIFIER);
                        sc.forward_by(n);
                        sc.set_state(SCE_SWIFT_DEFAULT);
                        continue 'outer;
                    } else if is_operator_char(ch) {
                        sc.set_state(SCE_SWIFT_OPERATOR);
                        sc.forward_set_state(SCE_SWIFT_DEFAULT);
                        continue 'outer;
                    }
                }
            }
            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerSwift {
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
        // keyword set (the Swift reserved words), slot 1 the type
        // names.
        let mut out = String::new();
        for desc in SWIFT_WORD_LISTS {
            out.push_str(desc);
            out.push('\n');
        }
        out
    }

    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize {
        let slot = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.types),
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
        // styled OPERATOR count (strings, multi-line content and
        // comments are excluded by their styles). Each line's level
        // derives from the PREVIOUS line's stored level word plus its
        // own delta — restart- and window-safe by construction.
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
                if i32::from(styler.style_at(p)) == SCE_SWIFT_OPERATOR {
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
        "swift".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_SWIFT
    }
}

/// Module descriptor for the `swift` lexer.
pub static LM_SWIFT: LexerModule = LexerModule {
    language: SCLEX_SWIFT,
    language_name: "swift",
    word_list_descriptions: Some(&SWIFT_WORD_LISTS),
    lex_classes: SWIFT_LEXICAL_CLASSES,
    factory: || Box::new(LexerSwift::new()),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDocument;

    /// Style (and fold) the document whole-file with `fold=1`.
    fn styled_doc(text: &[u8]) -> TestDocument {
        let mut lexer = LM_SWIFT.create();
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
        let mut lexer = LM_SWIFT.create();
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
    fn keywords_types_members() {
        let text = b"public func render(_ item: String) -> Int {\n    let `if` = item.count\n    x.default = 1\n}\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"public")], SCE_SWIFT_KEYWORD as u8);
        assert_eq!(s[at(text, b"func")], SCE_SWIFT_KEYWORD as u8);
        assert_eq!(s[at(text, b"let")], SCE_SWIFT_KEYWORD as u8);
        assert_eq!(s[at(text, b"item")], SCE_SWIFT_IDENTIFIER as u8);
        // Word list 1: the type names.
        assert_eq!(s[at(text, b"String")], SCE_SWIFT_TYPE as u8);
        assert_eq!(s[at(text, b"Int")], SCE_SWIFT_TYPE as u8);
        // Backtick-quoted keyword stays an identifier, all four bytes.
        let bt = at(text, b"`if`");
        assert_eq!(s[bt], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(s[bt + 3], SCE_SWIFT_IDENTIFIER as u8);
        // After a `.`, a word is a member name, never a keyword.
        assert_eq!(s[at(text, b"default")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"default") - 1], SCE_SWIFT_OPERATOR as u8);
    }

    #[test]
    fn comments_nested_with_restart() {
        let text = b"/* outer /* inner */ still outer */ code = 1\n// tail\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"outer")], SCE_SWIFT_COMMENT as u8);
        assert_eq!(s[at(text, b"inner")], SCE_SWIFT_COMMENT as u8);
        // The inner close does not end the outer comment.
        assert_eq!(s[at(text, b"still")], SCE_SWIFT_COMMENT as u8);
        // The second */ ends it; code resumes.
        assert_eq!(s[at(text, b"code")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"tail")], SCE_SWIFT_COMMENT as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn comment_overlap_slash_star_slash() {
        // `/*/` opens (the forward scan consumes `/*` atomically; the
        // back-scan resolves the overlap in favour of the opener).
        let text = b"a = 1 /*/ still comment */ b = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"still")], SCE_SWIFT_COMMENT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn strings_escapes_interpolation() {
        let text = b"let s = \"hi \\(who) done\\\"q\\\\(x)\"\n";
        let s = styles_of(text);
        let q = at(text, b"\"hi");
        assert_eq!(s[q], SCE_SWIFT_STRING as u8);
        // Interpolation with depth: `\(who)` styled INTERPOLATION.
        let interp = at(text, b"\\(who");
        assert_eq!(s[interp], SCE_SWIFT_INTERPOLATION as u8);
        assert_eq!(s[interp + 5], SCE_SWIFT_INTERPOLATION as u8); // )
        assert_eq!(s[interp + 6], SCE_SWIFT_STRING as u8);
        // `\\(x)`: the escaped backslash keeps the paren literal
        // (string, not interpolation).
        let esc = at(text, b"\\\\(x");
        assert_eq!(s[esc], SCE_SWIFT_STRING as u8);
        assert_eq!(s[esc + 1], SCE_SWIFT_STRING as u8);
        assert_eq!(s[esc + 2], SCE_SWIFT_STRING as u8);
        // The escaped quote does not close; the last quote does.
        let closing = text.iter().rposition(|&b| b == b'"').expect("close");
        assert_eq!(s[closing], SCE_SWIFT_STRING as u8);
        assert_eq!(s[closing + 1], SCE_SWIFT_DEFAULT as u8);
    }

    #[test]
    fn unterminated_string_stops_at_line_end() {
        let text = b"a = \"dangling\nb = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"dangling") + 7], SCE_SWIFT_STRING as u8);
        // The newline is DEFAULT and the next line lexes fresh.
        assert_eq!(s[at(text, b"dangling") + 8], SCE_SWIFT_DEFAULT as u8);
        assert_eq!(s[at(text, b"b =")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(s[at(text, b"2\n")], SCE_SWIFT_NUMBER as u8);
    }

    #[test]
    fn raw_strings() {
        let text =
            b"let r = #\"quote \" not end\"# tail\nlet s = ##\"pound\"## x\nlet u = #\"open\n";
        let s = styles_of(text);
        // The raw string runs to the quote-pounds close; inner quotes
        // are content.
        let r = at(text, b"#\"quote");
        assert_eq!(s[r], SCE_SWIFT_STRING as u8);
        assert_eq!(s[r + 1], SCE_SWIFT_STRING as u8);
        let close = at(text, b"\"# tail");
        assert_eq!(s[close], SCE_SWIFT_STRING as u8);
        assert_eq!(s[close + 1], SCE_SWIFT_STRING as u8);
        assert_eq!(s[close + 2], SCE_SWIFT_DEFAULT as u8);
        assert_eq!(s[at(text, b"tail")], SCE_SWIFT_IDENTIFIER as u8);
        // Two-pound close only on two pounds.
        let s2 = at(text, b"##\"pound");
        assert_eq!(s[s2], SCE_SWIFT_STRING as u8);
        let close2 = at(text, b"\"## x");
        assert_eq!(s[close2 + 2], SCE_SWIFT_STRING as u8);
        assert_eq!(s[at(text, b"x\n")], SCE_SWIFT_IDENTIFIER as u8);
        // An unterminated raw string ends at the line end like every
        // single-line construct (the newline itself stays DEFAULT).
        assert_eq!(s[at(text, b"#\"open")], SCE_SWIFT_STRING as u8);
        assert_eq!(s[text.len() - 2], SCE_SWIFT_STRING as u8);
    }

    #[test]
    fn raw_interpolation() {
        let text = b"r = #\"a \\#(1 + 2) b\"#\n";
        let s = styles_of(text);
        let interp = at(text, b"\\#(1");
        assert_eq!(s[interp], SCE_SWIFT_INTERPOLATION as u8);
        assert_eq!(s[interp + 8], SCE_SWIFT_INTERPOLATION as u8); // )
        assert_eq!(s[interp + 9], SCE_SWIFT_STRING as u8);
    }

    #[test]
    fn ml_string_styling_and_restart() {
        let text = b"let s = \"\"\"\nline \\(v) two\n\"\"\"\nafter = 1\n";
        let doc = styled_doc(text);
        let s = doc.styles_text().to_vec();
        // The opener token styles OPERATOR (the heredoc discipline).
        let op = at(text, b"\"\"\"");
        assert_eq!(s[op], SCE_SWIFT_OPERATOR as u8);
        assert_eq!(s[op + 2], SCE_SWIFT_OPERATOR as u8);
        // The opener line's newline styles STRING: the restart init.
        assert_eq!(s[op + 3], SCE_SWIFT_STRING as u8);
        // Content lines style STRING, interpolation inside them.
        assert_eq!(s[at(text, b"line")], SCE_SWIFT_STRING as u8);
        assert_eq!(s[at(text, b"\\(v)")], SCE_SWIFT_INTERPOLATION as u8);
        assert_eq!(s[at(text, b"\\(v)") + 3], SCE_SWIFT_INTERPOLATION as u8);
        // The closer line styles STRING through its newline...
        let closer = at(text, b"\"\"\"\nafter");
        assert_eq!(s[closer], SCE_SWIFT_STRING as u8);
        assert_eq!(s[closer + 3], SCE_SWIFT_STRING as u8);
        // ...and the line after the closer is fresh code.
        assert_eq!(s[at(text, b"after")], SCE_SWIFT_IDENTIFIER as u8);
        // Per-line restart reproduces the whole-file run.
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn ml_string_bare_opener_at_document_start() {
        // The walk-back edge: an opener line that IS the document's
        // first line must still be found (its first byte styles
        // OPERATOR, never STRING — the reason the opener token is an
        // operator).
        let text = b"\"\"\"\ncontent line\n\"\"\"\ndone = 1\n";
        let s = styles_of(text);
        assert_eq!(s[0], SCE_SWIFT_OPERATOR as u8);
        assert_eq!(s[at(text, b"content")], SCE_SWIFT_STRING as u8);
        assert_eq!(s[at(text, b"done")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn ml_string_indented_closer() {
        let text = b"let s = \"\"\"\n  body\n  \"\"\"\nx = 2\n";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"body")], SCE_SWIFT_STRING as u8);
        // The indented `  """` closes.
        assert_eq!(s[at(text, b"  \"\"\"") + 2], SCE_SWIFT_STRING as u8);
        assert_eq!(s[at(text, b"x =")], SCE_SWIFT_IDENTIFIER as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn ml_string_unterminated_covers_document() {
        let text = b"let s = \"\"\"\nbody\nno closer here";
        let s = styles_of(text);
        assert_eq!(s[at(text, b"body")], SCE_SWIFT_STRING as u8);
        assert_eq!(s[at(text, b"closer")], SCE_SWIFT_STRING as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn numbers() {
        let text = b"a = 1_000 + 0x1F + 1.5e-3 + 0o17 + 0b1010 + .5 + 0xFp2\n";
        let s = styles_of(text);
        for needle in [
            &b"1_000"[..],
            b"0x1F",
            b"1.5e-3",
            b"0o17",
            b"0b1010",
            b".5",
            b"0xFp2",
        ] {
            assert_eq!(s[at(text, needle)], SCE_SWIFT_NUMBER as u8);
        }
        // The last byte of the exponent form is styled too.
        assert_eq!(s[at(text, b"1.5e-3") + 5], SCE_SWIFT_NUMBER as u8);
    }

    #[test]
    fn attributes_directives_shebang() {
        let text = b"#!/usr/bin/env swift\n@available(iOS 13, *)\nfunc f() { #selector(self.tap) }\n# = 1\n";
        let s = styles_of(text);
        // The shebang line styles COMMENT (only at position 0).
        assert_eq!(s[0], SCE_SWIFT_COMMENT as u8);
        assert_eq!(s[at(text, b"usr")], SCE_SWIFT_COMMENT as u8);
        // Attributes and directives.
        assert_eq!(s[at(text, b"@available")], SCE_SWIFT_ATTRIBUTE as u8);
        assert_eq!(s[at(text, b"@available") + 9], SCE_SWIFT_ATTRIBUTE as u8);
        assert_eq!(s[at(text, b"#selector")], SCE_SWIFT_DIRECTIVE as u8);
        assert_eq!(s[at(text, b"#selector") + 8], SCE_SWIFT_DIRECTIVE as u8);
        // A `#` not at the document start and not followed by a name
        // is an operator.
        let lone = at(text, b"# =");
        assert_eq!(s[lone], SCE_SWIFT_OPERATOR as u8);
        assert_eq!(per_line_styles(text), s);
    }

    #[test]
    fn per_line_restart_convergence() {
        // The restart battery on one page: nesting, escapes, raw and
        // multi-line strings, interpolation, numbers, attributes.
        let text = b"import Foundation\n\n@MainActor\nfinal class Canvas {\n    /* block\n       /* nested */ still */\n    var title = \"\\(name) \\\"q\\\"\"\n    let raw = #\"raw \\#(v) \" text\"#\n    let doc = \"\"\"\n    line one \\(count)\n    \"\"\"\n    func draw() -> Int {\n        return 0xFp2\n    }\n}\n";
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
        let text = b"class Outer {\n    func a() {\n        return 1\n    }\n    var x = 1\n}\nfunc b() {\n}\n";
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
        let text = b"s = \"{{{ not folds\"\nt = \"\"\"\n{{{\n\"\"\"\nlet u = 1\n";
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
        let mut lexer = LM_SWIFT.create();
        lexer.word_list_set(0, b"customword");
        let mut doc = TestDocument::new();
        doc.set(text);
        lexer.lex(0, doc.length(), 0, &mut doc);
        let s = doc.styles_text().to_vec();
        assert_eq!(s[0], SCE_SWIFT_KEYWORD as u8);
        // The defaults are gone once slot 0 is overridden.
        let mut lexer2 = LM_SWIFT.create();
        lexer2.word_list_set(0, b"customword");
        let mut doc2 = TestDocument::new();
        doc2.set(b"let x = 1\n");
        lexer2.lex(0, doc2.length(), 0, &mut doc2);
        let s2 = doc2.styles_text().to_vec();
        assert_eq!(s2[0], SCE_SWIFT_IDENTIFIER as u8);
    }
}
