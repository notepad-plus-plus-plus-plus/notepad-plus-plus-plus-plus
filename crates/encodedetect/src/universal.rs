//! The universal detector orchestration (port of `nsUniversalDetector`):
//! BOM shortcut, input-state classification, prober lifecycle and the
//! `DataEnd` decision. Modern mode layers the Unicode-stage correctness
//! decisions on top of the same core.

use crate::candbuf::FixedBuf;
use crate::encoding::{Encoding, N_ENCODINGS};
use crate::esc::EscCharsetProber;
use crate::mbcs::MbcsGroupProber;
use crate::modern::MIN_UTF8_SEQUENCES;
use crate::modern::{Method, ModernState};
use crate::prober::Candidate;
use crate::prober::ProbingState;
use crate::sbcs::SbcsGroupProber;
use alloc::boxed::Box;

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
/// (`NS_FILTER_ALL`, Latin-1 prober disabled, as in `uchardet_new`),
/// optionally running the Modern-mode Unicode stages (`modern: Some`).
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
    /// Provenance of the shortcut result: `Bom` when a byte-order mark
    /// matched, `Statistical` when the escape prober decided.
    shortcut_method: Method,
    /// Whether the BOM-less UTF-16/32 heuristic may answer (Modern
    /// mode only; configuration, so it survives resets like language
    /// weights).
    bomless_utf16_32: bool,
    /// Which encodings may run and answer, indexed by the `Encoding`
    /// discriminant. All allowed by default — compat mode and an
    /// unhinted Modern detector never narrow it, so their behaviour
    /// is exactly today's. Modern hints narrow it at construction;
    /// denied encodings' probers are skipped and their answers
    /// (BOM, validation, statistics alike) are suppressed. This is
    /// configuration: it survives resets.
    allowed: [bool; N_ENCODINGS],
    /// Region encoding priors (Modern-mode ranking multipliers),
    /// static profile data. Empty for compat/unhinted detectors.
    encoding_weights: &'static [(Encoding, f32)],
    /// Whether the Phase-4 breadth models run: the KOI8-U, mac-roman,
    /// windows-874 and ISO-8859-14 single-byte models and the eight new
    /// Unicode language models. Modern mode always runs them; compat
    /// mode runs them only in `full-breadth` feature builds, keeping
    /// the default compat pipeline bit-exact with the reference.
    /// Configuration, not state: it survives resets.
    full_breadth: bool,
    /// Modern-mode state (`None` = compat mode, bit-exact reference
    /// behaviour only).
    modern: Option<ModernState>,
    mbcs_group: Option<MbcsGroupProber>,
    sbcs_group: Option<SbcsGroupProber>,
    esc_prober: Option<EscCharsetProber>,
    /// The reusable fixed-capacity output buffer: lazily boxed at the
    /// first `data_end`, reused by every later detection cycle (the
    /// Phase-6 allocation-free finish). Cleared to zero candidates on
    /// `reset`.
    out_buf: Option<Box<FixedBuf<Candidate>>>,
}

/// The internal candidate used to fill the reusable buffer.
const EMPTY_CANDIDATE: Candidate = Candidate {
    encoding: "",
    language: None,
    confidence: 0.0,
    method: crate::modern::Method::Statistical,
};

/// Applies the region encoding priors to the statistical ranking:
/// each candidate whose encoding the profile names gets its
/// confidence multiplied, then the descending-confidence contract is
/// restored. Multipliers are mild by design (a prior tilts a close
/// ranking; it must not manufacture certainty).
///
/// Priors apply to the statistical decision path only — the
/// provenance-certain answers (BOM, validated UTF-8) outrank and are
/// not multiplied.
fn apply_encoding_priors(encoding_weights: &'static [(Encoding, f32)], out: &mut [Candidate]) {
    if encoding_weights.is_empty() {
        return;
    }
    for c in out.iter_mut() {
        if let Some(w) = encoding_weights
            .iter()
            .find(|(e, _)| e.name() == c.encoding)
            .map(|(_, w)| *w)
        {
            c.confidence = (c.confidence * w).min(1.0);
        }
    }
    out.sort_by(|a, b| b.confidence.partial_cmp(&a.confidence).unwrap());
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
            shortcut_method: Method::Statistical,
            bomless_utf16_32: false,
            allowed: [true; N_ENCODINGS],
            encoding_weights: &[],
            full_breadth: cfg!(feature = "full-breadth"),
            modern: None,
            mbcs_group: None,
            sbcs_group: None,
            esc_prober: None,
            out_buf: None,
        }
    }

    /// A detector with the Modern-mode Unicode stages armed.
    pub(crate) fn modern() -> Self {
        let mut d = UniversalDetector::new();
        d.modern = Some(ModernState::new());
        // Modern mode is not bit-exact-pinned: the Phase-4 breadth
        // models always run there, feature or not.
        d.full_breadth = true;
        d
    }

    /// Installs the hint configuration: the prober filter mask and
    /// the region encoding priors. Configuration, not state — it
    /// survives resets and must be applied before the first feed
    /// (the constructor path guarantees that).
    pub(crate) fn apply_hint_filter(
        &mut self,
        allowed: &[bool; N_ENCODINGS],
        encoding_weights: &'static [(Encoding, f32)],
    ) {
        self.allowed = *allowed;
        self.encoding_weights = encoding_weights;
    }

    /// Whether the mask lets `encoding` run/answer.
    #[inline]
    fn allows(&self, encoding: Encoding) -> bool {
        self.allowed[encoding as usize]
    }

    /// Enable or disable the BOM-less UTF-16/32 heuristic (Modern mode
    /// only; a compat detector ignores it). Configuration, not state:
    /// the flag survives resets.
    pub(crate) fn set_bomless_utf16_32(&mut self, enabled: bool) {
        self.bomless_utf16_32 = enabled;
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
        self.shortcut_method = Method::Statistical;
        if let Some(m) = self.modern.as_mut() {
            m.reset();
        }
        if let Some(p) = self.esc_prober.as_mut() {
            p.reset();
        }
        if let Some(p) = self.mbcs_group.as_mut() {
            p.reset();
        }
        if let Some(b) = self.out_buf.as_mut() {
            b.clear();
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
        // The Modern trackers see every fed byte — even after the
        // compat pipeline has decided (`done`): they are whole-input
        // trackers whose decision comes at `data_end`, and a
        // statistical shortcut firing mid-stream must not blind them
        // (with chunked feeds the reference pipeline routinely stops
        // early; the validation stage still has to see the tail).
        // Compat detectors have no Modern state: for them this is a
        // no-op and the reference's feed-after-done behaviour below
        // is untouched.
        if let Some(m) = self.modern.as_mut() {
            m.observe(buf);
        }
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
                let mask = self.allowed;
                let prober = self
                    .esc_prober
                    .get_or_insert_with(|| EscCharsetProber::new_filtered(&mask));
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
    /// the group probers (idempotent, exactly like the original). The
    /// groups are constructed with the hint filter mask: denied
    /// encodings' probers never run (with the default all-true mask
    /// the construction is exactly the unhinted one).
    fn enter_high_byte(&mut self) {
        self.input_state = InputState::HighByte;
        // Upstream frees the escape prober here; we keep the
        // allocation and reset it, so a detector that cycles between
        // escape-containing and high-byte workloads never reallocates
        // (the Phase-6 allocation-free steady state). The prober is
        // not consulted in HighByte state, and the reset restores the
        // construction state for a possible later escape sequence.
        if let Some(p) = self.esc_prober.as_mut() {
            p.reset();
        }
        if self.mbcs_group.is_none() {
            let mask = self.allowed;
            self.mbcs_group = Some(MbcsGroupProber::new_filtered(&mask, self.full_breadth));
        }
        if self.sbcs_group.is_none() {
            let mask = self.allowed;
            self.sbcs_group = Some(SbcsGroupProber::new_filtered(&mask, self.full_breadth));
        }
        // The generic Latin-1 prober stays disabled, exactly like
        // upstream.
    }

    /// End-of-input notification. Fills the reusable fixed-capacity
    /// output buffer; the caller drains it through
    /// [`candidate_at`](Self::candidate_at) /
    /// [`n_candidates`](Self::n_candidates) and clears it with
    /// [`clear_candidates`](Self::clear_candidates) when done (the
    /// Phase-6 allocation-free finish: the boxed buffer is allocated
    /// once, at the first detection, and reused by every later cycle).
    pub(crate) fn data_end(&mut self) {
        self.out_clear();
        if !self.got_data {
            // No data at all: report nothing (callers sometimes call
            // DataEnd before any data has been sent).
            return;
        }
        if self.modern.is_some() {
            self.modern_data_end();
        } else {
            self.compat_data_end();
        }
    }

    /// The number of candidates in the output buffer.
    pub(crate) fn n_candidates(&self) -> usize {
        self.out_buf.as_ref().map_or(0, |b| b.len())
    }

    /// Copies the candidate at `index` (the internal candidate is
    /// `Copy`) out of the output buffer.
    pub(crate) fn candidate_at(&self, index: usize) -> Candidate {
        self.out_buf
            .as_ref()
            .map(|b| b.at(index))
            .unwrap_or(EMPTY_CANDIDATE)
    }

    /// Clears the output buffer (the boxed storage is retained).
    pub(crate) fn clear_candidates(&mut self) {
        if let Some(b) = self.out_buf.as_mut() {
            b.clear();
        }
    }

    fn out(&mut self) -> &mut FixedBuf<Candidate> {
        self.out_buf
            .get_or_insert_with(|| Box::new(FixedBuf::filled(EMPTY_CANDIDATE)))
    }

    fn out_clear(&mut self) {
        if let Some(b) = self.out_buf.as_mut() {
            b.clear();
        }
    }

    /// The Modern-mode decision tree, in order:
    ///
    /// 1. a BOM or escape-prover shortcut set while feeding (BOM hits
    ///    report [`Method::Bom`]);
    /// 2. the opt-in BOM-less UTF-16/32 NUL-parity heuristic
    ///    ([`Method::Heuristic`], below the BOM's certainty by
    ///    construction);
    /// 3. the ASCII-state answers (the NBSP → ISO-8859-1 quirk kept
    ///    for continuity, labelled [`Method::Heuristic`]; pure 7-bit
    ///    input → ASCII, [`Method::ValidatedUtf8`]);
    /// 4. whole-input strict UTF-8 with at least
    ///    [`MIN_UTF8_SEQUENCES`] non-ASCII sequences → `UTF-8`
    ///    outright ([`Method::ValidatedUtf8`]), with the statistical
    ///    candidates kept below for their language information (the
    ///    best UTF-8 language is adopted onto the validated answer
    ///    so language answers survive the stage);
    /// 5. the statistical ranking — richer than compat (the single-
    ///    byte group's top entries, not just its winner) — with the
    ///    byte-evidence tie-breaks, the hint encoding priors and the
    ///    answer-level filter applied.
    ///
    /// The hint filter gates the shortcut answers too (steps 1–4
    /// only fire for encodings the mask allows; with the default
    /// all-true mask every gate is open and the unhinted behaviour
    /// is exactly the above).
    ///
    /// An input that validates as UTF-8 with too little evidence
    /// (fewer than [`MIN_UTF8_SEQUENCES`] sequences) deliberately
    /// falls through to the statistical ranking instead of guessing.
    fn modern_data_end(&mut self) {
        // 1. BOM / escape shortcut, provenance already recorded.
        // (check_bom and the escape machines already consulted the
        // mask when they fired; this branch is unreachable for a
        // denied encoding.)
        if let Some(cs) = self.shortcut_charset {
            self.done = true;
            let (lang, conf, method) = (
                self.shortcut_language,
                self.shortcut_confidence,
                self.shortcut_method,
            );
            self.out().push(Candidate {
                encoding: cs,
                language: lang,
                confidence: conf,
                method,
            });
            return;
        }

        // 2. BOM-less UTF-16/32 heuristic (opt-in), when its answer
        // is allowed.
        if self.bomless_utf16_32
            && let Some((encoding, confidence)) = self
                .modern
                .as_ref()
                .and_then(|m| m.nul().classify())
                .filter(|(encoding, _)| self.allows(*encoding))
        {
            self.done = true;
            let name = encoding.name();
            self.out().push(Candidate {
                encoding: name,
                language: None,
                confidence,
                method: Method::Heuristic,
            });
            return;
        }

        // 3. ASCII-state answers (the compat state-based shortcuts,
        // honestly labelled), when allowed. NBSP with ISO-8859-1
        // denied does not fall back to ASCII — the NBSP byte is
        // Latin-1 evidence, and reporting 7-bit ASCII over it would
        // be dishonest; the detector then reports nothing.
        if self.input_state != InputState::HighByte {
            if self.nbsp_found {
                if self.allows(Encoding::Iso8859_1) {
                    self.done = true;
                    self.out().push(Candidate {
                        encoding: "ISO-8859-1",
                        language: None,
                        confidence: 0.99,
                        method: Method::Heuristic,
                    });
                    return;
                }
            } else if self.allows(Encoding::Ascii) {
                // Pure 7-bit input validates as ASCII; input with
                // escape sequences the escape probers rejected falls
                // back to ASCII as a default, not a validation.
                self.done = true;
                let method = if self.input_state == InputState::PureAscii {
                    Method::ValidatedUtf8
                } else {
                    Method::Heuristic
                };
                self.out().push(Candidate {
                    encoding: "ASCII",
                    language: None,
                    confidence: 0.99,
                    method,
                });
                return;
            }
        }

        // 4. Whole-input strict UTF-8 with enough non-ASCII evidence
        // (and allowed by the mask).
        let validated = self.allows(Encoding::Utf8)
            && self.modern.as_ref().is_some_and(|m| {
                m.validator().is_valid() && m.validator().sequences() >= MIN_UTF8_SEQUENCES
            });
        if validated {
            self.done = true;
            // The validated answer occupies slot 0; the statistical
            // candidates follow. The buffer is taken out of `self`
            // for the post-processing passes so the group probers,
            // the tie-break tables and the priors can be consulted
            // without borrow conflicts, then put back.
            self.out().push(Candidate {
                encoding: "UTF-8",
                language: None,
                confidence: 0.99,
                method: Method::ValidatedUtf8,
            });
            self.group_candidates_into(true);
            let mut buf = self.take_out();
            // The below-list obeys the mask (denied encodings are
            // never reported, even as alternatives) — applied to the
            // statistics region only, the validated answer stays.
            let allowed = self.allowed;
            buf.retain_from(1, |c| {
                Encoding::from_name(c.encoding).is_some_and(|e| allowed[e as usize])
            });
            // Adopt the best UTF-8 language onto the validated answer
            // (the statistical UTF-8 probers keep their own candidate
            // below; the collector's dedup merges the pair).
            let best_lang = buf.as_slice()[1..]
                .iter()
                .filter(|c| c.encoding == "UTF-8" && c.language.is_some())
                .max_by(|a, b| a.confidence.partial_cmp(&b.confidence).unwrap())
                .and_then(|c| c.language);
            buf.as_mut_slice()[0].language = best_lang;
            self.put_back(buf);
            return;
        }

        // 5. Statistical ranking + byte-evidence tie-breaks + the
        // hint encoding priors + the answer-level filter.
        self.group_candidates_into(true);
        let mut buf = self.take_out();
        if let Some(m) = self.modern.as_ref() {
            crate::modern::apply_tie_breaks(buf.as_mut_slice(), m.seen());
        }
        let encoding_weights = self.encoding_weights;
        apply_encoding_priors(encoding_weights, buf.as_mut_slice());
        let allowed = self.allowed;
        buf.retain(|c| Encoding::from_name(c.encoding).is_some_and(|e| allowed[e as usize]));
        self.put_back(buf);
    }

    /// Takes the output buffer out of `self` for a processing pass
    /// (allocating it on first use).
    fn take_out(&mut self) -> Box<FixedBuf<Candidate>> {
        self.out_buf
            .take()
            .unwrap_or_else(|| Box::new(FixedBuf::filled(EMPTY_CANDIDATE)))
    }

    /// Puts the output buffer back after a processing pass.
    fn put_back(&mut self, buf: Box<FixedBuf<Candidate>>) {
        self.out_buf = Some(buf);
    }

    /// The group-prober candidate collection shared by both modes:
    /// MBCS group candidates first, then the single-byte group's.
    /// Compat mode takes the SBCS group's single winner; Modern mode
    /// its top entries.
    /// The group-prober candidate collection shared by both modes:
    /// MBCS group candidates first, then the single-byte group's.
    /// Compat mode takes the SBCS group's single winner; Modern mode
    /// its top entries. The output buffer is taken out of `self` so
    /// the group probers can fill it without borrow conflicts.
    fn group_candidates_into(&mut self, modern_sbcs: bool) {
        let mut buf = self.take_out();
        if let Some(p) = self.mbcs_group.as_mut() {
            p.candidates_into(&mut buf);
        }
        if let Some(p) = self.sbcs_group.as_mut() {
            if modern_sbcs {
                p.candidates_modern_into(&mut buf);
            } else {
                let c = p.candidate();
                if c.confidence > MINIMUM_THRESHOLD {
                    buf.push(c);
                }
            }
        }
        self.put_back(buf);
    }

    /// The compat `DataEnd`: the reference decision tree, byte for byte.
    fn compat_data_end(&mut self) {
        if self.shortcut_charset.is_none() {
            match self.input_state {
                InputState::EscAscii | InputState::PureAscii => {
                    if self.nbsp_found {
                        // ASCII + NBSP is a good ISO-8859-1 candidate.
                        self.shortcut_charset = Some("ISO-8859-1");
                        self.shortcut_method = Method::Heuristic;
                    } else {
                        // ASCII with ESC or "~{" is still ASCII until
                        // proven otherwise.
                        self.shortcut_charset = Some("ASCII");
                        self.shortcut_method = if self.input_state == InputState::PureAscii {
                            Method::ValidatedUtf8
                        } else {
                            Method::Heuristic
                        };
                    }
                    self.shortcut_confidence = 0.99;
                }
                InputState::HighByte => {}
            }
        }

        if let Some(cs) = self.shortcut_charset {
            self.done = true;
            let (lang, conf, method) = (
                self.shortcut_language,
                self.shortcut_confidence,
                self.shortcut_method,
            );
            self.out().push(Candidate {
                encoding: cs,
                language: lang,
                confidence: conf,
                method,
            });
            return;
        }

        if self.input_state == InputState::HighByte {
            self.group_candidates_into(false);
        }

        // eEscAscii with no detection and no shortcut falls through to
        // nothing here; upstream's second switch has an empty eEscAscii
        // case (the ASCII/ISO-8859-1 shortcut above already covered it).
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
            self.shortcut_method = Method::Statistical;
        }
        self.done = true;
    }

    fn check_bom(&mut self, buf: &[u8]) {
        if buf.len() > 2 {
            match buf[0] {
                0xEF => {
                    if buf[1] == 0xBB && buf[2] == 0xBF && self.allows(Encoding::Utf8) {
                        // EF BB BF: UTF-8 BOM.
                        self.shortcut_charset = Some("UTF-8");
                        self.shortcut_confidence = 0.99;
                        self.shortcut_method = Method::Bom;
                    }
                }
                0xFE => {
                    if buf[1] == 0xFF && self.allows(Encoding::Utf16) {
                        // FE FF: UTF-16, big endian BOM.
                        self.shortcut_charset = Some("UTF-16");
                        self.shortcut_confidence = 0.99;
                        self.shortcut_method = Method::Bom;
                    }
                }
                0xFF => {
                    if buf[1] == 0xFE {
                        if buf.len() > 3 && buf[2] == 0x00 && buf[3] == 0x00 {
                            // FF FE 00 00: UTF-32 (LE). A denied UTF-32
                            // suppresses the shortcut entirely — the
                            // four-byte pattern is UTF-32 evidence and
                            // must not be re-reported as UTF-16.
                            if self.allows(Encoding::Utf32) {
                                self.shortcut_charset = Some("UTF-32");
                                self.shortcut_confidence = 0.99;
                                self.shortcut_method = Method::Bom;
                            }
                        } else if self.allows(Encoding::Utf16) {
                            // FF FE: UTF-16, little endian BOM.
                            self.shortcut_charset = Some("UTF-16");
                            self.shortcut_confidence = 0.99;
                            self.shortcut_method = Method::Bom;
                        }
                    }
                }
                0x00 if buf.len() > 3
                    && buf[1] == 0x00
                    && buf[2] == 0xFE
                    && buf[3] == 0xFF
                    && self.allows(Encoding::Utf32) =>
                {
                    // 00 00 FE FF: UTF-32 (BE).
                    self.shortcut_charset = Some("UTF-32");
                    self.shortcut_confidence = 0.99;
                    self.shortcut_method = Method::Bom;
                }
                _ => {}
            }
        }
    }
}
