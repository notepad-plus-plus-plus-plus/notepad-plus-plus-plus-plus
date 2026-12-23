//! Multi-byte charset detection (ports of `nsUTF8Prober`, `nsSJISProber`,
//! `nsEUCJPProber`, `nsEUCKRProber`, `nsGB18030Prober`, `nsBig5Prober`,
//! `nsEUCTWProber`, `nsJohabProber` and `nsMBCSGroupProber`).

use crate::chardist::{CharDistributionAnalysis, DistributionKind};
use crate::data::lang_models::*;
use crate::data::sm::{
    EUCJPSM_MODEL, EUCKRSM_MODEL, EUCTWSM_MODEL, GB18030_SM_MODEL, JOHAB_SM_MODEL, SJISSM_MODEL,
    UTF8_SM_MODEL,
};
use crate::jpcntx::{ContextKind, JapaneseContextAnalysis};
use crate::lang_detect::{CjkDetector, LanguageDetector};
use crate::modern::Method;
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sm::{CodingStateMachine, E_ITS_ME, E_START};

const SHORTCUT_THRESHOLD: f32 = 0.95;
const ENOUGH_CHAR_THRESHOLD: u32 = 256;
const ONE_CHAR_PROB: f32 = 0.50;
const CANDIDATE_THRESHOLD: f32 = 0.3;
/// Upstream's code-point buffer capacity; flush boundaries mirror it.
const CODEPOINT_BUFFER_SIZE: usize = 1024;

// ------------------------------------------------------------- UTF-8 -----

/// The UTF-8 prober. It is the only MBCS prober that decodes to Unicode,
/// so it carries the language detectors.
pub(crate) struct Utf8Prober {
    sm: CodingStateMachine,
    state: ProbingState,
    num_mb_char: u32,
    current_code_point: u32,
    lang_detectors: Vec<LangDetector>,
}

enum LangDetector {
    Model(LanguageDetector),
    Cjk(CjkDetector),
}

impl LangDetector {
    fn handle_data(&mut self, codepoints: &[i32]) {
        match self {
            LangDetector::Model(d) => {
                d.handle_data(codepoints);
            }
            LangDetector::Cjk(d) => {
                d.handle_data(codepoints);
            }
        }
    }
    fn confidence(&self) -> f32 {
        match self {
            LangDetector::Model(d) => d.confidence(),
            LangDetector::Cjk(d) => d.confidence(),
        }
    }
    fn language(&self) -> Option<&'static str> {
        match self {
            LangDetector::Model(d) => Some(d.language()),
            LangDetector::Cjk(d) => d.language(),
        }
    }
    fn reset(&mut self) {
        match self {
            LangDetector::Model(d) => d.reset(),
            LangDetector::Cjk(d) => d.reset(),
        }
    }
}

impl Utf8Prober {
    pub(crate) fn new() -> Self {
        // Detector order matches upstream's nsMBCSGroupProber constructor
        // exactly; it decides candidate ordering for equal confidences.
        let lang_detectors = vec![
            LangDetector::Model(LanguageDetector::new(&ARABIC_MODEL)),
            LangDetector::Model(LanguageDetector::new(&BELARUSIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&BULGARIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&CATALAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&CROATIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&CZECH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&DANISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&ENGLISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&ESPERANTO_MODEL)),
            LangDetector::Model(LanguageDetector::new(&ESTONIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&FINNISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&FRENCH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&GERMAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&GEORGIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&GREEK_MODEL)),
            LangDetector::Model(LanguageDetector::new(&HEBREW_MODEL)),
            LangDetector::Model(LanguageDetector::new(&HINDI_MODEL)),
            LangDetector::Model(LanguageDetector::new(&HUNGARIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&IRISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&ITALIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&LATVIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&LITHUANIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&MACEDONIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&MALTESE_MODEL)),
            LangDetector::Model(LanguageDetector::new(&NORWEGIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&POLISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&PORTUGUESE_MODEL)),
            LangDetector::Model(LanguageDetector::new(&ROMANIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&RUSSIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&SERBIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&SLOVAK_MODEL)),
            LangDetector::Model(LanguageDetector::new(&SLOVENE_MODEL)),
            LangDetector::Model(LanguageDetector::new(&SPANISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&SWEDISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&THAI_MODEL)),
            LangDetector::Model(LanguageDetector::new(&TURKISH_MODEL)),
            LangDetector::Model(LanguageDetector::new(&UKRAINIAN_MODEL)),
            LangDetector::Model(LanguageDetector::new(&VIETNAMESE_MODEL)),
            LangDetector::Cjk(CjkDetector::new()),
        ];
        Utf8Prober {
            sm: CodingStateMachine::new(&UTF8_SM_MODEL),
            state: ProbingState::Detecting,
            num_mb_char: 0,
            current_code_point: 0,
            lang_detectors,
        }
    }

    /// Feed a segment, appending decoded code points to `codepoints`.
    fn handle_data(&mut self, buf: &[u8], codepoints: &mut Vec<i32>) -> ProbingState {
        for &b in buf {
            let coding_state = self.sm.next_state(b);
            if coding_state == E_ITS_ME {
                self.state = ProbingState::FoundIt;
                break;
            }
            if coding_state == E_START {
                let char_len = self.sm.current_char_len();
                if char_len >= 2 {
                    self.num_mb_char += 1;
                    self.current_code_point = ((b as u32) & 0x3f) | (self.current_code_point << 6);
                    self.current_code_point = match char_len {
                        2 => self.current_code_point & 0x7ff,
                        3 => self.current_code_point & 0xffff,
                        _ => self.current_code_point & 0x1f_ffff,
                    };
                } else {
                    self.current_code_point = b as u32;
                }
                codepoints.push(self.current_code_point as i32);
                self.current_code_point = 0;
            } else {
                self.current_code_point = ((b as u32) & 0x3f) | (self.current_code_point << 6);
            }
        }

        if self.state == ProbingState::Detecting
            && self.num_mb_char > ENOUGH_CHAR_THRESHOLD
            && self.confidence() > SHORTCUT_THRESHOLD
        {
            self.state = ProbingState::FoundIt;
        }
        self.state
    }

    fn confidence(&self) -> f32 {
        if self.num_mb_char < 6 {
            let mut unlike = 0.5f32;
            for _ in 0..self.num_mb_char {
                unlike *= ONE_CHAR_PROB;
            }
            1.0 - unlike
        } else {
            0.99
        }
    }

    fn reset(&mut self) {
        self.sm.reset();
        self.num_mb_char = 0;
        self.state = ProbingState::Detecting;
        self.current_code_point = 0;
        for d in &mut self.lang_detectors {
            d.reset();
        }
    }

    #[allow(dead_code)]
    fn state(&self) -> ProbingState {
        self.state
    }
}

// ------------------------------------------------- SM + analysis probers --

/// Shared implementation for the state-machine probers with a distribution
/// analyser (and optionally a Japanese context analyser). Tracks the last
/// byte of the previous segment so two-byte characters spanning a segment
/// boundary are analyzed.
struct SmProber {
    sm: CodingStateMachine,
    state: ProbingState,
    distribution: CharDistributionAnalysis,
    context: Option<JapaneseContextAnalysis>,
    encoding: &'static str,
    language: Option<&'static str>,
    last_char: u8,
}

impl SmProber {
    fn new(
        model: &'static crate::data::sm::SmModel,
        kind: DistributionKind,
        context: Option<ContextKind>,
        encoding: &'static str,
        language: Option<&'static str>,
    ) -> Self {
        SmProber {
            sm: CodingStateMachine::new(model),
            state: ProbingState::Detecting,
            distribution: CharDistributionAnalysis::new(kind),
            context: context.map(JapaneseContextAnalysis::new),
            encoding,
            language,
            last_char: 0,
        }
    }

    fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        for i in 0..buf.len() {
            let coding_state = self.sm.next_state(buf[i]);
            if coding_state == E_ITS_ME {
                self.state = ProbingState::FoundIt;
                break;
            }
            if coding_state == E_START {
                let char_len = self.sm.current_char_len();
                // The character ending at `i` starts at `i + 1 - char_len`;
                // for the two-byte characters the analysers care about this
                // is `i - 1`. A character spanning the segment boundary is
                // reconstructed from `last_char`.
                let pair: [u8; 2] = if i == 0 {
                    [self.last_char, buf[0]]
                } else {
                    [buf[i - 1], buf[i]]
                };
                if let Some(ctx) = self.context.as_mut() {
                    ctx.handle_one_char(&pair, char_len);
                }
                self.distribution.handle_one_char(&pair, char_len);
            }
        }

        self.last_char = buf[buf.len() - 1];

        if self.state == ProbingState::Detecting {
            let enough = match &self.context {
                Some(ctx) => ctx.got_enough_data(),
                None => self.distribution.got_enough_data(),
            };
            if enough && self.confidence() > SHORTCUT_THRESHOLD {
                self.state = ProbingState::FoundIt;
            }
        }
        self.state
    }

    fn confidence(&self) -> f32 {
        let distrib_cf = self.distribution.confidence();
        match &self.context {
            Some(ctx) => {
                let ctx_cf = ctx.confidence();
                if ctx_cf > distrib_cf {
                    ctx_cf
                } else {
                    distrib_cf
                }
            }
            None => distrib_cf,
        }
    }

    fn reset(&mut self) {
        self.sm.reset();
        self.state = ProbingState::Detecting;
        self.distribution.reset(false);
        if let Some(ctx) = self.context.as_mut() {
            ctx.reset(false);
        }
        self.last_char = 0;
    }

    #[allow(dead_code)]
    fn state(&self) -> ProbingState {
        self.state
    }
}

// --------------------------------------------------------------- Big5 ----

/// The 2022 Big5 prober: a manual two-byte scanner with category counters
/// instead of a state machine.
pub(crate) struct Big5Prober {
    state: ProbingState,
    is_first_byte: bool,
    first_byte: u8,
    symbol_count: u32,
    ascii_letter_count: u32,
    graph_char_count: u32,
    freq_char_count: u32,
    reserved_count: u32,
    rare_char_count: u32,
}

impl Big5Prober {
    pub(crate) fn new() -> Self {
        Big5Prober {
            state: ProbingState::Detecting,
            is_first_byte: true,
            first_byte: 0,
            symbol_count: 0,
            ascii_letter_count: 0,
            graph_char_count: 0,
            freq_char_count: 0,
            reserved_count: 0,
            rare_char_count: 0,
        }
    }

    fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        if self.state == ProbingState::NotMe {
            return self.state;
        }
        for &c in buf {
            if self.is_first_byte {
                if (0x20..=0x40).contains(&c)
                    || (0x5C..=0x60).contains(&c)
                    || (0x7C..=0x7E).contains(&c)
                {
                    // Symbols and numbers.
                    self.symbol_count += 1;
                } else if (0x41..=0x5A).contains(&c) || (0x61..=0x7A).contains(&c) {
                    self.ascii_letter_count += 1;
                } else if (0x81..=0xFE).contains(&c) {
                    // Actual Big5 character: two bytes.
                    self.is_first_byte = false;
                    self.first_byte = c;
                } else {
                    // Invalid.
                    self.state = ProbingState::NotMe;
                    return self.state;
                }
            } else {
                let fb = self.first_byte;
                if (fb == 0x81 && c >= 0x40)
                    || (fb > 0x81 && fb < 0xA0)
                    || (fb == 0xA0 && c < 0xFE)
                    // NOTE: `c >= 0xC0 || c <= 0xFE` is always true for the
                    // bytes that reach this branch, so every 0xA3-prefixed
                    // pair counts as reserved; the graph branch below is
                    // unreachable for 0xA3. Ported verbatim.
                    || (fb == 0xA3 && (c >= 0xC0 || c <= 0xFE))
                    || (fb == 0xC6 && c >= 0xA1)
                    || (fb > 0xC6 && fb < 0xC8)
                    || (fb == 0xC8 && c < 0xFE)
                    || (fb == 0xF9 && c >= 0xD6)
                    || (fb > 0xF9 && fb < 0xFE)
                    || (fb == 0xFE && c < 0xFE)
                {
                    // Reserved ranges.
                    self.reserved_count += 1;
                } else if (fb == 0xA1 && c >= 0x40)
                    || (fb > 0xA1 && fb < 0xA3)
                    || (fb == 0xA3 && c < 0xBF)
                {
                    self.graph_char_count += 1;
                } else if (fb == 0xA4 && c >= 0x40)
                    || (fb > 0xA4 && fb < 0xC6)
                    || (fb == 0xC6 && c < 0x7E)
                {
                    self.freq_char_count += 1;
                } else if (fb == 0xC9 && c >= 0x40)
                    || (fb > 0xC9 && fb < 0xF9)
                    || (fb == 0xF9 && c < 0xD5)
                {
                    self.rare_char_count += 1;
                } else {
                    // Invalid.
                    self.state = ProbingState::NotMe;
                    return self.state;
                }
                self.is_first_byte = true;
            }
        }
        self.state
    }

    fn confidence(&self) -> f32 {
        let letter_count = self.ascii_letter_count + self.freq_char_count + self.rare_char_count;
        let char_count =
            letter_count + self.symbol_count + self.graph_char_count + self.reserved_count;
        // Upstream's literals (0.5, 2.0) are doubles: the whole numerator
        // and the division run in f64, narrowed once on return. Replicate.
        ((self.freq_char_count as f64 + 0.5 * self.rare_char_count as f64
            - self.ascii_letter_count as f64
            - 2.0 * self.reserved_count as f64)
            / char_count as f64) as f32
    }

    fn reset(&mut self) {
        self.state = ProbingState::Detecting;
        self.is_first_byte = true;
        self.symbol_count = 0;
        self.ascii_letter_count = 0;
        self.graph_char_count = 0;
        self.freq_char_count = 0;
        self.reserved_count = 0;
        self.rare_char_count = 0;
    }

    #[allow(dead_code)]
    fn state(&self) -> ProbingState {
        self.state
    }
}

// -------------------------------------------------------------- group ----

/// The MBCS group: eight probers fed with high-byte runs, plus the UTF-8
/// language detection machinery.
pub(crate) struct MbcsGroupProber {
    utf8: Utf8Prober,
    sjis: SmProber,
    eucjp: SmProber,
    gb18030: SmProber,
    euckr: SmProber,
    big5: Big5Prober,
    euctw: SmProber,
    johab: SmProber,
    state: ProbingState,
    keep_next: u32,
    utf8_codepoints: Vec<i32>,
}

impl MbcsGroupProber {
    pub(crate) fn new() -> Self {
        MbcsGroupProber {
            utf8: Utf8Prober::new(),
            sjis: SmProber::new(
                &SJISSM_MODEL,
                DistributionKind::Sjis,
                Some(ContextKind::Sjis),
                "SHIFT_JIS",
                Some("ja"),
            ),
            eucjp: SmProber::new(
                &EUCJPSM_MODEL,
                DistributionKind::EucJp,
                Some(ContextKind::EucJp),
                "EUC-JP",
                Some("ja"),
            ),
            gb18030: SmProber::new(
                &GB18030_SM_MODEL,
                DistributionKind::Gb2312,
                None,
                "GB18030",
                Some("zh"),
            ),
            euckr: SmProber::new(
                &EUCKRSM_MODEL,
                DistributionKind::EucKr,
                None,
                "UHC",
                Some("ko"),
            ),
            big5: Big5Prober::new(),
            euctw: SmProber::new(
                &EUCTWSM_MODEL,
                DistributionKind::EucTw,
                None,
                "EUC-TW",
                Some("zh"),
            ),
            johab: SmProber::new(
                &JOHAB_SM_MODEL,
                DistributionKind::Johab,
                None,
                "Johab",
                Some("ko"),
            ),
            state: ProbingState::Detecting,
            keep_next: 0,
            utf8_codepoints: Vec::new(),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.utf8.reset();
        self.sjis.reset();
        self.eucjp.reset();
        self.gb18030.reset();
        self.euckr.reset();
        self.big5.reset();
        self.euctw.reset();
        self.johab.reset();
        self.state = ProbingState::Detecting;
        self.keep_next = 0;
        self.utf8_codepoints.clear();
    }

    fn flush_language_data(&mut self) {
        if self.utf8_codepoints.is_empty() {
            return;
        }
        let cps = std::mem::take(&mut self.utf8_codepoints);
        for d in &mut self.utf8.lang_detectors {
            d.handle_data(&cps);
        }
        // The buffer is returned cleared.
        self.utf8_codepoints = cps;
        self.utf8_codepoints.clear();
    }

    /// Feed one high-byte segment (plus its trailing ASCII bytes) exactly
    /// the way upstream's main feed path does
    /// (`nsMBCSGroupProber::HandleData`, the `--keepNext == 0` branch):
    ///
    /// * pending language data is pre-flushed when the segment would
    ///   overflow the 1024-entry code-point buffer;
    /// * the UTF-8 prober is fed in ≤1024-byte sub-segments **always
    ///   starting at the segment head** — upstream passes the
    ///   loop-invariant `aBuf + start` on every iteration, so the first
    ///   `min(1024, remaining)` bytes are re-processed (and re-counted)
    ///   `ceil(len/1024)` times while the bytes past 1024 are never seen.
    ///   That upstream quirk is deterministic, memory-safe behaviour and
    ///   is reproduced verbatim;
    /// * the language data is flushed after every sub-segment;
    /// * the SM probers (and Big5) receive the whole segment in a single
    ///   call;
    /// * the group exits as soon as a prober that reached `FoundIt` also
    ///   passes the candidate threshold.
    fn feed_segment(&mut self, segment: &[u8]) -> ProbingState {
        // Pre-flush language data if the segment would overflow the code
        // point buffer.
        if self.utf8_codepoints.len() + segment.len() > CODEPOINT_BUFFER_SIZE {
            self.flush_language_data();
        }

        // Prober 0: UTF-8 (with code point decoding). The sub-segment
        // window is [0, min(1024, remaining)) on every iteration —
        // upstream re-feeds the segment head each time.
        let mut utf8_st = ProbingState::Detecting;
        {
            let mut seq = segment.len();
            while seq > 0 {
                let sub = seq.min(CODEPOINT_BUFFER_SIZE);
                utf8_st = self
                    .utf8
                    .handle_data(&segment[..sub], &mut self.utf8_codepoints);
                if !self.utf8_codepoints.is_empty() {
                    self.flush_language_data();
                }
                seq -= sub;
            }
        }
        if utf8_st == ProbingState::FoundIt && self.utf8_found_passes() {
            self.state = ProbingState::FoundIt;
            return self.state;
        }

        // Probers 1..7 (no code point decoding): whole segment, one call.
        fn sm_pass(p: &mut SmProber, segment: &[u8]) -> bool {
            let st = p.handle_data(segment);
            st == ProbingState::FoundIt && p.confidence() > CANDIDATE_THRESHOLD
        }
        if sm_pass(&mut self.sjis, segment)
            || sm_pass(&mut self.eucjp, segment)
            || sm_pass(&mut self.gb18030, segment)
            || sm_pass(&mut self.euckr, segment)
        {
            self.state = ProbingState::FoundIt;
            return self.state;
        }
        {
            // Big5 (slot 5): whole segment, one call.
            let st = self.big5.handle_data(segment);
            if st == ProbingState::FoundIt && self.big5.confidence() > CANDIDATE_THRESHOLD {
                self.state = ProbingState::FoundIt;
                return self.state;
            }
        }
        if sm_pass(&mut self.euctw, segment) || sm_pass(&mut self.johab, segment) {
            self.state = ProbingState::FoundIt;
            return self.state;
        }
        self.state
    }

    /// Feed the pending tail of a buffer that ends inside a high-byte run
    /// (upstream's `if (keepNext)` tail path). Upstream hands the whole
    /// tail to every prober in a single `HandleData` call with **no**
    /// pre-flush and no sub-segmentation — when more than 1024 code
    /// points are pending this writes past its fixed buffer (the
    /// confirmed upstream heap-buffer-overflow). EncodeDetect keeps the
    /// single-call shape but pre-flushes first so the buffer stays
    /// bounded; outside the overflow regime the behaviour is identical.
    fn feed_tail(&mut self, tail: &[u8]) -> ProbingState {
        if self.utf8_codepoints.len() + tail.len() > CODEPOINT_BUFFER_SIZE {
            self.flush_language_data();
        }
        let utf8_st = self.utf8.handle_data(tail, &mut self.utf8_codepoints);
        if !self.utf8_codepoints.is_empty() {
            self.flush_language_data();
        }
        if utf8_st == ProbingState::FoundIt && self.utf8_found_passes() {
            self.state = ProbingState::FoundIt;
            return self.state;
        }

        fn sm_pass(p: &mut SmProber, tail: &[u8]) -> bool {
            let st = p.handle_data(tail);
            st == ProbingState::FoundIt && p.confidence() > CANDIDATE_THRESHOLD
        }
        if sm_pass(&mut self.sjis, tail)
            || sm_pass(&mut self.eucjp, tail)
            || sm_pass(&mut self.gb18030, tail)
            || sm_pass(&mut self.euckr, tail)
        {
            self.state = ProbingState::FoundIt;
            return self.state;
        }
        {
            let st = self.big5.handle_data(tail);
            if st == ProbingState::FoundIt && self.big5.confidence() > CANDIDATE_THRESHOLD {
                self.state = ProbingState::FoundIt;
                return self.state;
            }
        }
        if sm_pass(&mut self.euctw, tail) || sm_pass(&mut self.johab, tail) {
            self.state = ProbingState::FoundIt;
            return self.state;
        }
        self.state
    }

    /// Whether the UTF-8 prober (currently in `FoundIt`) has at least one
    /// (charset, language) pair above the candidate threshold.
    fn utf8_found_passes(&self) -> bool {
        let cf = self.utf8.confidence();
        for d in &self.utf8.lang_detectors {
            if cf * d.confidence() > CANDIDATE_THRESHOLD {
                return true;
            }
        }
        false
    }

    pub(crate) fn handle_data(&mut self, buf: &[u8]) -> ProbingState {
        let mut start = 0usize;
        let mut keep_next = self.keep_next;

        for pos in 0..buf.len() {
            if buf[pos] & 0x80 != 0 {
                if keep_next == 0 {
                    start = pos;
                }
                keep_next = 2;
            } else if keep_next > 0 {
                keep_next -= 1;
                if keep_next == 0 {
                    // Feed the run [start, pos] plus this trailing ASCII
                    // byte to every active prober.
                    let segment_end = pos + 1;
                    let st = self.feed_segment(&buf[start..segment_end]);
                    if st == ProbingState::FoundIt {
                        self.keep_next = keep_next;
                        return st;
                    }
                }
            } else {
                // Isolated ASCII byte: accumulate for language detection.
                if self.utf8_codepoints.len() == CODEPOINT_BUFFER_SIZE - 1 {
                    self.flush_language_data();
                }
                self.utf8_codepoints.push(buf[pos] as i32);
            }
        }

        if keep_next > 0 {
            let st = self.feed_tail(&buf[start..]);
            if st == ProbingState::FoundIt {
                self.keep_next = keep_next;
                return st;
            }
        }
        self.keep_next = keep_next;
        self.state
    }

    /// Compute and return the candidate list (upstream `CheckCandidates`
    /// plus the enumeration in `GetCandidates`/`GetConfidence`).
    pub(crate) fn candidates(&mut self) -> Vec<Candidate> {
        // Process any remaining language data first.
        self.flush_language_data();

        let mut out = Vec::new();

        // UTF-8: one candidate per language whose combined confidence
        // passes the threshold.
        let utf8_cf = self.utf8.confidence();
        for d in &self.utf8.lang_detectors {
            let lang_conf = d.confidence();
            if utf8_cf * lang_conf > CANDIDATE_THRESHOLD {
                out.push(Candidate {
                    encoding: "UTF-8",
                    language: d.language(),
                    confidence: utf8_cf * lang_conf,
                    method: Method::Statistical,
                });
            }
        }

        // The SM probers: one candidate when the prober confidence passes.
        // (Upstream replicates one candidate per language slot here; the
        // duplicate (encoding, language) pairs are collapsed by the
        // collector's dedup, leaving a single entry.)
        // Order matters for equal confidences: upstream enumerates the
        // probers by their group slot — SJIS, EUC-JP, GB18030, EUCKR,
        // Big5 (slot 5), EUC-TW, Johab.
        for p in [&self.sjis, &self.eucjp, &self.gb18030, &self.euckr] {
            let cf = p.confidence();
            if cf > CANDIDATE_THRESHOLD {
                out.push(Candidate {
                    encoding: p.encoding,
                    language: p.language,
                    confidence: cf,
                    method: Method::Statistical,
                });
            }
        }
        let big5_cf = self.big5.confidence();
        if big5_cf > CANDIDATE_THRESHOLD {
            out.push(Candidate {
                encoding: "BIG5",
                language: Some("zh"),
                confidence: big5_cf,
                method: Method::Statistical,
            });
        }
        for p in [&self.euctw, &self.johab] {
            let cf = p.confidence();
            if cf > CANDIDATE_THRESHOLD {
                out.push(Candidate {
                    encoding: p.encoding,
                    language: p.language,
                    confidence: cf,
                    method: Method::Statistical,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_confidence_curve() {
        let mut p = Utf8Prober::new();
        assert_eq!(p.confidence(), 0.5); // 0 multibyte chars
        let mut cps = Vec::new();
        // Feed one valid multibyte sequence.
        p.handle_data(b"\xC3\xA9", &mut cps);
        assert_eq!(p.confidence(), 0.75); // 1 - 0.5*0.5
    }

    #[test]
    fn big5_rejects_controls() {
        let mut p = Big5Prober::new();
        assert_eq!(p.handle_data(b"hello"), ProbingState::Detecting);
        assert_eq!(p.handle_data(b"\x01"), ProbingState::NotMe);
    }
}
