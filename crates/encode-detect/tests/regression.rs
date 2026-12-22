//! Regression tests for historically fixed upstream behaviours.
//!
//! Each test maps to a fixed behaviour of the reference
//! implementation; see the test comments for specifics. Memory-safety fixes
//! (upstream bugs 101030/101032/101033, issues #10/#32/#33) are inherent
//! in safe Rust; the *behavioural* guarantees they established are
//! asserted here.

use encode_detect::{Detector, Encoding, detect};

// 256d195 (2015): get_charset never fails, "" on no detection.
#[test]
fn no_detection_returns_empty_charset() {
    let mut d = Detector::new();
    d.finish(); // no data at all
    assert_eq!(d.best().map(|c| c.encoding), None);
    assert_eq!(d.n_candidates(), 0);

    // Data that produces no candidate above the reporting threshold.
    // Random high bytes with no language structure.
    let garbage: Vec<u8> = (0..4096).map(|i| (i * 37 % 256) as u8).collect();
    let cands = detect(&garbage);
    // Whatever the outcome, charset() must never panic; if there are no
    // candidates it must be "".
    if cands.is_empty() {
        assert_eq!(
            {
                let mut d = Detector::new();
                d.feed(&garbage);
                d.finish();
                d.best().map(|c| c.encoding.name()).unwrap_or("")
            },
            ""
        );
    }
}

// 0289c2a (2015): ASCII is distinguished from detection failure.
#[test]
fn ascii_is_reported_as_ascii() {
    assert_eq!(detect(b"just plain text\n")[0].encoding, Encoding::Ascii);
    assert!((detect(b"just plain text\n")[0].confidence - 0.99).abs() < 1e-6);
}

// 4c8316f (2015): nearly-ASCII text with NBSP is ISO-8859-1, not ASCII.
#[test]
fn nbsp_makes_iso_8859_1() {
    assert_eq!(detect(b"a\xA0b\xA0c")[0].encoding, Encoding::Iso8859_1);
    // ...but a genuine high byte overrides the NBSP rule (verified
    // against upstream: this input reports WINDOWS-1250/ro).
    assert_eq!(
        detect(b"a\xA0b\xC3\xA9c")[0].encoding,
        Encoding::Windows1250
    );
}

// e5234d6 (2015): UTF-16/UTF-32 results do not state endianness.
#[test]
fn utf16_utf32_names_have_no_endianness() {
    for (data, expected) in [
        (&b"\xFE\xFF\x00h\x00i"[..], "UTF-16"),
        (&b"\xFF\xFEh\x00i\x00"[..], "UTF-16"),
        (&b"\x00\x00\xFE\xFF\x00\x00\x00h"[..], "UTF-32"),
        (&b"\xFF\xFE\x00\x00h\x00\x00\x00"[..], "UTF-32"),
    ] {
        let cands = detect(data);
        assert_eq!(cands[0].encoding.name(), expected, "for {data:?}");
    }
}

// dc371f3/41f3b75/9d92570 (2015): iconv-compatible uppercase names.
#[test]
fn names_are_iconv_compatible() {
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    for (file, expected) in [
        ("ru/windows-1251.txt", "WINDOWS-1251"),
        ("ru/koi8-r.txt", "KOI8-R"),
        ("ja/shift_jis.txt", "SHIFT_JIS"),
        ("zh/big5.txt", "BIG5"),
        ("cs/mac-centraleurope.txt", "MAC-CENTRALEUROPE"),
        ("ka/georgian-academy.txt", "GEORGIAN-ACADEMY"),
    ] {
        let data = std::fs::read(format!("{manifest}/{file}")).unwrap();
        assert_eq!(detect(&data)[0].encoding.name(), expected, "for {file}");
    }
}

// 157de1d (2016): the EUC-KR prober reports "UHC".
#[test]
fn euc_kr_reports_uhc() {
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    let data = std::fs::read(format!("{manifest}/ko/uhc.smi")).unwrap();
    assert_eq!(detect(&data)[0].encoding, Encoding::Uhc);
}

// 98bf4d7 (2017), bug 101204: results do not depend on chunking for the
// ASCII / ISO-8859-1 decisions (they are made in data_end).
#[test]
fn ascii_decision_is_chunk_independent() {
    for data in [
        &b"pure ascii content here"[..],
        &b"nearly ascii\xA0with nbsp"[..],
    ] {
        let oneshot = detect(data);
        let mut d = Detector::new();
        for chunk in data.chunks(1) {
            d.feed(chunk);
        }
        d.finish();
        assert_eq!(oneshot[0].encoding, d.best().unwrap().encoding);
    }
}

// 6c7f32a (2020), issue #10: zero-length handle_data calls are no-ops and
// must not disturb the BOM window (the BOM check happens on the first
// non-empty call).
#[test]
fn zero_length_calls_are_noops() {
    let mut d = Detector::new();
    d.feed(b"");
    d.feed(b"");
    d.feed(&[0xEF, 0xBB, 0xBF]);
    d.feed(b"text");
    d.feed(b"");
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
    assert!((d.best().unwrap().confidence - 0.99).abs() < 1e-6);
}

// BOM length requirement: the first non-empty chunk must be at least 3
// bytes (4 for the UTF-32 forms) for the BOM to be recognized. Verified
// against upstream: a 1-byte first chunk yields the low-confidence
// language path instead of the 0.99 shortcut.
#[test]
fn bom_requires_three_byte_first_chunk() {
    let mut d = Detector::new();
    d.feed(&[0xEF]);
    d.feed(&[0xBB, 0xBF, b'h']);
    d.feed(b"ello");
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
    assert!(
        (d.best().unwrap().confidence - 0.413274).abs() < 1e-5,
        "not the BOM shortcut"
    );

    // UTF-32 LE BOM split so the first chunk has only 3 bytes: upstream
    // sees FF FE 00 and reports UTF-16.
    let mut d = Detector::new();
    d.feed(&[0xFF, 0xFE, 0x00]);
    d.feed(&[0x00, b'h', 0x00, 0x00, 0x00]);
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Utf16);
}

// 5ef6016 (2015): control characters stop single-byte detection early
// (illegal codepoints reject the prober). ISO-8859-x maps mark undefined
// positions as illegal; feeding one must prevent that charset from being
// the SBCS group's answer.
#[test]
fn illegal_codepoints_reject_sb_prober() {
    // windows-1252 leaves 0x81, 0x8D, 0x8F, 0x90, 0x9D undefined.
    let mut data = b"hello world ".to_vec();
    data.extend_from_slice(&[0x81, 0x8D, 0x8F, 0x90, 0x9D]);
    let cands = detect(&data);
    if let Some(first) = cands.first() {
        assert_ne!(first.encoding, Encoding::Windows1252);
    }
}

// 9910941/baeefc0 (2022-23), issues #33/#21-era: the code point buffer
// used for language detection flushes at 1024 entries. A long
// single-language run must not lose or duplicate code points.
#[test]
fn long_single_language_run_flushes_codepoints() {
    // 4000 Cyrillic words in UTF-8: far more than 1024 code points; the
    // flush path must not corrupt the language statistics.
    let word = "Утро в маленьком портовом городе начиналось тихо. ";
    let mut data = Vec::new();
    for _ in 0..200 {
        data.extend_from_slice(word.as_bytes());
    }
    let cands = detect(&data);
    assert_eq!(cands[0].encoding, Encoding::Utf8);
    assert_eq!(cands[0].language, Some("ru"));
    assert!(cands[0].confidence > 0.9);
}

// ab1d2f1 (2023): handle long sequences of characters (shortcut paths).
// Verified against upstream: this exact input reports UTF-8/ru 0.972013.
#[test]
fn long_inputs_hit_shortcut_paths() {
    let sentence = "Утро в маленьком портовом городе начиналось тихо. \
                    Рыбаки проверяли сети, чинили лодки и спорили. ";
    let data = sentence.repeat(120).into_bytes();
    let cands = detect(&data);
    assert_eq!(cands[0].encoding, Encoding::Utf8);
    assert_eq!(cands[0].language, Some("ru"));
    assert!((cands[0].confidence - 0.972013).abs() < 1e-5);
}

// Discovered during differential testing (2026-12): upstream uchardet has
// a heap-buffer-overflow WRITE (confirmed with AddressSanitizer) in
// nsUTF8Prober::HandleData when `nsMBCSGroupProber::HandleData`'s tail
// path feeds the final high-byte run to the UTF-8 prober without the
// pre-flush/sub-segment logic that the issue #33 fix added to the main
// feed path. The overflow triggers when the input ends inside a long
// high-byte run while more than 1024 code points are pending.
//
// EncodeDetect routes the tail through the same safe segment feeding as the
// main path (bounds-checked, `unsafe` forbidden) and cannot reproduce the
// corruption; the result is the well-defined outcome of upstream's
// algorithm applied correctly. This is a documented, deliberate
// divergence — the only class found.
#[test]
fn long_final_high_byte_run_does_not_corrupt_state() {
    // Natural Russian text with NO trailing ASCII: the buffer ends inside
    // a high-byte run. Verified against upstream: UTF-8/ru 0.972013.
    let sentence = "Утро в маленьком портовом городе начиналось тихо. \
                    Рыбаки проверяли сети, чинили лодки и спорили. ";
    let data = sentence.repeat(120).into_bytes();
    let data = data.strip_suffix(b" ").unwrap();
    // Feed in one shot and in chunks: both must give the same,
    // well-defined result and must not panic.
    let oneshot = detect(data);
    let mut d = encode_detect::Detector::new();
    for chunk in data.chunks(700) {
        d.feed(chunk);
    }
    d.finish();
    assert_eq!(oneshot[0].encoding, d.best().unwrap().encoding);
    assert!((oneshot[0].confidence - d.best().unwrap().confidence).abs() < 1e-6);
    assert_eq!(oneshot[0].encoding, Encoding::Utf8);
    assert_eq!(oneshot[0].language, Some("ru"));
    assert!((oneshot[0].confidence - 0.972013).abs() < 1e-5);
}

// The exact input class that corrupts upstream's heap (a single
// high-byte run of synthetic alphabet-sequence bytes with more than 1024
// pending code points). EncodeDetect must return a well-defined result; the
// documented divergence from the crashing upstream is that the safe
// implementation reports its candidates normally.
#[test]
fn upstream_overflow_input_is_handled_safely() {
    let mut data = Vec::new();
    for i in 0..1900u32 {
        let c = char::from_u32(0x430 + i % 64).unwrap();
        data.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
    }
    // Must not panic; result is stable across chunkings.
    let oneshot = detect(&data);
    let mut d = encode_detect::Detector::new();
    for chunk in data.chunks(700) {
        d.feed(chunk);
    }
    d.finish();
    assert_eq!(oneshot[0].encoding, d.best().unwrap().encoding);
    assert!((oneshot[0].confidence - d.best().unwrap().confidence).abs() < 1e-6);
}

// Escape charsets: ESC or "~{" switches to escape probing; ISO-2022
// escapes must win with confidence 0.99.
#[test]
fn escape_charsets_win_immediately() {
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    for (file, expected, lang) in [
        ("ja/iso-2022-jp.txt", "ISO-2022-JP", Some("ja")),
        ("ko/iso-2022-kr.txt", "ISO-2022-KR", Some("ko")),
    ] {
        let data = std::fs::read(format!("{manifest}/{file}")).unwrap();
        let cands = detect(&data);
        assert_eq!(cands[0].encoding.name(), expected, "for {file}");
        assert_eq!(cands[0].language, lang);
        assert!((cands[0].confidence - 0.99).abs() < 1e-6);
    }
    // HZ-GB-2312 via the "~{" opener.
    let hz = b"~{<:Ky2;S{#,NpJ)l6HK!#~}ascii~{;X5=VPND~}";
    let cands = detect(hz);
    assert_eq!(cands[0].encoding, Encoding::HzGb2312);
}

// cec8817 (2022): the new Big5 prober rejects invalid bytes outright and
// computes confidence from its category counters.
#[test]
fn big5_rejects_invalid_bytes() {
    // 0x7F is invalid as a single byte in the new prober.
    let mut data = b"big5 text ".to_vec();
    data.push(0x7F);
    let cands = detect(&data);
    if let Some(first) = cands.first() {
        assert_ne!(first.encoding, Encoding::Big5);
    }
}

// 2a16ab2 (2021): the escape prober also reports the language.
#[test]
fn esc_prober_reports_language() {
    let mut d = Detector::new();
    d.feed(b"\x1b$B");
    d.feed("$BK\\$J8l(B".as_bytes());
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Iso2022Jp);
    assert_eq!(d.best().unwrap().language, Some("ja"));
}

// 5cf3c64 (2021): resetting clears the shortcut charset (a stale
// shortcut must not leak into the next detection round).
#[test]
fn reset_clears_shortcut() {
    let mut d = Detector::new();
    d.feed(b"\xEF\xBB\xBFutf8 bom text");
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Utf8);
    d.reset();
    d.feed(b"plain ascii after reset");
    d.finish();
    assert_eq!(d.best().unwrap().encoding, Encoding::Ascii);
}
