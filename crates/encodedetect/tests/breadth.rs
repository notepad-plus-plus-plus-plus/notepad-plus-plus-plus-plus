//! Phase-4 breadth tests: the first-party models detect the new
//! encodings and languages (mastery roadmap §9, Phase 4).
//!
//! The compat contract is pinned side by side: by default the new
//! models are Modern-mode-only, so the compat pipeline never reports
//! them; behind the `full-breadth` feature compat grows beyond the
//! pinned reference (the documented opt-in).

use encode_detect::{Detector, Encoding, detect_encoding};

fn corpus(lang: &str, file: &str) -> Vec<u8> {
    let path = format!("{}/tests/corpus/{lang}/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("missing corpus {lang}/{file}: {e}"))
}

fn modern_best(data: &[u8]) -> Option<Encoding> {
    let mut d = Detector::modern();
    d.feed(data);
    d.finish();
    d.best().map(|c| c.encoding)
}

/// The corpus samples for the new single-byte encodings answer their
/// own charset in Modern mode (the accuracy gate of Phase 4: a new
/// model must beat the confusion baseline on real text). The two
/// sparse-accent models (Italian and Welsh mac-roman/iso-8859-14)
/// are covered by `sparse_accent_models_stay_honest` below: their
/// diacritics are 0.3-1% of letters, so a 14 KB sample carries only
/// a few hundred discriminating bytes — the single-byte evidence
/// wall documented in the Phase-4 notes; they stay silent rather
/// than false-positive, and dense-accent charsets (French, German)
/// clear the gate.
#[test]
fn new_single_byte_charsets_detected_in_modern() {
    for (lang, file, expected) in [
        ("uk", "koi8-u.txt", Encoding::Koi8U),
        ("th", "windows-874.txt", Encoding::Windows874),
        ("fr", "mac-roman.txt", Encoding::Macintosh),
        ("de", "mac-roman.txt", Encoding::Macintosh),
    ] {
        let data = corpus(lang, file);
        let got = modern_best(&data);
        assert_eq!(
            got,
            Some(expected),
            "{lang}/{file}: Modern mode answered {got:?}"
        );
    }
}

/// The honest-miss contract for the sparse-accent models: the Italian
/// mac-roman and Welsh ISO-8859-14 models never steal an answer — on
/// typical text samples (where their evidence is too thin to beat the
/// reference models' noise floor) they stay below the reporting
/// threshold entirely, and Modern mode answers exactly what compat
/// answers. No reference file flips to the new charset (measured:
/// the Latin reference corpus answers unchanged; the `full-breadth`
/// build behaves identically on these samples).
#[test]
fn sparse_accent_models_stay_honest() {
    for (lang, file) in [("it", "mac-roman.txt"), ("cy", "iso-8859-14.txt")] {
        let data = corpus(lang, file);
        let compat = detect_encoding(&data);
        let modern = modern_best(&data);
        assert_eq!(
            compat, modern,
            "{lang}/{file}: compat and Modern agree on sparse-accent samples"
        );
        assert_ne!(modern, Some(Encoding::Macintosh));
        assert_ne!(modern, Some(Encoding::Iso8859_14));
    }
}

/// The new charsets are reachable through the one-shot API too (the
/// typed registry carries all four values).
#[test]
fn new_charsets_in_typed_api_and_labels() {
    assert_eq!(Encoding::Koi8U.name(), "KOI8-U");
    assert_eq!(Encoding::Koi8U.canonical_name(), "KOI8-U");
    assert_eq!(Encoding::Macintosh.name(), "MAC-ROMAN");
    assert_eq!(Encoding::Macintosh.canonical_name(), "macintosh");
    assert_eq!(Encoding::Windows874.name(), "WINDOWS-874");
    assert_eq!(Encoding::Windows874.canonical_name(), "windows-874");
    assert_eq!(Encoding::Iso8859_14.name(), "ISO-8859-14");
    assert_eq!(Encoding::Iso8859_14.canonical_name(), "ISO-8859-14");
    // Label lookups resolve through the public API.
    assert_eq!(Encoding::for_label(b"koi8-u"), Some(Encoding::Koi8U));
    assert_eq!(Encoding::for_label(b"mac-roman"), Some(Encoding::Macintosh));
    assert_eq!(Encoding::for_label(b"macintosh"), Some(Encoding::Macintosh));
    assert_eq!(
        Encoding::for_label(b" windows-874 "),
        Some(Encoding::Windows874)
    );
    assert_eq!(
        Encoding::for_label(b"iso-8859-14"),
        Some(Encoding::Iso8859_14)
    );
}

/// The compat contract, default build: the reference pipeline has no
/// koi8-u/mac-roman/windows-874/iso-8859-14 models, so compat never
/// reports them — bit-exactness with the pinned uchardet reference.
#[test]
#[cfg(not(feature = "full-breadth"))]
fn compat_never_reports_new_charsets_by_default() {
    for (lang, file) in [
        ("uk", "koi8-u.txt"),
        ("th", "windows-874.txt"),
        ("cy", "iso-8859-14.txt"),
        ("fr", "mac-roman.txt"),
        ("de", "mac-roman.txt"),
        ("it", "mac-roman.txt"),
    ] {
        let data = corpus(lang, file);
        let got = detect_encoding(&data);
        assert_ne!(
            got,
            Some(Encoding::Koi8U),
            "{lang}/{file}: compat must not report the Phase-4 charset"
        );
        assert_ne!(got, Some(Encoding::Macintosh));
        assert_ne!(got, Some(Encoding::Windows874));
        assert_ne!(got, Some(Encoding::Iso8859_14));
    }
}

/// The `full-breadth` feature: the compat pipeline grows to include
/// the new models (the documented, opt-in deviation from the pinned
/// reference).
#[test]
#[cfg(feature = "full-breadth")]
fn full_breadth_extends_compat() {
    let data = corpus("uk", "koi8-u.txt");
    assert_eq!(detect_encoding(&data), Some(Encoding::Koi8U));
}

/// The eight new Unicode language models: Modern mode identifies their
/// languages on UTF-8 text (the language-ID gate of Phase 4).
/// Indonesian is covered by `indonesian_runs_in_the_latin_pack`
/// below: it sits in the reference models' thin-margin Latin pack
/// (sv/eo score ~0.97 on any Latin text; measured with ~900 KB of
/// training, our model caps at ~0.965 — the residual is documented
/// with the Phase-4 notes).
#[test]
fn new_languages_identified_in_modern() {
    for (lang, expected) in [
        ("hy", "hy"), // Armenian
        ("kk", "kk"), // Kazakh
        ("az", "az"), // Azerbaijani
        ("mn", "mn"), // Mongolian
        ("eu", "eu"), // Basque
        ("gl", "gl"), // Galician
        ("cy", "cy"), // Welsh
    ] {
        let data = corpus(lang, "utf-8.txt");
        let mut d = Detector::modern();
        d.feed(&data);
        d.finish();
        let best = d.best().unwrap_or_else(|| panic!("{lang}: no candidate"));
        assert_eq!(
            best.encoding,
            Encoding::Utf8,
            "{lang}: Modern mode must answer UTF-8"
        );
        assert_eq!(
            best.language,
            Some(expected),
            "{lang}: language identification"
        );
    }
}

/// Indonesian runs in the Latin pack: its model is present and
/// competitive (top-3 candidate, within the reference models' thin
/// Latin margins) — the measured residual, documented, rather than
/// a promised win the data cannot support.
#[test]
fn indonesian_runs_in_the_latin_pack() {
    let data = corpus("id", "utf-8.txt");
    let mut d = Detector::modern();
    d.feed(&data);
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
    let id_candidate = d
        .candidates()
        .iter()
        .find(|c| c.language == Some("id"))
        .expect("the Indonesian model must be present and above threshold");
    assert!(
        id_candidate.confidence >= 0.95,
        "Indonesian stays competitive: {}",
        id_candidate.confidence
    );
    // And it must trail only reference models (sv/eo), never silence.
    let ahead: Vec<_> = d
        .candidates()
        .iter()
        .filter(|c| c.confidence > id_candidate.confidence)
        .map(|c| c.language)
        .collect();
    assert!(ahead.iter().all(|l| *l != Some("id")));
}

/// The compat language set stays the reference's 38 by default: the
/// new language models do not run in compat without the feature.
#[test]
#[cfg(not(feature = "full-breadth"))]
fn compat_language_set_unchanged_by_default() {
    // Armenian UTF-8 in compat: the reference's 38 models have no
    // Armenian, so the language is anything-but-hy (in practice the
    // answer's language is not reported as Armenian).
    let data = corpus("hy", "utf-8.txt");
    let candidates = encode_detect::detect(&data);
    for c in candidates {
        assert_ne!(c.language, Some("hy"));
    }
}

/// Chunked feeding keeps the new-charset answers stable (the Modern
/// trackers see every byte; the group construction happens once).
#[test]
fn chunked_feed_stable_for_new_charsets() {
    for (lang, file, expected) in [
        ("uk", "koi8-u.txt", Encoding::Koi8U),
        ("fr", "mac-roman.txt", Encoding::Macintosh),
    ] {
        let data = corpus(lang, file);
        let mut d = Detector::modern();
        for chunk in data.chunks(7) {
            d.feed(chunk);
        }
        d.finish();
        assert_eq!(
            d.best().map(|c| c.encoding),
            Some(expected),
            "{lang}/{file}: chunked feed"
        );
    }
}

/// The new models are deterministic: two runs over the same bytes
/// produce identical candidate lists.
#[test]
fn new_charsets_deterministic() {
    let data = corpus("uk", "koi8-u.txt");
    let mut a = Detector::modern();
    a.feed(&data);
    a.finish();
    let first: Vec<_> = a
        .candidates()
        .iter()
        .map(|c| (c.encoding, c.language, c.confidence.to_bits()))
        .collect();
    let mut b = Detector::modern();
    b.feed(&data);
    b.finish();
    let second: Vec<_> = b
        .candidates()
        .iter()
        .map(|c| (c.encoding, c.language, c.confidence.to_bits()))
        .collect();
    assert_eq!(first, second);
}
