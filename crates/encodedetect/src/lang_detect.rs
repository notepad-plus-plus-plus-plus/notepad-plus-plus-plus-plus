//! Generic Unicode language detection (port of `nsLanguageDetector` and
//! `nsCJKDetector`).
//!
//! The UTF-8 prober decodes code points; each language model maps code
//! points to language-relative character orders and scores two-character
//! sequences with a precedence matrix, weighted by how closely the very
//! frequent / rare character ratios match the model.

/// A generated language model over Unicode code points.
pub struct LanguageModel {
    pub lang_name: &'static str,
    /// Direct order lookup for ASCII code points (Phase 6): the exact
    /// binary-search result for every code point below 128, evaluated
    /// at compile time by [`ascii_orders`]. Latin-language text is
    /// overwhelmingly ASCII and every model's code-point range covers
    /// the ASCII letters, so indexing this table replaces the dominant
    /// share of the per-code-point binary searches without a single
    /// construction-time cost.
    pub ascii_orders: &'static [i32; 128],
    /// Sorted `(codepoint, order)` pairs, flattened.
    pub char_order_table: &'static [u32],
    /// Number of pairs in `char_order_table`.
    pub char_order_table_size: usize,
    /// `freq_char_count × freq_char_count` precedence matrix.
    pub precedence_matrix: &'static [u8],
    pub freq_char_count: usize,
    pub very_freq_char_count: usize,
    pub very_freq_ratio: f32,
    pub low_freq_order: usize,
    pub low_freq_ratio: f32,
}

/// The direct ASCII order table for `model` (Phase 6), evaluated at
/// compile time: for each code point below 128, the const evaluation
/// runs the **exact same binary search** the runtime loop would run
/// (models may carry duplicate codepoint keys — the Turkish dotted-I
/// pair, for example — and the search's landing on duplicates is part
/// of the pinned behaviour, so the table must reproduce it rather
/// than merge-join to a "first match").
///
/// Model files end with
/// `static NAME_ASCII: [i32; 128] = ascii_orders(&NAME_MODEL);`
/// and reference it from the model's `ascii_orders` field.
pub const fn ascii_orders(model: &LanguageModel) -> [i32; 128] {
    let table = model.char_order_table;
    let size = model.char_order_table_size;
    let mut out = [-1i32; 128];
    let mut cp = 0usize;
    while cp < 128 {
        // The exact `GetOrderFromCodePoint` search, verbatim.
        let codepoint = cp as i32;
        let mut min = 0usize;
        let mut max = size - 1;
        let mut i = max / 2;
        let mut c = table[i * 2] as i32;
        while c != codepoint {
            if c > codepoint {
                if i == min {
                    break;
                }
                max = i - 1;
            } else {
                if i == max {
                    break;
                }
                min = i + 1;
            }
            i = min + (max - min) / 2;
            c = table[i * 2] as i32;
        }
        if c == codepoint {
            out[cp] = table[i * 2 + 1] as i32;
        }
        cp += 1;
    }
    out
}

const LANG_SB_ENOUGH_REL_THRESHOLD: u32 = 2048;
const LANG_POSITIVE_SHORTCUT_THRESHOLD: f32 = 0.95;
const LANG_NEGATIVE_SHORTCUT_THRESHOLD: f32 = 0.05;
const LANG_NUMBER_OF_SEQ_CAT: usize = 4;
const LANG_POSITIVE_CAT: usize = 3;
const LANG_PROBABLE_CAT: usize = 2;
const LANG_NEGATIVE_CAT: usize = 0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetectState {
    Detecting,
    Found,
    Unlikely,
}

/// A detector over one language model, fed Unicode code points.
pub(crate) struct LanguageDetector {
    pub(crate) model: &'static LanguageModel,
    /// The model's codepoint range (`char_order_table` is sorted, so
    /// these are its first and last entries). Codepoints outside the
    /// range cannot be in the table; skipping the binary search for
    /// them keeps the 39-detector pass cheap — through any given
    /// language's detector, almost every codepoint of foreign-script
    /// text is out of range.
    min_cp: i32,
    max_cp: i32,
    state: DetectState,
    last_order: i32,
    total_seqs: u32,
    seq_counters: [u32; LANG_NUMBER_OF_SEQ_CAT],
    total_char: u32,
    freq_char: u32,
    very_freq_char: u32,
    low_freq_char: u32,
    out_char: u32,
}

impl LanguageDetector {
    pub(crate) fn new(model: &'static LanguageModel) -> Self {
        let size = model.char_order_table_size;
        let (min_cp, max_cp) = if size == 0 {
            (1, 0) // empty table: every codepoint is out of range
        } else {
            (
                model.char_order_table[0] as i32,
                model.char_order_table[2 * (size - 1)] as i32,
            )
        };
        LanguageDetector {
            model,
            min_cp,
            max_cp,
            state: DetectState::Detecting,
            last_order: -1,
            total_seqs: 0,
            seq_counters: [0; LANG_NUMBER_OF_SEQ_CAT],
            total_char: 0,
            freq_char: 0,
            very_freq_char: 0,
            low_freq_char: 0,
            out_char: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.state = DetectState::Detecting;
        self.last_order = -1;
        self.total_seqs = 0;
        self.seq_counters = [0; LANG_NUMBER_OF_SEQ_CAT];
        self.total_char = 0;
        self.freq_char = 0;
        self.very_freq_char = 0;
        self.low_freq_char = 0;
        self.out_char = 0;
    }

    pub(crate) fn language(&self) -> &'static str {
        self.model.lang_name
    }

    pub(crate) fn handle_data(&mut self, codepoints: &[i32]) -> DetectState {
        // Phase-6 survivor-scan cost: the model's loop invariants are
        // hoisted once for the whole buffer.
        let ascii_orders = self.model.ascii_orders;
        let fcc = self.model.freq_char_count;
        let vfc = self.model.very_freq_char_count;
        let lfo = self.model.low_freq_order;
        let matrix = self.model.precedence_matrix;
        for &cp in codepoints {
            // The range gate stays first: through any given detector,
            // almost every codepoint of foreign-script text is out of
            // range and must keep taking the cheapest path.
            let mut order = if cp < self.min_cp || cp > self.max_cp {
                // Outside the model's codepoint range: the binary
                // search would return -1; skip it.
                -1
            } else if cp < 128 {
                ascii_orders[cp as usize]
            } else {
                self.get_order_from_code_point(cp)
            };

            self.total_char += 1;

            if order == -1 {
                if is_neutral_code_point(cp) {
                    // Controls, punctuation, separators, emoji: ignored,
                    // order stays -1.
                } else {
                    // Non-frequent character: not disqualifying, but lowers
                    // confidence.
                    self.out_char += 1;
                    order = -2;
                    if self.last_order == -2 || self.last_order >= 0 {
                        self.total_seqs += 1;
                    }
                }
            } else if order >= 0 && (order as usize) < fcc {
                self.freq_char += 1;
                if self.last_order >= 0 && (self.last_order as usize) < fcc {
                    self.total_seqs += 1;
                    // Both factors are `< fcc` here, so the matrix index
                    // is in range by construction (the matrix is fcc²).
                    self.seq_counters
                        [matrix[self.last_order as usize * fcc + order as usize] as usize] += 1;
                } else if self.last_order == -2 {
                    self.total_seqs += 1;
                }

                if (order as usize) < vfc {
                    self.very_freq_char += 1;
                }
                if (order as usize) > lfo {
                    self.low_freq_char += 1;
                }
            }
            self.last_order = order;
        }

        if self.state == DetectState::Detecting && self.total_seqs > LANG_SB_ENOUGH_REL_THRESHOLD {
            let cf = self.confidence();
            if cf > LANG_POSITIVE_SHORTCUT_THRESHOLD {
                self.state = DetectState::Found;
            } else if cf < LANG_NEGATIVE_SHORTCUT_THRESHOLD {
                self.state = DetectState::Unlikely;
            }
        }
        self.state
    }

    pub(crate) fn confidence(&self) -> f32 {
        if self.total_seqs > 0 {
            let positive_seqs = self.seq_counters[LANG_POSITIVE_CAT] as f32;
            let probable_seqs = self.seq_counters[LANG_PROBABLE_CAT] as f32;
            let negative_seqs = self.seq_counters[LANG_NEGATIVE_CAT] as f32;

            let mut r = (positive_seqs + probable_seqs / 4.0 - negative_seqs * 4.0)
                / self.total_seqs as f32;
            r = r * (self.total_char - self.out_char) as f32 / self.total_char as f32;
            r = r * self.freq_char as f32 / (self.freq_char + self.out_char) as f32;

            if self.freq_char > 0 {
                // How similar the very frequent character ratio is. NOTE:
                // upstream computes these two factors through fabs()/1.0
                // doubles, i.e. the multiply happens in f64 and is stored
                // back to f32; replicate exactly.
                let t =
                    self.very_freq_char as f32 / self.freq_char as f32 - self.model.very_freq_ratio;
                r = ((r as f64) * (1.0 - (t as f64).abs() / 4.0)) as f32;
                // How similar the very rare character ratio is.
                let t =
                    self.low_freq_char as f32 / self.freq_char as f32 - self.model.low_freq_ratio;
                r = ((r as f64) * (1.0 - (t as f64).abs() / 4.0)) as f32;
            } else {
                // Upstream computes 0/0 here (NaN), which then fails every
                // threshold comparison; reproduce that behaviour.
                r = f32::NAN;
            }
            r
        } else {
            0.01
        }
    }

    /// Binary search in the sorted codepoint→order pairs (exact port of
    /// `GetOrderFromCodePoint`, including the Issue #32 bounds fix).
    pub(crate) fn get_order_from_code_point(&self, codepoint: i32) -> i32 {
        get_order_from_code_point(self.model, codepoint)
    }
}

/// The shared binary search over a model's sorted codepoint→order
/// pairs (used both per code point and to precompute the ASCII order
/// table at construction).
pub(crate) fn get_order_from_code_point(model: &LanguageModel, codepoint: i32) -> i32 {
    let table = model.char_order_table;
    let size = model.char_order_table_size;
    let mut min = 0usize;
    let mut max = size - 1;
    let mut i = max / 2;
    let mut c = table[i * 2] as i32;
    while c != codepoint {
        if c > codepoint {
            if i == min {
                break;
            }
            max = i - 1;
        } else {
            if i == max {
                break;
            }
            min = i + 1;
        }
        i = min + (max - min) / 2;
        c = table[i * 2] as i32;
    }
    if c == codepoint {
        table[i * 2 + 1] as i32
    } else {
        -1
    }
}

/// Neutral code points: controls, punctuation, symbols, emoji. Exact port
/// of the category checks in `nsLanguageDetector::HandleData` and
/// `nsCJKDetector::HandleData`.
pub(crate) fn is_neutral_code_point(cp: i32) -> bool {
    let cp = cp as u32;
    cp <= 0x1F
        || cp == 0x7F
        || (0x80..=0x9F).contains(&cp) // C1
        // Separators.
        || cp == 0x2028
        || cp == 0x2029
        // Deprecated tag character.
        || cp == 0xE0001
        // Interlinear annotations.
        || cp == 0xFFF9
        || cp == 0xFFFA
        || cp == 0xFFFB
        // Bidirectional text control.
        || cp == 0x061C
        || cp == 0x200E
        || cp == 0x200F
        || (0x202A..=0x202E).contains(&cp)
        || (0x2066..=0x2069).contains(&cp)
        // Control pictures.
        || (0x2400..=0x2426).contains(&cp)
        // Common characters: tab/newline and punctuation.
        || cp == 0x9
        || cp == 0xA
        || cp == 0xD
        || (0x20..=0x40).contains(&cp)
        || (0x5B..=0x5F).contains(&cp)
        || (0x7B..=0x7E).contains(&cp)
        || (0xA0..=0xA5).contains(&cp)
        || (0xA0..=0xB4).contains(&cp)
        || (0xB6..=0xBF).contains(&cp)
        || cp == 0xD7
        || cp == 0xF7
        // General punctuation.
        || (0x2000..=0x206F).contains(&cp)
        // Vertical forms.
        || (0xFE10..=0xFE1F).contains(&cp)
        // CJK symbols and punctuation.
        || (0x3000..=0x303F).contains(&cp)
        // Halfwidth and fullwidth forms.
        || (0xFF00..=0xFFEF).contains(&cp)
        // Emoji and symbols.
        || (0x1F600..=0x1F64F).contains(&cp)
        || cp == 0xFE0E
        || cp == 0xFE0F
        || (0x1F3FB..=0x1F3FF).contains(&cp)
        || (0x2600..=0x26FF).contains(&cp)
        || (0x1F90C..=0x1F93A).contains(&cp)
        || (0x1F93C..=0x1F945).contains(&cp)
        || (0x1F947..=0x1F978).contains(&cp)
        || (0x1F97A..=0x1F9CB).contains(&cp)
        || (0x1F9CD..=0x1F9FF).contains(&cp)
        || (0x1F300..=0x1F5FF).contains(&cp)
        || (0x1F680..=0x1F6FF).contains(&cp)
        || (0x2700..=0x27BF).contains(&cp)
}

// ---------------------------------------------------------------- CJK ----

const CJK_ENOUGH_CHAR_THRESHOLD: u32 = 4096;
const CJK_POSITIVE_SHORTCUT_THRESHOLD: f32 = 0.95;
const CJK_NEGATIVE_SHORTCUT_THRESHOLD: f32 = 0.05;

/// Chinese/Japanese/Korean classification from script-block counts (port
/// of `nsCJKDetector`). Confidence and language are computed on demand
/// from the counters, exactly like upstream's `ComputeConfidence` calls
/// inside `GetConfidence`/`GetLanguage`.
pub(crate) struct CjkDetector {
    state: DetectState,
    hanzi_char: u32,
    hangul_char: u32,
    kana_char: u32,
    total_char: u32,
    out_char: u32,
}

impl CjkDetector {
    pub(crate) fn new() -> Self {
        CjkDetector {
            state: DetectState::Detecting,
            hanzi_char: 0,
            hangul_char: 0,
            kana_char: 0,
            total_char: 0,
            out_char: 0,
        }
    }

    pub(crate) fn reset(&mut self) {
        self.state = DetectState::Detecting;
        self.hanzi_char = 0;
        self.hangul_char = 0;
        self.kana_char = 0;
        self.total_char = 0;
        self.out_char = 0;
    }

    pub(crate) fn handle_data(&mut self, codepoints: &[i32]) -> DetectState {
        for &cp_raw in codepoints {
            let cp = cp_raw as u32;
            self.total_char += 1;

            if (0xAC00..=0xD7A3).contains(&cp)
                || (0x1100..=0x11FF).contains(&cp)
                || (0x3130..=0x318F).contains(&cp)
                || (0xA960..=0xA97F).contains(&cp)
                || (0xD7B0..=0xD7FF).contains(&cp)
            {
                self.hangul_char += 1;
            } else if (0x3041..=0x309F).contains(&cp) || (0x30A0..=0x30FF).contains(&cp) {
                self.kana_char += 1;
            } else if (0x4E00..=0x9FBF).contains(&cp) {
                self.hanzi_char += 1;
            } else if is_neutral_code_point(cp_raw) {
                // Ignored.
            } else {
                self.out_char += 1;
            }
        }

        if self.state == DetectState::Detecting && self.total_char > CJK_ENOUGH_CHAR_THRESHOLD {
            if self.confidence() > CJK_POSITIVE_SHORTCUT_THRESHOLD {
                self.state = DetectState::Found;
            } else if self.confidence() < CJK_NEGATIVE_SHORTCUT_THRESHOLD {
                self.state = DetectState::Unlikely;
            }
        }
        self.state
    }

    /// Best confidence over ko/zh/ja (upstream `ComputeConfidence`).
    pub(crate) fn confidence(&self) -> f32 {
        let all_chars =
            (self.out_char + self.hanzi_char + self.hangul_char + self.kana_char) as f32;
        let hangul_chars = self.hangul_char as f32;
        let hanzi_chars = self.hanzi_char as f32;
        let kana_chars = self.kana_char as f32;

        if self.total_char > 0 {
            let conf_ko = hangul_chars / all_chars;
            let conf_zh = hanzi_chars / all_chars;
            // Japanese uses many hanzi; the naive upstream weighting.
            // Upstream computes `hanzi_chars / 2.0` in double (the 2.0
            // literal promotes) and narrows once on assignment to the
            // float confJa; replicate that exactly.
            let conf_ja =
                ((kana_chars as f64 + hanzi_chars as f64 / 2.0) / all_chars as f64) as f32;
            conf_ko.max(conf_zh).max(conf_ja)
        } else {
            0.01
        }
    }

    /// Language achieving the best confidence.
    pub(crate) fn language(&self) -> Option<&'static str> {
        let all_chars =
            (self.out_char + self.hanzi_char + self.hangul_char + self.kana_char) as f32;
        if self.total_char == 0 {
            return None;
        }
        let hangul_chars = self.hangul_char as f32;
        let hanzi_chars = self.hanzi_char as f32;
        let kana_chars = self.kana_char as f32;

        let conf_ko = hangul_chars / all_chars;
        let mut best = "ko";
        let mut best_conf = conf_ko;
        let conf_zh = hanzi_chars / all_chars;
        if conf_zh > best_conf {
            best = "zh";
            best_conf = conf_zh;
        }
        let conf_ja = ((kana_chars as f64 + hanzi_chars as f64 / 2.0) / all_chars as f64) as f32;
        if conf_ja > best_conf {
            best = "ja";
        }
        Some(best)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_table_matches_the_binary_search() {
        // Phase-6 correctness pin, checked from the one place that
        // sees every model (mbcs.rs's test below walks the full
        // detector list); here: the const merge join agrees with the
        // binary search on a hand-built model.
        let table: &[u32] = &[b'a' as u32, 1, b'z' as u32, 2, 0x417u32, 3];
        static ASCII: [i32; 128] = [0; 128];
        let model = LanguageModel {
            lang_name: "test",
            ascii_orders: &ASCII,
            char_order_table: table,
            char_order_table_size: 3,
            precedence_matrix: &[0],
            freq_char_count: 4,
            very_freq_char_count: 2,
            very_freq_ratio: 0.5,
            low_freq_order: 2,
            low_freq_ratio: 0.1,
        };
        let orders = ascii_orders(&model);
        assert_eq!(orders[b'a' as usize], 1);
        assert_eq!(orders[b'z' as usize], 2);
        assert_eq!(orders[b'q' as usize], -1);
        assert_eq!(orders[b'A' as usize], -1);
    }
}
