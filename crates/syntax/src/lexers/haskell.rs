//! Lexers for Haskell and literate Haskell.
//!
//! Port of Lexilla's `lexers/LexHaskell.cxx`: keyword/identifier lexing with
//! capital-qualified module names (`Data.List.map`), constructor operators
//! starting with `:` (except the lone `::` cons operator, and `::` only when
//! directly followed by a non-operator), MagicHash literals
//! (`foo##`, `3##`), decimal/`0x`/`0o` numbers with `.` and `e` exponents,
//! strings/chars with `\` escapes and the `\<newline>` continuation, `--`
//! line comments with the operator-takeover quirk (`-->` lexes as one
//! operator, `-- x` stays a comment), nested `{- -}` block comments cycling
//! through three block-comment styles by nesting level, `{-# … #-}` pragmas
//! (with `--` comment lines and `{-` blocks switching nesting inside), the
//! `#` C-preprocessor mode (disabled with `lexer.haskell.cpp=0`, switched to
//! command-word styling with `styling.within.preprocessor=1`), Template
//! Haskell quotes (`'n`, `''T`, promoted `':~>`/`'[T]`) and implicit
//! parameters (`?foo`) behind their options, and the keyword-mode machinery
//! tracking `import qualified/safe/… as/hiding`, `module`, `foreign` (FFI
//! word list) and `type family`. The `literatehaskell` variant shares the
//! colouriser plus bird tracks (`>` code lines) and the LaTeX
//! `\begin{code}`/`\end{code}` delimiters (recognized only as the sole word
//! on the line), carried across lines through the line state. The folder is
//! the Python-style indentation folder with `fold.haskell.imports` support
//! and the `firstImportLine`/`firstImportIndent` instance state. Like the
//! `eiffel` module this file registers two catalogue entries from one
//! implementation.

// Structure parity note: this module is a port of the C++ reference
// implementation. The branch nesting mirrors the upstream code so that
// behavioural review and future upstream diffs stay straightforward, so the
// structure-only clippy lints below are consciously allowed here rather than
// rewriting the control flow.
#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains
)]

use crate::alloc_compat::*;
use crate::character_category::{CharacterCategory, categorise_character};
use crate::character_set::{is_a_digit, is_a_digit_in_base, is_alpha_numeric, is_ascii_char};
use crate::constants::*;
use crate::document::{Document, SciPosition};
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const HASKELL_WORD_LISTS: &[&str] = &["Keywords", "FFI", "Reserved operators"];

/// The NUL-terminated prefix of a fixed-size C buffer.
fn c_str(buf: &[u8]) -> &[u8] {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    &buf[..end]
}

/// `u_iswupper`.
fn u_iswupper(ch: i32) -> bool {
    matches!(
        categorise_character(ch),
        CharacterCategory::Lu | CharacterCategory::Lt
    )
}

/// `u_iswalpha`.
fn u_iswalpha(ch: i32) -> bool {
    matches!(
        categorise_character(ch),
        CharacterCategory::Ll
            | CharacterCategory::Lu
            | CharacterCategory::Lt
            | CharacterCategory::Lo
    )
}

/// `u_iswalnum`.
fn u_iswalnum(ch: i32) -> bool {
    matches!(
        categorise_character(ch),
        CharacterCategory::Ll
            | CharacterCategory::Lu
            | CharacterCategory::Lt
            | CharacterCategory::Lo
            | CharacterCategory::Nd
            | CharacterCategory::No
    )
}

/// `u_IsHaskellSymbol`.
fn u_is_haskell_symbol(ch: i32) -> bool {
    matches!(
        categorise_character(ch),
        CharacterCategory::Pc
            | CharacterCategory::Pd
            | CharacterCategory::Po
            | CharacterCategory::Sm
            | CharacterCategory::Sc
            | CharacterCategory::Sk
            | CharacterCategory::So
    )
}

/// `IsHaskellLetter`.
fn is_haskell_letter(ch: i32) -> bool {
    if is_ascii_char(ch) {
        (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
            || (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
    } else {
        u_iswalpha(ch)
    }
}

/// `IsHaskellAlphaNumeric`.
fn is_haskell_alpha_numeric(ch: i32) -> bool {
    if is_ascii_char(ch) {
        is_alpha_numeric(ch)
    } else {
        u_iswalnum(ch)
    }
}

/// `IsHaskellUpperCase`.
fn is_haskell_upper_case(ch: i32) -> bool {
    if is_ascii_char(ch) {
        ch >= i32::from(b'A') && ch <= i32::from(b'Z')
    } else {
        u_iswupper(ch)
    }
}

/// `IsAnHaskellOperatorChar`.
#[allow(clippy::match_like_matches_macro)]
fn is_an_haskell_operator_char(ch: i32) -> bool {
    if is_ascii_char(ch) {
        crate::AnyOf!(
            ch,
            i32::from(b'!'),
            i32::from(b'#'),
            i32::from(b'$'),
            i32::from(b'%'),
            i32::from(b'&'),
            i32::from(b'*'),
            i32::from(b'+'),
            i32::from(b'-'),
            i32::from(b'.'),
            i32::from(b'/'),
            i32::from(b':'),
            i32::from(b'<'),
            i32::from(b'='),
            i32::from(b'>'),
            i32::from(b'?'),
            i32::from(b'@'),
            i32::from(b'^'),
            i32::from(b'|'),
            i32::from(b'~'),
            i32::from(b'\\')
        )
    } else {
        u_is_haskell_symbol(ch)
    }
}

/// `IsAHaskellWordStart`.
fn is_a_haskell_word_start(ch: i32) -> bool {
    is_haskell_letter(ch) || ch == i32::from(b'_')
}

/// `IsAHaskellWordChar`.
fn is_a_haskell_word_char(ch: i32) -> bool {
    is_haskell_alpha_numeric(ch) || ch == i32::from(b'_') || ch == i32::from(b'\'')
}

/// `IsCommentBlockStyle`.
fn is_comment_block_style(style: i32) -> bool {
    (style >= SCE_HA_COMMENTBLOCK) && (style <= SCE_HA_COMMENTBLOCK3)
}

/// `IsCommentStyle`.
fn is_comment_style(style: i32) -> bool {
    (style >= SCE_HA_COMMENTLINE && style <= SCE_HA_COMMENTBLOCK3)
        || (style == SCE_HA_LITERATE_COMMENT || style == SCE_HA_LITERATE_CODEDELIM)
}

// Styles which do not belong to Haskell, but to external tools.
/// `IsExternalStyle`.
fn is_external_style(style: i32) -> bool {
    style == SCE_HA_PREPROCESSOR
        || style == SCE_HA_LITERATE_COMMENT
        || style == SCE_HA_LITERATE_CODEDELIM
}

/// `CommentBlockStyleFromNestLevel`.
fn comment_block_style_from_nest_level(nest_level: u32) -> i32 {
    SCE_HA_COMMENTBLOCK + (nest_level % 3) as i32
}

/// The `HashCount` argument of `skipMagicHash`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HashCount {
    OneHash,
    TwoHashes,
    UnlimitedHashes,
}

/// `skipMagicHash`.
fn skip_magic_hash(sc: &mut StyleContext<'_>, magic_hash: bool, hashes: HashCount) {
    if magic_hash && sc.ch == i32::from(b'#') {
        sc.forward();
        if hashes == HashCount::TwoHashes && sc.ch == i32::from(b'#') {
            sc.forward();
        } else if hashes == HashCount::UnlimitedHashes {
            while sc.ch == i32::from(b'#') {
                sc.forward();
            }
        }
    }
}

/// `KeywordMode` (line-state low three bits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeywordMode {
    Default = 0,
    /// After "import", before "qualified" or "safe" or package name or
    /// module name.
    Import1 = 1,
    /// After module name, before "as" or "hiding".
    Import2 = 2,
    /// After "as", before "hiding".
    Import3 = 3,
    /// After "module", before module name.
    Module = 4,
    /// After "foreign", before FFI keywords.
    Ffi = 5,
    /// After "type" or "data", before "family".
    Type = 6,
}

impl KeywordMode {
    fn from_bits(bits: u32) -> Self {
        match bits {
            1 => Self::Import1,
            2 => Self::Import2,
            3 => Self::Import3,
            4 => Self::Module,
            5 => Self::Ffi,
            6 => Self::Type,
            // The reference holds any three-bit value via a static_cast;
            // only the six named modes are ever stored.
            _ => Self::Default,
        }
    }
}

/// `LiterateMode` (line-state bit 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LiterateMode {
    /// `>` as the first character of the line colours as a codedelim with
    /// the rest of the line as code; a lone `\begin{code}` switches to
    /// [`Self::Block`]; otherwise the line is a literate comment.
    Bird = 0,
    /// Lines are code until a lone `\end{code}` at column 0, which switches
    /// back to [`Self::Bird`].
    Block = 1,
}

impl LiterateMode {
    fn from_bits(bits: u32) -> Self {
        if bits == 1 { Self::Block } else { Self::Bird }
    }

    fn as_bits(self) -> u32 {
        self as u32
    }
}

/// `HaskellLineInfo`: the per-line state packed into `SetLineState`.
struct HaskellLineInfo {
    /// 22 bits ought to be enough for anybody.
    nest_level: u32,
    /// 5 bits, widen if number of styles goes beyond 31.
    nonexternal_style: i32,
    pragma: bool,
    lmode: LiterateMode,
    mode: KeywordMode,
}

impl HaskellLineInfo {
    fn from_state(state: i32) -> Self {
        // The reference shifts the signed state arithmetically and stores the
        // result in unsigned bit fields; states are non-negative in practice.
        Self {
            nest_level: (state >> 10) as u32,
            nonexternal_style: (state >> 5) & 0x1f,
            pragma: ((state >> 4) & 0x1) != 0,
            lmode: LiterateMode::from_bits(((state >> 3) & 0x1) as u32),
            mode: KeywordMode::from_bits((state & 0x7) as u32),
        }
    }

    fn to_line_state(&self) -> i32 {
        ((self.nest_level << 10)
            | ((self.nonexternal_style as u32 & 0x1f) << 5)
            | (u32::from(self.pragma) << 4)
            | (self.lmode.as_bits() << 3)
            | self.mode as u32) as i32
    }
}

/// `OptionsHaskell`.
#[derive(Clone)]
struct OptionsHaskell {
    magic_hash: bool,
    allow_quotes: bool,
    implicit_params: bool,
    highlight_safe: bool,
    cpp: bool,
    styling_within_preprocessor: bool,
    fold: bool,
    // `fold.comment` is declared in the reference OptionSet but never read
    // by the folder; kept so the property metadata matches byte for byte.
    fold_comment: bool,
    fold_compact: bool,
    fold_imports: bool,
}

impl Default for OptionsHaskell {
    fn default() -> Self {
        Self {
            magic_hash: true,       // Widespread use, enabled by default.
            allow_quotes: true,     // Widespread use, enabled by default.
            implicit_params: false, // Fell out of favor, seldom used, disabled.
            highlight_safe: true,   // Moderately used, doesn't hurt to enable.
            cpp: true,              // Widespread use, enabled by default;
            styling_within_preprocessor: false,
            fold: false,
            fold_comment: false,
            fold_compact: false,
            fold_imports: false,
        }
    }
}

fn make_option_set() -> OptionSet<OptionsHaskell> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.haskell.allow.hash",
        |o: &mut OptionsHaskell, v| set_option_value_bool(&mut o.magic_hash, v),
        "Set to 0 to disallow the '#' character at the end of identifiers and \
         literals with the haskell lexer \
         (GHC -XMagicHash extension)",
    );
    os.define_property_bool(
        "lexer.haskell.allow.quotes",
        |o, v| set_option_value_bool(&mut o.allow_quotes, v),
        "Set to 0 to disable highlighting of Template Haskell name quotations \
         and promoted constructors \
         (GHC -XTemplateHaskell and -XDataKinds extensions)",
    );
    os.define_property_bool(
        "lexer.haskell.allow.questionmark",
        |o, v| set_option_value_bool(&mut o.implicit_params, v),
        "Set to 1 to allow the '?' character at the start of identifiers \
         with the haskell lexer \
         (GHC & Hugs -XImplicitParams extension)",
    );
    os.define_property_bool(
        "lexer.haskell.import.safe",
        |o, v| set_option_value_bool(&mut o.highlight_safe, v),
        "Set to 0 to disallow \"safe\" keyword in imports \
         (GHC -XSafe, -XTrustworthy, -XUnsafe extensions)",
    );
    os.define_property_bool(
        "lexer.haskell.cpp",
        |o, v| set_option_value_bool(&mut o.cpp, v),
        "Set to 0 to disable C-preprocessor highlighting \
         (-XCPP extension)",
    );
    os.define_property_bool(
        "styling.within.preprocessor",
        |o, v| set_option_value_bool(&mut o.styling_within_preprocessor, v),
        "For Haskell code, determines whether all preprocessor code is styled in the \
         preprocessor style (0, the default) or only from the initial # to the end \
         of the command word(1).",
    );
    os.define_property_bool("fold", |o, v| set_option_value_bool(&mut o.fold, v), "");
    os.define_property_bool(
        "fold.comment",
        |o, v| set_option_value_bool(&mut o.fold_comment, v),
        "",
    );
    os.define_property_bool(
        "fold.compact",
        |o, v| set_option_value_bool(&mut o.fold_compact, v),
        "",
    );
    os.define_property_bool(
        "fold.haskell.imports",
        |o, v| set_option_value_bool(&mut o.fold_imports, v),
        "Set to 1 to enable folding of import declarations",
    );
    os.define_word_list_sets(HASKELL_WORD_LISTS);
    os
}

/// `HaskellIndentAmount`: mangled version of `Accessor::IndentAmount`,
/// modified to treat comment blocks as whitespace plus a special case for
/// commentline/preprocessor.
fn haskell_indent_amount(styler: &mut LexAccessor<'_>, line: SciPosition) -> i32 {
    // Determines the indentation level of the current line
    // Comment blocks are treated as whitespace

    let mut pos = styler.line_start(line);
    let eol_pos = styler.line_start(line + 1) - 1;

    let mut ch = styler.char_at(pos);
    let mut style = i32::from(styler.style_at(pos));

    let mut indent = 0;
    let mut in_prev_prefix = line > 0;

    let mut pos_prev = if in_prev_prefix {
        styler.line_start(line - 1)
    } else {
        0
    };

    while (ch == b' '
        || ch == b'\t'
        || is_comment_block_style(style)
        || style == SCE_HA_LITERATE_CODEDELIM)
        && (pos < eol_pos)
    {
        if in_prev_prefix {
            let ch_prev = styler.char_at(pos_prev);
            pos_prev += 1;
            if ch_prev != b' ' && ch_prev != b'\t' {
                in_prev_prefix = false;
            }
        }
        if ch == b'\t' {
            indent = (indent / 8 + 1) * 8;
        } else {
            // Space or comment block
            indent += 1;
        }
        pos += 1;
        ch = styler.char_at(pos);
        style = i32::from(styler.style_at(pos));
    }

    indent += SC_FOLDLEVELBASE;
    // if completely empty line or the start of a comment or preprocessor...
    if styler.line_start(line) == styler.length()
        || ch == b' '
        || ch == b'\t'
        || ch == b'\n'
        || ch == b'\r'
        || is_comment_style(style)
        || style == SCE_HA_PREPROCESSOR
    {
        indent | SC_FOLDLEVELWHITEFLAG
    } else {
        indent
    }
}

/// The Haskell lexer (`LexerHaskell`).
pub struct LexerHaskell {
    literate: bool,
    first_import_line: SciPosition,
    first_import_indent: i32,
    keywords: WordList,
    ffi: WordList,
    reserved_operators: WordList,
    options: OptionsHaskell,
    option_set: OptionSet<OptionsHaskell>,
    name: &'static str,
    identifier: i32,
}

impl LexerHaskell {
    fn new(literate: bool, name: &'static str, identifier: i32) -> Self {
        Self {
            literate,
            first_import_line: -1,
            first_import_indent: 0,
            keywords: WordList::new(false),
            ffi: WordList::new(false),
            reserved_operators: WordList::new(false),
            options: OptionsHaskell::default(),
            option_set: make_option_set(),
            name,
            identifier,
        }
    }

    /// `LineContainsImport`.
    fn line_contains_import(&self, line: SciPosition, styler: &mut LexAccessor<'_>) -> bool {
        if self.options.fold_imports {
            let mut current_pos = styler.line_start(line);
            let mut style = i32::from(styler.style_at(current_pos));

            let eol_pos = styler.line_start(line + 1) - 1;

            while current_pos < eol_pos {
                let ch = styler.char_at(current_pos);
                style = i32::from(styler.style_at(current_pos));

                if ch == b' '
                    || ch == b'\t'
                    || is_comment_block_style(style)
                    || style == SCE_HA_LITERATE_CODEDELIM
                {
                    current_pos += 1;
                } else {
                    break;
                }
            }

            style == SCE_HA_KEYWORD && styler.matches(current_pos, b"import")
        } else {
            false
        }
    }

    /// `IndentAmountWithOffset`.
    fn indent_amount_with_offset(&self, styler: &mut LexAccessor<'_>, line: SciPosition) -> i32 {
        let indent = haskell_indent_amount(styler, line);
        let indent_level = indent & SC_FOLDLEVELNUMBERMASK;
        if indent_level <= (self.first_import_indent - 1) + SC_FOLDLEVELBASE {
            indent
        } else {
            (indent_level + self.first_import_indent) | (indent & !SC_FOLDLEVELNUMBERMASK)
        }
    }

    /// `IndentLevelRemoveIndentOffset`.
    fn indent_level_remove_indent_offset(&self, indent_level: i32) -> i32 {
        if indent_level <= (self.first_import_indent - 1) + SC_FOLDLEVELBASE {
            indent_level
        } else {
            indent_level - self.first_import_indent
        }
    }

    /// `LexerHaskell::Lex`.
    #[allow(clippy::too_many_lines)]
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);

        let line_current = styler.get_line(start_pos as SciPosition);

        let mut hs = HaskellLineInfo::from_state(if line_current != 0 {
            styler.get_line_state(line_current - 1)
        } else {
            0
        });

        // Do not leak onto next line
        let mut init_style = init_style;
        if init_style == SCE_HA_STRINGEOL {
            init_style = SCE_HA_DEFAULT;
        } else if init_style == SCE_HA_LITERATE_CODEDELIM {
            init_style = hs.nonexternal_style;
        }

        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        let mut line_current = line_current;

        let mut base = 10;
        let mut dot = false;

        let mut in_dashes = false;
        let mut already_in_the_middle_of_operator = false;

        // The reference asserts that a comment-block init style comes with a
        // non-zero nest level here; that only happens with inconsistent
        // incremental lexing, never through the public entry points.

        while sc.more() {
            // Check for state end

            if !is_external_style(sc.state) {
                hs.nonexternal_style = sc.state;
            }

            // For lexer to work, states should unconditionally forward at least one
            // character.
            // If they don't, they should still check if they are at line end and
            // forward if so.
            // If a state forwards more than one character, it should check every time
            // that it is not a line end and cease forwarding otherwise.
            if sc.at_line_end {
                // Remember the line state for future incremental lexing
                sc.styler.set_line_state(line_current, hs.to_line_state());
                line_current += 1;
            }

            // Handle line continuation generically.
            if sc.ch == i32::from(b'\\')
                && (sc.ch_next == i32::from(b'\n') || sc.ch_next == i32::from(b'\r'))
                && (sc.state == SCE_HA_STRING || sc.state == SCE_HA_PREPROCESSOR)
            {
                // Remember the line state for future incremental lexing
                sc.styler.set_line_state(line_current, hs.to_line_state());
                line_current += 1;

                sc.forward();
                if sc.ch == i32::from(b'\r') && sc.ch_next == i32::from(b'\n') {
                    sc.forward();
                }
                sc.forward();

                continue;
            }

            if sc.at_line_start {
                if sc.state == SCE_HA_STRING || sc.state == SCE_HA_CHARACTER {
                    // Prevent SCE_HA_STRINGEOL from leaking back to previous line
                    let state = sc.state;
                    sc.set_state(state);
                }

                if self.literate && hs.lmode == LiterateMode::Bird {
                    if !is_external_style(sc.state) {
                        sc.set_state(SCE_HA_LITERATE_COMMENT);
                    }
                }
            }

            // External
            // Literate
            if self.literate
                && hs.lmode == LiterateMode::Bird
                && sc.at_line_start
                && sc.ch == i32::from(b'>')
            {
                sc.set_state(SCE_HA_LITERATE_CODEDELIM);
                let state = hs.nonexternal_style;
                sc.forward_set_state(state);
            } else if self.literate
                && hs.lmode == LiterateMode::Bird
                && sc.at_line_start
                && (sc.ch == i32::from(b' ')
                    || sc.ch == i32::from(b'\t')
                    || sc.matches(b"\\begin{code}"))
            {
                let state = sc.state;
                sc.set_state(state);

                while (sc.ch == i32::from(b' ') || sc.ch == i32::from(b'\t')) && sc.more() {
                    sc.forward();
                }

                if sc.matches(b"\\begin{code}") {
                    sc.forward_by(b"\\begin{code}".len() as SciPosition);

                    let mut correct = true;

                    while !sc.at_line_end && sc.more() {
                        if sc.ch != i32::from(b' ') && sc.ch != i32::from(b'\t') {
                            correct = false;
                        }
                        sc.forward();
                    }

                    if correct {
                        sc.change_state(SCE_HA_LITERATE_CODEDELIM); // color the line end
                        hs.lmode = LiterateMode::Block;
                    }
                }
            } else if self.literate
                && hs.lmode == LiterateMode::Block
                && sc.at_line_start
                && sc.matches(b"\\end{code}")
            {
                sc.set_state(SCE_HA_LITERATE_CODEDELIM);

                sc.forward_by(b"\\end{code}".len() as SciPosition);

                while !sc.at_line_end && sc.more() {
                    sc.forward();
                }

                sc.set_state(SCE_HA_LITERATE_COMMENT);
                hs.lmode = LiterateMode::Bird;
            }
            // Preprocessor
            else if sc.at_line_start
                && sc.ch == i32::from(b'#')
                && self.options.cpp
                && (!self.options.styling_within_preprocessor || sc.state == SCE_HA_DEFAULT)
            {
                sc.set_state(SCE_HA_PREPROCESSOR);
                sc.forward();
            }
            // Literate
            else if sc.state == SCE_HA_LITERATE_COMMENT {
                sc.forward();
            } else if sc.state == SCE_HA_LITERATE_CODEDELIM {
                let state = hs.nonexternal_style;
                sc.forward_set_state(state);
            }
            // Preprocessor
            else if sc.state == SCE_HA_PREPROCESSOR {
                if sc.at_line_end {
                    let state = if self.options.styling_within_preprocessor {
                        SCE_HA_DEFAULT
                    } else {
                        hs.nonexternal_style
                    };
                    sc.set_state(state);
                    sc.forward(); // prevent double counting a line
                } else if self.options.styling_within_preprocessor && !is_haskell_letter(sc.ch) {
                    sc.set_state(SCE_HA_DEFAULT);
                } else {
                    sc.forward();
                }
            }
            // Haskell
            // Operator
            else if sc.state == SCE_HA_OPERATOR {
                let mut style = SCE_HA_OPERATOR;

                if sc.ch == i32::from(b':')
                    && !already_in_the_middle_of_operator
                    // except "::"
                    && !(sc.ch_next == i32::from(b':')
                        && !is_an_haskell_operator_char(sc.get_relative(2, 0)))
                {
                    style = SCE_HA_CAPITAL;
                }

                already_in_the_middle_of_operator = false;

                while is_an_haskell_operator_char(sc.ch) {
                    sc.forward();
                }

                let mut s = [0u8; 100];
                sc.get_current(&mut s);
                let s = c_str(&s);

                if self.reserved_operators.in_list(s) {
                    style = SCE_HA_RESERVED_OPERATOR;
                }

                sc.change_state(style);
                sc.set_state(SCE_HA_DEFAULT);
            }
            // String
            else if sc.state == SCE_HA_STRING {
                if sc.at_line_end {
                    sc.change_state(SCE_HA_STRINGEOL);
                    sc.forward_set_state(SCE_HA_DEFAULT);
                } else if sc.ch == i32::from(b'"') {
                    sc.forward();
                    skip_magic_hash(&mut sc, self.options.magic_hash, HashCount::OneHash);
                    sc.set_state(SCE_HA_DEFAULT);
                } else if sc.ch == i32::from(b'\\') {
                    sc.forward_by(2);
                } else {
                    sc.forward();
                }
            }
            // Char
            else if sc.state == SCE_HA_CHARACTER {
                if sc.at_line_end {
                    sc.change_state(SCE_HA_STRINGEOL);
                    sc.forward_set_state(SCE_HA_DEFAULT);
                } else if sc.ch == i32::from(b'\'') {
                    sc.forward();
                    skip_magic_hash(&mut sc, self.options.magic_hash, HashCount::OneHash);
                    sc.set_state(SCE_HA_DEFAULT);
                } else if sc.ch == i32::from(b'\\') {
                    sc.forward_by(2);
                } else {
                    sc.forward();
                }
            }
            // Number
            else if sc.state == SCE_HA_NUMBER {
                if sc.at_line_end {
                    sc.set_state(SCE_HA_DEFAULT);
                    sc.forward(); // prevent double counting a line
                } else if is_a_digit_in_base(sc.ch, base) {
                    sc.forward();
                } else if sc.ch == i32::from(b'.') && dot && is_a_digit_in_base(sc.ch_next, base) {
                    sc.forward_by(2);
                    dot = false;
                } else if base == 10
                    && (sc.ch == i32::from(b'e') || sc.ch == i32::from(b'E'))
                    && (is_a_digit(sc.ch_next)
                        || sc.ch_next == i32::from(b'+')
                        || sc.ch_next == i32::from(b'-'))
                {
                    sc.forward();
                    if sc.ch == i32::from(b'+') || sc.ch == i32::from(b'-') {
                        sc.forward();
                    }
                } else {
                    skip_magic_hash(&mut sc, self.options.magic_hash, HashCount::TwoHashes);
                    sc.set_state(SCE_HA_DEFAULT);
                }
            }
            // Keyword or Identifier
            else if sc.state == SCE_HA_IDENTIFIER {
                let mut style = if is_haskell_upper_case(sc.ch) {
                    SCE_HA_CAPITAL
                } else {
                    SCE_HA_IDENTIFIER
                };

                // The reference asserts a word-start character here.

                sc.forward();

                while sc.more() {
                    if is_a_haskell_word_char(sc.ch) {
                        sc.forward();
                    } else if sc.ch == i32::from(b'.') && style == SCE_HA_CAPITAL {
                        if is_haskell_upper_case(sc.ch_next) {
                            sc.forward();
                            style = SCE_HA_CAPITAL;
                        } else if is_a_haskell_word_start(sc.ch_next) {
                            sc.forward();
                            style = SCE_HA_IDENTIFIER;
                        } else if is_an_haskell_operator_char(sc.ch_next) {
                            sc.forward();
                            style = if sc.ch == i32::from(b':') {
                                SCE_HA_CAPITAL
                            } else {
                                SCE_HA_OPERATOR
                            };
                            while is_an_haskell_operator_char(sc.ch) {
                                sc.forward();
                            }
                            break;
                        } else {
                            break;
                        }
                    } else {
                        break;
                    }
                }

                skip_magic_hash(&mut sc, self.options.magic_hash, HashCount::UnlimitedHashes);

                let mut s = [0u8; 100];
                sc.get_current(&mut s);
                let s = c_str(&s);

                let mut new_mode = KeywordMode::Default;

                if self.keywords.in_list(s) {
                    style = SCE_HA_KEYWORD;
                } else if style == SCE_HA_CAPITAL {
                    if hs.mode == KeywordMode::Import1 || hs.mode == KeywordMode::Import3 {
                        style = SCE_HA_MODULE;
                        new_mode = KeywordMode::Import2;
                    } else if hs.mode == KeywordMode::Module {
                        style = SCE_HA_MODULE;
                    }
                } else if hs.mode == KeywordMode::Import1 && s == b"qualified" {
                    style = SCE_HA_KEYWORD;
                    new_mode = KeywordMode::Import1;
                } else if self.options.highlight_safe
                    && hs.mode == KeywordMode::Import1
                    && s == b"safe"
                {
                    style = SCE_HA_KEYWORD;
                    new_mode = KeywordMode::Import1;
                } else if hs.mode == KeywordMode::Import2 {
                    if s == b"as" {
                        style = SCE_HA_KEYWORD;
                        new_mode = KeywordMode::Import3;
                    } else if s == b"hiding" {
                        style = SCE_HA_KEYWORD;
                    }
                } else if hs.mode == KeywordMode::Type {
                    if s == b"family" {
                        style = SCE_HA_KEYWORD;
                    }
                }

                if hs.mode == KeywordMode::Ffi && self.ffi.in_list(s) {
                    style = SCE_HA_KEYWORD;
                    new_mode = KeywordMode::Ffi;
                }

                sc.change_state(style);
                sc.set_state(SCE_HA_DEFAULT);

                if s == b"import" && hs.mode != KeywordMode::Ffi {
                    new_mode = KeywordMode::Import1;
                } else if s == b"module" {
                    new_mode = KeywordMode::Module;
                } else if s == b"foreign" {
                    new_mode = KeywordMode::Ffi;
                } else if s == b"type" || s == b"data" {
                    new_mode = KeywordMode::Type;
                }

                hs.mode = new_mode;
            }
            // Comments
            // Oneliner
            else if sc.state == SCE_HA_COMMENTLINE {
                if sc.at_line_end {
                    let state = if hs.pragma {
                        SCE_HA_PRAGMA
                    } else {
                        SCE_HA_DEFAULT
                    };
                    sc.set_state(state);
                    sc.forward(); // prevent double counting a line
                } else if in_dashes && sc.ch != i32::from(b'-') && !hs.pragma {
                    in_dashes = false;
                    if is_an_haskell_operator_char(sc.ch) {
                        already_in_the_middle_of_operator = true;
                        sc.change_state(SCE_HA_OPERATOR);
                    }
                } else {
                    sc.forward();
                }
            }
            // Nested
            else if is_comment_block_style(sc.state) {
                if sc.matches2(b'{', b'-') {
                    let state = comment_block_style_from_nest_level(hs.nest_level);
                    sc.set_state(state);
                    sc.forward_by(2);
                    hs.nest_level += 1;
                } else if sc.matches2(b'-', b'}') {
                    sc.forward_by(2);
                    // The reference asserts a non-zero nest level here.
                    if hs.nest_level > 0 {
                        hs.nest_level -= 1;
                    }
                    let state = if hs.nest_level == 0 {
                        if hs.pragma {
                            SCE_HA_PRAGMA
                        } else {
                            SCE_HA_DEFAULT
                        }
                    } else {
                        comment_block_style_from_nest_level(hs.nest_level - 1)
                    };
                    sc.set_state(state);
                } else {
                    sc.forward();
                }
            }
            // Pragma
            else if sc.state == SCE_HA_PRAGMA {
                if sc.matches(b"#-}") {
                    hs.pragma = false;
                    sc.forward_by(3);
                    sc.set_state(SCE_HA_DEFAULT);
                } else if sc.matches2(b'-', b'-') {
                    sc.set_state(SCE_HA_COMMENTLINE);
                    sc.forward_by(2);
                    in_dashes = false;
                } else if sc.matches2(b'{', b'-') {
                    let state = comment_block_style_from_nest_level(hs.nest_level);
                    sc.set_state(state);
                    sc.forward_by(2);
                    hs.nest_level = 1;
                } else {
                    sc.forward();
                }
            }
            // New state?
            else if sc.state == SCE_HA_DEFAULT {
                // Digit
                if is_a_digit(sc.ch) {
                    hs.mode = KeywordMode::Default;

                    sc.set_state(SCE_HA_NUMBER);
                    if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'X') || sc.ch_next == i32::from(b'x'))
                    {
                        // Match anything starting with "0x" or "0X", too
                        sc.forward_by(2);
                        base = 16;
                        dot = false;
                    } else if sc.ch == i32::from(b'0')
                        && (sc.ch_next == i32::from(b'O') || sc.ch_next == i32::from(b'o'))
                    {
                        // Match anything starting with "0o" or "0O", too
                        sc.forward_by(2);
                        base = 8;
                        dot = false;
                    } else {
                        sc.forward();
                        base = 10;
                        dot = true;
                    }
                }
                // Pragma
                else if sc.matches(b"{-#") {
                    hs.pragma = true;
                    sc.set_state(SCE_HA_PRAGMA);
                    sc.forward_by(3);
                }
                // Comment line
                else if sc.matches2(b'-', b'-') {
                    sc.set_state(SCE_HA_COMMENTLINE);
                    sc.forward_by(2);
                    in_dashes = true;
                }
                // Comment block
                else if sc.matches2(b'{', b'-') {
                    let state = comment_block_style_from_nest_level(hs.nest_level);
                    sc.set_state(state);
                    sc.forward_by(2);
                    hs.nest_level = 1;
                }
                // String
                else if sc.ch == i32::from(b'"') {
                    sc.set_state(SCE_HA_STRING);
                    sc.forward();
                }
                // Character or quoted name or promoted term
                else if sc.ch == i32::from(b'\'') {
                    hs.mode = KeywordMode::Default;

                    sc.set_state(SCE_HA_CHARACTER);
                    sc.forward();

                    if self.options.allow_quotes {
                        // Quoted type ''T
                        if sc.ch == i32::from(b'\'') && is_a_haskell_word_start(sc.ch_next) {
                            sc.forward();
                            sc.change_state(SCE_HA_IDENTIFIER);
                        } else if sc.ch_next != i32::from(b'\'') {
                            // Quoted name 'n or promoted constructor 'N
                            if is_a_haskell_word_start(sc.ch) {
                                sc.change_state(SCE_HA_IDENTIFIER);
                            // Promoted constructor operator ':~>
                            } else if sc.ch == i32::from(b':') {
                                already_in_the_middle_of_operator = false;
                                sc.change_state(SCE_HA_OPERATOR);
                            // Promoted list or tuple '[T]
                            } else if sc.ch == i32::from(b'[') || sc.ch == i32::from(b'(') {
                                sc.change_state(SCE_HA_OPERATOR);
                                sc.forward_set_state(SCE_HA_DEFAULT);
                            }
                        }
                    }
                }
                // Operator starting with '?' or an implicit parameter
                else if sc.ch == i32::from(b'?') {
                    hs.mode = KeywordMode::Default;

                    already_in_the_middle_of_operator = false;
                    sc.set_state(SCE_HA_OPERATOR);

                    if self.options.implicit_params
                        && is_a_haskell_word_start(sc.ch_next)
                        && !is_haskell_upper_case(sc.ch_next)
                    {
                        sc.forward();
                        sc.change_state(SCE_HA_IDENTIFIER);
                    }
                }
                // Operator
                else if is_an_haskell_operator_char(sc.ch) {
                    hs.mode = KeywordMode::Default;

                    sc.set_state(SCE_HA_OPERATOR);
                }
                // Braces and punctuation
                else if sc.ch == i32::from(b',')
                    || sc.ch == i32::from(b';')
                    || sc.ch == i32::from(b'(')
                    || sc.ch == i32::from(b')')
                    || sc.ch == i32::from(b'[')
                    || sc.ch == i32::from(b']')
                    || sc.ch == i32::from(b'{')
                    || sc.ch == i32::from(b'}')
                {
                    sc.set_state(SCE_HA_OPERATOR);
                    sc.forward_set_state(SCE_HA_DEFAULT);
                }
                // Keyword or Identifier
                else if is_a_haskell_word_start(sc.ch) {
                    sc.set_state(SCE_HA_IDENTIFIER);
                // Something we don't care about
                } else {
                    sc.forward();
                }
            }
            // This branch should never be reached.
            else {
                // The reference asserts false here.
                sc.forward();
            }
        }
        sc.complete();
    }

    /// `LexerHaskell::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        if !self.options.fold {
            return;
        }

        let mut styler = LexAccessor::new(doc);

        let mut line_current = styler.get_line(start_pos as SciPosition);

        if line_current <= self.first_import_line {
            self.first_import_line = -1; // readjust first import position
            self.first_import_indent = 0;
        }

        let max_pos = start_pos as SciPosition + length;
        let max_lines = if max_pos == styler.length() {
            styler.get_line(max_pos)
        } else {
            styler.get_line(max_pos - 1) // Requested last line
        };
        let doc_lines = styler.get_line(styler.length()); // Available last line

        // Backtrack to previous non-blank line so we can determine indent level
        // for any white space lines
        // and so we can fix any preceding fold level (which is why we go back
        // at least one line in all cases)
        let mut import_here = self.line_contains_import(line_current, &mut styler);
        let mut indent_current = self.indent_amount_with_offset(&mut styler, line_current);

        while line_current > 0 {
            line_current -= 1;
            import_here = self.line_contains_import(line_current, &mut styler);
            indent_current = self.indent_amount_with_offset(&mut styler, line_current);
            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                break;
            }
        }

        let mut indent_current_level = indent_current & SC_FOLDLEVELNUMBERMASK;

        if import_here {
            indent_current_level = self.indent_level_remove_indent_offset(indent_current_level);
            if self.first_import_line == -1 {
                self.first_import_line = line_current;
                self.first_import_indent = (1 + indent_current_level) - SC_FOLDLEVELBASE;
            }
            if self.first_import_line != line_current {
                indent_current_level += 1;
            }
        }

        let mut indent_current = indent_current_level | (indent_current & !SC_FOLDLEVELNUMBERMASK);

        // Process all characters to end of requested range
        // that hangs over the end of the range.  Cap processing in all cases
        // to end of document.
        while line_current <= doc_lines && line_current <= max_lines {
            // Gather info
            let mut line_next = line_current + 1;
            let mut import_here = false;
            let mut indent_next = indent_current;

            if line_next <= doc_lines {
                // Information about next line is only available if not at end of document
                import_here = self.line_contains_import(line_next, &mut styler);
                indent_next = self.indent_amount_with_offset(&mut styler, line_next);
            }
            if (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                indent_next = SC_FOLDLEVELWHITEFLAG | indent_current_level;
            }

            // Skip past any blank lines for next indent level info; we skip also
            // comments (all comments, not just those starting in column 0)
            // which effectively folds them into surrounding code rather
            // than screwing up folding.

            while line_next < doc_lines && (indent_next & SC_FOLDLEVELWHITEFLAG) != 0 {
                line_next += 1;
                import_here = self.line_contains_import(line_next, &mut styler);
                indent_next = self.indent_amount_with_offset(&mut styler, line_next);
            }

            let mut indent_next_level = indent_next & SC_FOLDLEVELNUMBERMASK;

            if import_here {
                indent_next_level = self.indent_level_remove_indent_offset(indent_next_level);
                if self.first_import_line == -1 {
                    self.first_import_line = line_next;
                    self.first_import_indent = (1 + indent_next_level) - SC_FOLDLEVELBASE;
                }
                if self.first_import_line != line_next {
                    indent_next_level += 1;
                }
            }

            let indent_next = indent_next_level | (indent_next & !SC_FOLDLEVELNUMBERMASK);

            let level_before_comments = indent_current_level.max(indent_next_level);

            // Now set all the indent levels on the lines we skipped
            // Do this from end to start.  Once we encounter one line
            // which is indented more than the line after the end of
            // the comment-block, use the level of the block before

            let mut skip_line = line_next;
            let mut skip_level = indent_next_level;

            loop {
                skip_line -= 1;
                if skip_line <= line_current {
                    break;
                }
                let skip_line_indent = self.indent_amount_with_offset(&mut styler, skip_line);

                if self.options.fold_compact {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > indent_next_level {
                        skip_level = level_before_comments;
                    }

                    let white_flag = skip_line_indent & SC_FOLDLEVELWHITEFLAG;

                    styler.set_level(skip_line, skip_level | white_flag);
                } else {
                    if (skip_line_indent & SC_FOLDLEVELNUMBERMASK) > indent_next_level
                        && (skip_line_indent & SC_FOLDLEVELWHITEFLAG) == 0
                    {
                        skip_level = level_before_comments;
                    }

                    styler.set_level(skip_line, skip_level);
                }
            }

            let mut lev = indent_current;

            if (indent_current & SC_FOLDLEVELWHITEFLAG) == 0 {
                if (indent_current & SC_FOLDLEVELNUMBERMASK)
                    < (indent_next & SC_FOLDLEVELNUMBERMASK)
                {
                    lev |= SC_FOLDLEVELHEADERFLAG;
                }
            }

            // Set fold level for this line and move to next line
            styler.set_level(
                line_current,
                if self.options.fold_compact {
                    lev
                } else {
                    lev & !SC_FOLDLEVELWHITEFLAG
                },
            );

            indent_current = indent_next;
            indent_current_level = indent_next_level;
            line_current = line_next;
        }

        // NOTE: Cannot set level of last line here because indentCurrent doesn't have
        // header flag set; the loop above is crafted to take care of this case!
        styler.flush();
    }
}

impl Lexer5 for LexerHaskell {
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
        let word_list_n = match n {
            0 => Some(&mut self.keywords),
            1 => Some(&mut self.ffi),
            2 => Some(&mut self.reserved_operators),
            _ => None,
        };
        let mut first_modification = -1;
        if let Some(word_list) = word_list_n {
            if word_list.set(wl, false) {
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
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, doc);
    }

    fn get_name(&mut self) -> String {
        self.name.to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `haskell` lexer.
pub static LM_HASKELL: LexerModule = LexerModule {
    language: SCLEX_HASKELL,
    language_name: "haskell",
    word_list_descriptions: Some(HASKELL_WORD_LISTS),
    lex_classes: &[],
    factory: || Box::new(LexerHaskell::new(false, "haskell", SCLEX_HASKELL)),
};

/// Module descriptor for the `literatehaskell` lexer.
pub static LM_LITERATE_HASKELL: LexerModule = LexerModule {
    language: SCLEX_LITERATEHASKELL,
    language_name: "literatehaskell",
    word_list_descriptions: Some(HASKELL_WORD_LISTS),
    lex_classes: &[],
    factory: || {
        Box::new(LexerHaskell::new(
            true,
            "literatehaskell",
            SCLEX_LITERATEHASKELL,
        ))
    },
};
