//! The generic windows-1252 prober (port of `nsLatin1Prober`).
//!
//! NOTE: upstream instantiates this prober class but **disables** it in
//! `nsUniversalDetector` (commit d6c5c26, 2021) in favour of the
//! per-language models. EncodeDetect ports the prober for completeness and
//! keeps it disabled exactly like upstream; it is not part of the default
//! detection pipeline.

use crate::modern::Method;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::prober::filter_with_english_letters;

// Byte classes.
const OTH: u8 = 1;
const ASC: u8 = 2;
const ASS: u8 = 3;
const ACV: u8 = 4;
const ACO: u8 = 5;
const ASV: u8 = 6;
const ASO: u8 = 7;
const CLASS_NUM: usize = 8;
const FREQ_CAT_NUM: usize = 4;

static LATIN1_CHAR_TO_CLASS: [u8; 256] = [
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 00-07
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 08-0F
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 10-17
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 18-1F
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 20-27
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 28-2F
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 30-37
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 38-3F
    OTH, ASC, ASC, ASC, ASC, ASC, ASC, ASC, // 40-47
    ASC, ASC, ASC, ASC, ASC, ASC, ASC, ASC, // 48-4F
    ASC, ASC, ASC, ASC, ASC, ASC, ASC, ASC, // 50-57
    ASC, ASC, ASC, OTH, OTH, OTH, OTH, OTH, // 58-5F
    OTH, ASS, ASS, ASS, ASS, ASS, ASS, ASS, // 60-67
    ASS, ASS, ASS, ASS, ASS, ASS, ASS, ASS, // 68-6F
    ASS, ASS, ASS, ASS, ASS, ASS, ASS, ASS, // 70-77
    ASS, ASS, ASS, OTH, OTH, OTH, OTH, OTH, // 78-7F
    OTH, 0, OTH, ASO, OTH, OTH, OTH, OTH, // 80-87 (0 = UDF, undefined)
    OTH, OTH, ACO, OTH, ACO, 0, ACO, 0, // 88-8F
    0, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // 90-97
    OTH, OTH, ASO, OTH, ASO, 0, ASO, ACO, // 98-9F
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // A0-A7
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // A8-AF
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // B0-B7
    OTH, OTH, OTH, OTH, OTH, OTH, OTH, OTH, // B8-BF
    ACV, ACV, ACV, ACV, ACV, ACV, ACO, ACO, // C0-C7
    ACV, ACV, ACV, ACV, ACV, ACV, ACV, ACV, // C8-CF
    ACO, ACO, ACV, ACV, ACV, ACV, ACV, OTH, // D0-D7
    ACV, ACV, ACV, ACV, ACV, ACO, ACO, ACO, // D8-DF
    ASV, ASV, ASV, ASV, ASV, ASV, ASO, ASO, // E0-E7
    ASV, ASV, ASV, ASV, ASV, ASV, ASV, ASV, // E8-EF
    ASO, ASO, ASV, ASV, ASV, ASV, ASV, OTH, // F0-F7
    ASV, ASV, ASV, ASV, ASV, ASO, ASO, ASO, // F8-FF
];

/// Class-pair model: 0 illegal, 1 very unlikely, 2 normal, 3 very likely.
static LATIN1_CLASS_MODEL: [u8; CLASS_NUM * CLASS_NUM] = [
    0, 0, 0, 0, 0, 0, 0, 0, //
    0, 3, 3, 3, 3, 3, 3, 3, //
    0, 3, 3, 3, 3, 3, 3, 3, //
    0, 3, 3, 3, 1, 1, 3, 3, //
    0, 3, 3, 3, 1, 2, 1, 2, //
    0, 3, 3, 3, 3, 3, 3, 3, //
    0, 3, 1, 3, 1, 1, 1, 3, //
    0, 3, 1, 3, 1, 1, 3, 3, //
];

pub(crate) struct Latin1Prober {
    state: ProbingState,
    last_char_class: u8,
    freq_counter: [u32; FREQ_CAT_NUM],
}

impl Latin1Prober {
    pub(crate) fn new() -> Self {
        Latin1Prober {
            state: ProbingState::Detecting,
            last_char_class: OTH,
            freq_counter: [0; FREQ_CAT_NUM],
        }
    }

    pub(crate) fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        let filtered = filter_with_english_letters(buf);
        for &b in &filtered {
            let char_class = LATIN1_CHAR_TO_CLASS[b as usize];
            let freq =
                LATIN1_CLASS_MODEL[self.last_char_class as usize * CLASS_NUM + char_class as usize];
            if freq == 0 {
                self.state = ProbingState::NotMe;
                break;
            }
            self.freq_counter[freq as usize] += 1;
            self.last_char_class = char_class;
        }
        self.state
    }

    pub(crate) fn state(&self) -> ProbingState {
        self.state
    }

    pub(crate) fn reset(&mut self) {
        self.state = ProbingState::Detecting;
        self.last_char_class = OTH;
        self.freq_counter = [0; FREQ_CAT_NUM];
    }

    pub(crate) fn confidence(&self) -> f32 {
        if self.state == ProbingState::NotMe {
            return 0.01;
        }
        let total: u32 = self.freq_counter.iter().sum();
        let mut confidence = if total == 0 {
            0.0
        } else {
            self.freq_counter[3] as f32 / total as f32
                - self.freq_counter[1] as f32 * 20.0 / total as f32
        };
        if confidence < 0.0 {
            confidence = 0.0;
        }
        // Lower the confidence so more accurate detectors take priority.
        confidence * 0.5
    }

    pub(crate) fn candidate(&self) -> Candidate {
        Candidate {
            encoding: "WINDOWS-1252",
            language: None,
            confidence: self.confidence(),
            method: Method::Statistical,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_french_accents_score_positive() {
        let mut p = Latin1Prober::new();
        p.handle_data(b"caf\xE9 cr\xE8me br\xFBl\xE9e \xE0 c\xF4t\xE9");
        assert!(p.confidence() > 0.0);
    }
}
