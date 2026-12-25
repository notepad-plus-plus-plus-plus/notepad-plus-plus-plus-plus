//! Japanese hiragana context analysis (port of `JapaneseContextAnalysis`).
//!
//! Confidence is `(total - negative_category) / total` over two-character
//! hiragana sequences; SJIS and EUC-JP map their hiragana rows to a common
//! 0..83 order space.

use crate::data::jp_context::JP2_CHAR_CONTEXT;

const NUM_OF_CATEGORY: usize = 6;
const ENOUGH_REL_THRESHOLD: u32 = 100;
const MAX_REL_THRESHOLD: u32 = 1000;
const MINIMUM_DATA_THRESHOLD: u32 = 4;
/// "Don't know" sentinel returned by upstream as -1.
pub(crate) const DONT_KNOW: f32 = -1.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContextKind {
    Sjis,
    EucJp,
}

pub(crate) struct JapaneseContextAnalysis {
    kind: ContextKind,
    rel_sample: [u32; NUM_OF_CATEGORY],
    total_rel: u32,
    data_threshold: u32,
    last_char_order: i32,
    done: bool,
}

impl JapaneseContextAnalysis {
    pub(crate) fn new(kind: ContextKind) -> Self {
        JapaneseContextAnalysis {
            kind,
            rel_sample: [0; NUM_OF_CATEGORY],
            total_rel: 0,
            data_threshold: MINIMUM_DATA_THRESHOLD,
            last_char_order: -1,
            done: false,
        }
    }

    pub(crate) fn reset(&mut self, is_preferred_language: bool) {
        self.total_rel = 0;
        self.rel_sample = [0; NUM_OF_CATEGORY];
        self.last_char_order = -1;
        self.done = false;
        self.data_threshold = if is_preferred_language {
            0
        } else {
            MINIMUM_DATA_THRESHOLD
        };
    }

    /// Feed one character (exact port of `HandleOneChar`; only two-byte
    /// characters are of interest).
    pub(crate) fn handle_one_char(&mut self, bytes: &[u8], char_len: u32) {
        if self.total_rel > MAX_REL_THRESHOLD {
            self.done = true;
        }
        if self.done {
            return;
        }
        let order = if char_len == 2 {
            self.get_order(bytes)
        } else {
            -1
        };
        if order != -1 && self.last_char_order != -1 {
            self.total_rel += 1;
            self.rel_sample
                [JP2_CHAR_CONTEXT[self.last_char_order as usize][order as usize] as usize] += 1;
        }
        self.last_char_order = order;
    }

    pub(crate) fn confidence(&self) -> f32 {
        if self.total_rel > self.data_threshold {
            (self.total_rel - self.rel_sample[0]) as f32 / self.total_rel as f32
        } else {
            DONT_KNOW
        }
    }

    pub(crate) fn got_enough_data(&self) -> bool {
        self.total_rel > ENOUGH_REL_THRESHOLD
    }

    fn get_order(&self, bytes: &[u8]) -> i32 {
        let (b0, b1) = (bytes[0], bytes[1]);
        match self.kind {
            ContextKind::Sjis => {
                // Hiragana: first byte 0x82, second 0x9F..=0xF1.
                if b0 == 0x82 && (0x9F..=0xF1).contains(&b1) {
                    b1 as i32 - 0x9F
                } else {
                    -1
                }
            }
            ContextKind::EucJp => {
                // Hiragana: first byte 0xA4, second 0xA1..=0xF3.
                if b0 == 0xA4 && (0xA1..=0xF3).contains(&b1) {
                    b1 as i32 - 0xA1
                } else {
                    -1
                }
            }
        }
    }
}
