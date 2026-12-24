//! Lexer for EDIFACT.
//!
//! Port of Lexilla's `lexers/LexEDIFACT.cxx`: segment scanning driven
//! by the `UNA` header's custom separators (component/data/release/
//! segment), `?` release escapes, `UNH`/`UNG`/`UNA` highlighting with
//! the `lexer.edifact.highlight.un.all` option, bad-segment marking,
//! and UNH/UNG→UNT/UNE fold levels.

#![allow(
    clippy::collapsible_if,
    clippy::collapsible_else_if,
    clippy::if_same_then_else,
    clippy::collapsible_match
)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;

/// `ForwardPastWhitespace`.
fn forward_past_whitespace(doc: &dyn Document, mut start_pos: isize, max_length: isize) -> isize {
    while start_pos < max_length {
        let mut buf = [0u8; 1];
        doc.get_char_range(&mut buf, start_pos);
        match buf[0] {
            b'\t' | b'\r' | b'\n' | b' ' => {}
            _ => return start_pos,
        }
        start_pos += 1;
    }
    max_length
}

pub struct LexerEdifact {
    props: PropSet,
    m_b_fold: bool,
    m_b_highlight_all_un: bool,
    m_ch_component: u8,
    m_ch_data: u8,
    m_ch_decimal: u8,
    m_ch_release: u8,
    m_ch_segment: u8,
}

impl Default for LexerEdifact {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerEdifact {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            m_b_fold: false,
            m_b_highlight_all_un: false,
            m_ch_component: b':',
            m_ch_data: b'+',
            m_ch_decimal: b'.',
            m_ch_release: b'?',
            m_ch_segment: b'\'',
        }
    }

    fn char_at(doc: &dyn Document, pos: isize) -> u8 {
        let mut buf = [0u8; 1];
        doc.get_char_range(&mut buf, pos);
        buf[0]
    }

    fn get_range(doc: &dyn Document, pos: isize, len: usize) -> Vec<u8> {
        let mut buf = vec![0u8; len];
        doc.get_char_range(&mut buf, pos);
        buf
    }

    /// `InitialiseFromUNA`.
    fn initialise_from_una(&mut self, doc: &mut dyn Document, max_length: isize) {
        let max_length = max_length - 9; // room for "UNA:+.? '"

        let start_pos = forward_past_whitespace(doc, 0, max_length);
        if start_pos < max_length {
            let buf_una = Self::get_range(doc, start_pos, 9);
            if buf_una.len() >= 9 && &buf_una[..3] == b"UNA" {
                self.m_ch_component = buf_una[3];
                self.m_ch_data = buf_una[4];
                self.m_ch_decimal = buf_una[5];
                self.m_ch_release = buf_una[6];
                // buf_una[7] should be space - reserved
                self.m_ch_segment = buf_una[8];
                return; // success
            }
        }

        // We failed to find a UNA, so drop to defaults
        self.m_ch_component = b':';
        self.m_ch_data = b'+';
        self.m_ch_release = b'?';
        self.m_ch_segment = b'\'';
    }

    /// `DetectSegmentHeader`.
    fn detect_segment_header(&self, header: &[u8]) -> i32 {
        if header.len() < 3
            || !header[0].is_ascii_uppercase()
            || !header[1].is_ascii_uppercase()
            || !header[2].is_ascii_uppercase()
        {
            return SCE_EDI_BADSEGMENT;
        }

        if &header[..3] == b"UNA" {
            return SCE_EDI_UNA;
        }

        if self.m_b_highlight_all_un && &header[..2] == b"UN" {
            SCE_EDI_UNH
        } else if &header[..3] == b"UNH" {
            SCE_EDI_UNH
        } else if &header[..3] == b"UNG" {
            SCE_EDI_UNH
        } else {
            SCE_EDI_SEGMENTSTART
        }
    }

    /// `FindPreviousEnd`.
    fn find_previous_end(&self, doc: &dyn Document, mut start_pos: isize) -> isize {
        while start_pos > 0 {
            let c = Self::char_at(doc, start_pos);
            if c == self.m_ch_segment {
                return start_pos;
            }
            start_pos -= 1;
        }
        0
    }

    /// `LexerEDIFACT::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let pos_finish = start_pos as isize + length;
        self.initialise_from_una(doc, pos_finish);

        // Look backwards for a ' or a document beginning
        let mut pos_current = self.find_previous_end(doc, start_pos as isize);
        if pos_current != 0 {
            pos_current += 1;
        }

        let mut styler = LexAccessor::new(doc);
        styler.start_at(pos_current as usize);
        styler.start_segment(pos_current as usize);
        let mut pos_segment_start: isize = -1;

        while pos_current < pos_finish && pos_segment_start == -1 {
            pos_current = forward_past_whitespace(styler.p_access, pos_current, pos_finish);
            // Mark whitespace as default
            if pos_current > 0 {
                styler.colour_to((pos_current - 1) as usize, SCE_EDI_DEFAULT);
            }
            if pos_current >= pos_finish {
                break;
            }

            let segment_header = Self::get_range(styler.p_access, pos_current, 3);
            let segment_style = self.detect_segment_header(&segment_header);
            if segment_style == SCE_EDI_BADSEGMENT {
                break;
            }
            if segment_style == SCE_EDI_UNA {
                pos_current += 9;
                styler.colour_to((pos_current - 1) as usize, SCE_EDI_UNA);
                continue;
            }
            pos_segment_start = pos_current;
            pos_current += 3;

            styler.colour_to((pos_current - 1) as usize, segment_style);

            // Colour in the rest of the segment
            while pos_current < pos_finish {
                let c = Self::char_at(styler.p_access, pos_current);

                if c == self.m_ch_release {
                    // ? escape character, check first, in case of ?'
                    pos_current += 1;
                } else if c == self.m_ch_segment {
                    // Make sure the whole segment is on one line.
                    let line_segment_start = styler.p_access.line_from_position(pos_segment_start);
                    let line_segment_end = styler.p_access.line_from_position(pos_current);
                    if line_segment_start == line_segment_end {
                        styler.colour_to(pos_current as usize, SCE_EDI_SEGMENTEND);
                    } else {
                        styler.colour_to(pos_current as usize, SCE_EDI_BADSEGMENT);
                    }
                    pos_segment_start = -1;
                    pos_current += 1;
                    break;
                } else if c == self.m_ch_component {
                    styler.colour_to(pos_current as usize, SCE_EDI_SEP_COMPOSITE);
                } else if c == self.m_ch_data {
                    styler.colour_to(pos_current as usize, SCE_EDI_SEP_ELEMENT);
                } else {
                    styler.colour_to(pos_current as usize, SCE_EDI_DEFAULT);
                }
                pos_current += 1;
            }
        }
        styler.flush();

        if pos_segment_start == -1 {
            return;
        }

        styler.p_access.start_styling(pos_segment_start);
        styler
            .p_access
            .set_style_for(pos_finish - pos_segment_start, SCE_EDI_BADSEGMENT as u8);
    }

    /// `LexerEDIFACT::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.m_b_fold {
            return;
        }

        let end_pos = start_pos as isize + length;
        let mut start_pos = self.find_previous_end(doc, start_pos as isize);

        let mut awaiting_segment = true;
        let mut curr_line = doc.line_from_position(start_pos);
        let mut level_current_style = SC_FOLDLEVELBASE;
        if curr_line > 0 {
            level_current_style = doc.get_level(curr_line - 1);
        }
        let mut indent_current = level_current_style & SC_FOLDLEVELNUMBERMASK;
        let mut indent_next = indent_current;

        while start_pos < end_pos {
            let c = Self::char_at(doc, start_pos);
            match c {
                b'\t' | b'\r' | b' ' => {
                    start_pos += 1;
                    continue;
                }
                b'\n' => {
                    curr_line = doc.line_from_position(start_pos);
                    doc.set_level(curr_line, level_current_style | indent_current);
                    start_pos += 1;
                    level_current_style = SC_FOLDLEVELBASE;
                    indent_current = indent_next;
                    continue;
                }
                _ => {}
            }
            if c == self.m_ch_release {
                start_pos += 2;
                continue;
            }
            if c == self.m_ch_segment {
                awaiting_segment = true;
                start_pos += 1;
                continue;
            }

            if !awaiting_segment {
                start_pos += 1;
                continue;
            }

            // Segment!
            let segment_header = Self::get_range(doc, start_pos, 3);
            if segment_header.len() < 3 || segment_header[0] != b'U' || segment_header[1] != b'N' {
                start_pos += 1;
                continue;
            }

            awaiting_segment = false;
            match segment_header[2] {
                b'H' | b'G' => {
                    indent_next += 1;
                    level_current_style = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
                }
                b'T' | b'E' if indent_next > 0 => {
                    indent_next -= 1;
                }
                _ => {}
            }

            start_pos += 3;
        }
    }
}

impl Lexer5 for LexerEdifact {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.fold(start_pos, length_doc, init_style, doc);
    }

    fn property_names(&mut self) -> String {
        // Hand-written PropertyNames in the reference.
        "fold\nlexer.edifact.highlight.un.all".to_string()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, name: &str) -> String {
        match name {
            "fold" => "Whether to apply folding to document or not",
            "lexer.edifact.highlight.un.all" => {
                "Whether to apply UN* highlighting to all UN segments, or just to UNH"
            }
            _ => "",
        }
        .to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        // The reference reads properties through the raw key/value pair.
        self.props.set(key, val);
        match key {
            "fold" => {
                self.m_b_fold = val != b"0";
                0
            }
            "lexer.edifact.highlight.un.all" => {
                self.m_b_highlight_all_un = val != b"0";
                0
            }
            _ => -1,
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        match key {
            "fold" => {
                if self.m_b_fold {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                }
            }
            "lexer.edifact.highlight.un.all" => {
                if self.m_b_highlight_all_un {
                    b"1".to_vec()
                } else {
                    b"0".to_vec()
                }
            }
            _ => Vec::new(),
        }
    }

    fn describe_word_list_sets(&mut self) -> String {
        // The reference module declares no word list descriptions.
        String::new()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        -1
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
        "edifact".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_EDIFACT
    }
}

/// Module descriptor for the `edifact` lexer.
pub static LM_EDIFACT: LexerModule = LexerModule {
    language: SCLEX_EDIFACT,
    language_name: "edifact",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerEdifact::new()),
};
