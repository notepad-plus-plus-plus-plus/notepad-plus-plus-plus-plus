//! The universal detector orchestration (port of `nsUniversalDetector`):
//! BOM shortcut, input-state classification, prober lifecycle and the
//! `DataEnd` decision.

use crate::esc::EscCharsetProber;
use crate::mbcs::MbcsGroupProber;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sbcs::SbcsGroupProber;

const MINIMUM_THRESHOLD: f32 = 0.20;

/// Number of leading bytes of `buf` that cannot change the input state
/// from pure-ASCII: everything below 0x80 that is neither ESC nor `~`.
/// Skips eight bytes at a time via 64-bit words.
#[inline]
fn skip_plain_ascii(buf: &[u8]) -> usize {
    // Tiny buffers (the byte-at-a-time feeding pattern) are cheaper to
    // classify directly; the word scan only pays off from 8 bytes up.
    if buf.len() < 8 {
        return 0;
    }
    let mut i = 0usize;
    while i + 8 <= buf.len() {
        let w = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
        if w & 0x8080_8080_8080_8080 != 0 || has_byte(w, 0x1B) || has_byte(w, b'~') {
            break;
        }
        i += 8;
    }
    while i < buf.len() {
        let b = buf[i];
        if b >= 0x80 || b == 0x1B || b == b'~' {
            break;
        }
        i += 1;
    }
    i
}

/// Number of leading bytes of `buf` that cannot change the input state
/// from escape-ASCII: everything below 0x80 (NBSP and high bytes are
/// the only interesting values, and both have the high bit set).
#[inline]
fn skip_plain_esc(buf: &[u8]) -> usize {
    if buf.len() < 8 {
        return 0;
    }
    let mut i = 0usize;
    while i + 8 <= buf.len() {
        let w = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
        if w & 0x8080_8080_8080_8080 != 0 {
            break;
        }
        i += 8;
    }
    while i < buf.len() && buf[i] < 0x80 {
        i += 1;
    }
    i
}

/// Whether any byte of `w` equals `byte`, given that every byte of `w`
/// is below 0x80 (the classic zero-byte test).
#[inline]
fn has_byte(w: u64, byte: u8) -> bool {
    let x = w ^ u64::from_le_bytes([byte; 8]);
    x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 != 0
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InputState {
    PureAscii,
    EscAscii,
    HighByte,
}

/// Port of `nsUniversalDetector` with upstream's default configuration
/// (`NS_FILTER_ALL`, Latin-1 prober disabled, as in `uchardet_new`).
pub(crate) struct UniversalDetector {
    input_state: InputState,
    nbsp_found: bool,
    done: bool,
    got_data: bool,
    /// Whether no non-empty buffer has been seen yet (BOM window).
    first_call: bool,
    last_char: u8,
    shortcut_charset: Option<&'static str>,
    shortcut_language: Option<&'static str>,
    shortcut_confidence: f32,
    mbcs_group: Option<MbcsGroupProber>,
    sbcs_group: Option<SbcsGroupProber>,
    esc_prober: Option<EscCharsetProber>,
}

impl UniversalDetector {
    pub(crate) fn new() -> Self {
        UniversalDetector {
            input_state: InputState::PureAscii,
            nbsp_found: false,
            done: false,
            got_data: false,
            first_call: true,
            last_char: 0,
            shortcut_charset: None,
            shortcut_language: None,
            shortcut_confidence: 0.01,
            mbcs_group: None,
            sbcs_group: None,
            esc_prober: None,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.input_state = InputState::PureAscii;
        self.nbsp_found = false;
        self.done = false;
        self.got_data = false;
        self.first_call = true;
        self.last_char = 0;
        self.shortcut_charset = None;
        self.shortcut_language = None;
        self.shortcut_confidence = 0.01;
        if let Some(p) = self.esc_prober.as_mut() {
            p.reset();
        }
        if let Some(p) = self.mbcs_group.as_mut() {
            p.reset();
        }
        if let Some(p) = self.sbcs_group.as_mut() {
            p.reset();
        }
    }

    /// Feed data. Exact port of `nsUniversalDetector::HandleData`,
    /// including the BOM length requirement (`len > 2`, `len > 3` for the
    /// UTF-32 forms) on the first non-empty call.
    ///
    /// The per-byte input classification of the original is preserved
    /// bit-for-bit, with one structural shortcut: once the input is in
    /// high-byte mode the classification loop is a no-op (`nbsp_found`
    /// and `last_char` are only read for the pure-ASCII and escape end
    /// decisions), so the buffer goes straight to the group probers. In
    /// the ASCII states, runs of bytes that cannot change the state
    /// (everything below 0x80 that is not ESC and not `~`) are skipped
    /// eight bytes at a time.
    pub(crate) fn handle_data(&mut self, buf: &[u8]) {
        if self.done {
            return;
        }
        if !buf.is_empty() {
            self.got_data = true;
        }

        if self.first_call {
            self.first_call = false;
            self.check_bom(buf);
            if self.shortcut_charset.is_some() {
                self.done = true;
                return;
            }
        }

        self.classify(buf);

        match self.input_state {
            InputState::EscAscii => {
                let prober = self.esc_prober.get_or_insert_with(EscCharsetProber::new);
                if prober.handle_data(buf) == ProbingState::FoundIt {
                    let best = prober.candidates().first().copied();
                    self.escape_shortcut(best);
                }
            }
            InputState::HighByte => {
                if let Some(p) = self.mbcs_group.as_mut()
                    && p.handle_data(buf) == ProbingState::FoundIt
                {
                    self.done = true;
                    return;
                }
                if let Some(p) = self.sbcs_group.as_mut()
                    && p.handle_data(buf) == ProbingState::FoundIt
                {
                    self.done = true;
                }
            }
            InputState::PureAscii => {}
        }
    }

    /// Input-state classification, equivalent to the original per-byte
    /// loop. Bytes that cannot affect the state are skipped word-wise;
    /// the moment the input is high-byte the classification is over
    /// (nothing observable can change afterwards). Tiny buffers use
    /// the plain byte loop instead — the word scan does not pay off
    /// below one 64-bit word.
    fn classify(&mut self, buf: &[u8]) {
        if buf.len() < 8 {
            self.classify_small(buf);
            return;
        }
        let mut i = 0usize;
        while i < buf.len() {
            match self.input_state {
                InputState::HighByte => return,
                InputState::PureAscii => {
                    // `~` at the end of the previous chunk makes the
                    // current byte a potential `{` — classify precisely.
                    if self.last_char != b'~' {
                        i += skip_plain_ascii(&buf[i..]);
                        if i >= buf.len() {
                            // Only boring bytes: the loop would have
                            // left `last_char` at the last of them.
                            self.last_char = buf[buf.len() - 1];
                            return;
                        }
                    }
                    let b = buf[i];
                    if b & 0x80 != 0 && b != 0xA0 {
                        self.enter_high_byte();
                        return;
                    }
                    if b == 0xA0 {
                        self.nbsp_found = true;
                    } else if b == 0x1B || (b == b'{' && self.last_char == b'~') {
                        self.input_state = InputState::EscAscii;
                    }
                    self.last_char = b;
                    i += 1;
                }
                InputState::EscAscii => {
                    i += skip_plain_esc(&buf[i..]);
                    if i >= buf.len() {
                        return;
                    }
                    let b = buf[i];
                    if b & 0x80 != 0 && b != 0xA0 {
                        self.enter_high_byte();
                        return;
                    }
                    if b == 0xA0 {
                        self.nbsp_found = true;
                    }
                    // In short tail slices the skip helper returns
                    // early, so ASCII bytes can reach here; they are
                    // inert in escape mode.
                    i += 1;
                }
            }
        }
    }

    /// The plain per-byte classification for buffers below one word
    /// (the byte-at-a-time feeding pattern): the original loop, with
    /// the one structural shortcut that high-byte mode is terminal.
    fn classify_small(&mut self, buf: &[u8]) {
        for &b in buf {
            if b & 0x80 != 0 && b != 0xA0 {
                if self.input_state != InputState::HighByte {
                    self.enter_high_byte();
                }
                // Nothing observable can change after this point.
                return;
            } else {
                if b == 0xA0 {
                    self.nbsp_found = true;
                } else if self.input_state == InputState::PureAscii
                    && (b == 0x1B || (b == b'{' && self.last_char == b'~'))
                {
                    // Escape character or HZ "~{".
                    self.input_state = InputState::EscAscii;
                }
                self.last_char = b;
            }
        }
    }

    /// Switch to high-byte probing: kill the escape prober and start
    /// the group probers (idempotent, exactly like the original).
    fn enter_high_byte(&mut self) {
        self.input_state = InputState::HighByte;
        self.esc_prober = None;
        if self.mbcs_group.is_none() {
            self.mbcs_group = Some(MbcsGroupProber::new());
        }
        if self.sbcs_group.is_none() {
            self.sbcs_group = Some(SbcsGroupProber::new());
        }
        // The generic Latin-1 prober stays disabled, exactly like
        // upstream.
    }

    /// End-of-input notification. Returns the candidates to report.
    pub(crate) fn data_end(&mut self) -> Vec<Candidate> {
        if !self.got_data {
            // No data at all: report nothing (callers sometimes call
            // DataEnd before any data has been sent).
            return Vec::new();
        }

        if self.shortcut_charset.is_none() {
            match self.input_state {
                InputState::EscAscii | InputState::PureAscii => {
                    if self.nbsp_found {
                        // ASCII + NBSP is a good ISO-8859-1 candidate.
                        self.shortcut_charset = Some("ISO-8859-1");
                    } else {
                        // ASCII with ESC or "~{" is still ASCII until
                        // proven otherwise.
                        self.shortcut_charset = Some("ASCII");
                    }
                    self.shortcut_confidence = 0.99;
                }
                InputState::HighByte => {}
            }
        }

        if let Some(cs) = self.shortcut_charset {
            self.done = true;
            return vec![Candidate {
                encoding: cs,
                language: self.shortcut_language,
                confidence: self.shortcut_confidence,
            }];
        }

        if self.input_state == InputState::HighByte {
            let mut out = Vec::new();
            // MBCS group candidates first, then the single SBCS candidate,
            // in upstream prober order.
            if let Some(p) = self.mbcs_group.as_mut() {
                for c in p.candidates() {
                    if c.confidence > MINIMUM_THRESHOLD {
                        out.push(c);
                    }
                }
            }
            if let Some(p) = self.sbcs_group.as_mut() {
                let c = p.candidate();
                if c.confidence > MINIMUM_THRESHOLD {
                    out.push(c);
                }
            }
            return out;
        }

        // eEscAscii with no detection and no shortcut falls through to
        // nothing here; upstream's second switch has an empty eEscAscii
        // case (the ASCII/ISO-8859-1 shortcut above already covered it).
        Vec::new()
    }

    /// Records a positive escape-prober answer as the shortcut result.
    /// Detection stops even when the prober reported no candidate (the
    /// shortcut fields then stay unset and `data_end` falls through to
    /// the state-based decision — upstream behaviour).
    fn escape_shortcut(&mut self, best: Option<Candidate>) {
        if let Some(c) = best {
            self.shortcut_charset = Some(c.encoding);
            self.shortcut_language = c.language;
            self.shortcut_confidence = c.confidence;
        }
        self.done = true;
    }

    fn check_bom(&mut self, buf: &[u8]) {
        if buf.len() > 2 {
            match buf[0] {
                0xEF => {
                    if buf[1] == 0xBB && buf[2] == 0xBF {
                        // EF BB BF: UTF-8 BOM.
                        self.shortcut_charset = Some("UTF-8");
                        self.shortcut_confidence = 0.99;
                    }
                }
                0xFE => {
                    if buf[1] == 0xFF {
                        // FE FF: UTF-16, big endian BOM.
                        self.shortcut_charset = Some("UTF-16");
                        self.shortcut_confidence = 0.99;
                    }
                }
                0xFF => {
                    if buf[1] == 0xFE {
                        if buf.len() > 3 && buf[2] == 0x00 && buf[3] == 0x00 {
                            // FF FE 00 00: UTF-32 (LE).
                            self.shortcut_charset = Some("UTF-32");
                            self.shortcut_confidence = 0.99;
                        } else {
                            // FF FE: UTF-16, little endian BOM.
                            self.shortcut_charset = Some("UTF-16");
                            self.shortcut_confidence = 0.99;
                        }
                    }
                }
                0x00 if buf.len() > 3 && buf[1] == 0x00 && buf[2] == 0xFE && buf[3] == 0xFF => {
                    // 00 00 FE FF: UTF-32 (BE).
                    self.shortcut_charset = Some("UTF-32");
                    self.shortcut_confidence = 0.99;
                }
                _ => {}
            }
        }
    }
}
