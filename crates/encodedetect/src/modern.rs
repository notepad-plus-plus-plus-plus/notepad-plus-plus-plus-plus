//! Modern mode: the Unicode-stage correctness layer.
//!
//! Compat mode reproduces the reference detector bit-for-bit, including
//! its calibration quirks. Modern mode keeps the same statistical core
//! but adds the stages the reference never had, each strictly opt-in
//! relative to compat behaviour:
//!
//! * a whole-input strict UTF-8 validation stage — valid UTF-8 with
//!   enough non-ASCII evidence answers `UTF-8` outright instead of
//!   letting a statistical fluke rank a legacy charset above it;
//! * an opt-in BOM-less UTF-16/UTF-32 disambiguation heuristic (NUL
//!   ratio + residue alignment), reported as [`Method::Heuristic`] so a
//!   confident BOM hit stays distinguishable from a heuristic guess;
//! * byte-evidence tie-breaks for the known ambiguous pairs
//!   (ISO-8859-1 ↔ ISO-8859-15 ↔ windows-1252, short Cyrillic
//!   languages) that the language models provably cannot separate
//!   because the distinguishing bytes map to the same model class;
//! * richer single-byte candidate exposure so the alternatives behind
//!   the group winner are visible to callers (and to the tie-breaks).
//!
//! Every rule below is justified by *bytes present in the sample*; no
//! rule fires on vibes. Compat mode computes none of this and remains
//! byte-identical to the reference.

use crate::prober::Candidate;

/// Which decision pipeline a detector runs.
///
/// The default is [`Mode::Compat`]; [`Detector::modern`](crate::Detector::modern)
/// arms the Modern stages. The modes share the entire statistical
/// core — compat answers never change when Modern exists; Modern only
/// adds decision stages on top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The bit-exact reference behaviour (the compatibility contract
    /// the differential ABI suite pins).
    Compat,
    /// The Unicode-stage correctness layers: strict UTF-8 validation,
    /// the opt-in BOM-less UTF-16/32 heuristic, byte-evidence
    /// tie-breaks and richer single-byte candidates, each labelled
    /// with [`Method`] provenance.
    Modern,
}

/// How a detection answer was reached.
///
/// Provenance lets callers treat answers differently: a BOM hit is
/// certain, a strict-validation answer is certain modulo the non-ASCII
/// evidence threshold, a statistical answer is a ranking, and a
/// heuristic answer is a guess with its own confidence semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// A byte-order mark matched. Confidence 0.99, certain.
    Bom,
    /// The whole input validated as a Unicode encoding form: strict
    /// UTF-8 with at least [`MIN_UTF8_SEQUENCES`] non-ASCII sequences
    /// (the answer is `UTF-8`), or pure 7-bit input (the answer is
    /// `ASCII`).
    ValidatedUtf8,
    /// The answer comes from the prober pipeline's statistical
    /// ranking (language models, frequency analysis, escape state
    /// machines) — including the Modern-mode tie-break adjustments,
    /// which only re-rank statistical answers.
    Statistical,
    /// A heuristic shortcut: the ASCII + NBSP → ISO-8859-1 quirk, the
    /// undetected-escape fallback to ASCII, or the opt-in BOM-less
    /// UTF-16/32 disambiguation.
    Heuristic,
}

/// Minimum completed non-ASCII sequences for the strict UTF-8 stage to
/// answer `UTF-8` outright.
///
/// One complete multi-byte sequence in a sea of ASCII can be a
/// coincidence of a legacy single-byte document (a stray `Ã©` pair);
/// two or more make the whole-input strict validity decisive. Real
/// UTF-8 content sits far above this bar; the threshold only guards
/// the degenerate short cases, which fall back to the statistical
/// ranking instead of guessing.
pub(crate) const MIN_UTF8_SEQUENCES: u32 = 2;

// ----------------------------------------------------- UTF-8 validator ----

/// Where a partial multi-byte sequence stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    /// Between sequences.
    Start,
    /// Expecting the constrained first continuation `lo..=hi`, then
    /// `more` generic continuation bytes.
    Lead { lo: u8, hi: u8, more: u8 },
    /// Expecting `left` generic continuation bytes.
    Tail { left: u8 },
}

/// Streaming, whole-input strict UTF-8 validator.
///
/// Rejects overlong encodings, surrogates and code points above
/// U+10FFFF exactly as strict UTF-8 requires; counts completed
/// multi-byte sequences (the non-ASCII evidence).
///
/// Once invalid, always invalid: a single illegal byte anywhere in the
/// input disqualifies the whole-input validation answer, no matter how
/// valid the prefix looked — which is precisely the property that
/// makes "valid UTF-8" a sound detection answer.
pub(crate) struct Utf8Validator {
    valid: bool,
    sequences: u32,
    state: Pending,
}

impl Utf8Validator {
    pub(crate) fn new() -> Self {
        Utf8Validator {
            valid: true,
            sequences: 0,
            state: Pending::Start,
        }
    }

    pub(crate) fn reset(&mut self) {
        *self = Utf8Validator::new();
    }

    /// Whether the input fed so far is *complete* strict UTF-8: every
    /// byte consumed without error and no partial sequence pending.
    /// A stream that ends mid-sequence is not whole-input valid UTF-8 —
    /// exactly the property a detection answer needs (a truncated tail
    /// must not launder a legacy file into "valid UTF-8").
    pub(crate) fn is_valid(&self) -> bool {
        self.valid && self.state == Pending::Start
    }

    /// Completed multi-byte sequences fed so far.
    pub(crate) fn sequences(&self) -> u32 {
        self.sequences
    }

    /// Feed bytes; ASCII runs are skipped eight bytes at a time while
    /// the validator is between sequences. (Used by the unit tests;
    /// production feeds through [`ModernState::observe`]'s fused scan.)
    #[cfg(test)]
    pub(crate) fn feed(&mut self, buf: &[u8]) {
        if !self.valid {
            return;
        }
        let mut i = 0usize;
        while i < buf.len() {
            if buf.len() - i >= 8 && self.state == Pending::Start {
                let w = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
                if w & 0x8080_8080_8080_8080 == 0 {
                    i += 8;
                    continue;
                }
            }
            self.step(buf[i]);
            if !self.valid {
                return;
            }
            i += 1;
        }
    }

    /// The per-byte strict UTF-8 DFA.
    fn step(&mut self, b: u8) {
        if !self.valid {
            return;
        }
        match self.state {
            Pending::Start => match b {
                0x00..=0x7F => {}
                0xC2..=0xDF => {
                    self.state = Pending::Lead {
                        lo: 0x80,
                        hi: 0xBF,
                        more: 0,
                    }
                }
                0xE0 => {
                    self.state = Pending::Lead {
                        lo: 0xA0,
                        hi: 0xBF,
                        more: 1,
                    }
                }
                0xE1..=0xEC | 0xEE | 0xEF => {
                    self.state = Pending::Lead {
                        lo: 0x80,
                        hi: 0xBF,
                        more: 1,
                    }
                }
                0xED => {
                    self.state = Pending::Lead {
                        lo: 0x80,
                        hi: 0x9F,
                        more: 1,
                    }
                }
                0xF0 => {
                    self.state = Pending::Lead {
                        lo: 0x90,
                        hi: 0xBF,
                        more: 2,
                    }
                }
                0xF1..=0xF3 => {
                    self.state = Pending::Lead {
                        lo: 0x80,
                        hi: 0xBF,
                        more: 2,
                    }
                }
                0xF4 => {
                    self.state = Pending::Lead {
                        lo: 0x80,
                        hi: 0x8F,
                        more: 2,
                    }
                }
                // 0x80..=0xC1: stray continuation or overlong lead.
                // 0xF5..=0xFF: beyond U+10FFFF.
                _ => self.valid = false,
            },
            Pending::Lead { lo, hi, more } => {
                if (lo..=hi).contains(&b) {
                    if more == 0 {
                        self.sequences += 1;
                        self.state = Pending::Start;
                    } else {
                        self.state = Pending::Tail { left: more };
                    }
                } else {
                    self.valid = false;
                }
            }
            Pending::Tail { left } => {
                if matches!(b, 0x80..=0xBF) {
                    if left == 1 {
                        self.sequences += 1;
                        self.state = Pending::Start;
                    } else {
                        self.state = Pending::Tail { left: left - 1 };
                    }
                } else {
                    self.valid = false;
                }
            }
        }
    }
}

impl Default for Utf8Validator {
    fn default() -> Self {
        Utf8Validator::new()
    }
}

// --------------------------------------------------- NUL-parity heuristic --

/// NUL-position statistics for the BOM-less UTF-16/UTF-32 heuristic.
///
/// Counts NUL bytes per offset residue mod 4 plus the total length:
/// pure-ASCII UTF-16 puts a NUL on every second byte (one parity),
/// pure-ASCII UTF-32 on three of four residues, and real text mixes
/// the pattern down accordingly. The signal is the *alignment*; the
/// ratio bounds keep the heuristic away from inputs NULs cannot
/// explain.
pub(crate) struct NulParity {
    total: u64,
    /// NUL counts at offsets ≡ 0, 1, 2, 3 (mod 4).
    residues: [u64; 4],
}

impl NulParity {
    pub(crate) fn new() -> Self {
        NulParity {
            total: 0,
            residues: [0; 4],
        }
    }

    pub(crate) fn reset(&mut self) {
        *self = NulParity::new();
    }

    /// Record one observed byte; the position advances with it.
    pub(crate) fn observe_byte(&mut self, b: u8) {
        if b == 0 {
            self.residues[(self.total & 3) as usize] += 1;
        }
        self.total += 1;
    }

    /// Skip `n` bytes that are known to be NUL-free (the word fast
    /// path only skips NUL-free ASCII words).
    pub(crate) fn advance(&mut self, n: u64) {
        self.total += n;
    }

    /// Classify the accumulated evidence.
    ///
    /// Returns `(encoding, confidence)` when the input looks like
    /// BOM-less UTF-16 or UTF-32, `None` when the NUL structure cannot
    /// support either claim. The reported encoding is the
    /// endianness-agnostic registry value (the parity evidence does
    /// determine an endianness, but the registry — exactly like the
    /// BOM path — reports `UTF-16`/`UTF-32` without it; see the
    /// encoding registry documentation).
    ///
    /// Confidence stays below the BOM's 0.99 by construction and is
    /// combined from alignment quality and sample size.
    pub(crate) fn classify(&self) -> Option<(crate::Encoding, f32)> {
        let n = self.total;
        if n == 0 {
            return None;
        }
        let [r0, r1, r2, r3] = self.residues;
        let z = r0 + r1 + r2 + r3;
        // Four aligned NULs are the smallest pattern that beats noise;
        // a pair could be one U+0000 code unit in UTF-8 text.
        if z < 4 {
            return None;
        }
        let z = z as f32;
        let ratio = z / n as f32;

        // UTF-32, ASCII-dominant content: three of the four residues
        // carry the NULs, the fourth (0 for LE, 3 for BE) stays empty.
        // The three loaded residues must each carry real weight, which
        // is what separates UTF-32 from an odd/even NUL pattern.
        if (0.55..=0.90).contains(&ratio) {
            let p_le = (r1 + r2 + r3) as f32 / z;
            if r0 as f32 <= z * 0.02 && [r1, r2, r3].iter().all(|&r| r as f32 >= z * 0.20) {
                let conf = (0.60 + 0.30 * p_le + 0.08 * ((z / 32.0).min(1.0))).min(0.98);
                return Some((crate::Encoding::Utf32, conf));
            }
            let p_be = (r0 + r1 + r2) as f32 / z;
            if r3 as f32 <= z * 0.02 && [r0, r1, r2].iter().all(|&r| r as f32 >= z * 0.20) {
                let conf = (0.60 + 0.30 * p_be + 0.08 * ((z / 32.0).min(1.0))).min(0.98);
                return Some((crate::Encoding::Utf32, conf));
            }
        }

        // UTF-16: NULs on a single byte parity. The ratio tops out at
        // 0.5 for pure-ASCII UTF-16, so anything above 0.6 cannot be
        // UTF-16 (and was already offered to the UTF-32 patterns).
        if ratio <= 0.60 {
            let even = (r0 + r2) as f32;
            let odd = (r1 + r3) as f32;
            let alignment = even.max(odd) / z;
            if alignment >= 0.95 {
                let conf = (0.60 + 0.30 * alignment + 0.08 * ((z / 32.0).min(1.0))).min(0.98);
                return Some((crate::Encoding::Utf16, conf));
            }
        }
        None
    }
}

impl Default for NulParity {
    fn default() -> Self {
        NulParity::new()
    }
}

// ------------------------------------------------------------ seen bytes --

/// Which byte values (≥ 0x80) the input has contained.
///
/// The Modern tie-breaks are justified by distinguishing bytes
/// present in the sample; this is the incremental, chunk-safe record
/// of exactly that. Only high bytes are tracked: every rule consults
/// bytes in the 0x80..=0xFF range, and pure-ASCII runs stay free.
pub(crate) struct SeenBytes {
    seen: [bool; 256],
}

impl SeenBytes {
    pub(crate) fn new() -> Self {
        SeenBytes { seen: [false; 256] }
    }

    pub(crate) fn reset(&mut self) {
        *self = SeenBytes::new();
    }

    /// Record one byte if it is a high byte.
    pub(crate) fn observe(&mut self, b: u8) {
        if b >= 0x80 {
            self.seen[b as usize] = true;
        }
    }

    /// Whether the byte was seen.
    pub(crate) fn saw(&self, b: u8) -> bool {
        self.seen[b as usize]
    }

    /// Whether any of the bytes was seen.
    pub(crate) fn saw_any(&self, bytes: &[u8]) -> bool {
        bytes.iter().any(|&b| self.saw(b))
    }
}

impl Default for SeenBytes {
    fn default() -> Self {
        SeenBytes::new()
    }
}

// -------------------------------------------------------- modern state ----

/// Per-detection Modern-mode state, maintained while feeding. The
/// configuration (whether the BOM-less heuristic is enabled) lives on
/// the detector, not here — this is state, and resets clear it.
pub(crate) struct ModernState {
    validator: Utf8Validator,
    nul: NulParity,
    seen: SeenBytes,
}

impl ModernState {
    pub(crate) fn new() -> Self {
        ModernState {
            validator: Utf8Validator::new(),
            nul: NulParity::new(),
            seen: SeenBytes::new(),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.validator.reset();
        self.nul.reset();
        self.seen.reset();
    }

    pub(crate) fn validator(&self) -> &Utf8Validator {
        &self.validator
    }

    pub(crate) fn nul(&self) -> &NulParity {
        &self.nul
    }

    pub(crate) fn seen(&self) -> &SeenBytes {
        &self.seen
    }

    /// Observe a fed buffer: one fused scan feeding all three trackers.
    ///
    /// Words of pure ASCII without a NUL skip eight bytes at a time
    /// (the only bytes any tracker cares about beyond the validator
    /// are high bytes and NULs); everything else goes through the
    /// per-byte path, where the validator sees every byte — an ASCII
    /// byte mid-sequence is invalid UTF-8 and must not be skipped.
    pub(crate) fn observe(&mut self, buf: &[u8]) {
        let mut i = 0usize;
        while i < buf.len() {
            if buf.len() - i >= 8 && self.validator.state == Pending::Start {
                let w = u64::from_le_bytes(buf[i..i + 8].try_into().unwrap());
                if w & 0x8080_8080_8080_8080 == 0 && !has_nul(w) {
                    self.nul.advance(8);
                    i += 8;
                    continue;
                }
            }
            let b = buf[i];
            self.nul.observe_byte(b);
            self.seen.observe(b);
            self.validator.step(b);
            i += 1;
        }
    }
}

/// Whether the 64-bit word contains a NUL byte (classic zero-byte
/// test; the caller already knows every byte is ASCII).
#[inline]
fn has_nul(w: u64) -> bool {
    w.wrapping_sub(0x0101_0101_0101_0101) & !w & 0x8080_8080_8080_8080 != 0
}

// ------------------------------------------------------------ tie-breaks --

/// The byte positions that decide ISO-8859-1 vs ISO-8859-15.
///
/// In ISO-8859-1 these carry ¤ ¦ ¨ ´ ¸ — characters that are rare in
/// running prose; ISO-8859-15 replaced them with € Š š Ž ž, which are
/// common in modern European text. A sample containing any of these
/// bytes is far more likely the ISO-8859-15 reading.
///
/// The three *fraction* positions (0xBC ¼, 0xBD ½, 0xBE ¾) where the
/// charsets also differ are deliberately excluded: fractions are
/// common in ISO-8859-1 prose ("cirka ¾ inn i" — corpus file
/// `no/iso-8859-1.txt`), so their presence is not decisive evidence
/// for ISO-8859-15. A differentiator must be rare in the ISO-8859-1
/// reading to count. The language models cannot express any of this:
/// in both charsets' order maps the differing bytes collapse into the
/// same model class, so the two probers score identically on real
/// data and the winner is prober order, not evidence.
const ISO_8859_15_DIFFERENTIATORS: &[u8] = &[0xA4, 0xA6, 0xA8, 0xB4, 0xB8];

/// The windows-1252 C1 area: bytes ISO-8859-1/15 leave undefined and
/// windows-1252 defines as typographic characters. Their presence is
/// definitive windows-1252 evidence. (Five positions are undefined in
/// windows-1252 too, so they are excluded.)
const WINDOWS_1252_C1_AREA: &[u8] = &[
    0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x8C, 0x8E, 0x91, 0x92, 0x93,
    0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0x9B, 0x9C, 0x9E, 0x9F,
];

/// Cyrillic language evidence: bytes whose *letters* belong to one
/// language's alphabet and no other, per charset. Derived from the
/// actual charset definitions (each byte value verified against the
/// standard tables).
///
/// (charset name, language, byte values that only that language's
/// text contains in this charset)
const LANG_HINTS: &[(&str, &str, &[u8])] = &[
    // windows-1251: і (0xB3) is Ukrainian and Belarusian; ї (0xBF),
    // є (0xBA) and ґ (0xB4) are Ukrainian; ў (0xA2) is Belarusian;
    // ќ (0x9D) and ѓ (0x83) are Macedonian. Russian, Bulgarian and
    // Serbian use none of these.
    ("WINDOWS-1251", "uk", &[0xBF, 0xBA, 0xB4, 0xB3]),
    ("WINDOWS-1251", "be", &[0xA2, 0xB3]),
    ("WINDOWS-1251", "mk", &[0x9D, 0x83]),
    // ISO-8859-5: ў (0xFE) Belarusian, і (0xF6) Belarusian,
    // ќ (0xFC) and ѓ (0xF3) Macedonian.
    ("ISO-8859-5", "be", &[0xFE, 0xF6]),
    ("ISO-8859-5", "mk", &[0xFC, 0xF3]),
    // IBM855: ќ (0x96) and ѓ (0x82) Macedonian.
    ("IBM855", "mk", &[0x96, 0x82]),
];

/// Apply the Modern-mode byte-evidence tie-breaks to the collected
/// statistical candidates, then re-sort.
///
/// Each rule nudges confidences by a small multiplier — they are
/// ranking adjustments within the statistical family, not new
/// certainty — and only fires when the byte evidence exists *and* the
/// competitors are actually present in the candidate list, so a rule
/// can never promote an encoding the statistical core rejected.
/// Equal-confidence order is preserved (stable sort keeps the
/// prober-slot order the compat ranking would have chosen).
pub(crate) fn apply_tie_breaks(candidates: &mut [Candidate], seen: &SeenBytes) {
    let has = |candidates: &[Candidate], name: &str| candidates.iter().any(|c| c.encoding == name);
    let has_15 = has(candidates, "ISO-8859-15");
    let has_1 = has(candidates, "ISO-8859-1");
    let has_1252 = has(candidates, "WINDOWS-1252");

    // ISO-8859-15 vs ISO-8859-1: the eight differing positions.
    if seen.saw_any(ISO_8859_15_DIFFERENTIATORS) && has_15 && has_1 {
        for c in candidates.iter_mut() {
            if c.encoding == "ISO-8859-15" {
                c.confidence = (c.confidence * 1.05).min(1.0);
            } else if c.encoding == "ISO-8859-1" {
                c.confidence *= 0.95;
            }
        }
    }

    // windows-1252 vs the ISO Latin-1 family: C1-area bytes exist only
    // in windows-1252.
    if seen.saw_any(WINDOWS_1252_C1_AREA) && has_1252 && (has_1 || has_15) {
        for c in candidates.iter_mut() {
            if c.encoding == "WINDOWS-1252" {
                c.confidence = (c.confidence * 1.05).min(1.0);
            } else if c.encoding == "ISO-8859-1" || c.encoding == "ISO-8859-15" {
                c.confidence *= 0.95;
            }
        }
    }

    // Cyrillic language evidence, per charset. Allocation-free since
    // the Phase-6 instalment: the languages and the fired hints are
    // collected into fixed stack arrays (bounded by LANG_HINTS and the
    // possible language count), never heap `Vec`s.
    const MAX_LANGS: usize = 8;
    let mut charsets: [&str; MAX_LANGS] = [""; MAX_LANGS];
    let mut n_charsets = 0;
    for (cs, _, _) in LANG_HINTS {
        if !charsets[..n_charsets].contains(cs) {
            charsets[n_charsets] = cs;
            n_charsets += 1;
        }
    }
    for &cs in charsets[..n_charsets].iter() {
        let mut in_charset: [&str; MAX_LANGS] = [""; MAX_LANGS];
        let mut n_langs = 0;
        for c in candidates.iter().filter(|c| c.encoding == cs) {
            if let Some(l) = c.language
                && !in_charset[..n_langs].contains(&l)
            {
                in_charset[n_langs] = l;
                n_langs += 1;
            }
        }
        // Nothing to disambiguate with a single language present.
        if n_langs < 2 {
            continue;
        }
        let mut fired: [&str; MAX_LANGS] = [""; MAX_LANGS];
        let mut n_fired = 0;
        for (hcs, lang, bytes) in LANG_HINTS {
            if *hcs == cs && seen.saw_any(bytes) && !fired[..n_fired].contains(lang) {
                fired[n_fired] = lang;
                n_fired += 1;
            }
        }
        if n_fired == 0 {
            continue;
        }
        for c in candidates.iter_mut() {
            if c.encoding != cs {
                continue;
            }
            let hinted = c.language.is_some_and(|l| fired[..n_fired].contains(&l));
            if hinted {
                c.confidence = (c.confidence * 1.06).min(1.0);
            } else {
                // A sibling language's letters appeared; this language
                // (hinted-but-unfired, or hint-less like ru/bg/sr) is
                // the less likely reading.
                c.confidence *= 0.94;
            }
        }
    }

    // Keep the descending-confidence contract; stable so equal scores
    // preserve the prober-slot (compat) order.
    candidates.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap());
}

#[cfg(test)]
mod tests {
    use super::*;
    // The std prelude items these unit tests name (the library itself
    // is `no_std` without the `std` feature; the test profile links
    // `std` back in for exactly these paths).
    use std::vec::Vec;

    fn valid(bytes: &[u8], sequences: u32) {
        let mut v = Utf8Validator::new();
        v.feed(bytes);
        assert!(v.is_valid(), "expected valid: {bytes:?}");
        assert_eq!(v.sequences(), sequences, "sequence count {bytes:?}");
    }

    fn invalid(bytes: &[u8]) {
        let mut v = Utf8Validator::new();
        v.feed(bytes);
        assert!(!v.is_valid(), "expected invalid: {bytes:?}");
    }

    #[test]
    fn utf8_validator_strict_rules() {
        // Plain ASCII and NULs are valid, no sequences.
        valid(b"hello\0world", 0);
        // Each class of well-formed sequence.
        valid(b"a\xC2\x80b", 1);
        valid(b"a\xE0\xA0\x80b", 1); // U+0800, minimal 3-byte
        valid(b"a\xEF\xBF\xBFb", 1); // U+FFFF (non-character, but legal)
        valid(b"a\xF0\x90\x80\x80b", 1); // U+10000, minimal 4-byte
        valid(b"a\xF4\x8F\xBF\xBFb", 1); // U+10FFFF, maximal
        valid(&[0xF4, 0x8F, 0xBF, 0xBF, 0xF0, 0x90, 0x80, 0x80], 2);
        // Overlong forms.
        invalid(&[0xC0, 0x80]); // U+0000 overlong
        invalid(&[0xC1, 0xBF]);
        invalid(&[0xE0, 0x80, 0x80]); // overlong 3-byte
        invalid(&[0xF0, 0x80, 0x80, 0x80]); // overlong 4-byte
        // Surrogates.
        invalid(&[0xED, 0xA0, 0x80]); // U+D800
        invalid(&[0xED, 0xBF, 0xBF]); // U+DFFF
        // Beyond U+10FFFF.
        invalid(&[0xF4, 0x90, 0x80, 0x80]);
        invalid(&[0xF5, 0x80, 0x80, 0x80]);
        // Stray continuation / truncated sequences.
        invalid(b"\x80");
        invalid(b"\xBF");
        invalid(&[0xC2]); // lead at end of input
        invalid(&[0xE0, 0xA0]); // incomplete 3-byte
        invalid(&[0xE0, 0x9F, 0x80]); // E0 with 0x9F continuation (overlong)
        invalid(&[0xED, 0xA0]); // ED with out-of-range continuation
        invalid(&[0xF0, 0x8F, 0x80, 0x80]); // F0 with 0x8F (overlong)
        invalid(&[0xF4, 0x90, 0x80]); // F4 with 0x90 continuation
    }

    #[test]
    fn utf8_validator_chunking_invariance() {
        let sample = "ab€cdé——🚀z".as_bytes().to_vec();
        let mut whole = Utf8Validator::new();
        whole.feed(&sample);
        for chunk in [1usize, 2, 3, 5, 7, 4096] {
            let mut v = Utf8Validator::new();
            for c in sample.chunks(chunk) {
                v.feed(c);
            }
            assert_eq!(v.is_valid(), whole.is_valid(), "chunk {chunk}");
            assert_eq!(v.sequences(), whole.sequences(), "chunk {chunk}");
        }
        assert_eq!(whole.sequences(), 5);
        // A sequence split across feeds is still one sequence.
        let mut v = Utf8Validator::new();
        v.feed(&[0xE2, 0x82]);
        v.feed(&[0xAC]);
        assert!(v.is_valid());
        assert_eq!(v.sequences(), 1);
    }

    fn parity(bytes: &[u8]) -> NulParity {
        let mut n = NulParity::new();
        for &b in bytes {
            n.observe_byte(b);
        }
        n
    }

    #[test]
    fn nul_parity_utf16_patterns() {
        // "Hello" in UTF-16LE: NULs on odd offsets.
        let le: Vec<u8> = b"Hello".iter().flat_map(|&c| [c, 0]).collect();
        let (enc, conf) = parity(&le).classify().expect("LE pattern");
        assert_eq!(enc, crate::Encoding::Utf16);
        assert!(conf > 0.85 && conf < 0.99, "conf {conf}");
        // BE mirrors it.
        let be: Vec<u8> = b"Hello".iter().flat_map(|&c| [0, c]).collect();
        assert_eq!(parity(&be).classify().unwrap().0, crate::Encoding::Utf16);
        // Plain ASCII text does not fire.
        assert!(parity(b"Hello world").classify().is_none());
        // A NUL-delimited list with mixed token lengths (find -print0
        // style) has no single parity and does not fire.
        let print0 = b"alpha\0beta\0gamma\0delta\0epsilon\0";
        assert!(parity(print0).classify().is_none());
        // Tokens that put NULs on *all four* offset residues (NUL every
        // third byte) support no parity claim; the heuristic stays
        // silent rather than guessing — an honest None, not a misfire.
        let spread = b"ab\0cd\0ef\0gh\0";
        assert!(parity(spread).classify().is_none());
        // Fewer than four NULs never fire.
        assert!(parity(b"a\0b\0").classify().is_none());
    }

    #[test]
    fn nul_parity_utf32_patterns() {
        // "Hi" in UTF-32LE: residues 1,2,3 carry NULs, 0 does not.
        let le: Vec<u8> = b"Hi".iter().flat_map(|&c| [c, 0, 0, 0]).collect();
        let (enc, conf) = parity(&le).classify().expect("UTF-32LE pattern");
        assert_eq!(enc, crate::Encoding::Utf32);
        assert!(conf > 0.85 && conf < 0.99, "conf {conf}");
        let be: Vec<u8> = b"Hi".iter().flat_map(|&c| [0, 0, 0, c]).collect();
        assert_eq!(parity(&be).classify().unwrap().0, crate::Encoding::Utf32);
        // UTF-16LE ASCII must classify as UTF-16, not UTF-32 (four
        // code units put it over the four-NUL gate).
        let le16: Vec<u8> = b"Hi!!".iter().flat_map(|&c| [c, 0]).collect();
        assert_eq!(parity(&le16).classify().unwrap().0, crate::Encoding::Utf16);
        // All-NUL input (padding) fits no pattern.
        assert!(parity(&[0u8; 16]).classify().is_none());
    }

    #[test]
    fn modern_state_fused_observe() {
        // The fused scanner agrees with the individual trackers on a
        // mixed buffer, including a mid-word invalidation.
        let mut m = ModernState::new();
        m.observe(b"hello \xC3\xA9 no");
        assert!(m.validator().is_valid());
        assert_eq!(m.validator().sequences(), 1);
        m.observe(&[0x80]);
        assert!(!m.validator().is_valid());
        assert!(m.seen().saw(0x80));
        // The NUL tracker still observes after validator death (four
        // NULs clear the minimum-evidence gate).
        m.observe(b"a\0b\0c\0d\0");
        assert!(m.nul().classify().is_some());
    }

    #[test]
    fn tie_break_latin_rules() {
        // ISO-8859-15 differentiator present with both charsets in
        // the list: 15 promoted over 1.
        let mut cands = vec![
            Candidate {
                encoding: "ISO-8859-1",
                language: Some("es"),
                confidence: 0.80,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "ISO-8859-15",
                language: Some("es"),
                confidence: 0.80,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "WINDOWS-1252",
                language: Some("es"),
                confidence: 0.80,
                method: Method::Statistical,
            },
        ];
        // 0xBC/0xBD/0xBE (fractions) are deliberately not differentiators —
        // see the set's documentation.
        let mut seen = SeenBytes::new();
        seen.observe(0xA4); // € in ISO-8859-15
        apply_tie_breaks(&mut cands, &seen);
        assert_eq!(cands[0].encoding, "ISO-8859-15");
        assert!((cands[0].confidence - 0.84).abs() < 1e-4);
        assert_eq!(cands[1].encoding, "WINDOWS-1252");
        assert!((cands[1].confidence - 0.80).abs() < 1e-6);

        // No differentiator byte: nothing fires, order preserved.
        let mut cands2 = vec![
            Candidate {
                encoding: "ISO-8859-15",
                language: Some("da"),
                confidence: 0.86,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "ISO-8859-1",
                language: Some("da"),
                confidence: 0.86,
                method: Method::Statistical,
            },
        ];
        apply_tie_breaks(&mut cands2, &SeenBytes::new());
        assert_eq!(cands2[0].encoding, "ISO-8859-15");

        // C1-area byte present with 1252 and ISO both in the list:
        // windows-1252 is definitive.
        let mut cands3 = vec![
            Candidate {
                encoding: "ISO-8859-1",
                language: Some("de"),
                confidence: 0.80,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "WINDOWS-1252",
                language: Some("de"),
                confidence: 0.79,
                method: Method::Statistical,
            },
        ];
        let mut seen3 = SeenBytes::new();
        seen3.observe(0x92); // right single quote, 1252-only
        apply_tie_breaks(&mut cands3, &seen3);
        assert_eq!(cands3[0].encoding, "WINDOWS-1252");

        // A fraction byte (¾ = 0xBE) is NOT differentiator evidence —
        // fractions are common in ISO-8859-1 prose (corpus
        // `no/iso-8859-1.txt`), so the rule must not fire and the
        // compat ordering is preserved.
        let mut cands4 = vec![
            Candidate {
                encoding: "ISO-8859-1",
                language: Some("no"),
                confidence: 0.80,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "ISO-8859-15",
                language: Some("no"),
                confidence: 0.79,
                method: Method::Statistical,
            },
        ];
        let mut seen4 = SeenBytes::new();
        seen4.observe(0xBE); // ¾ — legitimate ISO-8859-1 usage
        apply_tie_breaks(&mut cands4, &seen4);
        assert_eq!(cands4[0].encoding, "ISO-8859-1");
        assert!((cands4[0].confidence - 0.80).abs() < 1e-6);
    }

    #[test]
    fn tie_break_cyrillic_language() {
        // windows-1251 candidates for ru/uk/be; ї present: uk wins.
        let mut cands = vec![
            Candidate {
                encoding: "WINDOWS-1251",
                language: Some("ru"),
                confidence: 0.80,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "WINDOWS-1251",
                language: Some("uk"),
                confidence: 0.78,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "WINDOWS-1251",
                language: Some("be"),
                confidence: 0.77,
                method: Method::Statistical,
            },
            Candidate {
                encoding: "UTF-8",
                language: Some("ru"),
                confidence: 0.60,
                method: Method::Statistical,
            },
        ];
        let mut seen = SeenBytes::new();
        seen.observe(0xBF); // ї
        apply_tie_breaks(&mut cands, &seen);
        assert_eq!(cands[0].encoding, "WINDOWS-1251");
        assert_eq!(cands[0].language, Some("uk"));
        // Non-Cyrillic candidates untouched.
        assert!(
            (cands
                .iter()
                .find(|c| c.encoding == "UTF-8")
                .unwrap()
                .confidence
                - 0.60)
                .abs()
                < 1e-6
        );

        // Single language present: no gate, nothing changes.
        let mut cands2 = vec![Candidate {
            encoding: "WINDOWS-1251",
            language: Some("ru"),
            confidence: 0.80,
            method: Method::Statistical,
        }];
        apply_tie_breaks(&mut cands2, &seen);
        assert!((cands2[0].confidence - 0.80).abs() < 1e-6);
    }
}
