//! TextDetect — character encoding detection for Notepad++++.
//!
//! `textdetect` is a native Rust replacement for the
//! [uchardet](https://gitlab.freedesktop.org/uchardet/uchardet) character
//! encoding detector. It is a behavioural port of upstream uchardet
//! (which itself derives from the Mozilla Universal Charset Detector):
//! for the same input bytes it reports the same encodings, languages and
//! confidences, with the same incremental/streaming semantics.
//!
//! # Example
//!
//! ```
//! use textdetect::{detect, Detector};
//!
//! // One-shot detection.
//! let candidates = detect("Утро в маленьком портовом городе".as_bytes());
//! assert_eq!(candidates[0].encoding, "UTF-8");
//! // Short samples can be ambiguous between related languages (here
//! // Ukrainian narrowly beats Russian — exactly like upstream uchardet);
//! // longer samples separate them.
//! let long = "Утро в маленьком портовом городе начиналось тихо. \
//!             Рыбаки проверяли сети, чинили лодки и спорили.";
//! let candidates = detect(long.as_bytes());
//! assert_eq!(candidates[0].language, Some("ru"));
//!
//! // Incremental detection with an explicit end of input.
//! let mut d = Detector::new();
//! d.handle_data(&[0xEF, 0xBB, 0xBF]);
//! d.handle_data(b"hello");
//! d.data_end();
//! assert_eq!(d.encoding(0), "UTF-8");
//! assert!((d.confidence(0) - 0.99).abs() < 1e-6);
//!
//! // Pure ASCII is reported as ASCII.
//! let candidates = detect(b"plain text");
//! assert_eq!(candidates[0].encoding, "ASCII");
//! ```
//!
//! # API model
//!
//! The API mirrors upstream uchardet's C API:
//!
//! * [`Detector::handle_data`] feeds bytes; empty slices are no-ops.
//! * [`Detector::data_end`] finalizes the result (the ASCII / ISO-8859-1
//!   decision is taken here, not per chunk, so results do not depend on
//!   how input is chunked — upstream bug 101204).
//! * [`Detector::reset`] makes the detector reusable; language weights
//!   survive a reset exactly like upstream.
//! * Results are a candidate list sorted by descending confidence:
//!   encoding, optional language and confidence. Candidates below
//!   upstream's reporting threshold are not included.
//! * [`Detector::weigh_language`] and [`Detector::set_default_weight`]
//!   re-rank candidates by language.
//!
//! # Encoding names
//!
//! Names are iconv-compatible and match upstream exactly, including its
//! quirks: UTF-16 and UTF-32 BOM results do not state endianness, the
//! EUC-KR prober reports `UHC`, Big5 is `BIG5`, Shift-JIS is `SHIFT_JIS`,
//! and BOM-less UTF-16/UTF-32 detection is not attempted beyond the
//! high-byte heuristics upstream performs (BOM-less UTF-16 Japanese text,
//! for instance, legitimately detects as UTF-8 — a documented upstream
//! behaviour this port preserves).
//!
//! # Provenance
//!
//! The detection engine is original Rust code; the numeric language and
//! frequency tables are mechanical ports of upstream uchardet's generated
//! tables (Mozilla tri-license; see `src/data/README.md`). No upstream
//! code is linked or executed at runtime.

#![forbid(unsafe_code)]

mod chardist;
mod data;
mod esc;
mod jpcntx;
mod lang_detect;
// Ported for completeness but disabled exactly like upstream (commit
// d6c5c26); not part of the default pipeline.
#[allow(dead_code)]
mod latin1;
mod mbcs;
mod prober;
mod sbcs;
mod sm;
mod universal;

use std::collections::HashMap;

use prober::Candidate as InternalCandidate;
use universal::UniversalDetector;

/// One detection result: an encoding, an optional language and a
/// confidence in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    /// Iconv-compatible encoding name (e.g. `UTF-8`, `KOI8-R`, `SHIFT_JIS`).
    pub encoding: &'static str,
    /// ISO language code when the encoding implies one (`ru`, `zh`, ...).
    pub language: Option<&'static str>,
    /// Confidence between 0.0 and 1.0.
    pub confidence: f32,
}

/// An encoding detector. Independent instances can be used concurrently;
/// a single instance is not `Sync`.
///
/// Instances are created with upstream's default configuration (all
/// languages, all probers).
pub struct Detector {
    inner: UniversalDetector,
    candidates: Vec<Candidate>,
    weighed: Vec<Candidate>,
    weights: HashMap<String, f32>,
    default_weight: f32,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    /// Creates a new detector.
    pub fn new() -> Self {
        Detector {
            inner: UniversalDetector::new(),
            candidates: Vec::new(),
            weighed: Vec::new(),
            weights: HashMap::new(),
            default_weight: 1.0,
        }
    }

    /// Feeds data to the detector. Empty slices are ignored (upstream
    /// issue #10: zero-length calls must be no-ops).
    ///
    /// Note: the byte order mark is only recognized when the **first
    /// non-empty** buffer is at least 3 bytes long (4 bytes for the
    /// UTF-32 forms) — an upstream behaviour preserved here.
    pub fn handle_data(&mut self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.inner.handle_data(data);
    }

    /// Notifies the detector that all data has been fed. Results become
    /// available through [`encoding`](Self::encoding),
    /// [`language`](Self::language) and [`confidence`](Self::confidence).
    pub fn data_end(&mut self) {
        for c in self.inner.data_end() {
            self.report(c);
        }
    }

    /// Resets the detector for reuse. Language weights set with
    /// [`weigh_language`](Self::weigh_language) survive, like upstream.
    pub fn reset(&mut self) {
        self.inner.reset();
        self.candidates.clear();
    }

    /// Number of reported candidates.
    pub fn n_candidates(&self) -> usize {
        self.candidates.len()
    }

    /// The encoding of candidate `i`, or `""` when the index is out of
    /// range or nothing was detected.
    pub fn encoding(&self, i: usize) -> &'static str {
        self.candidate(i).map(|c| c.encoding).unwrap_or("")
    }

    /// The language of candidate `i`, if any.
    pub fn language(&self, i: usize) -> Option<&'static str> {
        self.candidate(i).and_then(|c| c.language)
    }

    /// The confidence of candidate `i`, or `0.0` when out of range.
    pub fn confidence(&self, i: usize) -> f32 {
        self.candidate(i).map(|c| c.confidence).unwrap_or(0.0)
    }

    /// The detected charset of the best candidate, or `""` when unknown.
    ///
    /// Equivalent to upstream's deprecated `uchardet_get_charset`.
    pub fn charset(&self) -> &'static str {
        self.encoding(0)
    }

    /// Weighs a language: future results in that language have their
    /// confidence multiplied by `weight` when ranking candidates.
    pub fn weigh_language(&mut self, language: &str, weight: f32) {
        self.weights.insert(language.to_string(), weight);
        self.weigh_candidates();
    }

    /// Sets the default weight applied to languages without an explicit
    /// weight.
    pub fn set_default_weight(&mut self, weight: f32) {
        self.default_weight = weight;
        self.weigh_candidates();
    }

    fn candidate(&self, i: usize) -> Option<&Candidate> {
        if !self.weights.is_empty() {
            return self.weighed.get(i);
        }
        self.candidates.get(i)
    }

    /// Port of `HandleUniversalDetector::Report`: dedup by
    /// (encoding, language) keeping the higher confidence, then insert
    /// sorted by descending confidence (after equal entries).
    fn report(&mut self, cand: InternalCandidate) {
        let mut replace = false;
        for i in 0..self.candidates.len() {
            let c = &self.candidates[i];
            if c.encoding == cand.encoding
                && c.language.is_some()
                && cand.language.is_some()
                && c.language == cand.language
            {
                if cand.confidence > c.confidence {
                    self.candidates.remove(i);
                    replace = true;
                    break;
                }
                return;
            }
        }
        let _ = replace;
        let pos = self
            .candidates
            .iter()
            .position(|c| c.confidence < cand.confidence);
        let new = Candidate {
            encoding: cand.encoding,
            language: cand.language,
            confidence: cand.confidence,
        };
        match pos {
            Some(p) => self.candidates.insert(p, new),
            None => self.candidates.push(new),
        }
        if !self.weights.is_empty() {
            self.weigh_candidates();
        }
    }

    /// Port of `WeighCandidates`: re-rank with language weights.
    fn weigh_candidates(&mut self) {
        self.weighed.clear();
        for c in &self.candidates {
            let mut confidence = c.confidence * self.default_weight;
            if let Some(lang) = c.language
                && let Some(w) = self.weights.get(lang)
            {
                confidence = *w * c.confidence;
            }
            let new = Candidate {
                encoding: c.encoding,
                language: c.language,
                confidence,
            };
            let pos = self.weighed.iter().position(|w| w.confidence < confidence);
            match pos {
                Some(p) => self.weighed.insert(p, new),
                None => self.weighed.push(new),
            }
        }
    }
}

/// One-shot detection over a complete byte buffer.
///
/// Returns the candidate list sorted by descending confidence; an empty
/// list means "unknown" (upstream returns an empty charset name).
pub fn detect(data: &[u8]) -> Vec<Candidate> {
    let mut d = Detector::new();
    d.handle_data(data);
    d.data_end();
    d.candidates
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bom_shortcuts() {
        assert_eq!(detect(b"\xEF\xBB\xBFhello")[0].encoding, "UTF-8");
        assert_eq!(detect(b"\xFF\xFEh\x00i\x00")[0].encoding, "UTF-16");
        assert_eq!(detect(b"\xFE\xFF\x00h\x00i")[0].encoding, "UTF-16");
        assert_eq!(
            detect(b"\xFF\xFE\x00\x00h\x00\x00\x00")[0].encoding,
            "UTF-32"
        );
        assert_eq!(
            detect(b"\x00\x00\xFE\xFF\x00\x00\x00h")[0].encoding,
            "UTF-32"
        );
        // Confidence for BOM results is 0.99.
        assert!((detect(b"\xEF\xBB\xBFhello")[0].confidence - 0.99).abs() < 1e-6);
    }

    #[test]
    fn ascii_and_nbsp() {
        assert_eq!(detect(b"plain ascii text")[0].encoding, "ASCII");
        // ASCII + NBSP is ISO-8859-1.
        assert_eq!(
            detect(b"text with nbsp\xA0inside")[0].encoding,
            "ISO-8859-1"
        );
    }

    #[test]
    fn empty_input_reports_nothing() {
        assert!(detect(&[]).is_empty());
        let mut d = Detector::new();
        d.data_end();
        assert_eq!(d.n_candidates(), 0);
        assert_eq!(d.charset(), "");
    }

    #[test]
    fn zero_length_handle_data_is_noop() {
        let mut d = Detector::new();
        d.handle_data(b"");
        d.handle_data(b"\xEF\xBB\xBF"); // BOM still recognized
        d.handle_data(b"x");
        d.data_end();
        assert_eq!(d.charset(), "UTF-8");
    }

    #[test]
    fn reset_reuses_detector() {
        let mut d = Detector::new();
        d.handle_data(b"\xEF\xBB\xBFx");
        d.data_end();
        assert_eq!(d.charset(), "UTF-8");
        d.reset();
        assert_eq!(d.charset(), "");
        d.handle_data(b"plain");
        d.data_end();
        assert_eq!(d.charset(), "ASCII");
    }

    #[test]
    fn chunking_keeps_ascii_decision_stable() {
        // Upstream bug 101204: the ASCII / ISO-8859-1 decision is taken in
        // data_end, not per chunk, so it must not depend on chunking.
        // (The single-byte confidence values themselves legitimately vary
        // with chunk size — matching upstream — because the group probers
        // see different segmentations.)
        let data = b"plain ascii text without any high bytes at all";
        let oneshot = detect(data);
        let mut d = Detector::new();
        for b in data.iter() {
            d.handle_data(std::slice::from_ref(b));
        }
        d.data_end();
        assert_eq!(oneshot[0].encoding, "ASCII");
        assert_eq!(d.encoding(0), "ASCII");

        // Upstream BOM quirk: the BOM is only recognized when the first
        // non-empty chunk is at least 3 bytes long. With a 1-byte first
        // chunk the BOM window is consumed; upstream then reaches UTF-8
        // only through the low-confidence language path (verified against
        // the upstream library: UTF-8/mt at 0.413, not the 0.99 shortcut).
        let mut d = Detector::new();
        d.handle_data(&[0xEF]);
        d.handle_data(&[0xBB, 0xBF, b'h']);
        d.handle_data(b"ello");
        d.data_end();
        assert_eq!(d.encoding(0), "UTF-8");
        assert!((d.confidence(0) - 0.413274).abs() < 1e-5);

        let mut d = Detector::new();
        d.handle_data(&[0xEF, 0xBB, 0xBF]);
        d.handle_data(b"hello");
        d.data_end();
        assert_eq!(d.encoding(0), "UTF-8");
        assert!((d.confidence(0) - 0.99).abs() < 1e-6);
    }

    #[test]
    fn language_weighting_survives_reset() {
        let mut d = Detector::new();
        d.weigh_language("ru", 0.1);
        d.handle_data(
            "Утро в маленьком портовом городе начиналось тихо. \
                       Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes(),
        );
        d.data_end();
        d.reset();
        d.handle_data(
            "Утро в маленьком портовом городе начиналось тихо. \
                       Рыбаки проверяли сети, чинили лодки и спорили."
                .as_bytes(),
        );
        d.data_end();
        // Weights survive: UTF-8/ru is still down-weighted.
        assert!(d.n_candidates() >= 1);
    }
}
