//! Structural analysis for BOM-less multi-byte CJK encodings.
//!
//! Without full decoding tables, detection is evidence-based: every
//! candidate is checked for structural validity, and lead/trail byte
//! distributions are matched against the bands each encoding's common
//! characters actually occupy. Several gates encode real distribution
//! facts:
//!
//! - EUC-JP: hiragana/katakana rows (0xA4/0xA5) are uniquely Japanese.
//! - EUC-KR: modern Korean text is overwhelmingly Hangul (lead bytes
//!   0xB0-0xC8) and essentially never uses the higher hanja rows.
//! - GBK: simplified Chinese concentrates in the GB2312 level-1 band
//!   (0xB0-0xD7); text whose leads sit almost entirely in the Hangul
//!   subrange is dampened (it is Korean, not Chinese).
//! - Big5: traditional Chinese uses lead band 0xA4-0xB5 **and** about half
//!   of its trail bytes below 0xA1; EUC-family encodings never produce
//!   trail bytes below 0xA1, so the low-trail factor separates Big5 from
//!   EUC-JP/EUC-KR/GB2312-shaped text.
//! - Shift-JIS: single half-width kana bytes (0xA1-0xDF) and the 0x82/0x83
//!   kana pair band are Japanese signatures.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MultiByte {
    ShiftJis,
    EucJp,
    Gbk,
    Big5,
    EucKr,
}

pub(crate) struct MultiByteScore {
    /// Fraction of bytes consumed by structurally valid sequences.
    pub valid_ratio: f64,
    /// Encoding-specific band evidence in 0..=1.
    pub feature: f64,
}

impl MultiByteScore {
    pub(crate) fn quality(&self) -> f64 {
        self.valid_ratio * 0.6 + self.feature * 0.4
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }
}

/// Scans the sample for one candidate, tracking band statistics.
pub(crate) fn analyze(bytes: &[u8], enc: MultiByte) -> MultiByteScore {
    let sample = &bytes[..bytes.len().min(8192)];
    let mut c = Cursor {
        bytes: sample,
        pos: 0,
    };
    let mut total = 0usize;
    let mut pairs = 0usize;
    let mut band = 0usize; // pairs in the encoding's characteristic band
    let mut single_kana = 0usize;
    let mut low_trail = 0usize; // pairs with trail byte < 0xA1
    let mut b0_d7 = 0usize; // pairs with lead in 0xB0-0xD7 (GBK band)
    let mut b0_c8 = 0usize; // pairs with lead in 0xB0-0xC8 (Hangul band)

    let mut euc_triples = 0usize; // 0x8F-prefixed triples (EUC-JP only)

    while let Some(b) = c.peek() {
        if b < 0x80 {
            c.pos += 1;
            total += 1;
            continue;
        }
        let mut consumed = 0usize;
        match enc {
            MultiByte::ShiftJis => {
                if (0xA1..=0xDF).contains(&b) {
                    single_kana += 1;
                    consumed = 1;
                } else if ((0x81..=0x9F).contains(&b) || (0xE0..=0xEF).contains(&b))
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && ((0x40..=0x7E).contains(&t) || (0x80..=0xFC).contains(&t))
                {
                    if (0x82..=0x83).contains(&b) {
                        band += 1;
                    }
                    pairs += 1;
                    consumed = 2;
                }
            }
            MultiByte::EucJp => {
                if b == 0x8E
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && (0xA1..=0xDF).contains(&t)
                {
                    band += 1;
                    pairs += 1;
                    consumed = 2;
                } else if b == 0x8F
                    && let Some(t1) = c.bytes.get(c.pos + 1).copied()
                    && let Some(t2) = c.bytes.get(c.pos + 2).copied()
                    && (0xA1..=0xFE).contains(&t1)
                    && (0xA1..=0xFE).contains(&t2)
                {
                    euc_triples += 1;
                    pairs += 1;
                    consumed = 3;
                } else if (0xA1..=0xFE).contains(&b)
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && (0xA1..=0xFE).contains(&t)
                {
                    if b == 0xA4 || b == 0xA5 {
                        band += 1;
                    }
                    pairs += 1;
                    consumed = 2;
                }
            }
            MultiByte::Gbk => {
                if (0x81..=0xFE).contains(&b)
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && ((0x40..=0x7E).contains(&t) || (0x80..=0xFE).contains(&t))
                    && t != 0x7F
                {
                    pairs += 1;
                    consumed = 2;
                    if (0xB0..=0xD7).contains(&b) {
                        b0_d7 += 1;
                        if b <= 0xC8 {
                            b0_c8 += 1;
                        }
                    }
                }
            }
            MultiByte::Big5 => {
                if (0x81..=0xFE).contains(&b)
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && ((0x40..=0x7E).contains(&t) || (0xA1..=0xFE).contains(&t))
                {
                    pairs += 1;
                    consumed = 2;
                    if t < 0xA1 {
                        low_trail += 1;
                    }
                    if (0xA4..=0xB5).contains(&b) {
                        band += 1;
                    }
                }
            }
            MultiByte::EucKr => {
                if (0xA1..=0xFE).contains(&b)
                    && let Some(&t) = c.bytes.get(c.pos + 1)
                    && (0xA1..=0xFE).contains(&t)
                {
                    pairs += 1;
                    consumed = 2;
                    if (0xB0..=0xC8).contains(&b) {
                        b0_c8 += 1;
                    }
                    if (0xC9..=0xFE).contains(&b) {
                        // Hanja/symbol rows that modern Korean text
                        // essentially never uses.
                        b0_d7 += 1; // reused as the "post-hangul" penalty counter
                    }
                }
            }
        }
        if consumed > 0 {
            total += consumed;
            c.pos += consumed;
        } else {
            c.pos += 1;
        }
    }

    let valid_ratio = if sample.is_empty() {
        0.0
    } else {
        total as f64 / sample.len() as f64
    };
    let pair_ratio = |x: usize| {
        if pairs == 0 {
            0.0
        } else {
            x as f64 / pairs as f64
        }
    };

    let feature = match enc {
        MultiByte::ShiftJis => {
            let kana_singles = if sample.is_empty() {
                0.0
            } else {
                single_kana as f64 / sample.len() as f64
            };
            pair_ratio(band) + 0.25 * kana_singles
        }
        MultiByte::EucJp => {
            // Kana rows are decisive; the rare JIS X 0212 triples add a
            // little extra Japanese evidence.
            (pair_ratio(band) + 0.1 * pair_ratio(euc_triples)).min(1.0)
        }
        MultiByte::Gbk => {
            let gb_band = pair_ratio(b0_d7);
            // Hangul-shaped damp: if nearly all of the 0xB0-0xD8 leads sit
            // inside the Hangul subrange, this is Korean text, not GBK.
            let hangul_share = if b0_d7 == 0 {
                0.0
            } else {
                (b0_c8 as f64 / b0_d7 as f64).max(0.0)
            };
            let damp = if hangul_share > 0.85 { 0.3 } else { 1.0 };
            gb_band * damp
        }
        MultiByte::Big5 => {
            // Real Big5 mixes trail ranges; EUC-shaped text never produces
            // trails below 0xA1.
            let low_factor = (pair_ratio(low_trail) * 3.0).min(1.0);
            pair_ratio(band) * low_factor
        }
        MultiByte::EucKr => (pair_ratio(b0_c8) - 2.0 * pair_ratio(b0_d7)).max(0.0),
    };

    MultiByteScore {
        valid_ratio,
        feature: feature.clamp(0.0, 1.0),
    }
}

pub(crate) fn all() -> [MultiByte; 5] {
    [
        MultiByte::ShiftJis,
        MultiByte::EucJp,
        MultiByte::Gbk,
        MultiByte::Big5,
        MultiByte::EucKr,
    ]
}

/// The minimum band feature a candidate needs before it may win: kana
/// evidence (Shift-JIS, EUC-JP) is decisive at lower ratios than the
/// distribution bands, which need real concentration to mean anything
/// (uniform random bytes score ~0.3-0.4 there).
pub(crate) fn min_feature(enc: MultiByte) -> f64 {
    match enc {
        MultiByte::ShiftJis | MultiByte::EucJp => 0.25,
        MultiByte::Gbk | MultiByte::Big5 | MultiByte::EucKr => 0.55,
    }
}
