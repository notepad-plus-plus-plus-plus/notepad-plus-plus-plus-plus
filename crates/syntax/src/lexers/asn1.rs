//! Lexer for ASN.1.
//!
//! Port of Lexilla's `lexers/LexAsn1.cxx`: four keyword lists, `--` line
//! comments, strings, scalars, the `::=` operator with sub-loops that
//! highlight `{ iso … 1 2 }` OID definitions and trap numbers. The
//! reference's folder only checks the `fold` property and implements no
//! folding; that is mirrored here.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::manual_range_contains,
    clippy::while_let_loop
)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;
use crate::word_list::WordList;

const ASN1_WORD_LIST_DESC: &[&str] = &["Keywords", "Attributes", "Descriptors", "Types"];

/// `isAsn1Number`.
fn is_asn1_number(ch: i32) -> bool {
    ch >= i32::from(b'0') && ch <= i32::from(b'9')
}

/// `isAsn1Letter`.
fn is_asn1_letter(ch: i32) -> bool {
    (ch >= i32::from(b'A') && ch <= i32::from(b'Z'))
        || (ch >= i32::from(b'a') && ch <= i32::from(b'z'))
}

/// `isAsn1Char`.
fn is_asn1_char(ch: i32) -> bool {
    ch == i32::from(b'-') || is_asn1_number(ch) || is_asn1_letter(ch)
}

/// The `asn1_default` state entry logic (the target of the reference's
/// `goto asn1_default`).
fn asn1_default(sc: &mut StyleContext<'_>) {
    if sc.ch == i32::from(b'-') && sc.ch_next == i32::from(b'-') {
        // A comment begins here
        sc.set_state(SCE_ASN1_COMMENT);
    } else if sc.ch == i32::from(b'"') {
        // A string begins here
        sc.set_state(SCE_ASN1_STRING);
    } else if is_asn1_number(sc.ch) {
        // A number starts here (identifier should start with a letter in ASN.1)
        sc.set_state(SCE_ASN1_SCALAR);
    } else if is_asn1_char(sc.ch) {
        // An identifier starts here (identifier always start with a letter)
        sc.set_state(SCE_ASN1_IDENTIFIER);
    } else if sc.ch == i32::from(b':') {
        // A ::= operator starts here
        sc.set_state(SCE_ASN1_OPERATOR);
    }
}

pub struct LexerAsn1 {
    keywords: Vec<WordList>,
    props: PropSet,
}

impl Default for LexerAsn1 {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerAsn1 {
    pub fn new() -> Self {
        Self {
            keywords: (0..4).map(|_| WordList::new(false)).collect(),
            props: PropSet::new(),
        }
    }

    /// `ColouriseAsn1Doc`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        while sc.more() {
            // The state engine
            match sc.state {
                SCE_ASN1_DEFAULT => {
                    // Plain characters
                    asn1_default(&mut sc);
                }
                SCE_ASN1_COMMENT => {
                    if sc.ch == i32::from(b'\r') || sc.ch == i32::from(b'\n') {
                        // A comment ends here
                        sc.set_state(SCE_ASN1_DEFAULT);
                    }
                }
                SCE_ASN1_IDENTIFIER => {
                    if !is_asn1_char(sc.ch) {
                        // The end of identifier is here: look for it in the
                        // lists and change its state.
                        let mut s = [0u8; 100];
                        sc.get_current(&mut s);
                        let len = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                        if self.keywords[0].in_list(&s[..len]) {
                            // It's a keyword, change its state
                            sc.change_state(SCE_ASN1_KEYWORD);
                        } else if self.keywords[1].in_list(&s[..len]) {
                            // It's an attribute, change its state
                            sc.change_state(SCE_ASN1_ATTRIBUTE);
                        } else if self.keywords[2].in_list(&s[..len]) {
                            // It's a descriptor, change its state
                            sc.change_state(SCE_ASN1_DESCRIPTOR);
                        } else if self.keywords[3].in_list(&s[..len]) {
                            // It's a type, change its state
                            sc.change_state(SCE_ASN1_TYPE);
                        }

                        // Set to default now
                        sc.set_state(SCE_ASN1_DEFAULT);
                    }
                }
                SCE_ASN1_STRING => {
                    // A string delimited by ""
                    if sc.ch == i32::from(b'"') {
                        // A string ends here
                        sc.forward_set_state(SCE_ASN1_DEFAULT);

                        // To correctly manage a char sticking to the string quote
                        asn1_default(&mut sc);
                    }
                }
                SCE_ASN1_SCALAR => {
                    // A plain number
                    if !is_asn1_number(sc.ch) {
                        // A number ends here
                        sc.set_state(SCE_ASN1_DEFAULT);
                    }
                }
                SCE_ASN1_OPERATOR => {
                    // The affectation operator ::= and what follows
                    // (eg: ::= { org 6 } OID or ::= 12 trap)
                    if sc.ch == i32::from(b'{') {
                        // An OID definition starts here: enter the sub loop
                        while sc.more() {
                            if is_asn1_number(sc.ch)
                                && (!is_asn1_char(sc.ch_prev) || is_asn1_number(sc.ch_prev))
                            {
                                // The OID number is highlighted
                                sc.set_state(SCE_ASN1_OID);
                            } else if is_asn1_char(sc.ch) {
                                // The OID parent identifier is plain
                                sc.set_state(SCE_ASN1_IDENTIFIER);
                            } else {
                                sc.set_state(SCE_ASN1_DEFAULT);
                            }

                            if sc.ch == i32::from(b'}') {
                                // Here ends the OID and the operator sub loop
                                break;
                            }
                            sc.forward();
                        }
                    } else if is_asn1_number(sc.ch) {
                        // A trap number definition starts here: enter the sub loop
                        while sc.more() {
                            if is_asn1_number(sc.ch) {
                                // The trap number is highlighted
                                sc.set_state(SCE_ASN1_OID);
                            } else {
                                // The number ends here: go back to main loop
                                sc.set_state(SCE_ASN1_DEFAULT);
                                break;
                            }
                            sc.forward();
                        }
                    } else if sc.ch != i32::from(b':')
                        && sc.ch != i32::from(b'=')
                        && sc.ch != i32::from(b' ')
                    {
                        // The operator doesn't imply an OID definition nor a
                        // trap, back to main loop
                        asn1_default(&mut sc);
                    }
                }
                _ => {}
            }

            sc.forward();
        }
        sc.complete();
    }
}

impl Lexer5 for LexerAsn1 {
    fn property_names(&mut self) -> String {
        // The reference lexer reads raw properties without an OptionSet.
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
        crate::option_set::join_word_list_descriptions(ASN1_WORD_LIST_DESC)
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
        // No folding implemented: doesn't make sense for ASN.1. The
        // reference returns early when the fold property is unset/0.
        if self.props.get_int("fold", 0) != 0 {
            // A fold was requested but no folding is implemented.
        }
    }

    fn get_name(&mut self) -> String {
        "asn1".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ASN1
    }
}

/// Module descriptor for the `asn1` lexer.
pub static LM_ASN1: LexerModule = LexerModule {
    language: SCLEX_ASN1,
    language_name: "asn1",
    word_list_descriptions: Some(ASN1_WORD_LIST_DESC),
    lex_classes: &[],
    factory: || Box::new(LexerAsn1::new()),
};
