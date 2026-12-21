//! Fixture-driven detection tests. Every fixture is an original sample
//! document in a known encoding; see `scripts` in the project repository
//! for the generator.

use rust_ced::{Confidence, Encoding, detect};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("read {path}: {e}"))
}

fn detects(name: &str, expected: Encoding, min_confidence: Confidence) {
    let data = fixture(name);
    let d = detect(&data).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(
        d.encoding, expected,
        "{name}: detected {} (wanted {expected}); evidence: {:?}",
        d.encoding, d.evidence
    );
    assert!(
        d.confidence >= min_confidence,
        "{name}: confidence {:?} < {min_confidence:?}; evidence: {:?}",
        d.confidence,
        d.evidence
    );
}

#[test]
fn utf8_family() {
    detects("en_ascii.txt", Encoding::Ascii, Confidence::Certain);
    detects("en_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("en_utf8bom.txt", Encoding::Utf8, Confidence::Certain);
    detects("fr_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("de_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("ru_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("ja_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("ko_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("zh_cn_utf8.txt", Encoding::Utf8, Confidence::High);
    detects("zh_tw_utf8.txt", Encoding::Utf8, Confidence::High);
}

#[test]
fn utf16_and_utf32() {
    detects("ru_utf16le_bom.txt", Encoding::Utf16Le, Confidence::Certain);
    detects("ru_utf16be_bom.txt", Encoding::Utf16Be, Confidence::Certain);
    detects("ru_utf16le_nobom.txt", Encoding::Utf16Le, Confidence::High);
    detects("en_utf32le_bom.txt", Encoding::Utf32Le, Confidence::Certain);
}

#[test]
fn cyrillic_single_byte() {
    detects("ru_cp1251.txt", Encoding::Windows1251, Confidence::High);
    detects("ru_koi8r.txt", Encoding::Koi8R, Confidence::High);
}

#[test]
fn latin_single_byte() {
    // windows-1252 showcase text uses 0x80-0x9F, which is decisive.
    detects("en_cp1252.txt", Encoding::Windows1252, Confidence::High);
    let d = detect(&fixture("en_cp1252.txt")).unwrap();
    assert!(d.evidence.iter().any(|e| e.contains("0x80-0x9F")));

    // Latin-1 French with no 0x80-0x9F bytes: the two encodings are
    // indistinguishable and must be reported as such.
    let d = detect(&fixture("fr_latin1.txt")).unwrap();
    assert!(
        d.encoding == Encoding::Windows1252 || d.encoding == Encoding::Iso8859_1,
        "got {} with {:?}",
        d.encoding,
        d.evidence
    );
    assert!(
        !d.also_compatible.is_empty(),
        "must list the compatible twin: {:?}",
        d.evidence
    );
    assert!(d.confidence <= Confidence::Medium, "must not claim High");
}

#[test]
fn cjk_multibyte() {
    detects("ja_sjis.txt", Encoding::ShiftJis, Confidence::Medium);
    detects("ja_eucjp.txt", Encoding::EucJp, Confidence::Medium);
    detects("ko_euckr.txt", Encoding::EucKr, Confidence::Medium);
    detects("zh_cn_gbk.txt", Encoding::Gbk, Confidence::Medium);
    detects("zh_tw_big5.txt", Encoding::Big5, Confidence::Medium);
}

#[test]
fn hard_and_degenerate_inputs() {
    // Truncated UTF-8 tail: not valid UTF-8, honest about it.
    let d = detect(&fixture("truncated_utf8.txt")).unwrap();
    assert_ne!(d.encoding, Encoding::Utf8);
    assert!(d.evidence.iter().any(|e| e.contains("truncated")));

    // Empty input has no evidence.
    let d = detect(&[]).unwrap();
    assert_eq!(d.encoding, Encoding::Unknown);

    // A handful of bytes never earns more than Low confidence (no BOM).
    let d = detect(b"abc\xE9").unwrap();
    assert!(d.confidence <= Confidence::Low);

    // High-byte garbage with no letter structure stays unknown.
    let d = detect(&fixture("garbage.bin")).unwrap();
    assert!(
        d.encoding == Encoding::Unknown || d.confidence == Confidence::Low,
        "garbage must not be guessed confidently: {} {:?} {:?}",
        d.encoding,
        d.confidence,
        d.evidence
    );
}

#[test]
fn evidence_is_always_present() {
    for name in [
        "en_ascii.txt",
        "ru_koi8r.txt",
        "ja_sjis.txt",
        "garbage.bin",
        "truncated_utf8.txt",
    ] {
        let d = detect(&fixture(name)).unwrap();
        assert!(!d.evidence.is_empty(), "{name} needs an evidence trail");
        assert!(d.evidence.iter().any(|e| e.contains("no byte order mark")));
    }
}

#[test]
fn doctest_shapes() {
    let d = detect(b"\xEF\xBB\xBFhello").unwrap();
    assert_eq!(d.encoding, Encoding::Utf8);
    assert_eq!(d.confidence, Confidence::Certain);
    assert!(d.had_bom);

    let d = detect("héllo wörld — déjà vu".as_bytes()).unwrap();
    assert_eq!(d.encoding, Encoding::Utf8);

    let d = detect(b"plain text").unwrap();
    assert_eq!(d.encoding, Encoding::Ascii);
    assert_eq!(d.confidence, Confidence::Certain);

    // Russian prose in KOI8-R (the fixture sample's opening, escaped).
    let koi8 = b"\xf5\xd4\xd2\xcf\x20\xd7\x20\xcd\xc1\xcc\xc5\xce\xd8\xcb\xcf\xcd\x20\xd0\xcf\xd2\xd4\xcf\xd7\xcf\xcd\x20\xc7\xcf\xd2\xcf\xc4\xc5\x20\xce\xc1\xde\xc9\xce\xc1\xcc\xcf\xd3\xd8\x20\xd4\xc9\xc8\xcf\x2e\x20\xf2\xd9\xc2\xc1\xcb\xc9\x20\xd0\xd2\xcf\xd7\xc5\xd2\xd1\xcc\xc9\x20\xd3\xc5\xd4\xc9\x2c\x20\xde\xc9\xce\xc9\xcc\xc9\x20\xcc\xcf\xc4\xcb\xc9\x20\xc9\x20\xd3\xd0\xcf\xd2\xc9\xcc\xc9";
    let d = detect(koi8).unwrap();
    assert_eq!(d.encoding, Encoding::Koi8R);
    // And the same opening in windows-1251 must not be mislabelled KOI8-R.
    let cp1251 = b"\xd3\xf2\xf0\xee\x20\xe2\x20\xec\xe0\xeb\xe5\xed\xfc\xea\xee\xec\x20\xef\xee\xf0\xf2\xee\xe2\xee\xec\x20\xe3\xee\xf0\xee\xe4\xe5\x20\xed\xe0\xf7\xe8\xed\xe0\xeb\xee\xf1\xfc\x20\xf2\xe8\xf5\xee\x2e\x20\xd0\xfb\xe1\xe0\xea\xe8\x20\xef\xf0\xee\xe2\xe5\xf0\xff\xeb\xe8\x20\xf1\xe5\xf2\xe8\x2c\x20\xf7\xe8\xed\xe8\xeb\xe8\x20\xeb\xee\xe4\xea\xe8\x20\xe8\x20\xf1\xef\xee\xf0\xe8\xeb\xe8";
    let d = detect(cp1251).unwrap();
    assert_eq!(d.encoding, Encoding::Windows1251);
}

#[test]
fn display_names_are_canonical() {
    assert_eq!(Encoding::Utf8.to_string(), "UTF-8");
    assert_eq!(Encoding::Windows1252.to_string(), "windows-1252");
    assert_eq!(Encoding::Iso8859_1.to_string(), "ISO-8859-1");
    assert_eq!(Encoding::ShiftJis.to_string(), "Shift_JIS");
    assert_eq!(Encoding::Unknown.to_string(), "unknown");
}
