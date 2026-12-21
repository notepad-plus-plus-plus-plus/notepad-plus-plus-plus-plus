//! Character frequency distribution analysis (port of
//! `CharDistributionAnalysis`).
//!
//! Two-byte characters are mapped to a per-encoding "order"; orders below
//! 512 in the frequency table count as frequent characters. Confidence is
//! derived from the ratio of frequent characters, capped at
//! `SURE_YES = 0.7`.
//!
//! Upstream also contains a `Big5DistributionAnalysis` order function, but
//! the current Big5 prober (2022 rewrite) does not use distribution
//! analysis; it is not ported.

use crate::data::freq::{
    EUCKR_CHAR_TO_FREQ_ORDER, EUCKR_TABLE_SIZE, EUCKR_TYPICAL_DISTRIBUTION_RATIO,
    EUCTW_CHAR_TO_FREQ_ORDER, EUCTW_TABLE_SIZE, EUCTW_TYPICAL_DISTRIBUTION_RATIO,
    GB2312_CHAR_TO_FREQ_ORDER, GB2312_TABLE_SIZE, GB2312_TYPICAL_DISTRIBUTION_RATIO,
    JIS_CHAR_TO_FREQ_ORDER, JIS_TABLE_SIZE, JIS_TYPICAL_DISTRIBUTION_RATIO, JOHAB_CHO, JOHAB_JONG,
    JOHAB_JUNG, JOHAB_TO_EUCKR_ORDER,
};

const ENOUGH_DATA_THRESHOLD: u32 = 1024;
const MINIMUM_DATA_THRESHOLD: u32 = 4;
const SURE_YES: f32 = 0.7;
const SURE_NO: f32 = 0.01;

/// The per-encoding order function and frequency table selection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DistributionKind {
    /// Shift-JIS, using the JIS frequency table.
    Sjis,
    /// EUC-JP, using the JIS frequency table.
    EucJp,
    /// EUC-KR.
    EucKr,
    /// GB18030 (GB2312 frequency table).
    Gb2312,
    /// EUC-TW.
    EucTw,
    /// Johab, converted to EUC-KR order through the Johab composition
    /// tables.
    Johab,
}

pub(crate) struct CharDistributionAnalysis {
    kind: DistributionKind,
    freq_chars: u32,
    total_chars: u32,
    data_threshold: u32,
}

impl CharDistributionAnalysis {
    pub(crate) fn new(kind: DistributionKind) -> Self {
        CharDistributionAnalysis {
            kind,
            freq_chars: 0,
            total_chars: 0,
            data_threshold: MINIMUM_DATA_THRESHOLD,
        }
    }

    pub(crate) fn reset(&mut self, is_preferred_language: bool) {
        self.total_chars = 0;
        self.freq_chars = 0;
        self.data_threshold = if is_preferred_language {
            0
        } else {
            MINIMUM_DATA_THRESHOLD
        };
    }

    /// Feed one character. `bytes` starts at the character's first byte;
    /// `char_len` is its byte length. Only two-byte characters
    /// participate.
    pub(crate) fn handle_one_char(&mut self, bytes: &[u8], char_len: u32) {
        let order = if char_len == 2 {
            self.get_order(bytes)
        } else {
            -1
        };
        if order >= 0 {
            self.total_chars += 1;
            if (order as usize) < self.table_size()
                && 512 > self.char_to_freq_order()[order as usize]
            {
                self.freq_chars += 1;
            }
        }
    }

    pub(crate) fn confidence(&self) -> f32 {
        if self.total_chars == 0 || self.freq_chars <= self.data_threshold {
            return SURE_NO;
        }
        if self.total_chars != self.freq_chars {
            let r = self.freq_chars as f32
                / ((self.total_chars - self.freq_chars) as f32 * self.typical_ratio());
            if r < SURE_YES {
                return r;
            }
        }
        SURE_YES
    }

    pub(crate) fn got_enough_data(&self) -> bool {
        self.total_chars > ENOUGH_DATA_THRESHOLD
    }

    fn table_size(&self) -> usize {
        match self.kind {
            DistributionKind::Sjis | DistributionKind::EucJp => JIS_TABLE_SIZE,
            DistributionKind::EucKr | DistributionKind::Johab => EUCKR_TABLE_SIZE,
            DistributionKind::Gb2312 => GB2312_TABLE_SIZE,
            DistributionKind::EucTw => EUCTW_TABLE_SIZE,
        }
    }

    fn char_to_freq_order(&self) -> &'static [i16] {
        match self.kind {
            DistributionKind::Sjis | DistributionKind::EucJp => &JIS_CHAR_TO_FREQ_ORDER,
            DistributionKind::EucKr | DistributionKind::Johab => &EUCKR_CHAR_TO_FREQ_ORDER,
            DistributionKind::Gb2312 => &GB2312_CHAR_TO_FREQ_ORDER,
            DistributionKind::EucTw => &EUCTW_CHAR_TO_FREQ_ORDER,
        }
    }

    fn typical_ratio(&self) -> f32 {
        match self.kind {
            DistributionKind::Sjis | DistributionKind::EucJp => JIS_TYPICAL_DISTRIBUTION_RATIO,
            DistributionKind::EucKr | DistributionKind::Johab => EUCKR_TYPICAL_DISTRIBUTION_RATIO,
            DistributionKind::Gb2312 => GB2312_TYPICAL_DISTRIBUTION_RATIO,
            DistributionKind::EucTw => EUCTW_TYPICAL_DISTRIBUTION_RATIO,
        }
    }

    /// Convert a two-byte character to its frequency order. Exact port of
    /// the per-encoding `GetOrder` overrides.
    fn get_order(&self, bytes: &[u8]) -> i32 {
        let (b0, b1) = (bytes[0], bytes[1]);
        match self.kind {
            DistributionKind::Sjis => {
                let mut order;
                if (0x81..=0x9F).contains(&b0) {
                    order = 188 * (b0 as i32 - 0x81);
                } else if (0xE0..=0xEF).contains(&b0) {
                    order = 188 * (b0 as i32 - 0xE0 + 31);
                } else {
                    return -1;
                }
                order += b1 as i32 - 0x40;
                if b1 > 0x7F {
                    order -= 1;
                }
                order
            }
            DistributionKind::EucJp => {
                if b0 >= 0xA0 {
                    94 * (b0 as i32 - 0xA1) + b1 as i32 - 0xA1
                } else {
                    -1
                }
            }
            DistributionKind::EucKr => {
                if b0 >= 0xB0 {
                    94 * (b0 as i32 - 0xB0) + b1 as i32 - 0xA1
                } else {
                    -1
                }
            }
            DistributionKind::Gb2312 => {
                if b0 >= 0xB0 && b1 >= 0xA1 {
                    94 * (b0 as i32 - 0xB0) + b1 as i32 - 0xA1
                } else {
                    -1
                }
            }
            DistributionKind::EucTw => {
                if b0 >= 0xC4 {
                    94 * (b0 as i32 - 0xC4) + b1 as i32 - 0xA1
                } else {
                    -1
                }
            }
            DistributionKind::Johab => johab_to_euc_kr_order(b0, b1),
        }
    }
}

/// Johab two-byte code → EUC-KR frequency order (port of
/// `JohabDistributionAnalysis::JohabToEUCKR`).
fn johab_to_euc_kr_order(c1: u8, c2: u8) -> i32 {
    if !(0x88..=0xD3).contains(&c1) {
        return -1;
    }
    let a = JOHAB_CHO[((c1 >> 2) & 0x1f) as usize];
    let b = JOHAB_JUNG[(((c1 as u32) << 3 | (c2 as u32) >> 5) & 0x1f) as usize];
    let c = JOHAB_JONG[(c2 & 0x1f) as usize];
    if a == 0xff || b == 0xff || c == 0xff {
        return -1;
    }
    JOHAB_TO_EUCKR_ORDER[(a as usize) * 21 * 28 + (b as usize) * 28 + c as usize] as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sjis_order_math() {
        let a = CharDistributionAnalysis::new(DistributionKind::Sjis);
        // 0x82 0xA0 (hiragana A): 188*(0x82-0x81) + 0xA0-0x40 - 1
        assert_eq!(a.get_order(&[0x82, 0xA0]), 188 + 0x60 - 1);
        // 0xE0 row: 188*(0xE0-0xE0+31)
        assert_eq!(a.get_order(&[0xE0, 0x40]), 188 * 31);
        assert_eq!(a.get_order(&[0xA0, 0x40]), -1);
    }

    #[test]
    fn eucjp_order_includes_negative_base_quirk() {
        let a = CharDistributionAnalysis::new(DistributionKind::EucJp);
        // b0 == 0xA0 passes the >= 0xA0 test but subtracts 0xA1.
        assert_eq!(a.get_order(&[0xA0, 0xA1]), -94);
        assert_eq!(a.get_order(&[0xA4, 0xA1]), 94 * 3);
    }

    #[test]
    fn confidence_low_without_data() {
        let mut a = CharDistributionAnalysis::new(DistributionKind::EucKr);
        assert_eq!(a.confidence(), 0.01);
        a.handle_one_char(&[0xB0, 0xA1], 2);
        assert_eq!(a.confidence(), 0.01); // below data threshold of 4
    }
}
