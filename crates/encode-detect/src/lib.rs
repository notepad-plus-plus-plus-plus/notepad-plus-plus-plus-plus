//! EncodeDetect — character encoding detection for byte streams.
//!
//! EncodeDetect identifies the character encoding of arbitrary bytes:
//! the Unicode formats, ISO-2022 escape charsets, multi-byte CJK
//! encodings and 39 single-byte legacy charsets across 48+ languages
//! (the four Phase-4 charsets — KOI8-U, mac-roman, windows-874,
//! ISO-8859-14 — and eight more language models ride in Modern mode;
//! compat gains them behind the `full-breadth` feature), with
//! per-candidate confidence and language identification.
//!
//! The engine is safe Rust (`#![forbid(unsafe_code)]`) with zero
//! runtime dependencies. It never panics on any input and is fully
//! deterministic. For native consumers, the crate also builds C
//! libraries with a `textdetect_*` C API — and a compatibility
//! interface that matches the established `uchardet_*` ABI exactly
//! (see `docs/compatibility.md`).
//!
//! # Example
//!
//! ```
//! use encode_detect::{Encoding, detect, detect_encoding, Detector};
//!
//! // One-shot detection: candidates sorted by descending confidence,
//! // with a typed encoding result.
//! let candidates = detect("Утро в маленьком портовом городе".as_bytes());
//! assert_eq!(candidates[0].encoding, Encoding::Utf8);
//! // The compat name string of the typed result is the iconv name:
//! assert_eq!(candidates[0].encoding.name(), "UTF-8");
//! // Short samples can be ambiguous between related languages (here
//! // Ukrainian narrowly beats Russian — exactly like the reference);
//! // longer samples separate them.
//! let long = "Утро в маленьком портовом городе начиналось тихо. \
//!             Рыбаки проверяли сети, чинили лодки и спорили.";
//! assert_eq!(detect_encoding(long.as_bytes()), Some(Encoding::Utf8));
//! let candidates = detect(long.as_bytes());
//! assert_eq!(candidates[0].language, Some("ru"));
//!
//! // Incremental detection with an explicit end of input.
//! let mut d = Detector::new();
//! d.feed(&[0xEF, 0xBB, 0xBF]);
//! d.feed(b"hello");
//! d.finish();
//! assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
//! assert!((d.best().unwrap().confidence - 0.99).abs() < 1e-6);
//!
//! // Pure ASCII is reported as ASCII.
//! assert_eq!(detect_encoding(b"plain text"), Some(Encoding::Ascii));
//!
//! // Labels (WHATWG-style aliases) resolve to typed values:
//! assert_eq!(Encoding::for_label(b"koi8-r"), Some(Encoding::Koi8R));
//! ```
//!
//! # Modern mode
//!
//! The default pipeline is **compat mode**: answers reproduce the
//! reference detector bit-for-bit, guarded by the differential ABI
//! suite. [`Detector::modern`] arms the Modern stages on top of the
//! same statistical core — compat answers are never changed, only
//! better ones added:
//!
//! * strict whole-input UTF-8 validation answers `UTF-8` outright
//!   (with its language from the statistical probers);
//! * byte-evidence tie-breaks for the known ambiguous pairs the
//!   language models provably cannot separate (ISO-8859-1 ↔ -15 ↔
//!   windows-1252, short Cyrillic languages);
//! * richer single-byte candidate lists;
//! * an opt-in BOM-less UTF-16/32 heuristic.
//!
//! Every answer then carries [`Method`] provenance — how it was
//! reached — and [`Candidate::calibrated_confidence`] maps the raw
//! ranking score to an empirical accuracy estimate.
//!
//! ```
//! use encode_detect::{Detector, Encoding, Method};
//!
//! // Valid UTF-8 answers by validation, not statistics:
//! let text = "Рыбаки покинули гавань до рассвета. Лодки везли сети.";
//! let mut d = Detector::modern();
//! d.feed(text.as_bytes());
//! d.finish();
//! let top = d.best().unwrap();
//! assert_eq!(top.encoding, Encoding::Utf8);
//! assert_eq!(top.method, Method::ValidatedUtf8);
//! assert_eq!(top.language, Some("ru"));
//!
//! // BOM-less UTF-16 (opt-in) is a heuristic answer, distinguishable
//! // from a BOM hit by its method:
//! let le: Vec<u8> = b"BOM-less text".iter().flat_map(|&c| [c, 0]).collect();
//! let mut d = Detector::modern();
//! d.set_bomless_utf16_32(true);
//! d.feed(&le);
//! d.finish();
//! let top = d.best().unwrap();
//! assert_eq!(top.encoding, Encoding::Utf16);
//! assert_eq!(top.method, Method::Heuristic);
//! assert!(top.confidence < 0.99);
//! ```
//!
//! # API model
//!
//! * [`Detector::feed`] feeds bytes; empty slices are no-ops.
//! * [`Detector::finish`] finalizes the result (the ASCII /
//!   ISO-8859-1 decision is taken here, not per chunk). For
//!   ordinary text the top answer is stable across chunk
//!   schedules (test-pinned on the corpus ladder); adversarially
//!   mixed escape input can still flip it between schedules —
//!   exactly like the pinned reference, verified bit-exact in
//!   both directions during the Phase 9 fuzz campaign.
//! * [`Detector::candidates`] returns the ranked candidate list;
//!   [`Detector::best`] the top answer. Candidates below the
//!   reporting threshold are not included; empty input reports none.
//! * [`Detector::reset`] makes the detector reusable; language
//!   weights survive a reset.
//! * [`Detector::weigh_language`] and [`Detector::set_default_weight`]
//!   re-rank candidates by language.
//! * [`detect_reader`] performs the same detection over any
//!   [`io::Read`](std::io::Read) source, and [`DetectingReader`] is an
//!   [`io::Read`](std::io::Read) adapter that detects the bytes read
//!   through it.
//!
//! # Encoding results
//!
//! Detection results carry a typed [`Encoding`] value; its
//! [`name`](Encoding::name) is the iconv-compatible string (and the
//! string the 0.1 API returned, quirks included: UTF-16 and UTF-32
//! BOM results do not state endianness, the EUC-KR prober reports
//! `UHC`, Big5 is `BIG5`, Shift-JIS is `SHIFT_JIS`, and BOM-less
//! UTF-16/UTF-32 detection is not attempted beyond the high-byte
//! heuristics — BOM-less UTF-16 Japanese text, for instance,
//! legitimately detects as UTF-8 in compat mode, a documented
//! behaviour EncodeDetect preserves; Modern mode's opt-in heuristic
//! covers the NUL-structured cases).
//! [`Encoding::for_label`] resolves WHATWG-style labels (aliases) to
//! the same typed values.
//!
//! # Guarantees
//!
//! * **Determinism**: the same bytes fed in the same chunks produce
//!   the same candidates, confidences (bit-exact `f32`) and order.
//! * **Thread-safety**: [`Detector`] is `Send` and `Sync` (plain
//!   owned data, no interior mutability); the borrow checker prevents
//!   concurrent mutation, and independent detectors never share
//!   state.
//! * **Panics**: the engine does not panic on any input (fuzz
//!   verified); feeding arbitrary bytes is always safe.
//! * **Memory**: bounded, input-independent state; no per-fed-byte
//!   allocation beyond the prober state.
//!
//! # Provenance
//!
//! The detection engine is original Rust code. The numeric language
//! and frequency tables are ports of third-party generated tables
//! (Mozilla tri-license; see `src/data/README.md` and
//! `THIRD-PARTY-NOTICES.md`). No third-party code is linked or
//! executed at runtime.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

// The engine's only runtime substrate besides `core`: the lazily
// boxed fixed-capacity buffers (and the hints API's `Vec`/`String`).
// Under the default `std` feature these are the prelude's own items;
// without it they resolve through `alloc` — identical types either
// way, so the detection core is one implementation in both builds.
extern crate alloc;

// The test profile links `std` back in: the in-crate unit tests keep
// their `std::` paths (file fixtures) and macros while the library
// under test is still the `no_std` configuration whenever the `std`
// feature is off. Release builds never see this.
#[cfg(test)]
#[macro_use]
extern crate std;

mod calibration;
mod candbuf;
mod chardist;
mod data;
mod encoding;
mod esc;
mod hints;
mod jpcntx;
mod lang_detect;
// Ported for completeness but disabled exactly like the reference
// (upstream commit d6c5c26); not part of the default pipeline.
#[allow(dead_code)]
mod latin1;
mod mbcs;
mod modern;
mod prober;
mod sbcs;
mod sm;
#[cfg(feature = "std")]
mod stream;
mod universal;
mod weights;

use crate::candbuf::FixedBuf;
use crate::weights::WeightStore;
use alloc::{boxed::Box, vec::Vec};
use prober::Candidate as InternalCandidate;
use universal::UniversalDetector;

/// The fill value for lazily created candidate buffers.
const EMPTY_CANDIDATE: Candidate = Candidate {
    encoding: Encoding::Ascii,
    language: None,
    confidence: 0.0,
    method: Method::Statistical,
};

pub use encoding::{Encoding, Family};
pub use hints::{Hints, Iso2022JpPolicy, Region, Utf8Policy};
pub use modern::{Method, Mode};
#[cfg(feature = "std")]
pub use stream::{DetectingReader, detect_reader};

/// The EncodeDetect version this crate was built from
/// (`"0.1.0"`-style semver).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The language codes a detection can ever attach to a
/// [`Candidate`](crate::Candidate) — the 46 model languages plus the
/// CJK names the escape/SM probers carry — sorted. The set is static
/// (a new model extends it; completeness is test-pinned), so ABI v2
/// consumers build their language-string tables from the same list.
pub const LANGUAGE_CODES: &[&str] = weights::KNOWN_LANGUAGES;

/// One detection result: an encoding, an optional language, a
/// confidence in `0.0..=1.0`, and the provenance of how the answer
/// was reached.
///
/// Confidence is a relative score for ranking the candidates of one
/// detection — not a calibrated probability; see
/// [`calibrated_confidence`](Self::calibrated_confidence) for the
/// empirical-accuracy mapping.
///
/// The encoding is the typed [`Encoding`] value; its
/// [`name`](Encoding::name) is the iconv-compatible string (and the
/// string this field carried before 0.2 — `encoding.name()` is the
/// one-line migration).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// The detected encoding (typed; `encoding.name()` gives the
    /// iconv-compatible name string, e.g. `UTF-8`, `KOI8-R`,
    /// `SHIFT_JIS`).
    pub encoding: Encoding,
    /// ISO language code when the encoding implies one (`ru`, `zh`, ...).
    pub language: Option<&'static str>,
    /// Confidence between 0.0 and 1.0 for unweighted rankings.
    /// The language-weighted view multiplies these scores for
    /// ranking, and may legitimately exceed 1.0 (the reference's
    /// weigh semantics, preserved exactly).
    pub confidence: f32,
    /// How this answer was reached (BOM, validation, statistics,
    /// heuristic). Compat-mode answers carry the same provenance
    /// labels; only Modern mode has stages beyond statistics and
    /// shortcuts.
    pub method: Method,
}

impl Candidate {
    /// The iconv-compatible name of this candidate's encoding —
    /// `self.encoding.name()`. Every 0.1-era string comparison
    /// (`candidate.encoding == "UTF-8"`) migrates to either a typed
    /// comparison (`candidate.encoding == Encoding::Utf8`) or this
    /// accessor.
    #[must_use]
    pub fn encoding_name(&self) -> &'static str {
        self.encoding.name()
    }

    /// The calibrated accuracy estimate of this candidate's raw
    /// confidence: the empirical frequency with which a top-1 answer
    /// of that raw score was correct, measured on the labelled corpus
    /// and independent samples (`tests/calibration.rs` re-verifies the
    /// committed curve).
    ///
    /// The mapping is fit on top-1 answers; for lower-ranked candidates
    /// it is an upper-bound estimate. BOM-less UTF-16/32 heuristic
    /// answers have no labelled samples yet — their provenance
    /// ([`Method::Heuristic`]) is the honest signal.
    #[must_use]
    pub fn calibrated_confidence(&self) -> f32 {
        calibration::calibrated(self.confidence)
    }
}

/// An encoding detector. Feed bytes with [`feed`](Detector::feed),
/// finalize with [`finish`](Detector::finish), read the ranked
/// candidates, then [`reset`](Detector::reset) to reuse the detector
/// on new input.
///
/// A `Detector` is a self-contained value with no global state;
/// independent instances can be used concurrently. It is `Send` and
/// `Sync`, so it can be moved to or shared between threads (feeding
/// requires `&mut`, enforced by the borrow checker).
///
/// Instances start with the default configuration: all languages, all
/// probers, no language weights. The default mode is
/// [`Mode::Compat`](Mode::Compat) (the bit-exact reference pipeline);
/// [`modern`](Self::modern) arms the Modern stages.
pub struct Detector {
    inner: UniversalDetector,
    mode: Mode,
    /// The reported candidates of the finished detection, in a
    /// lazily boxed fixed-capacity buffer (the Phase-6
    /// allocation-free finish: allocated at the first detection,
    /// reused by every later cycle).
    candidates: Option<Box<FixedBuf<Candidate>>>,
    /// The weighed ranking view (active only while language weights
    /// are set), in its own lazily boxed fixed-capacity buffer.
    weighed: Option<Box<FixedBuf<Candidate>>>,
    /// The language weights, in the fixed store over the engine's
    /// static language-name table (the `HashMap<String, f32>` of the
    /// pre-0.8 API, allocation-free in the steady state).
    weights: WeightStore,
    default_weight: f32,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl core::fmt::Debug for Detector {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Detector")
            .field("mode", &self.mode)
            .field(
                "n_candidates",
                &self.candidates.as_ref().map_or(0, |b| b.len()),
            )
            .field("default_weight", &self.default_weight)
            .finish()
    }
}

impl Detector {
    /// Creates a new detector in compat mode (the default).
    pub fn new() -> Self {
        Detector {
            inner: UniversalDetector::new(),
            mode: Mode::Compat,
            candidates: None,
            weighed: None,
            weights: WeightStore::new(),
            default_weight: 1.0,
        }
    }

    /// Creates a new detector with the Modern-mode stages armed:
    /// whole-input strict UTF-8 validation, byte-evidence tie-breaks,
    /// richer single-byte candidates and [`Method`] provenance on
    /// every answer. The BOM-less UTF-16/32 heuristic stays opt-in via
    /// [`set_bomless_utf16_32`](Self::set_bomless_utf16_32).
    ///
    /// Compat answers are never changed by Modern mode — the stages
    /// only add better answers where the reference's statistics
    /// provably cannot decide.
    ///
    /// ```
    /// # use encode_detect::{Detector, Encoding, Method};
    /// let mut d = Detector::modern();
    /// // Two non-ASCII sequences (ä, ö) clear the evidence gate:
    /// d.feed("Der Fjord war eng, das Wetter aber schön. Die Fässer rollten.".as_bytes());
    /// d.finish();
    /// let top = d.best().unwrap();
    /// assert_eq!(top.encoding, Encoding::Utf8);
    /// assert_eq!(top.method, Method::ValidatedUtf8);
    /// ```
    pub fn modern() -> Self {
        Detector {
            inner: UniversalDetector::modern(),
            mode: Mode::Modern,
            candidates: None,
            weighed: None,
            weights: WeightStore::new(),
            default_weight: 1.0,
        }
    }

    /// Creates a Modern-mode detector armed with the caller's
    /// [`Hints`]: region/TLD priors, allow/deny encoding sets, the
    /// UTF-8 and ISO-2022-JP policies, and language weights — see the
    /// [`Hints`] documentation for the semantics of each.
    ///
    /// The hints are configuration: they survive
    /// [`reset`](Self::reset) like language weights do. Compat mode
    /// takes no hints (the compatibility contract); a compat detector
    /// keeps its reference-exact `weigh_language` tuning directly.
    ///
    /// ```
    /// # use encode_detect::{Detector, Encoding, Hints};
    /// // Legacy-content sniffing: forbid the UTF-8 answer.
    /// let mut hints = Hints::new();
    /// hints.deny(&[Encoding::Utf8]);
    /// let mut d = Detector::modern_with_hints(&hints);
    /// d.feed("Café au lait déjà vu, s'il vous plaît.".as_bytes());
    /// d.finish();
    /// // Valid UTF-8 that would answer UTF-8 unhinted (three
    /// // non-ASCII sequences clear the evidence gate) now falls
    /// // through to the legacy statistical ranking:
    /// assert!(d.candidates().iter().all(|c| c.encoding != Encoding::Utf8));
    /// ```
    pub fn modern_with_hints(hints: &Hints) -> Self {
        let resolved = hints.resolve();
        let mut detector = Detector {
            inner: UniversalDetector::modern(),
            mode: Mode::Modern,
            candidates: None,
            weighed: None,
            weights: WeightStore::new(),
            default_weight: 1.0,
        };
        // Region profile languages first, explicit weights after, so
        // the caller's word wins for that language (the fixed store
        // replaces the old hash map; unknown names activate the
        // weighed view but can never match a candidate, exactly like
        // the reference's unreachable hash entries).
        for (lang, weight) in resolved.region_language_weights {
            detector.weights.set(lang, *weight);
        }
        for (lang, weight) in &hints.language_weights {
            detector.weights.set(lang, *weight);
        }
        detector
            .inner
            .apply_hint_filter(&resolved.mask, resolved.region_encoding_weights);
        detector
    }

    /// The detector's mode (compat or modern).
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Enables or disables the BOM-less UTF-16/32 heuristic (NUL-ratio
    /// and residue alignment). Off by default.
    ///
    /// Modern mode only: in compat mode the flag is stored (and
    /// survives resets) but never consulted, exactly like the
    /// reference family, which does not attempt BOM-less UTF-16/32
    /// detection. When the heuristic answers, the candidate carries
    /// [`Method::Heuristic`] and a confidence below the BOM's 0.99, so
    /// a caller can keep telling a certain BOM hit from a heuristic
    /// guess.
    ///
    /// ```
    /// # use encode_detect::{Detector, Encoding, Method};
    /// let le: Vec<u8> = b"no BOM here".iter().flat_map(|&c| [c, 0]).collect();
    /// let mut d = Detector::modern();
    /// d.set_bomless_utf16_32(true);
    /// d.feed(&le);
    /// d.finish();
    /// let top = d.best().unwrap();
    /// assert_eq!(top.encoding, Encoding::Utf16);
    /// assert_eq!(top.method, Method::Heuristic);
    /// ```
    pub fn set_bomless_utf16_32(&mut self, enabled: bool) -> &mut Self {
        self.inner.set_bomless_utf16_32(enabled);
        self
    }

    /// Feeds data to the detector. Empty slices are no-ops (the
    /// reference treats zero-length calls as no-ops: upstream issue
    /// #10).
    ///
    /// Returns `&mut self` so feeds can be chained:
    ///
    /// ```
    /// # use encode_detect::{Detector, Encoding};
    /// let mut d = Detector::new();
    /// d.feed(b"hello ").feed(b"world");
    /// d.finish();
    /// # assert_eq!(d.best().unwrap().encoding, Encoding::Ascii);
    /// ```
    ///
    /// Note: the byte order mark is only recognized when the **first
    /// non-empty** buffer is at least 3 bytes long (4 bytes for the
    /// UTF-32 forms) — a reference behaviour preserved here.
    pub fn feed(&mut self, data: &[u8]) -> &mut Self {
        if data.is_empty() {
            return self;
        }
        self.inner.handle_data(data);
        self
    }

    /// Notifies the detector that all data has been fed. Afterwards
    /// the results are available through
    /// [`candidates`](Self::candidates) and [`best`](Self::best).
    ///
    /// Calling `finish` again without new data re-runs the finalize
    /// pass exactly like the reference's second `data_end`
    /// (differential-verified bit-exact): candidates that carry a
    /// language re-deduplicate, so their reported entries are
    /// unchanged; language-less answers (BOM and pure-ASCII hits)
    /// are re-appended as duplicates. The top answer and every
    /// deduplicated entry stay the same.
    pub fn finish(&mut self) {
        self.inner.data_end();
        for i in 0..self.inner.n_candidates() {
            let c = self.inner.candidate_at(i);
            self.report(c);
        }
        self.inner.clear_candidates();
    }

    /// Resets the detector for reuse on new input: the next
    /// [`feed`](Self::feed) starts a fresh detection and the current
    /// results are cleared.
    ///
    /// Language weights set with
    /// [`weigh_language`](Self::weigh_language) survive a reset.
    /// While weights are active, [`candidates`](Self::candidates) —
    /// like the reference — keeps returning the previously weighed
    /// list until new results replace it (the reference hands out
    /// pointers into freed memory there; EncodeDetect returns the same
    /// logical values safely). [`n_candidates`](Self::n_candidates)
    /// always counts the current detection and reads `0` right after
    /// a reset.
    pub fn reset(&mut self) {
        self.inner.reset();
        if let Some(b) = self.candidates.as_mut() {
            b.clear();
        }
    }

    /// The ranked candidate list of the finished detection: sorted by
    /// descending confidence, best answer first. Empty when nothing
    /// was detected (in particular before the first
    /// [`finish`](Self::finish)).
    ///
    /// While language weights are active this is the *weighed*
    /// ranking (see [`weigh_language`](Self::weigh_language)).
    pub fn candidates(&self) -> &[Candidate] {
        if !self.weights.is_active() {
            self.candidates.as_ref().map_or(&[], |b| b.as_slice())
        } else {
            self.weighed.as_ref().map_or(&[], |b| b.as_slice())
        }
    }

    /// The best candidate, or `None` when nothing was detected.
    pub fn best(&self) -> Option<&Candidate> {
        self.candidates().first()
    }

    /// The number of candidates of the **current** detection. This is
    /// always equal to [`candidates()`](Self::candidates)`.len()`
    /// except in one documented case: right after a
    /// [`reset()`](Self::reset) with weights active, a stale weighed
    /// list may still be observable through `candidates()` while
    /// `n_candidates()` already reports `0` (reference behaviour,
    /// see [`reset`](Self::reset)).
    pub fn n_candidates(&self) -> usize {
        self.candidates.as_ref().map_or(0, |b| b.len())
    }

    /// Weighs a language: candidates in that language get their
    /// confidence multiplied by `weight` for ranking.
    ///
    /// Calling this switches [`candidates()`](Self::candidates) to
    /// the weighed ranking — even when the language matches nothing
    /// (a reference behaviour). Weights survive
    /// [`reset()`](Self::reset).
    pub fn weigh_language(&mut self, language: &str, weight: f32) {
        self.weights.set(language, weight);
        self.weigh_candidates();
    }

    /// Sets the default weight applied to candidates whose language
    /// has no explicit weight and to language-less candidates.
    ///
    /// Note (reference behaviour): this alone does **not** activate
    /// the weighed ranking; only [`weigh_language`](Self::weigh_language)
    /// does.
    pub fn set_default_weight(&mut self, weight: f32) {
        self.default_weight = weight;
        self.weigh_candidates();
    }

    /// Report/dedup step: a new candidate replaces an existing
    /// `(encoding, language)` entry only when its confidence is
    /// strictly higher, and is dropped otherwise; new entries are
    /// inserted after equal confidences (port of the reference's
    /// `HandleUniversalDetector::Report`).
    fn report(&mut self, cand: InternalCandidate) {
        // Internal candidates carry the compat-name strings of the
        // registry; the mapping is total and pinned by tests (the
        // golden parity suite walks every name the engine emits over
        // the whole corpus).
        let encoding = Encoding::from_name(cand.encoding)
            .expect("internal candidate name is in the encoding registry");
        let cands = self
            .candidates
            .get_or_insert_with(|| Box::new(FixedBuf::filled(EMPTY_CANDIDATE)));
        for i in 0..cands.len() {
            let c = cands.at(i);
            if c.encoding == encoding
                && c.language.is_some()
                && cand.language.is_some()
                && c.language == cand.language
            {
                if cand.confidence > c.confidence {
                    cands.remove_at(i);
                    break;
                }
                return;
            }
        }
        let pos = cands
            .as_slice()
            .iter()
            .position(|c| c.confidence < cand.confidence);
        let new = Candidate {
            encoding,
            language: cand.language,
            confidence: cand.confidence,
            method: cand.method,
        };
        match pos {
            Some(p) => cands.insert_at(p, new),
            None => cands.push(new),
        }
        if self.weights.is_active() {
            self.weigh_candidates();
        }
    }

    /// Re-rank with language weights (port of the reference's
    /// `WeighCandidates`).
    fn weigh_candidates(&mut self) {
        let default_weight = self.default_weight;
        // Take both buffers out of `self` so the weight lookups and
        // the writes cannot conflict.
        let cands_box = self.candidates.take();
        let mut weighed = self
            .weighed
            .take()
            .unwrap_or_else(|| Box::new(FixedBuf::filled(EMPTY_CANDIDATE)));
        weighed.clear();
        if let Some(cands) = cands_box.as_ref() {
            for i in 0..cands.len() {
                let c = cands.at(i);
                let mut confidence = c.confidence * default_weight;
                if let Some(lang) = c.language
                    && let Some(w) = self.weights.get(lang)
                {
                    confidence = w * c.confidence;
                }
                let new = Candidate {
                    encoding: c.encoding,
                    language: c.language,
                    confidence,
                    method: c.method,
                };
                let pos = weighed
                    .as_slice()
                    .iter()
                    .position(|w| w.confidence < confidence);
                match pos {
                    Some(p) => weighed.insert_at(p, new),
                    None => weighed.push(new),
                }
            }
        }
        self.candidates = cands_box;
        self.weighed = Some(weighed);
    }
}

/// One-shot detection over a complete byte buffer.
///
/// Returns the candidate list sorted by descending confidence; an
/// empty list means "unknown".
#[must_use]
pub fn detect(data: &[u8]) -> Vec<Candidate> {
    let mut d = Detector::new();
    d.feed(data);
    d.finish();
    d.candidates().to_vec()
}

/// One-shot convenience: the encoding of the best candidate, or
/// `None` when nothing was detected.
#[must_use]
pub fn detect_encoding(data: &[u8]) -> Option<Encoding> {
    detect(data).first().map(|c| c.encoding)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_shortcuts() {
        assert_eq!(detect(b"\xEF\xBB\xBFhello")[0].encoding, Encoding::Utf8);
        assert_eq!(detect(b"\xFF\xFEh\x00i\x00")[0].encoding, Encoding::Utf16);
        assert_eq!(detect(b"\xFE\xFF\x00h\x00i")[0].encoding, Encoding::Utf16);
        assert_eq!(
            detect(b"\xFF\xFE\x00\x00h\x00\x00\x00")[0].encoding,
            Encoding::Utf32
        );
        assert_eq!(
            detect(b"\x00\x00\xFE\xFF\x00\x00\x00h")[0].encoding,
            Encoding::Utf32
        );
        // Confidence for BOM results is 0.99.
        assert!((detect(b"\xEF\xBB\xBFhello")[0].confidence - 0.99).abs() < 1e-6);
    }

    #[test]
    fn ascii_and_nbsp() {
        assert_eq!(detect(b"plain ascii text")[0].encoding, Encoding::Ascii);
        // ASCII + NBSP is ISO-8859-1.
        assert_eq!(
            detect(b"text with nbsp\xA0inside")[0].encoding,
            Encoding::Iso8859_1
        );
    }

    #[test]
    fn empty_input_reports_nothing() {
        assert!(detect(&[]).is_empty());
        let mut d = Detector::new();
        d.finish();
        assert_eq!(d.n_candidates(), 0);
        assert!(d.best().is_none());
        assert_eq!(detect_encoding(&[]), None);
    }

    #[test]
    fn zero_length_feed_is_noop() {
        let mut d = Detector::new();
        d.feed(b"");
        d.feed(b"\xEF\xBB\xBF"); // BOM still recognized
        d.feed(b"x");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
    }

    #[test]
    fn feeds_chain() {
        let mut d = Detector::new();
        d.feed(b"hello ").feed(b"world");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Ascii);
    }

    #[test]
    fn reset_reuses_detector() {
        let mut d = Detector::new();
        d.feed(b"\xEF\xBB\xBFx");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
        d.reset();
        assert_eq!(d.n_candidates(), 0);
        assert!(d.best().is_none());
        d.feed(b"plain");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Ascii);
    }

    #[test]
    fn chunking_keeps_ascii_decision_stable() {
        // The ASCII / ISO-8859-1 decision is taken in finish, not per
        // chunk, so it must not depend on chunking. (The single-byte
        // confidence values themselves legitimately vary with chunk
        // size — matching the reference — because the group probers
        // see different segmentations.)
        let data = b"plain ascii text without any high bytes at all";
        let oneshot = detect(data);
        let mut d = Detector::new();
        for b in data.iter() {
            d.feed(std::slice::from_ref(b));
        }
        d.finish();
        assert_eq!(oneshot[0].encoding, Encoding::Ascii);
        assert_eq!(d.best().unwrap().encoding, Encoding::Ascii);

        // Reference BOM quirk: the BOM is only recognized when the
        // first non-empty chunk is at least 3 bytes long. With a
        // 1-byte first chunk the BOM window is consumed; the reference
        // then reaches UTF-8 only through the low-confidence language
        // path (verified against the reference library: UTF-8/mt at
        // 0.413, not the 0.99 shortcut).
        let mut d = Detector::new();
        d.feed(&[0xEF]);
        d.feed(&[0xBB, 0xBF, b'h']);
        d.feed(b"ello");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
        assert!((d.best().unwrap().confidence - 0.413274).abs() < 1e-5);

        let mut d = Detector::new();
        d.feed(&[0xEF, 0xBB, 0xBF]);
        d.feed(b"hello");
        d.finish();
        assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
        assert!((d.best().unwrap().confidence - 0.99).abs() < 1e-6);
    }

    #[test]
    fn language_weighting_survives_reset() {
        let mut d = Detector::new();
        d.weigh_language("ru", 0.1);
        d.feed(
            "Утро в маленьком портовом городе начиналось тихо. \
                       Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes(),
        );
        d.finish();
        d.reset();
        // Weights survive: the stale weighed list stays observable
        // (reference behaviour) and the next detection is still
        // down-weighted.
        assert_eq!(d.n_candidates(), 0);
        assert!(!d.candidates().is_empty());
        d.feed(
            "Утро в маленьком портовом городе начиналось тихо. \
                       Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes(),
        );
        d.finish();
        assert!(d.n_candidates() >= 1);
        let top = d.best().unwrap();
        assert!(top.confidence > 0.0 && top.confidence < 0.99);
    }

    #[test]
    fn default_weight_alone_does_not_weigh() {
        // Reference quirk: set_default_weight alone never activates
        // the weighed ranking.
        let mut d = Detector::new();
        d.set_default_weight(0.5);
        d.feed(b"\xEF\xBB\xBFhello");
        d.finish();
        assert!((d.best().unwrap().confidence - 0.99).abs() < 1e-6);
    }

    #[test]
    fn candidates_sorted_descending() {
        let candidates = detect(
            "Утро в маленьком портовом городе начиналось тихо. \
             Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes(),
        );
        assert!(candidates.len() >= 2);
        let mut prev = f32::INFINITY;
        for c in &candidates {
            assert!(c.confidence <= prev);
            assert!((0.0..=1.0).contains(&c.confidence));
            assert!(!c.encoding.name().is_empty());
            prev = c.confidence;
        }
    }

    #[test]
    fn version_matches_cargo() {
        assert_eq!(VERSION, env!("CARGO_PKG_VERSION"));
    }
}
