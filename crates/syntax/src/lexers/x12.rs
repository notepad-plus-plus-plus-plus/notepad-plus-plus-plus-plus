//! Lexer for X12 EDI.
//!
//! Port of Lexilla's `lexers/LexX12.cxx`: envelope validation from the
//! fixed-layout ISA header (element separator at column 3, sub-element
//! separator at 104, segment separator determined by scanning for the
//! following GS/IEA), ISA/IEA/GS/GE/ST/SE segment kinds with fold
//! changes, element/sub-element separator styling, and multi-character
//! segment separators including CRLF tails.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;

/// `LexerX12::Terminator`.
#[derive(Clone, Copy)]
struct Terminator {
    style: i32,
    pos: isize,
    length: isize,
    fold_change: i32,
}

impl Terminator {
    fn bad(pos: isize) -> Self {
        Self {
            style: SCE_X12_BAD,
            pos,
            length: 0,
            fold_change: 0,
        }
    }

    fn envelope() -> Self {
        Self {
            style: SCE_X12_ENVELOPE,
            pos: 0,
            length: 0,
            fold_change: 0,
        }
    }
}

pub struct LexerX12 {
    props: PropSet,
    m_b_fold: bool,
    m_separator_sub_element: u8,
    m_separator_element: u8,
    m_separator_segment: Vec<u8>, // might be multiple characters
    m_line_feed: Vec<u8>,
}

impl Default for LexerX12 {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerX12 {
    pub fn new() -> Self {
        Self {
            props: PropSet::new(),
            m_b_fold: false,
            m_separator_sub_element: 0,
            m_separator_element: 0,
            m_separator_segment: Vec::new(),
            m_line_feed: Vec::new(),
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

    /// `LexerX12::Lex`.
    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let pos_finish = start_pos as isize + length;

        let mut t = self.initialise_from_isa(doc);

        if t.style == SCE_X12_BAD {
            if t.pos < start_pos as isize {
                t.pos = start_pos as isize; // we may be colouring in batches
            }
            doc.start_styling(start_pos as isize);
            doc.set_style_for(t.pos - start_pos as isize, SCE_X12_ENVELOPE as u8);
            doc.set_style_for(pos_finish - t.pos, SCE_X12_BAD as u8);
            return;
        }

        // Look backwards for a segment start or a document beginning
        let mut pos_current = self.find_previous_segment_start(doc, start_pos as isize);

        // Style buffer, so we're not issuing loads of notifications
        doc.start_styling(pos_current);

        while pos_current < pos_finish {
            // Look for first element marker, so we can denote segment
            t = self.detect_segment_header(doc, pos_current);
            if t.style == SCE_X12_BAD {
                break;
            }

            doc.set_style_for(t.pos - pos_current, t.style as u8);
            doc.set_style_for(t.length, SCE_X12_SEP_ELEMENT as u8);
            pos_current = t.pos + t.length;

            while t.style != SCE_X12_BAD && t.style != SCE_X12_SEGMENTEND {
                // Break on bad or segment ending
                t = self.find_next_terminator(doc, pos_current, false);
                if t.style == SCE_X12_BAD {
                    break;
                }

                let style = t.style;

                doc.set_style_for(t.pos - pos_current, SCE_X12_DEFAULT as u8);
                doc.set_style_for(t.length, style as u8);
                pos_current = t.pos + t.length;
            }
            if t.style == SCE_X12_BAD {
                break;
            }
        }

        doc.set_style_for(pos_finish - pos_current, SCE_X12_BAD as u8);
    }

    /// `LexerX12::Fold`.
    fn fold(&mut self, start_pos: usize, length: isize, _init_style: i32, doc: &mut dyn Document) {
        if !self.m_b_fold {
            return;
        }

        // Are we even foldable? Check for cr, lf, cr+lf.
        if self.m_line_feed.is_empty() {
            return;
        }

        let pos_finish = start_pos as isize + length;

        // Look backwards for a segment start or a document beginning
        let mut start_pos = self.find_previous_segment_start(doc, start_pos as isize);
        let mut t;

        let mut curr_line = doc.line_from_position(start_pos);
        let mut level_current_style;
        let mut indent_current = 0;
        if curr_line > 0 {
            level_current_style = doc.get_level(curr_line - 1); // bottom 12 bits are level
            indent_current = level_current_style & (SC_FOLDLEVELBASE - 1); // indent from previous line
            let pos_line = doc.line_start(curr_line - 1);
            t = self.detect_segment_header(doc, pos_line);
            indent_current += t.fold_change;
        }

        while start_pos < pos_finish {
            t = self.detect_segment_header(doc, start_pos);
            let mut indent_next = indent_current + t.fold_change;
            if indent_next < 0 {
                indent_next = 0;
            }

            level_current_style = if t.fold_change > 0 {
                SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG
            } else {
                SC_FOLDLEVELBASE
            };

            curr_line = doc.line_from_position(start_pos);
            doc.set_level(curr_line, level_current_style | indent_current);

            t = self.find_next_terminator(doc, start_pos, true);

            if t.style == SCE_X12_BAD {
                break;
            }

            start_pos = t.pos + t.length;
            indent_current = indent_next;
        }
    }

    /// `LexerX12::InitialiseFromISA`.
    fn initialise_from_isa(&mut self, doc: &dyn Document) -> Terminator {
        let length = doc.length();
        if length <= 108 {
            return Terminator::bad(0);
        }

        self.m_separator_element = Self::char_at(doc, 3);
        self.m_separator_sub_element = Self::char_at(doc, 104);

        // Look for GS, as that's the next segment. Anything between 105
        // and GS/IEA is our segment separator.
        for pos_next_segment in 105..(length - 3) {
            let buf = Self::get_range(doc, pos_next_segment, 3);
            if &buf[..2] == b"GS" || &buf[..3] == b"IEA" {
                self.m_separator_segment =
                    Self::get_range(doc, 105, (pos_next_segment - 105) as usize);

                // Is some of that CR+LF?
                let n_pos = self
                    .m_separator_segment
                    .iter()
                    .rposition(|&c| c != b'\r' && c != b'\n');
                match n_pos {
                    Some(n_pos) => {
                        self.m_line_feed = self.m_separator_segment[n_pos + 1..].to_vec();
                        self.m_separator_segment.truncate(n_pos + 1);
                    }
                    None => {
                        // All CR/LF: the C++ find_last_not_of returns npos
                        // and substr(0, npos+1) yields everything.
                        self.m_line_feed = self.m_separator_segment.clone();
                        self.m_separator_segment.clear();
                    }
                }
                break;
            }
        }
        if self.m_separator_segment.is_empty() && self.m_line_feed.is_empty() {
            return Terminator::bad(105);
        }

        // Validate we have an element separator, and it's not silly!
        if self.m_separator_element == 0
            || self.m_separator_element == b'\n'
            || self.m_separator_element == b'\r'
        {
            return Terminator::bad(3);
        }

        // Validate we have a sub-element separator, and it's not silly!
        if self.m_separator_sub_element == 0
            || self.m_separator_sub_element == b'\n'
            || self.m_separator_sub_element == b'\r'
        {
            return Terminator::bad(103);
        }
        if self.m_separator_element == self.m_separator_sub_element {
            return Terminator::bad(104);
        }
        for &c in &self.m_separator_segment {
            if self.m_separator_element == c {
                return Terminator::bad(105);
            }
            if self.m_separator_sub_element == c {
                return Terminator::bad(105);
            }
        }

        // Check we have element markers at all the right places! ISA
        // element has fixed entries.
        const ELEMENT_MARKERS: [isize; 16] = [
            3, 6, 17, 20, 31, 34, 50, 53, 69, 76, 81, 83, 89, 99, 101, 103,
        ];
        for &i in &ELEMENT_MARKERS {
            let c = Self::char_at(doc, i);
            if c != self.m_separator_element {
                return Terminator::bad(i);
            }
        }
        // Check we have no element markers anywhere else!
        for i in 0..105 {
            if ELEMENT_MARKERS.contains(&i) {
                continue;
            }

            let c = Self::char_at(doc, i);
            if c == self.m_separator_element {
                return Terminator::bad(i);
            }
        }

        Terminator::envelope()
    }

    /// `LexerX12::FindPreviousSegmentStart`.
    fn find_previous_segment_start(&self, doc: &dyn Document, mut start_pos: isize) -> isize {
        let length = doc.length();
        let buf_compare: Vec<u8> = self
            .m_separator_segment
            .iter()
            .chain(self.m_line_feed.iter())
            .copied()
            .collect();

        while start_pos > 0 {
            if start_pos + buf_compare.len() as isize > length {
                start_pos -= 1;
                continue;
            }

            let buf_test = Self::get_range(doc, start_pos, buf_compare.len());
            if buf_test == buf_compare {
                return start_pos + buf_compare.len() as isize;
            }
            start_pos -= 1;
        }
        // We didn't find one, so just go with the beginning
        0
    }

    /// `LexerX12::DetectSegmentHeader`.
    fn detect_segment_header(&self, doc: &dyn Document, pos: isize) -> Terminator {
        let mut length = doc.length();
        length -= pos;
        let mut buf = [0u8; 4]; // max 3 + separator
        let mut pos_offset = 0isize;
        while pos_offset < buf.len() as isize && pos_offset < length {
            let c = Self::char_at(doc, pos + pos_offset);
            if c != self.m_separator_element {
                buf[pos_offset as usize] = c;
                pos_offset += 1;
                continue;
            }

            // check for special segments, involved in folding start/stop.
            if &buf[..3] == b"ISA" {
                return Terminator {
                    style: SCE_X12_ENVELOPE,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: 1,
                };
            }
            if &buf[..3] == b"IEA" {
                return Terminator {
                    style: SCE_X12_ENVELOPE,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: -1,
                };
            }
            if &buf[..2] == b"GS" {
                return Terminator {
                    style: SCE_X12_FUNCTIONGROUP,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: 1,
                };
            }
            if &buf[..2] == b"GE" {
                return Terminator {
                    style: SCE_X12_FUNCTIONGROUP,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: -1,
                };
            }
            if &buf[..2] == b"ST" {
                return Terminator {
                    style: SCE_X12_TRANSACTIONSET,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: 1,
                };
            }
            if &buf[..2] == b"SE" {
                return Terminator {
                    style: SCE_X12_TRANSACTIONSET,
                    pos: pos + pos_offset,
                    length: 1,
                    fold_change: -1,
                };
            }
            return Terminator {
                style: SCE_X12_SEGMENTHEADER,
                pos: pos + pos_offset,
                length: 1,
                fold_change: 0,
            };
        }
        Terminator::bad(pos)
    }

    /// `LexerX12::FindNextTerminator`.
    fn find_next_terminator(
        &self,
        doc: &dyn Document,
        mut pos: isize,
        b_just_segment_terminator: bool,
    ) -> Terminator {
        let length = doc.length();

        while pos < length {
            let c = Self::char_at(doc, pos);

            let buf_test_segment: Vec<u8> =
                if pos + self.m_separator_segment.len() as isize > length {
                    Vec::new()
                } else {
                    Self::get_range(doc, pos, self.m_separator_segment.len())
                };
            let mut buf_test_line_feed: Vec<u8> = if pos + self.m_line_feed.len() as isize > length
            {
                Vec::new()
            } else {
                Self::get_range(doc, pos, self.m_line_feed.len())
            };

            if !b_just_segment_terminator && c == self.m_separator_element {
                return Terminator {
                    style: SCE_X12_SEP_ELEMENT,
                    pos,
                    length: 1,
                    fold_change: 0,
                };
            } else if !b_just_segment_terminator && c == self.m_separator_sub_element {
                return Terminator {
                    style: SCE_X12_SEP_SUBELEMENT,
                    pos,
                    length: 1,
                    fold_change: 0,
                };
            } else if !self.m_separator_segment.is_empty()
                && buf_test_segment == self.m_separator_segment
            {
                if self.m_line_feed.is_empty() {
                    return Terminator {
                        style: SCE_X12_SEGMENTEND,
                        pos,
                        length: self.m_separator_segment.len() as isize,
                        fold_change: 0,
                    };
                }
                // is this the end?
                if pos + self.m_separator_segment.len() as isize == length {
                    return Terminator {
                        style: SCE_X12_SEGMENTEND,
                        pos,
                        length: self.m_separator_segment.len() as isize,
                        fold_change: 0,
                    };
                }
                // Check if we're followed by a linefeed.
                if pos + self.m_separator_segment.len() as isize + self.m_line_feed.len() as isize
                    > length
                {
                    return Terminator::bad(pos);
                }
                buf_test_line_feed = Self::get_range(
                    doc,
                    pos + self.m_separator_segment.len() as isize,
                    self.m_line_feed.len(),
                );
                if buf_test_line_feed == self.m_line_feed {
                    return Terminator {
                        style: SCE_X12_SEGMENTEND,
                        pos,
                        length: self.m_separator_segment.len() as isize
                            + self.m_line_feed.len() as isize,
                        fold_change: 0,
                    };
                }
                break;
            } else if self.m_separator_segment.is_empty() && buf_test_line_feed == self.m_line_feed
            {
                return Terminator {
                    style: SCE_X12_SEGMENTEND,
                    pos,
                    length: self.m_line_feed.len() as isize,
                    fold_change: 0,
                };
            }
            pos += 1;
        }

        Terminator::bad(pos)
    }
}

impl Lexer5 for LexerX12 {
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
        "fold".to_string()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, name: &str) -> String {
        match name {
            "fold" => "Whether to apply folding to document or not",
            _ => "",
        }
        .to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if key == "fold" {
            self.props.set(key, val);
            self.m_b_fold = val != b"0";
            return 0;
        }
        -1
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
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
        "x12".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_X12
    }
}

/// Module descriptor for the `x12` lexer.
pub static LM_X12: LexerModule = LexerModule {
    language: SCLEX_X12,
    language_name: "x12",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(LexerX12::new()),
};
