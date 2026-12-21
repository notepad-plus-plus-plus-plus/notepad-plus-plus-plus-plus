//! The universal detector orchestration (port of `nsUniversalDetector`):
//! BOM shortcut, input-state classification, prober lifecycle and the
//! `DataEnd` decision.

use crate::esc::EscCharsetProber;
use crate::mbcs::MbcsGroupProber;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sbcs::SbcsGroupProber;

const MINIMUM_THRESHOLD: f32 = 0.20;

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

        for &b in buf {
            if b & 0x80 != 0 && b != 0xA0 {
                // A high byte: switch to high-byte probing.
                if self.input_state != InputState::HighByte {
                    self.input_state = InputState::HighByte;
                    // Kill the escape prober.
                    self.esc_prober = None;
                    // Start the MBCS and SBCS group probers.
                    if self.mbcs_group.is_none() {
                        self.mbcs_group = Some(MbcsGroupProber::new());
                    }
                    if self.sbcs_group.is_none() {
                        self.sbcs_group = Some(SbcsGroupProber::new());
                    }
                    // The generic Latin-1 prober stays disabled, exactly
                    // like upstream.
                }
            } else {
                // Pure ASCII or NBSP so far.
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
