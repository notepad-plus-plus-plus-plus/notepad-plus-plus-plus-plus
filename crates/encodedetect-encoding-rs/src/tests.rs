//! Bridge tests: the mapping is pinned to the engine registry, the
//! round-trips are pinned to `encoding_rs`'s own label data, and the
//! decode delegation follows the WHATWG semantics.

use crate::{EncodingRsExt, decode, from_encoding_rs, to_encoding_rs};
use encode_detect::Encoding;

/// The engine registry, pinned: id order, mapped WHATWG name, and
/// the explicit `None`s for the extras. A registry change (new
/// variant, renumber) fails here — extend the bridge with it.
#[test]
fn mapping_is_pinned_to_the_registry() {
    // (variant, expected WHATWG name after conversion; None = extra)
    const EXPECTED: &[(Encoding, Option<&str>)] = &[
        (Encoding::Ascii, Some("UTF-8")),
        (Encoding::Utf8, Some("UTF-8")),
        (Encoding::Utf16, None),
        (Encoding::Utf32, None),
        (Encoding::ShiftJis, Some("Shift_JIS")),
        (Encoding::EucJp, Some("EUC-JP")),
        (Encoding::Gb18030, Some("gb18030")),
        (Encoding::Uhc, Some("EUC-KR")),
        (Encoding::Big5, Some("Big5")),
        (Encoding::EucTw, None),
        (Encoding::Johab, None),
        (Encoding::Iso2022Jp, Some("ISO-2022-JP")),
        (Encoding::Iso2022Kr, None),
        (Encoding::Iso2022Cn, None),
        (Encoding::HzGb2312, None),
        (Encoding::Iso8859_1, Some("windows-1252")),
        (Encoding::Iso8859_2, Some("ISO-8859-2")),
        (Encoding::Iso8859_3, Some("ISO-8859-3")),
        (Encoding::Iso8859_4, Some("ISO-8859-4")),
        (Encoding::Iso8859_5, Some("ISO-8859-5")),
        (Encoding::Iso8859_6, Some("ISO-8859-6")),
        (Encoding::Iso8859_7, Some("ISO-8859-7")),
        (Encoding::Iso8859_8, Some("ISO-8859-8")),
        (Encoding::Iso8859_9, Some("windows-1254")),
        (Encoding::Iso8859_10, Some("ISO-8859-10")),
        (Encoding::Iso8859_11, Some("windows-874")),
        (Encoding::Iso8859_13, Some("ISO-8859-13")),
        (Encoding::Iso8859_14, Some("ISO-8859-14")),
        (Encoding::Iso8859_15, Some("ISO-8859-15")),
        (Encoding::Iso8859_16, Some("ISO-8859-16")),
        (Encoding::Koi8R, Some("KOI8-R")),
        (Encoding::Koi8U, Some("KOI8-U")),
        (Encoding::Windows1250, Some("windows-1250")),
        (Encoding::Windows1251, Some("windows-1251")),
        (Encoding::Windows1252, Some("windows-1252")),
        (Encoding::Windows1253, Some("windows-1253")),
        (Encoding::Windows1255, Some("windows-1255")),
        (Encoding::Windows1256, Some("windows-1256")),
        (Encoding::Windows1257, Some("windows-1257")),
        (Encoding::Windows1258, Some("windows-1258")),
        (Encoding::Windows874, Some("windows-874")),
        (Encoding::Ibm852, None),
        (Encoding::Ibm855, None),
        (Encoding::Ibm862, None),
        (Encoding::Ibm865, None),
        (Encoding::Ibm866, Some("IBM866")),
        (Encoding::Cp737, None),
        (Encoding::MacCentraleurope, None),
        (Encoding::MacCyrillic, Some("x-mac-cyrillic")),
        (Encoding::Macintosh, Some("macintosh")),
        (Encoding::Tis620, Some("windows-874")),
        (Encoding::Viscii, None),
        (Encoding::GeorgianAcademy, None),
        (Encoding::GeorgianPs, None),
    ];

    // The registry covers exactly the table — no gaps, no extras.
    let mut count = 0u32;
    while let Some(encoding) = Encoding::from_id(count) {
        assert!(
            count < EXPECTED.len() as u32,
            "registry grew past the pinned bridge table: id {count} = {encoding:?}"
        );
        assert_eq!(EXPECTED[count as usize].0, encoding);
        count += 1;
    }
    assert_eq!(
        count as usize,
        EXPECTED.len(),
        "registry smaller than the pinned bridge table"
    );

    for &(encoding, expected) in EXPECTED {
        assert_eq!(
            to_encoding_rs(encoding).map(|e| e.name()),
            expected,
            "conversion for {encoding:?}"
        );
    }
}

/// Every shared-subset conversion round-trips: their static for our
/// variant maps back to the registry's canonical owner.
#[test]
fn shared_subset_round_trips() {
    const CANONICAL: &[Encoding] = &[
        Encoding::Utf8,
        Encoding::ShiftJis,
        Encoding::EucJp,
        Encoding::Gb18030,
        Encoding::Uhc,
        Encoding::Big5,
        Encoding::Iso2022Jp,
        Encoding::Iso8859_2,
        Encoding::Iso8859_3,
        Encoding::Iso8859_4,
        Encoding::Iso8859_5,
        Encoding::Iso8859_6,
        Encoding::Iso8859_7,
        Encoding::Iso8859_8,
        Encoding::Iso8859_10,
        Encoding::Iso8859_13,
        Encoding::Iso8859_14,
        Encoding::Iso8859_15,
        Encoding::Iso8859_16,
        Encoding::Koi8R,
        Encoding::Koi8U,
        Encoding::Windows1250,
        Encoding::Windows1251,
        Encoding::Windows1252,
        Encoding::Windows1253,
        Encoding::Windows1255,
        Encoding::Windows1256,
        Encoding::Windows1257,
        Encoding::Windows1258,
        Encoding::Windows874,
        Encoding::Ibm866,
        Encoding::MacCyrillic,
        Encoding::Macintosh,
    ];
    for &encoding in CANONICAL {
        let target = to_encoding_rs(encoding)
            .unwrap_or_else(|| panic!("canonical {encoding:?} must convert"));
        let back =
            from_encoding_rs(target).unwrap_or_else(|| panic!("{} must map back", target.name()));
        assert_eq!(back, encoding, "round-trip via {}", target.name());
    }
}

/// The documented repertoire collapses: several of our variants map to
/// one WHATWG encoding, and the reverse picks the canonical owner.
#[test]
fn repertoire_collapses_reverse_to_the_owner() {
    // iso-8859-1 is a WHATWG label of windows-1252; the reverse
    // returns the registry's windows-1252 variant, not the alias.
    assert_eq!(
        from_encoding_rs(encoding_rs::WINDOWS_1252),
        Some(Encoding::Windows1252)
    );
    // iso-8859-11 / tis-620 are labels of windows-874.
    assert_eq!(
        from_encoding_rs(encoding_rs::WINDOWS_874),
        Some(Encoding::Windows874)
    );
    // iso-8859-9 is a label of windows-1254; our representative.
    assert_eq!(
        from_encoding_rs(encoding_rs::WINDOWS_1254),
        Some(Encoding::Iso8859_9)
    );
    // The engine reports one variant for the GBK repertoire.
    assert_eq!(from_encoding_rs(encoding_rs::GBK), Some(Encoding::Gb18030));
    // Logical Hebrew: the engine's answer is windows-1255.
    assert_eq!(
        from_encoding_rs(encoding_rs::ISO_8859_8_I),
        Some(Encoding::Windows1255)
    );
    // ASCII content is reported as ASCII; UTF-8's owner is UTF-8.
    assert_eq!(from_encoding_rs(encoding_rs::UTF_8), Some(Encoding::Utf8));

    // Forward collapses, for contrast:
    for (alias, owner) in [
        (Encoding::Iso8859_1, "windows-1252"),
        (Encoding::Iso8859_9, "windows-1254"),
        (Encoding::Iso8859_11, "windows-874"),
        (Encoding::Tis620, "windows-874"),
        (Encoding::Uhc, "EUC-KR"),
        (Encoding::Ascii, "UTF-8"),
    ] {
        assert_eq!(to_encoding_rs(alias).map(|e| e.name()), Some(owner));
    }
}

/// The extras — encodings WHATWG does not define — convert to `None`
/// and decode to `None`: explicit, never a guess.
#[test]
fn extras_map_to_none() {
    const EXTRAS: &[Encoding] = &[
        Encoding::Utf16,
        Encoding::Utf32,
        Encoding::EucTw,
        Encoding::Johab,
        Encoding::Iso2022Kr,
        Encoding::Iso2022Cn,
        Encoding::HzGb2312,
        Encoding::Ibm852,
        Encoding::Ibm855,
        Encoding::Ibm862,
        Encoding::Ibm865,
        Encoding::Cp737,
        Encoding::MacCentraleurope,
        Encoding::Viscii,
        Encoding::GeorgianAcademy,
        Encoding::GeorgianPs,
    ];
    for &encoding in EXTRAS {
        assert_eq!(
            to_encoding_rs(encoding),
            None,
            "extra {encoding:?} must be an explicit None"
        );
        assert!(decode(encoding, b"payload").is_none());
        assert!(encoding.decode_with(b"payload").is_none());
    }
    // No engine counterpart for the WHATWG-only statics either:
    assert_eq!(from_encoding_rs(encoding_rs::UTF_16LE), None);
    assert_eq!(from_encoding_rs(encoding_rs::UTF_16BE), None);
    assert_eq!(from_encoding_rs(encoding_rs::REPLACEMENT), None);
    assert_eq!(from_encoding_rs(encoding_rs::X_USER_DEFINED), None);
}

/// The name table used by the reverse mapping resolves through
/// `encoding_rs`'s own label data — spelling pinned against the
/// pinned dependency.
#[test]
fn reverse_names_resolve_through_their_labels() {
    const PAIRS: &[(&str, Encoding)] = &[
        ("UTF-8", Encoding::Utf8),
        ("Shift_JIS", Encoding::ShiftJis),
        ("EUC-JP", Encoding::EucJp),
        ("gb18030", Encoding::Gb18030),
        ("GBK", Encoding::Gb18030),
        ("EUC-KR", Encoding::Uhc),
        ("Big5", Encoding::Big5),
        ("ISO-2022-JP", Encoding::Iso2022Jp),
        ("windows-1252", Encoding::Windows1252),
        ("windows-1254", Encoding::Iso8859_9),
        ("windows-874", Encoding::Windows874),
        ("ISO-8859-2", Encoding::Iso8859_2),
        ("ISO-8859-3", Encoding::Iso8859_3),
        ("ISO-8859-4", Encoding::Iso8859_4),
        ("ISO-8859-5", Encoding::Iso8859_5),
        ("ISO-8859-6", Encoding::Iso8859_6),
        ("ISO-8859-7", Encoding::Iso8859_7),
        ("ISO-8859-8", Encoding::Iso8859_8),
        ("ISO-8859-8-I", Encoding::Windows1255),
        ("ISO-8859-10", Encoding::Iso8859_10),
        ("ISO-8859-13", Encoding::Iso8859_13),
        ("ISO-8859-14", Encoding::Iso8859_14),
        ("ISO-8859-15", Encoding::Iso8859_15),
        ("ISO-8859-16", Encoding::Iso8859_16),
        ("KOI8-R", Encoding::Koi8R),
        ("KOI8-U", Encoding::Koi8U),
        ("windows-1250", Encoding::Windows1250),
        ("windows-1251", Encoding::Windows1251),
        ("windows-1253", Encoding::Windows1253),
        ("windows-1255", Encoding::Windows1255),
        ("windows-1256", Encoding::Windows1256),
        ("windows-1257", Encoding::Windows1257),
        ("windows-1258", Encoding::Windows1258),
        ("IBM866", Encoding::Ibm866),
        ("x-mac-cyrillic", Encoding::MacCyrillic),
        ("macintosh", Encoding::Macintosh),
    ];
    for &(their_name, ours) in PAIRS {
        let target = encoding_rs::Encoding::for_label(their_name.as_bytes())
            .unwrap_or_else(|| panic!("{their_name:?} must be one of their labels"));
        assert_eq!(from_encoding_rs(target), Some(ours), "label {their_name:?}");
        // And the forward conversion from that variant round-trips back
        // through a static of the same repertoire:
        let forward = to_encoding_rs(ours).unwrap_or_else(|| panic!("{ours:?} must convert"));
        assert_eq!(
            from_encoding_rs(forward),
            Some(ours),
            "forward conversion of {ours:?} round-trips"
        );
    }
}

/// The flagship workflow, as the roadmap example specifies it: file
/// bytes → `detect()` → typed `Encoding` → bridge → decode → display.
#[test]
fn detect_then_decode_a_windows_1251_sample() {
    // "Тихо в лесу; только снег хрустит под ногами, и зимнее солнце
    //  освещает старые сосны на опушке." in windows-1251.
    const BYTES: &[u8] = &[
        0xD2, 0xE8, 0xF5, 0xEE, 0x20, 0xE2, 0x20, 0xEB, 0xE5, 0xF1, 0xF3, 0x3B, 0x20, 0xF2, 0xEE,
        0xEB, 0xFC, 0xEA, 0xEE, 0x20, 0xF1, 0xED, 0xE5, 0xE3, 0x20, 0xF5, 0xF0, 0xF3, 0xF1, 0xF2,
        0xE8, 0xF2, 0x20, 0xEF, 0xEE, 0xE4, 0x20, 0xED, 0xEE, 0xE3, 0xE0, 0xEC, 0xE8, 0x2C, 0x20,
        0xE8, 0x20, 0xE7, 0xE8, 0xEC, 0xED, 0xE5, 0xE5, 0x20, 0xF1, 0xEE, 0xEB, 0xED, 0xF6, 0xE5,
        0x20, 0xEE, 0xF1, 0xE2, 0xE5, 0xF9, 0xE0, 0xE5, 0xF2, 0x20, 0xF1, 0xF2, 0xE0, 0xF0, 0xFB,
        0xE5, 0x20, 0xF1, 0xEE, 0xF1, 0xED, 0xFB, 0x20, 0xED, 0xE0, 0x20, 0xEE, 0xEF, 0xF3, 0xF8,
        0xEA, 0xE5, 0x2E,
    ];
    const TEXT: &str = "Тихо в лесу; только снег хрустит под ногами, и зимнее солнце \
                        освещает старые сосны на опушке.";

    let detected = encode_detect::detect_encoding(BYTES).expect("the engine always answers");
    assert_eq!(detected, Encoding::Windows1251);

    let (text, actual, had_errors) =
        decode(detected, BYTES).expect("windows-1251 is in the shared subset");
    assert!(!had_errors);
    assert_eq!(actual.name(), "windows-1251");
    assert_eq!(&*text, TEXT);

    // The trait spelling does the same:
    let (text2, _, _) = detected.decode_with(BYTES).unwrap();
    assert_eq!(text2, text);
}

/// The decode delegation follows the WHATWG `decode` semantics: BOM
/// sniffing overrides the detection, malformed input becomes U+FFFD
/// and sets the flag.
#[test]
fn decode_follows_whatwg_semantics() {
    // A UTF-8 BOM in front of UTF-8 text overrides a windows-1252
    // detection, and the BOM is stripped:
    let (text, actual, had_errors) =
        decode(Encoding::Windows1252, b"\xEF\xBB\xBFcaf\xC3\xA9").unwrap();
    assert!(!had_errors);
    assert_eq!(actual.name(), "UTF-8");
    assert_eq!(&*text, "café");

    // A UTF-16LE BOM overrides any detection too:
    let (text, actual, had_errors) = decode(Encoding::Windows1252, b"\xFF\xFEA\x00B\x00").unwrap();
    assert!(!had_errors);
    assert_eq!(actual.name(), "UTF-16LE");
    assert_eq!(&*text, "AB");

    // Malformed input is replaced, not rejected, and the flag says so
    // (0xFF is never valid UTF-8 — this encoding_rs fills every
    // single-byte slot, even the legacy undefined ones, so the
    // guaranteed-error case is a broken multi-byte sequence):
    let (text, _, had_errors) = decode(Encoding::Utf8, b"ok\xFF").unwrap();
    assert!(had_errors);
    assert_eq!(&*text, "ok\u{FFFD}");

    // Valid single-byte conversions are error-free and exact:
    let (text, _, had_errors) = decode(Encoding::Windows1252, b"caf\xE9").unwrap();
    assert!(!had_errors);
    assert_eq!(&*text, "café");
    // ASCII detection decodes losslessly through UTF-8:
    let (text, actual, had_errors) = decode(Encoding::Ascii, b"plain ASCII").unwrap();
    assert!(!had_errors);
    assert_eq!(actual.name(), "UTF-8");
    assert_eq!(&*text, "plain ASCII");
}

/// The extension trait and the free functions are the same surface.
#[test]
fn trait_and_free_function_agree() {
    for encoding in [Encoding::ShiftJis, Encoding::Koi8R, Encoding::Johab] {
        assert_eq!(encoding.to_encoding_rs(), to_encoding_rs(encoding));
        let bytes = b"0123";
        assert_eq!(encoding.decode_with(bytes), decode(encoding, bytes));
    }
}
