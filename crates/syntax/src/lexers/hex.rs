//! Lexers for the Motorola S-Record, Intel HEX and Tektronix extended HEX
//! firmware formats.
//!
//! Port of Lexilla's `lexers/LexHex.cxx`: three colourisers sharing the
//! hex-nibble/checksum helpers, each validating the record structure
//! (start code, byte count, address field kinds, odd/even data digit
//! pairs, checksums, garbage past the intended record end). The Intel
//! HEX variant additionally folds data records under extended-address
//! records.

#![allow(clippy::collapsible_if, clippy::collapsible_else_if)]

use crate::alloc_compat::*;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::LexAccessor;
use crate::lexer_module::{Lexer5, LexerModule};
use crate::prop_set::PropSet;
use crate::style_context::StyleContext;

/// `IsNewline`.
fn is_newline(ch: u8) -> bool {
    ch == b'\n' || ch == b'\r'
}

/// `GetHexaNibble`.
fn get_hexa_nibble(hd: u8) -> i32 {
    if hd.is_ascii_digit() {
        (hd - b'0') as i32
    } else if (b'A'..=b'F').contains(&hd) {
        (hd - b'A' + 10) as i32
    } else if (b'a'..=b'f').contains(&hd) {
        (hd - b'a' + 10) as i32
    } else {
        -1
    }
}

/// `GetHexaChar` from two digits.
fn get_hexa_char_pair(hd1: u8, hd2: u8) -> i32 {
    let mut hex_value = 0;
    if hd1.is_ascii_digit() {
        hex_value += 16 * (hd1 - b'0') as i32;
    } else if (b'A'..=b'F').contains(&hd1) {
        hex_value += 16 * (hd1 - b'A' + 10) as i32;
    } else if (b'a'..=b'f').contains(&hd1) {
        hex_value += 16 * (hd1 - b'a' + 10) as i32;
    } else {
        return -1;
    }

    if hd2.is_ascii_digit() {
        hex_value += (hd2 - b'0') as i32;
    } else if (b'A'..=b'F').contains(&hd2) {
        hex_value += (hd2 - b'A' + 10) as i32;
    } else if (b'a'..=b'f').contains(&hd2) {
        hex_value += (hd2 - b'a' + 10) as i32;
    } else {
        return -1;
    }
    hex_value
}

/// `GetHexaChar` at `pos`.
fn get_hexa_char_at(styler: &mut LexAccessor<'_>, pos: isize) -> i32 {
    let high_nibble = styler.safe_get_char_at(pos, b'\0');
    let low_nibble = styler.safe_get_char_at(pos + 1, b'\0');
    get_hexa_char_pair(high_nibble, low_nibble)
}

/// `ForwardWithinLine`: forward `nb` characters, aborting at line end.
fn forward_within_line(sc: &mut StyleContext<'_>, nb: isize) -> bool {
    for _ in 0..nb {
        if sc.at_line_end {
            // line is too short
            sc.set_state(SCE_HEX_DEFAULT);
            sc.forward();
            return false;
        }
        sc.forward();
    }
    true
}

/// `PosInSameRecord`.
fn pos_in_same_record(styler: &LexAccessor<'_>, pos1: isize, pos2: isize) -> bool {
    styler.get_line(pos1) == styler.get_line(pos2)
}

/// `CountByteCount`.
fn count_byte_count(
    styler: &mut LexAccessor<'_>,
    start_pos: isize,
    uncounted_digits: isize,
) -> isize {
    let mut pos = start_pos;
    while !is_newline(styler.safe_get_char_at(pos, b'\n')) {
        pos += 1;
    }
    let mut cnt = pos - start_pos - uncounted_digits;
    if cnt >= 0 {
        cnt += 1;
    }
    cnt / 2
}

/// `CalcChecksum`.
fn calc_checksum(
    styler: &mut LexAccessor<'_>,
    start_pos: isize,
    cnt: isize,
    twos_compl: bool,
) -> i32 {
    let mut cs: i32 = 0;
    let mut pos = start_pos;
    while pos < start_pos + cnt {
        let val = get_hexa_char_at(styler, pos);
        if val < 0 {
            return val;
        }
        // overflow does not matter
        cs = cs.wrapping_add(val);
        pos += 2;
    }

    if twos_compl {
        // low byte of two's complement
        -cs & 0xFF
    } else {
        // low byte of one's complement
        !cs & 0xFF
    }
}

// ---------------------------------------------------------------------------
// Motorola S-Record helpers
// ---------------------------------------------------------------------------

fn get_srec_rec_start_pos(styler: &mut LexAccessor<'_>, pos: isize) -> isize {
    let mut pos = pos;
    while styler.safe_get_char_at(pos, b'\0') != b'S' {
        pos -= 1;
    }
    pos
}

fn get_srec_byte_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let val = get_hexa_char_at(styler, rec_start_pos + 2);
    if val < 0 { 0 } else { val }
}

fn count_srec_byte_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    count_byte_count(styler, rec_start_pos, 4)
}

fn get_srec_address_field_size(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    match styler.safe_get_char_at(rec_start_pos + 1, b'\0') {
        b'0' | b'1' | b'5' | b'9' => 2, // 16 bit
        b'2' | b'6' | b'8' => 3,        // 24 bit
        b'3' | b'7' => 4,               // 32 bit
        _ => 0,
    }
}

fn get_srec_address_field_type(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    match styler.safe_get_char_at(rec_start_pos + 1, b'\0') {
        b'0' => SCE_HEX_NOADDRESS,
        b'1' | b'2' | b'3' => SCE_HEX_DATAADDRESS,
        b'5' | b'6' => SCE_HEX_RECCOUNT,
        b'7' | b'8' | b'9' => SCE_HEX_STARTADDRESS,
        _ => SCE_HEX_ADDRESSFIELD_UNKNOWN,
    }
}

fn get_srec_data_field_type(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    match styler.safe_get_char_at(rec_start_pos + 1, b'\0') {
        b'0' | b'1' | b'2' | b'3' => SCE_HEX_DATA_ODD,
        b'5' | b'6' | b'7' | b'8' | b'9' => SCE_HEX_DATA_EMPTY,
        _ => SCE_HEX_DATA_UNKNOWN,
    }
}

fn get_srec_required_data_field_size(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    match styler.safe_get_char_at(rec_start_pos + 1, b'\0') {
        b'5' | b'6' | b'7' | b'8' | b'9' => 0,
        _ => {
            get_srec_byte_count(styler, rec_start_pos) as isize
                - get_srec_address_field_size(styler, rec_start_pos)
                - 1
        } // -1 for checksum field
    }
}

fn get_srec_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let byte_count = get_srec_byte_count(styler, rec_start_pos);
    get_hexa_char_at(styler, rec_start_pos + 2 + byte_count as isize * 2)
}

fn calc_srec_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let byte_count = get_srec_byte_count(styler, rec_start_pos);
    // sum over "byte count", "address" and "data" fields
    calc_checksum(styler, rec_start_pos + 2, byte_count as isize * 2, false)
}

// ---------------------------------------------------------------------------
// Intel HEX helpers
// ---------------------------------------------------------------------------

fn get_ihex_rec_start_pos(styler: &mut LexAccessor<'_>, pos: isize) -> isize {
    let mut pos = pos;
    while styler.safe_get_char_at(pos, b'\0') != b':' {
        pos -= 1;
    }
    pos
}

fn get_ihex_byte_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let val = get_hexa_char_at(styler, rec_start_pos + 1);
    if val < 0 { 0 } else { val }
}

fn count_ihex_byte_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    count_byte_count(styler, rec_start_pos, 11)
}

fn get_ihex_address_field_type(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    if !pos_in_same_record(styler, rec_start_pos, rec_start_pos + 7) {
        // malformed (record too short): type cannot be determined
        return SCE_HEX_ADDRESSFIELD_UNKNOWN;
    }
    match get_hexa_char_at(styler, rec_start_pos + 7) {
        0x00 => SCE_HEX_DATAADDRESS,
        0x01..=0x05 => SCE_HEX_NOADDRESS,
        _ => SCE_HEX_ADDRESSFIELD_UNKNOWN,
    }
}

fn get_ihex_data_field_type(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    match get_hexa_char_at(styler, rec_start_pos + 7) {
        0x00 => SCE_HEX_DATA_ODD,
        0x01 => SCE_HEX_DATA_EMPTY,
        0x02 | 0x04 => SCE_HEX_EXTENDEDADDRESS,
        0x03 | 0x05 => SCE_HEX_STARTADDRESS,
        _ => SCE_HEX_DATA_UNKNOWN,
    }
}

fn get_ihex_required_data_field_size(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    match get_hexa_char_at(styler, rec_start_pos + 7) {
        0x01 => 0,
        0x02 | 0x04 => 2,
        0x03 | 0x05 => 4,
        _ => get_ihex_byte_count(styler, rec_start_pos) as isize,
    }
}
fn get_ihex_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let byte_count = get_ihex_byte_count(styler, rec_start_pos);
    get_hexa_char_at(styler, rec_start_pos + 9 + byte_count as isize * 2)
}

fn calc_ihex_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let byte_count = get_ihex_byte_count(styler, rec_start_pos);
    // sum over "byte count", "address", "type" and "data" fields
    calc_checksum(styler, rec_start_pos + 1, 8 + byte_count as isize * 2, true)
}

// ---------------------------------------------------------------------------
// Tektronix extended HEX helpers
// ---------------------------------------------------------------------------

fn get_tehex_digit_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let val = get_hexa_char_at(styler, rec_start_pos + 1);
    if val < 0 { 0 } else { val }
}

fn count_tehex_digit_count(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> isize {
    let mut pos = rec_start_pos + 1;
    while !is_newline(styler.safe_get_char_at(pos, b'\n')) {
        pos += 1;
    }
    pos - (rec_start_pos + 1)
}

fn get_tehex_address_field_type(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    match styler.safe_get_char_at(rec_start_pos + 3, b'\0') {
        b'6' => SCE_HEX_DATAADDRESS,
        b'8' => SCE_HEX_STARTADDRESS,
        _ => SCE_HEX_ADDRESSFIELD_UNKNOWN,
    }
}

fn get_tehex_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    get_hexa_char_at(styler, rec_start_pos + 4)
}

fn calc_tehex_checksum(styler: &mut LexAccessor<'_>, rec_start_pos: isize) -> i32 {
    let mut pos = rec_start_pos + 1;
    let length = get_tehex_digit_count(styler, rec_start_pos) as isize;

    let mut cs: i32 = get_hexa_nibble(styler.safe_get_char_at(pos, b'\0')); // length
    pos += 1;
    cs += get_hexa_nibble(styler.safe_get_char_at(pos, b'\0')); // length
    pos += 1;

    cs += get_hexa_nibble(styler.safe_get_char_at(pos, b'\0')); // type
    pos += 1;

    pos += 2; // jump over CS field

    while pos <= rec_start_pos + length {
        let val = get_hexa_nibble(styler.safe_get_char_at(pos, b'\0'));
        if val < 0 {
            return val;
        }
        // overflow does not matter
        cs = cs.wrapping_add(val);
        pos += 1;
    }

    // low byte
    cs & 0xFF
}

/// The shared colouriser state machine driver.
struct HexLexer {
    /// SCLEX identifier of the concrete format.
    identifier: i32,
    /// Format kind.
    kind: HexKind,
    /// Property storage (LexerSimple keeps every property).
    props: PropSet,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HexKind {
    Srec,
    IHex,
    TEHex,
}

impl HexLexer {
    fn new(identifier: i32, kind: HexKind) -> Self {
        Self {
            identifier,
            kind,
            props: PropSet::new(),
        }
    }

    fn colourise(
        &mut self,
        start_pos: usize,
        length: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        let styler = LexAccessor::new(doc);
        let mut sc = StyleContext::new(start_pos, length, init_style, styler);

        match self.kind {
            HexKind::Srec => self.colourise_srec(&mut sc),
            HexKind::IHex => self.colourise_ihex(&mut sc),
            HexKind::TEHex => self.colourise_tehex(&mut sc),
        }
        sc.complete();
    }

    /// `ColouriseSrecDoc`.
    fn colourise_srec(&mut self, sc: &mut StyleContext<'_>) {
        while sc.more() {
            match sc.state {
                SCE_HEX_DEFAULT => {
                    if sc.at_line_start && sc.matches_char(b'S') {
                        sc.set_state(SCE_HEX_RECSTART);
                    }
                    forward_within_line(sc, 1);
                }
                SCE_HEX_RECSTART => {
                    let rec_start_pos = sc.current_pos as isize - 1;
                    let addr_field_type =
                        get_srec_address_field_type(&mut sc.styler, rec_start_pos);

                    if addr_field_type == SCE_HEX_ADDRESSFIELD_UNKNOWN {
                        sc.set_state(SCE_HEX_RECTYPE_UNKNOWN);
                    } else {
                        sc.set_state(SCE_HEX_RECTYPE);
                    }

                    forward_within_line(sc, 1);
                }
                SCE_HEX_RECTYPE | SCE_HEX_RECTYPE_UNKNOWN => {
                    let rec_start_pos = sc.current_pos as isize - 2;
                    let byte_count = get_srec_byte_count(&mut sc.styler, rec_start_pos);
                    let req_byte_count = get_srec_address_field_size(&mut sc.styler, rec_start_pos)
                        + get_srec_required_data_field_size(&mut sc.styler, rec_start_pos)
                        + 1; // +1 for checksum field

                    if byte_count as isize == count_srec_byte_count(&mut sc.styler, rec_start_pos)
                        && byte_count as isize == req_byte_count
                    {
                        sc.set_state(SCE_HEX_BYTECOUNT);
                    } else {
                        sc.set_state(SCE_HEX_BYTECOUNT_WRONG);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_BYTECOUNT | SCE_HEX_BYTECOUNT_WRONG => {
                    let rec_start_pos = sc.current_pos as isize - 4;
                    let addr_field_size =
                        get_srec_address_field_size(&mut sc.styler, rec_start_pos);
                    let addr_field_type =
                        get_srec_address_field_type(&mut sc.styler, rec_start_pos);

                    sc.set_state(addr_field_type);
                    forward_within_line(sc, addr_field_size * 2);
                }
                SCE_HEX_NOADDRESS
                | SCE_HEX_DATAADDRESS
                | SCE_HEX_RECCOUNT
                | SCE_HEX_STARTADDRESS
                | SCE_HEX_ADDRESSFIELD_UNKNOWN => {
                    let rec_start_pos =
                        get_srec_rec_start_pos(&mut sc.styler, sc.current_pos as isize);
                    let data_field_type = get_srec_data_field_type(&mut sc.styler, rec_start_pos);

                    // Using the required size here if possible has the effect
                    // that the checksum is highlighted at a fixed position after
                    // this field for specific record types, independent on the
                    // "byte count" value.
                    let data_field_size =
                        get_srec_required_data_field_size(&mut sc.styler, rec_start_pos);

                    sc.set_state(data_field_type);

                    if data_field_type == SCE_HEX_DATA_ODD {
                        for i in 0..data_field_size * 2 {
                            if (i & 0x3) == 0 {
                                sc.set_state(SCE_HEX_DATA_ODD);
                            } else if (i & 0x3) == 2 {
                                sc.set_state(SCE_HEX_DATA_EVEN);
                            }

                            if !forward_within_line(sc, 1) {
                                break;
                            }
                        }
                    } else if data_field_size >= 0 {
                        forward_within_line(sc, data_field_size * 2);
                    }
                }
                SCE_HEX_DATA_ODD | SCE_HEX_DATA_EVEN | SCE_HEX_DATA_EMPTY
                | SCE_HEX_DATA_UNKNOWN => {
                    let rec_start_pos =
                        get_srec_rec_start_pos(&mut sc.styler, sc.current_pos as isize);
                    let cs1 = calc_srec_checksum(&mut sc.styler, rec_start_pos);
                    let cs2 = get_srec_checksum(&mut sc.styler, rec_start_pos);

                    if cs1 != cs2 || cs1 < 0 || cs2 < 0 {
                        sc.set_state(SCE_HEX_CHECKSUM_WRONG);
                    } else {
                        sc.set_state(SCE_HEX_CHECKSUM);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_CHECKSUM | SCE_HEX_CHECKSUM_WRONG | SCE_HEX_GARBAGE => {
                    // record finished or line too long
                    sc.set_state(SCE_HEX_GARBAGE);
                    forward_within_line(sc, 1);
                }
                _ => {
                    // prevent endless loop in faulty state
                    sc.set_state(SCE_HEX_DEFAULT);
                }
            }
        }
    }

    /// `ColouriseIHexDoc`.
    fn colourise_ihex(&mut self, sc: &mut StyleContext<'_>) {
        while sc.more() {
            match sc.state {
                SCE_HEX_DEFAULT => {
                    if sc.at_line_start && sc.matches_char(b':') {
                        sc.set_state(SCE_HEX_RECSTART);
                    }
                    forward_within_line(sc, 1);
                }
                SCE_HEX_RECSTART => {
                    let rec_start_pos = sc.current_pos as isize - 1;
                    let byte_count = get_ihex_byte_count(&mut sc.styler, rec_start_pos);
                    let data_field_size =
                        get_ihex_required_data_field_size(&mut sc.styler, rec_start_pos);

                    if byte_count as isize == count_ihex_byte_count(&mut sc.styler, rec_start_pos)
                        && byte_count as isize == data_field_size
                    {
                        sc.set_state(SCE_HEX_BYTECOUNT);
                    } else {
                        sc.set_state(SCE_HEX_BYTECOUNT_WRONG);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_BYTECOUNT | SCE_HEX_BYTECOUNT_WRONG => {
                    let rec_start_pos = sc.current_pos as isize - 3;
                    let addr_field_type =
                        get_ihex_address_field_type(&mut sc.styler, rec_start_pos);

                    sc.set_state(addr_field_type);
                    forward_within_line(sc, 4);
                }
                SCE_HEX_NOADDRESS | SCE_HEX_DATAADDRESS | SCE_HEX_ADDRESSFIELD_UNKNOWN => {
                    let rec_start_pos = sc.current_pos as isize - 7;
                    let addr_field_type =
                        get_ihex_address_field_type(&mut sc.styler, rec_start_pos);

                    if addr_field_type == SCE_HEX_ADDRESSFIELD_UNKNOWN {
                        sc.set_state(SCE_HEX_RECTYPE_UNKNOWN);
                    } else {
                        sc.set_state(SCE_HEX_RECTYPE);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_RECTYPE | SCE_HEX_RECTYPE_UNKNOWN => {
                    let rec_start_pos = sc.current_pos as isize - 9;
                    let data_field_type = get_ihex_data_field_type(&mut sc.styler, rec_start_pos);

                    // Using the required size here if possible has the effect
                    // that the checksum is highlighted at a fixed position after
                    // this field for specific record types, independent on the
                    // "byte count" value.
                    let data_field_size =
                        get_ihex_required_data_field_size(&mut sc.styler, rec_start_pos);

                    sc.set_state(data_field_type);

                    if data_field_type == SCE_HEX_DATA_ODD {
                        for i in 0..data_field_size * 2 {
                            if (i & 0x3) == 0 {
                                sc.set_state(SCE_HEX_DATA_ODD);
                            } else if (i & 0x3) == 2 {
                                sc.set_state(SCE_HEX_DATA_EVEN);
                            }

                            if !forward_within_line(sc, 1) {
                                break;
                            }
                        }
                    } else {
                        forward_within_line(sc, data_field_size * 2);
                    }
                }
                SCE_HEX_DATA_ODD
                | SCE_HEX_DATA_EVEN
                | SCE_HEX_DATA_EMPTY
                | SCE_HEX_EXTENDEDADDRESS
                | SCE_HEX_STARTADDRESS
                | SCE_HEX_DATA_UNKNOWN => {
                    let rec_start_pos =
                        get_ihex_rec_start_pos(&mut sc.styler, sc.current_pos as isize);
                    let cs1 = calc_ihex_checksum(&mut sc.styler, rec_start_pos);
                    let cs2 = get_ihex_checksum(&mut sc.styler, rec_start_pos);

                    if cs1 != cs2 || cs1 < 0 || cs2 < 0 {
                        sc.set_state(SCE_HEX_CHECKSUM_WRONG);
                    } else {
                        sc.set_state(SCE_HEX_CHECKSUM);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_CHECKSUM | SCE_HEX_CHECKSUM_WRONG | SCE_HEX_GARBAGE => {
                    // record finished or line too long
                    sc.set_state(SCE_HEX_GARBAGE);
                    forward_within_line(sc, 1);
                }
                _ => {
                    // prevent endless loop in faulty state
                    sc.set_state(SCE_HEX_DEFAULT);
                }
            }
        }
    }

    /// `ColouriseTEHexDoc`.
    fn colourise_tehex(&mut self, sc: &mut StyleContext<'_>) {
        while sc.more() {
            match sc.state {
                SCE_HEX_DEFAULT => {
                    if sc.at_line_start && sc.matches_char(b'%') {
                        sc.set_state(SCE_HEX_RECSTART);
                    }
                    forward_within_line(sc, 1);
                }
                SCE_HEX_RECSTART => {
                    let rec_start_pos = sc.current_pos as isize - 1;

                    if get_tehex_digit_count(&mut sc.styler, rec_start_pos) as isize
                        == count_tehex_digit_count(&mut sc.styler, rec_start_pos)
                    {
                        sc.set_state(SCE_HEX_BYTECOUNT);
                    } else {
                        sc.set_state(SCE_HEX_BYTECOUNT_WRONG);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_BYTECOUNT | SCE_HEX_BYTECOUNT_WRONG => {
                    let rec_start_pos = sc.current_pos as isize - 3;
                    let addr_field_type =
                        get_tehex_address_field_type(&mut sc.styler, rec_start_pos);

                    if addr_field_type == SCE_HEX_ADDRESSFIELD_UNKNOWN {
                        sc.set_state(SCE_HEX_RECTYPE_UNKNOWN);
                    } else {
                        sc.set_state(SCE_HEX_RECTYPE);
                    }

                    forward_within_line(sc, 1);
                }
                SCE_HEX_RECTYPE | SCE_HEX_RECTYPE_UNKNOWN => {
                    let rec_start_pos = sc.current_pos as isize - 4;
                    let cs1 = calc_tehex_checksum(&mut sc.styler, rec_start_pos);
                    let cs2 = get_tehex_checksum(&mut sc.styler, rec_start_pos);

                    if cs1 != cs2 || cs1 < 0 || cs2 < 0 {
                        sc.set_state(SCE_HEX_CHECKSUM_WRONG);
                    } else {
                        sc.set_state(SCE_HEX_CHECKSUM);
                    }

                    forward_within_line(sc, 2);
                }
                SCE_HEX_CHECKSUM | SCE_HEX_CHECKSUM_WRONG => {
                    let rec_start_pos = sc.current_pos as isize - 6;
                    let addr_field_type =
                        get_tehex_address_field_type(&mut sc.styler, rec_start_pos);

                    sc.set_state(addr_field_type);
                    forward_within_line(sc, 9);
                }
                SCE_HEX_DATAADDRESS | SCE_HEX_STARTADDRESS | SCE_HEX_ADDRESSFIELD_UNKNOWN => {
                    let rec_start_pos = sc.current_pos as isize - 15;
                    let digit_count =
                        get_tehex_digit_count(&mut sc.styler, rec_start_pos) as isize - 14;

                    sc.set_state(SCE_HEX_DATA_ODD);

                    for i in 0..digit_count {
                        if (i & 0x3) == 0 {
                            sc.set_state(SCE_HEX_DATA_ODD);
                        } else if (i & 0x3) == 2 {
                            sc.set_state(SCE_HEX_DATA_EVEN);
                        }

                        if !forward_within_line(sc, 1) {
                            break;
                        }
                    }
                }
                SCE_HEX_DATA_ODD | SCE_HEX_DATA_EVEN | SCE_HEX_GARBAGE => {
                    // record finished or line too long
                    sc.set_state(SCE_HEX_GARBAGE);
                    forward_within_line(sc, 1);
                }
                _ => {
                    // prevent endless loop in faulty state
                    sc.set_state(SCE_HEX_DEFAULT);
                }
            }
        }
    }

    /// `FoldIHexDoc` — folding is Intel-HEX specific.
    fn fold_ihex(&mut self, start_pos: usize, length: isize, doc: &mut dyn Document) {
        let mut styler = LexAccessor::new(doc);
        let end_pos = start_pos as isize + length;

        let mut line_current = styler.get_line(start_pos as isize);
        let mut level_current = SC_FOLDLEVELBASE;
        if line_current > 0 {
            level_current = styler.level_at(line_current - 1);
        }

        let mut line_start_next = styler.line_start(line_current + 1);
        let mut level_next = SC_FOLDLEVELBASE; // default if no specific line found

        let mut i = start_pos as isize;
        while i < end_pos {
            let at_eol = i == line_start_next - 1;
            let style = i32::from(styler.style_at(i));

            // search for specific lines
            if style == SCE_HEX_EXTENDEDADDRESS {
                // extended address record
                level_next = SC_FOLDLEVELBASE | SC_FOLDLEVELHEADERFLAG;
            } else if style == SCE_HEX_DATAADDRESS
                || (style == SCE_HEX_DEFAULT && i == styler.line_start(line_current))
            {
                // data record or no record start code at all
                if level_current & SC_FOLDLEVELHEADERFLAG != 0 {
                    level_next = SC_FOLDLEVELBASE + 1;
                } else {
                    // continue level 0 or 1, no fold point
                    level_next = level_current;
                }
            }

            if at_eol || (i == end_pos - 1) {
                styler.set_level(line_current, level_next);

                line_current += 1;
                line_start_next = styler.line_start(line_current + 1);
                level_current = level_next;
                level_next = SC_FOLDLEVELBASE;
            }
            i += 1;
        }
    }
}

impl Lexer5 for HexLexer {
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        // Upstream LexerSimple::Fold is gated on the `fold` property, and
        // LexerModule::Fold moves the fold span back one line in case deletion
        // wrecked the current line's fold state.
        if self.props.get_int("fold", 0) == 0 {
            return;
        }
        let (start_pos, length_doc) =
            crate::lexers::shared::fold_rewind_span(doc, start_pos, length_doc);

        if self.kind == HexKind::IHex {
            self.fold_ihex(start_pos, length_doc, doc);
        }
        // Upstream registers no folder for srec/tehex.
    }

    fn property_names(&mut self) -> String {
        // The reference lexers register no OptionSet.
        String::new()
    }

    fn property_type(&mut self, _name: &str) -> i32 {
        SC_TYPE_BOOLEAN
    }

    fn describe_property(&mut self, _name: &str) -> String {
        String::new()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        // LexerBase::PropertySet stores every property; 0 when changed.
        if self.props.set(key, val) { 0 } else { -1 }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.props.get(key).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        // The reference modules declare no word list descriptions.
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
        match self.kind {
            HexKind::Srec => "srec".to_string(),
            HexKind::IHex => "ihex".to_string(),
            HexKind::TEHex => "tehex".to_string(),
        }
    }

    fn get_identifier(&mut self) -> i32 {
        self.identifier
    }
}

/// Module descriptor for the `srec` lexer.
pub static LM_SREC: LexerModule = LexerModule {
    language: SCLEX_SREC,
    language_name: "srec",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(HexLexer::new(SCLEX_SREC, HexKind::Srec)),
};

/// Module descriptor for the `ihex` lexer.
pub static LM_IHEX: LexerModule = LexerModule {
    language: SCLEX_IHEX,
    language_name: "ihex",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(HexLexer::new(SCLEX_IHEX, HexKind::IHex)),
};

/// Module descriptor for the `tehex` lexer.
pub static LM_TEHEX: LexerModule = LexerModule {
    language: SCLEX_TEHEX,
    language_name: "tehex",
    word_list_descriptions: None,
    lex_classes: &[],
    factory: || Box::new(HexLexer::new(SCLEX_TEHEX, HexKind::TEHex)),
};
