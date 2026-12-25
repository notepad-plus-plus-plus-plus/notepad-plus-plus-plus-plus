//! Lexer for error lists. Used for the output pane in SciTE.
//!
//! Port of Lexilla's `lexers/LexErrorList.cxx`: whole-line recognition of
//! known compiler/tool diagnostic formats (Python, GCC, Microsoft,
//! Borland, Perl, .NET, Lua, ctags, diff, PHP, Fortran compilers, HTML
//! Tidy, Java stack traces, Bash, GCC excerpts, …) through the
//! hand-rolled state machine that also separates the value column, plus
//! the `lexer.errorlist.value.separate` and
//! `lexer.errorlist.escape.sequences` options (the latter styling `ESC [`
//! control sequences and colouring following text with the SGR colour
//! styles).

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer errorlist SCLEX_ERRORLIST SCE_ERR_
    LexicalClass {
        value: 0,
        name: "SCE_ERR_DEFAULT",
        tags: "diagnostic",
        description: "Text",
    },
    LexicalClass {
        value: 1,
        name: "SCE_ERR_PYTHON",
        tags: "diagnostic",
        description: "Python Error",
    },
    LexicalClass {
        value: 2,
        name: "SCE_ERR_GCC",
        tags: "diagnostic",
        description: "GCC Error",
    },
    LexicalClass {
        value: 3,
        name: "SCE_ERR_MS",
        tags: "diagnostic",
        description: "Microsoft Error",
    },
    LexicalClass {
        value: 4,
        name: "SCE_ERR_CMD",
        tags: "default",
        description: "Command or return status",
    },
    LexicalClass {
        value: 5,
        name: "SCE_ERR_BORLAND",
        tags: "diagnostic",
        description: "Borland error and warning messages",
    },
    LexicalClass {
        value: 6,
        name: "SCE_ERR_PERL",
        tags: "diagnostic",
        description: "Perl error and warning messages",
    },
    LexicalClass {
        value: 7,
        name: "SCE_ERR_NET",
        tags: "diagnostic",
        description: ".NET tracebacks",
    },
    LexicalClass {
        value: 8,
        name: "SCE_ERR_LUA",
        tags: "diagnostic",
        description: "Lua error and warning messages",
    },
    LexicalClass {
        value: 9,
        name: "SCE_ERR_CTAG",
        tags: "diagnostic",
        description: "ctags",
    },
    LexicalClass {
        value: 10,
        name: "SCE_ERR_DIFF_CHANGED",
        tags: "default",
        description: "Diff changed !",
    },
    LexicalClass {
        value: 11,
        name: "SCE_ERR_DIFF_ADDITION",
        tags: "default",
        description: "Diff addition +",
    },
    LexicalClass {
        value: 12,
        name: "SCE_ERR_DIFF_DELETION",
        tags: "default",
        description: "Diff deletion -",
    },
    LexicalClass {
        value: 13,
        name: "SCE_ERR_DIFF_MESSAGE",
        tags: "default",
        description: "Diff message ---",
    },
    LexicalClass {
        value: 14,
        name: "SCE_ERR_PHP",
        tags: "diagnostic",
        description: "PHP error",
    },
    LexicalClass {
        value: 15,
        name: "SCE_ERR_ELF",
        tags: "diagnostic",
        description: "Essential Lahey Fortran 90 error",
    },
    LexicalClass {
        value: 16,
        name: "SCE_ERR_IFC",
        tags: "diagnostic",
        description: "Intel Fortran Compiler error",
    },
    LexicalClass {
        value: 17,
        name: "SCE_ERR_IFORT",
        tags: "diagnostic",
        description: "Intel Fortran Compiler v8.0 error/warning",
    },
    LexicalClass {
        value: 18,
        name: "SCE_ERR_ABSF",
        tags: "diagnostic",
        description: "Absoft Pro Fortran 90/95 v8.2 error or warning",
    },
    LexicalClass {
        value: 19,
        name: "SCE_ERR_TIDY",
        tags: "diagnostic",
        description: "HTML Tidy",
    },
    LexicalClass {
        value: 20,
        name: "SCE_ERR_JAVA_STACK",
        tags: "diagnostic",
        description: "Java runtime stack trace",
    },
    LexicalClass {
        value: 21,
        name: "SCE_ERR_VALUE",
        tags: "default",
        description: "Text matched with find in files and message part of GCC errors",
    },
    LexicalClass {
        value: 22,
        name: "SCE_ERR_GCC_INCLUDED_FROM",
        tags: "diagnostic",
        description: "GCC showing include path to following error",
    },
    LexicalClass {
        value: 23,
        name: "SCE_ERR_ESCSEQ",
        tags: "escapesequence",
        description: "Escape sequence",
    },
    LexicalClass {
        value: 24,
        name: "SCE_ERR_ESCSEQ_UNKNOWN",
        tags: "escapesequence",
        description: "Escape sequence unknown",
    },
    LexicalClass {
        value: 25,
        name: "SCE_ERR_GCC_EXCERPT",
        tags: "diagnostic",
        description: "GCC showing excerpt of code with pointer",
    },
    LexicalClass {
        value: 26,
        name: "SCE_ERR_BASH",
        tags: "diagnostic",
        description: "Bash diagnostic",
    },
    LexicalClass {
        value: 27,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 28,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 29,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 30,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 31,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 32,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 33,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 34,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 35,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 36,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 37,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 38,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 39,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 40,
        name: "SCE_ERR_ES_BLACK",
        tags: "default",
        description: "Black",
    },
    LexicalClass {
        value: 41,
        name: "SCE_ERR_ES_RED",
        tags: "default",
        description: "Red",
    },
    LexicalClass {
        value: 42,
        name: "SCE_ERR_ES_GREEN",
        tags: "default",
        description: "Green",
    },
    LexicalClass {
        value: 43,
        name: "SCE_ERR_ES_BROWN",
        tags: "default",
        description: "Brown",
    },
    LexicalClass {
        value: 44,
        name: "SCE_ERR_ES_BLUE",
        tags: "default",
        description: "Blue",
    },
    LexicalClass {
        value: 45,
        name: "SCE_ERR_ES_MAGENTA",
        tags: "default",
        description: "Magenta",
    },
    LexicalClass {
        value: 46,
        name: "SCE_ERR_ES_CYAN",
        tags: "default",
        description: "Cyan",
    },
    LexicalClass {
        value: 47,
        name: "SCE_ERR_ES_GRAY",
        tags: "default",
        description: "Gray",
    },
    LexicalClass {
        value: 48,
        name: "SCE_ERR_ES_DARK_GRAY",
        tags: "default",
        description: "Dark Gray",
    },
    LexicalClass {
        value: 49,
        name: "SCE_ERR_ES_BRIGHT_RED",
        tags: "default",
        description: "Bright Red",
    },
    LexicalClass {
        value: 50,
        name: "SCE_ERR_ES_BRIGHT_GREEN",
        tags: "default",
        description: "Bright Green",
    },
    LexicalClass {
        value: 51,
        name: "SCE_ERR_ES_YELLOW",
        tags: "default",
        description: "Yellow",
    },
    LexicalClass {
        value: 52,
        name: "SCE_ERR_ES_BRIGHT_BLUE",
        tags: "default",
        description: "Bright Blue",
    },
    LexicalClass {
        value: 53,
        name: "SCE_ERR_ES_BRIGHT_MAGENTA",
        tags: "default",
        description: "Bright Magenta",
    },
    LexicalClass {
        value: 54,
        name: "SCE_ERR_ES_BRIGHT_CYAN",
        tags: "default",
        description: "Bright Cyan",
    },
    LexicalClass {
        value: 55,
        name: "SCE_ERR_ES_WHITE",
        tags: "default",
        description: "White",
    },
];

/// Options used for `LexerErrorList`.
#[derive(Clone, Copy, Default)]
struct OptionsErrorList {
    value_separate: bool,
    escape_sequences: bool,
}

fn make_option_set() -> OptionSet<OptionsErrorList> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.errorlist.value.separate",
        |o: &mut OptionsErrorList, v| set_option_value_bool(&mut o.value_separate, v),
        "For lines in the output pane that are matches from Find in Files or GCC-stylediagnostics, \
         style the path and line number separately from the rest of theline with style 21 used \
         for the rest of the line.This allows matched text to be more easily distinguished from \
         its location.",
    );
    os.define_property_bool(
        "lexer.errorlist.escape.sequences",
        |o: &mut OptionsErrorList, v| set_option_value_bool(&mut o.escape_sequences, v),
        "Set to 1 to interpret escape sequences.",
    );
    os.define_word_list_sets(&[]);
    os
}

/// `find` of a byte substring at or after `from` (`std::string_view::find`).
fn find_from(text: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from);
    }
    if text.len() < needle.len() {
        return None;
    }
    // First-byte scan (autovectorises) plus `memcmp`, the shape the
    // reference's `string_view::find` compiles to; the old per-position
    // slice comparison dominated every `Contains` in the recogniser.
    let last = text.len() - needle.len();
    let first = needle[0];
    let mut i = from;
    while i <= last {
        let p = text[i..=last].iter().position(|&b| b == first)?;
        i += p;
        if text[i..].starts_with(needle) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `Contains`.
fn contains(text: &[u8], a: &[u8]) -> bool {
    find_from(text, a, 0).is_some()
}

/// `ContainsOrdered` — does text contain both `a` and `b` with `b` after `a`.
fn contains_ordered(text: &[u8], a: &[u8], b: &[u8]) -> bool {
    let pos_a = match find_from(text, a, 0) {
        Some(pos) => pos,
        None => return false,
    };
    find_from(text, b, pos_a + a.len()).is_some()
}

/// `Is0To9`.
fn is_0_to_9(ch: u8) -> bool {
    ch.is_ascii_digit()
}

/// `Is1To9`.
fn is_1_to_9(ch: u8) -> bool {
    (b'1'..=b'9').contains(&ch)
}

/// `LetterPrefix`.
fn letter_prefix(sv: &[u8]) -> &[u8] {
    let mut i = 0usize;
    while i < sv.len() && (sv[i].is_ascii_uppercase() || sv[i].is_ascii_lowercase()) {
        i += 1;
    }
    &sv[..i]
}

/// `IsBashDiagnostic`.
fn is_bash_diagnostic(sv: &[u8]) -> bool {
    const BASH_DIAGNOSTIC_MARK: &[u8] = b": line ";
    let mark = match find_from(sv, BASH_DIAGNOSTIC_MARK, 0) {
        Some(pos) => pos,
        None => return false,
    };
    let mut rest = &sv[mark + BASH_DIAGNOSTIC_MARK.len()..];
    if rest.is_empty() || !is_0_to_9(rest[0]) {
        return false;
    }
    while !rest.is_empty() && is_0_to_9(rest[0]) {
        rest = &rest[1..];
    }
    !rest.is_empty() && rest[0] == b':'
}

/// `IsGccExcerpt`.
fn is_gcc_excerpt(mut sv: &[u8]) -> bool {
    while !sv.is_empty() {
        if sv.len() >= 3 && sv[0] == b' ' && sv[1] == b'|' && (sv[2] == b' ' || sv[2] == b'+') {
            return true;
        }
        if !(sv[0] == b' ' || sv[0] == b'+' || is_0_to_9(sv[0])) {
            return false;
        }
        sv = &sv[1..];
    }
    true
}

/// The words accepted after `file(line)` (`InListCaseInsensitive` list).
const MS_DIAGNOSTIC_WORDS: &[&str] = &[
    "error",
    "warning",
    "fatal",
    "catastrophic",
    "note",
    "remark",
];

/// States of the `RecogniseErrorListLine` machine.
#[derive(Clone, Copy, PartialEq, Eq)]
enum RecogniseState {
    Initial,
    GccStart,
    GccDigit,
    GccColumn,
    Gcc,
    MsStart,
    MsDigit,
    MsBracket,
    MsVc,
    MsDigitComma,
    MsDotNet,
    CtagsStart,
    CtagsFile,
    CtagsStartString,
    CtagsStringDollar,
    Ctags,
    Unrecognized,
}

/// `RecogniseErrorListLine`.
fn recognise_error_list_line(line_buffer: &[u8], start_value: &mut SciPosition) -> i32 {
    if line_buffer.is_empty() {
        return SCE_ERR_DEFAULT;
    }

    match line_buffer[0] {
        b'>' => {
            // Command or return status
            return SCE_ERR_CMD;
        }
        b'<' => {
            // Diff removal.
            return SCE_ERR_DIFF_DELETION;
        }
        b'!' => {
            return SCE_ERR_DIFF_CHANGED;
        }
        b'+' => {
            if line_buffer.starts_with(b"+++ ") {
                return SCE_ERR_DIFF_MESSAGE;
            }
            return SCE_ERR_DIFF_ADDITION;
        }
        b'-' => {
            if line_buffer.starts_with(b"--- ") {
                return SCE_ERR_DIFF_MESSAGE;
            }
            return SCE_ERR_DIFF_DELETION;
        }
        _ => {}
    }

    if line_buffer.starts_with(b"cf90-") {
        // Absoft Pro Fortran 90/95 v8.2 error and/or warning message
        SCE_ERR_ABSF
    } else if line_buffer.starts_with(b"fortcom:") {
        // Intel Fortran Compiler v8.0 error/warning message
        SCE_ERR_IFORT
    } else if contains(line_buffer, b"File \"") && contains(line_buffer, b", line ") {
        SCE_ERR_PYTHON
    } else if contains(line_buffer, b" in ") && contains(line_buffer, b" on line ") {
        SCE_ERR_PHP
    } else if (line_buffer.starts_with(b"Error ") || line_buffer.starts_with(b"Warning "))
        && contains_ordered(line_buffer, b" at (", b") : ")
    {
        // Intel Fortran Compiler error/warning message
        SCE_ERR_IFC
    } else if line_buffer.starts_with(b"Error ") {
        // Borland error message
        SCE_ERR_BORLAND
    } else if line_buffer.starts_with(b"Warning ") {
        // Borland warning message
        SCE_ERR_BORLAND
    } else if contains(line_buffer, b"at line ") && contains(line_buffer, b"file ") {
        // Lua 4 error message
        SCE_ERR_LUA
    } else if contains_ordered(line_buffer, b" at ", b" line ") {
        // perl error message:
        // <message> at <file> line <line>
        SCE_ERR_PERL
    } else if line_buffer.starts_with(b"   at ") && contains(line_buffer, b":line ") {
        // A .NET traceback
        SCE_ERR_NET
    } else if line_buffer.starts_with(b"Line ") && contains(line_buffer, b", file ") {
        // Essential Lahey Fortran error message
        SCE_ERR_ELF
    } else if line_buffer.starts_with(b"line ") && contains(line_buffer, b" column ") {
        // HTML tidy style: line 42 column 1
        SCE_ERR_TIDY
    } else if line_buffer.starts_with(b"\tat ")
        && contains(line_buffer, b"(")
        && contains(line_buffer, b".java:")
    {
        // Java stack back trace
        SCE_ERR_JAVA_STACK
    } else if line_buffer.starts_with(b"In file included from ")
        || line_buffer.starts_with(b"                 from ")
    {
        // GCC showing include path to following error
        SCE_ERR_GCC_INCLUDED_FROM
    } else if line_buffer.starts_with(b"NMAKE : fatal error") {
        // Microsoft nmake fatal error:
        // NMAKE : fatal error <code>: <program> : return code <return>
        SCE_ERR_MS
    } else if contains(line_buffer, b"warning LNK") || contains(line_buffer, b"error LNK") {
        // Microsoft linker warning:
        // {<object> : } (warning|error) LNK9999
        SCE_ERR_MS
    } else if is_bash_diagnostic(line_buffer) {
        // Bash diagnostic
        // <filename>: line <line>:<message>
        SCE_ERR_BASH
    } else if is_gcc_excerpt(line_buffer) {
        // GCC code excerpt and pointer to issue
        //    73 |   GTimeVal last_popdown;
        //       |            ^~~~~~~~~~~~
        SCE_ERR_GCC_EXCERPT
    } else {
        // Look for one of the following formats:
        // GCC: <filename>:<line>:<message>
        // Microsoft: <filename>(<line>) :<message>
        // Common: <filename>(<line>): warning|error|note|remark|catastrophic|fatal
        // Common: <filename>(<line>) warning|error|note|remark|catastrophic|fatal
        // Microsoft: <filename>(<line>,<column>)<message>
        // CTags: <identifier>\t<filename>\t<message>
        // Lua 5 traceback: \t<filename>:<line>:<message>
        // Lua 5.1: <exe>: <filename>:<line>:<message>
        let initial_tab = line_buffer[0] == b'\t';
        let mut initial_colon_part = false;
        let mut can_be_ctags = !initial_tab; // For ctags must have an identifier with no spaces then a tab
        let mut state = RecogniseState::Initial;
        let mut i = 0usize;
        while i < line_buffer.len() {
            let ch = line_buffer[i];
            let ch_next = if (i + 1) < line_buffer.len() {
                line_buffer[i + 1]
            } else {
                b' '
            };
            if state == RecogniseState::Initial {
                if ch == b':' {
                    // May be GCC, or might be Lua 5 (Lua traceback same but with tab prefix)
                    if (ch_next != b'\\') && (ch_next != b'/') && (ch_next != b' ') {
                        // This check is not completely accurate as may be on
                        // GTK+ with a file name that includes ':'.
                        state = RecogniseState::GccStart;
                    } else if ch_next == b' ' {
                        // indicates a Lua 5.1 error message
                        initial_colon_part = true;
                    }
                } else if (ch == b'(') && is_1_to_9(ch_next) && (!initial_tab) {
                    // May be Microsoft
                    // Check against '0' often removes phone numbers
                    state = RecogniseState::MsStart;
                } else if (ch == b'\t') && can_be_ctags {
                    // May be CTags
                    state = RecogniseState::CtagsStart;
                } else if ch == b' ' {
                    can_be_ctags = false;
                }
            } else if state == RecogniseState::GccStart {
                // <filename>:
                state = if (ch == b'-') || is_0_to_9(ch) {
                    RecogniseState::GccDigit
                } else {
                    RecogniseState::Unrecognized
                };
            } else if state == RecogniseState::GccDigit {
                // <filename>:<line>
                if ch == b':' {
                    state = RecogniseState::GccColumn; // :9.*: is GCC
                    *start_value = i as SciPosition + 1;
                } else if !is_0_to_9(ch) {
                    state = RecogniseState::Unrecognized;
                }
            } else if state == RecogniseState::GccColumn {
                // <filename>:<line>:<column>
                if !is_0_to_9(ch) {
                    state = RecogniseState::Gcc;
                    if ch == b':' {
                        *start_value = i as SciPosition + 1;
                    }
                    break;
                }
            } else if state == RecogniseState::MsStart {
                // <filename>(
                state = if is_0_to_9(ch) {
                    RecogniseState::MsDigit
                } else {
                    RecogniseState::Unrecognized
                };
            } else if state == RecogniseState::MsDigit {
                // <filename>(<line>
                if ch == b',' {
                    state = RecogniseState::MsDigitComma;
                } else if ch == b')' {
                    state = RecogniseState::MsBracket;
                } else if (ch != b' ') && !is_0_to_9(ch) {
                    state = RecogniseState::Unrecognized;
                }
            } else if state == RecogniseState::MsBracket {
                // <filename>(<line>)
                if (ch == b' ') && (ch_next == b':') {
                    state = RecogniseState::MsVc;
                } else if (ch == b':' && ch_next == b' ') || (ch == b' ') {
                    // Possibly Microsoft or Delphi.
                    // Move past above prefix: " " -> 1, ": " -> 2
                    // " " is likely a Delphi diagnostic, ": " a Microsoft diagnostic
                    let numstep = if ch == b' ' { 1 } else { 2 };
                    let word = if i + numstep <= line_buffer.len() {
                        letter_prefix(&line_buffer[i + numstep..])
                    } else {
                        &[]
                    };
                    if crate::in_list::in_list_case_insensitive(word, MS_DIAGNOSTIC_WORDS) {
                        state = RecogniseState::MsVc;
                    } else {
                        state = RecogniseState::Unrecognized;
                    }
                } else {
                    state = RecogniseState::Unrecognized;
                }
            } else if state == RecogniseState::MsDigitComma {
                // <filename>(<line>,
                if ch == b')' {
                    state = RecogniseState::MsDotNet;
                    break;
                }
                if (ch != b' ') && !is_0_to_9(ch) {
                    state = RecogniseState::Unrecognized;
                }
            } else if state == RecogniseState::CtagsStart {
                if ch == b'\t' {
                    state = RecogniseState::CtagsFile;
                }
            } else if state == RecogniseState::CtagsFile {
                if (line_buffer[i - 1] == b'\t')
                    && ((ch == b'/' && ch_next == b'^') || is_0_to_9(ch))
                {
                    state = RecogniseState::Ctags;
                    break;
                }
                if (ch == b'/') && (ch_next == b'^') {
                    state = RecogniseState::CtagsStartString;
                }
            } else if (state == RecogniseState::CtagsStartString)
                && (line_buffer[i] == b'$')
                && (line_buffer.get(i + 1).copied().unwrap_or(0) == b'/')
            {
                state = RecogniseState::CtagsStringDollar;
                break;
            }

            i += 1;
        }
        if state == RecogniseState::Gcc {
            if initial_colon_part {
                SCE_ERR_LUA
            } else {
                SCE_ERR_GCC
            }
        } else if (state == RecogniseState::MsVc) || (state == RecogniseState::MsDotNet) {
            SCE_ERR_MS
        } else if (state == RecogniseState::CtagsStringDollar) || (state == RecogniseState::Ctags) {
            SCE_ERR_CTAG
        } else if initial_colon_part && contains(line_buffer, b": warning C") {
            // Microsoft warning without line number
            // <filename>: warning C9999
            SCE_ERR_MS
        } else {
            SCE_ERR_DEFAULT
        }
    }
}

/// `CSI` — the ESC [ control sequence introducer.
const CSI: &[u8] = b"\x1b[";

/// `SequenceEnd`.
fn sequence_end(ch: i32) -> bool {
    (ch == 0) || ((ch >= i32::from(b'@')) && (ch <= i32::from(b'~')))
}

/// Byte at `i` of `seq`, 0 past the end (the NUL terminator of the
/// reference C string).
fn at(seq: &[u8], i: usize) -> i32 {
    i32::from(seq.get(i).copied().unwrap_or(0))
}

/// `StyleFromSequence`.
fn style_from_sequence(seq: &[u8]) -> i32 {
    let mut bold = 0;
    let mut style = 0;
    let mut i = 0usize;
    while !sequence_end(at(seq, i)) {
        if is_0_to_9(seq.get(i).copied().unwrap_or(0)) {
            let mut base = at(seq, i) - i32::from(b'0');
            if is_0_to_9(seq.get(i + 1).copied().unwrap_or(0)) {
                base *= 10;
                base += at(seq, i + 1) - i32::from(b'0');
                i += 1;
            }
            if base == 0 {
                // Reset to default.
                style = 0;
                bold = 0;
            } else if base == 1 {
                // Set style as bright.
                bold = 1;
                if style == 0 {
                    style = 40;
                }
            } else if (30..=37).contains(&base) {
                // Set dim style which starts at 40.
                style = base + 10;
            } else if (90..=97).contains(&base) {
                // Set bright style which starts at 48.
                style = base - 42;
            }
        }
        i += 1;
    }
    // Set dim style as bright style if bold is set.
    if bold != 0 && (40..=47).contains(&style) {
        style += 8;
    }
    // Return the style which if 0 will be SCE_ERR_DEFAULT style.
    style
}

/// `strstr` on the NUL-terminated view of the line: the offset of the
/// next `\x1b[` at or after `from`, if any.
fn find_csi(line: &[u8], from: usize) -> Option<usize> {
    if from >= line.len() {
        return None;
    }
    let mut i = from;
    while i + 1 < line.len() {
        if line[i] == 0x1b && line[i + 1] == b'[' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The error-list lexer (`LexerErrorList`).
pub struct LexerErrorList {
    options: OptionsErrorList,
    option_set: OptionSet<OptionsErrorList>,
}

impl Default for LexerErrorList {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerErrorList {
    pub fn new() -> Self {
        Self {
            options: OptionsErrorList::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerErrorList::ColouriseLine`.
    fn colourise_line(
        &self,
        line_buffer: &[u8],
        end_pos: SciPosition,
        styler: &mut LexAccessor<'_>,
    ) {
        let mut start_value: SciPosition = -1;
        let style = recognise_error_list_line(line_buffer, &mut start_value);
        if self.options.escape_sequences && contains(line_buffer, CSI) {
            let start_pos = end_pos - line_buffer.len() as SciPosition;
            // The reference searches the NUL-terminated c_str(), so embedded
            // NULs truncate the searched portion.
            let line = match line_buffer.iter().position(|&b| b == 0) {
                Some(n) => &line_buffer[..n],
                None => line_buffer,
            };
            let mut line_portion = 0usize;
            let mut start_portion = start_pos;
            let mut portion_style = style;
            while let Some(seq_off) = find_csi(line, line_portion) {
                if seq_off > line_portion {
                    styler.colour_to(
                        (start_portion + (seq_off - line_portion) as SciPosition) as usize,
                        portion_style,
                    );
                }
                let mut end_seq = seq_off + 2;
                while !sequence_end(at(line, end_seq)) {
                    end_seq += 1;
                }
                let end_seq_position = start_portion + (end_seq - line_portion) as SciPosition + 1;
                match at(line, end_seq) {
                    0 => {
                        styler.colour_to(end_pos as usize, SCE_ERR_ESCSEQ_UNKNOWN);
                        return;
                    }
                    ch if ch == i32::from(b'm') => {
                        // Colour command
                        styler.colour_to(end_seq_position as usize, SCE_ERR_ESCSEQ);
                        portion_style = style_from_sequence(&line[seq_off + 2..]);
                    }
                    ch if ch == i32::from(b'K') => {
                        // Erase to end of line -> ignore
                        styler.colour_to(end_seq_position as usize, SCE_ERR_ESCSEQ);
                    }
                    _ => {
                        styler.colour_to(end_seq_position as usize, SCE_ERR_ESCSEQ_UNKNOWN);
                        portion_style = style;
                    }
                }
                start_portion = end_seq_position;
                line_portion = end_seq + 1;
            }
            styler.colour_to(end_pos as usize, portion_style);
        } else if self.options.value_separate && start_value >= 0 {
            styler.colour_to(
                (end_pos - (line_buffer.len() as SciPosition - start_value)) as usize,
                style,
            );
            styler.colour_to(end_pos as usize, SCE_ERR_VALUE);
        } else {
            styler.colour_to(end_pos as usize, style);
        }
    }
}

impl Lexer5 for LexerErrorList {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer (DefaultLexer::Fold).
    }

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

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        // The reference DefaultLexer rejects every word list.
        -1
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let end_pos = start_pos as SciPosition + length_doc;
        let mut line = styler.get_line(start_pos as SciPosition);
        let mut start_of_line = styler.line_start(line);
        // One buffer reused across lines, like the reference's fixed
        // stack array; `get_range` would allocate per line.
        let mut line_buffer: Vec<u8> = Vec::new();
        while start_of_line < end_pos {
            let end_line = styler.line_start(line + 1);
            styler.get_range_into_vec(&mut line_buffer, start_of_line, end_line);
            self.colourise_line(&line_buffer, end_line - 1, &mut styler);
            line += 1;
            start_of_line = end_line;
        }
        styler.flush();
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
        "errorlist".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ERRORLIST
    }
}

/// Module descriptor for the `errorlist` lexer.
pub static LM_ERRORLIST: LexerModule = LexerModule {
    language: SCLEX_ERRORLIST,
    language_name: "errorlist",
    word_list_descriptions: Some(&[]),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerErrorList::new()),
};
