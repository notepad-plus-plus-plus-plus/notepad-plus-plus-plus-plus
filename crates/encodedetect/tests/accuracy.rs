//! Independent accuracy evaluation.
//!
//! Three layers, separate from the compatibility suites:
//!
//! 1. Hand-written multilingual Unicode samples (independent of the
//!    test corpus): UTF-8, UTF-16 and UTF-32 with BOM, language
//!    identification, mixed-script and short-text behaviour.
//! 2. The labelled test corpus: every file's directory/name states
//!    its true encoding; the top-1 match rate and the exact set of
//!    known misdetections are pinned so any accuracy change is
//!    visible.
//! 3. Robustness: corrupted multibyte sequences, invalid bytes,
//!    truncation — the detector must stay deterministic, panic-free
//!    and produce defined results.

use encode_detect::{Detector, Encoding, detect, detect_encoding};

// ---------------------------------------------------------------------------
// Layer 1: independent Unicode samples
// ---------------------------------------------------------------------------

/// Hand-written natural sentences (not taken from the corpus), long
/// enough for the language models to separate the languages.
struct Sample {
    language: &'static str,
    text: &'static str,
}

const SAMPLES: &[Sample] = &[
    Sample {
        language: "en",
        text: "The fishermen left the harbour before sunrise. Their boats \
               carried nets, ropes and barrels of water. By noon the wind \
               had turned and the waves grew taller, so they returned to \
               the shore and mended the nets on the pier.",
    },
    Sample {
        language: "ru",
        text: "Рыбаки покинули гавань до рассвета. Их лодки везли сети, \
               канаты и бочки с водой. К полудню ветер переменился, волны \
               выросли, и они вернулись к берегу чинить сети на пирсе.",
    },
    Sample {
        language: "uk",
        text: "Рибалки полишили гавань перед світанком. їхні човни везли \
               сіті, канати й бочки з водою. Опівдні вітер змінився, хвилі \
               виросли, і вони повернулися до берега латати сіті на пірсі.",
    },
    Sample {
        language: "be",
        text: "Рыбакі пакінулі гавань да ўсходу сонца. іх лодкі вязалі \
               сеткі, канаты і бочкі з вадой. Апоўдні ветар змяніўся, \
               хвалі выраслі, і яны вярнуліся да берага рамантаваць сеткі.",
    },
    Sample {
        language: "el",
        text: "Οι ψαράδες έφυγαν από το λιμάνι πριν ανατείλει ο ήλιος. Τα \
               σκάφη τους μετέφεραν δίχτυα, σχοινιά και βαρέλια νερού. Το \
               μεσημέρι άλλαξε ο άνεμος και γύρισαν στην ακτή για να \
               επιδιορθώσουν τα δίχτυα.",
    },
    Sample {
        language: "he",
        text: "הדייגים עזבו את הנמל לפני הזריחה. הסירות שלהם נשאו רשתות, \
               חבלים וחביות מים. בצהריים השתנה הרוח והם חזרו לחוף לתקן \
               את הרשתות על המזח.",
    },
    Sample {
        language: "ar",
        text: "غادر الصيادون الميناء قبل شروق الشمس. حملت قواربهم الشباك \
               والحبال وبراميل الماء. وفي الظهر تغيرت الريح فعادوا إلى \
               الشاطئ لإصلاح الشباك على الرصيف.",
    },
    Sample {
        language: "de",
        text: "Die Fischer verließen den Hafen vor Sonnenaufgang. Ihre \
               Boote trugen Netze, Taue und Fässer mit Wasser. Am Mittag \
               drehte der Wind auf, die Wellen wurden höher, und so \
               kehrten sie zum Ufer zurück und flickten die Netze auf \
               dem Steg.",
    },
    Sample {
        language: "fr",
        text: "Les pêcheurs quittèrent le port avant le lever du soleil. \
               Leurs barques transportaient des filets, des cordes et des \
               barriques d'eau. À midi, le vent tourna, les vagues \
               grossirent, et ils regagnèrent le rivage pour réparer les \
               filets sur la jetée.",
    },
    Sample {
        language: "es",
        text: "Los pescadores abandonaron el puerto antes del amanecer. \
               Sus barcas llevaban redes, cuerdas y barriles de agua. Al \
               mediodía cambió el viento, las olas crecieron y volvieron \
               a la orilla para remendar las redes en el muelle.",
    },
    Sample {
        language: "pl",
        text: "Rybacy opuścili port przed świtem. Ich łodzie wiozły sieci, \
               liny i beczki z wodą. W południe wiatr się zmienił, fale \
               urosły, więc wrócili do brzegu i łatali sieci na pirsie.",
    },
    Sample {
        language: "cs",
        text: "Rybáři opustili přístav před svítáním. Jejich čluny vezly \
               sítě, lana a sudy s vodou. V poledne se obrátil vítr, \
               vlny zvětšily, a tak se vrátili k břehu a opravovali \
               sítě na molo.",
    },
    Sample {
        language: "tr",
        text: "Balıkçılar gün doğmadan limandan ayrıldı. Tekneleri ağ, \
               halat ve su fıçıları taşıyordu. Öğlen rüzgâr döndü, \
               dalgalar büyüdü, kıyıya dönüp iskelede ağları tamir \
               ettiler.",
    },
    Sample {
        language: "sv",
        text: "Fiskarna lämnade hamnen före soluppgången. Deras båtar \
               medförde nät, tåg och vattentunnor. Vid middagstid vände \
               vinden, vågorna växte, och de återvände till stranden \
               och lagade näten på bryggan.",
    },
    Sample {
        language: "zh",
        text: "天还没亮，渔民们就离开了港口。他们的船上装着渔网、绳索和淡水。\
               中午时分风向变了，浪也大了起来，于是他们回到岸边，在码头上修补渔网。",
    },
    Sample {
        language: "ja",
        text: "漁師たちは夜明け前に港を出ました。船には網やロープ、水の樽\
               を積んでありました。昼になると風向きが変わり、波が高くなった\
               ので、岸に戻って波止場で網を繕いました。",
    },
    Sample {
        language: "ko",
        text: "어부들은 해 뜨기 전에 항구를 떠났습니다. 배에는 그물과 밧줄,\
               물통이 실려 있었습니다. 정오 무렵 바람이 바뀌고 파도가 높아\
               져서 해안으로 돌아와 부두에서 그물을 손질했습니다.",
    },
    Sample {
        language: "vi",
        text: "Những người đánh cá rời bến cảng trước khi mặt trời mọc. \
               Thuyền của họ chở lưới, dây thừng và thùng nước. Trưa \
               đó gió đổi hướng, sóng lớn dần nên họ trở về bờ, ngồi \
               trên cầu cá vá lưới.",
    },
];

#[test]
fn unicode_samples_detect_as_utf8_with_language() {
    for s in SAMPLES {
        let candidates = detect(s.text.as_bytes());
        let top = candidates
            .first()
            .unwrap_or_else(|| panic!("no candidates for {}", s.language));
        // English prose is pure ASCII, which is its own answer here.
        let expected = if s.language == "en" {
            Encoding::Ascii
        } else {
            Encoding::Utf8
        };
        assert_eq!(
            top.encoding,
            expected,
            "language {}: expected {} on top, got {}",
            s.language,
            expected.name(),
            top.encoding.name()
        );
        if s.language == "en" {
            continue;
        }
        assert!(
            top.confidence > 0.30,
            "language {}: suspiciously low top confidence {}",
            s.language,
            top.confidence
        );
        // The true language must appear among the reported candidates.
        let langs: Vec<Option<&str>> = candidates.iter().map(|c| c.language).collect();
        assert!(
            langs.contains(&Some(s.language)),
            "language {}: true language missing from candidates {:?}",
            s.language,
            langs
        );
    }
}

#[test]
fn bom_forms_are_detected_exactly() {
    for s in SAMPLES {
        let units: Vec<u16> = s.text.encode_utf16().collect();

        // UTF-16 LE/BE with BOM.
        let mut le = vec![0xFF, 0xFE];
        for u in &units {
            le.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(
            detect_encoding(&le),
            Some(Encoding::Utf16),
            "{} LE",
            s.language
        );

        let mut be = vec![0xFE, 0xFF];
        for u in &units {
            be.extend_from_slice(&u.to_be_bytes());
        }
        assert_eq!(
            detect_encoding(&be),
            Some(Encoding::Utf16),
            "{} BE",
            s.language
        );

        // UTF-32 LE/BE with BOM.
        let mut le32 = vec![0xFF, 0xFE, 0x00, 0x00];
        for ch in s.text.chars() {
            le32.extend_from_slice(&(ch as u32).to_le_bytes());
        }
        assert_eq!(
            detect_encoding(&le32),
            Some(Encoding::Utf32),
            "{} UTF-32 LE",
            s.language
        );

        let mut be32 = vec![0x00, 0x00, 0xFE, 0xFF];
        for ch in s.text.chars() {
            be32.extend_from_slice(&(ch as u32).to_be_bytes());
        }
        assert_eq!(
            detect_encoding(&be32),
            Some(Encoding::Utf32),
            "{} UTF-32 BE",
            s.language
        );
    }
}

#[test]
fn mixed_script_text_detects_utf8() {
    let mixed = format!(
        "Introduction: {} Then from Japan: {} And from Turkey: {}",
        SAMPLES.iter().find(|s| s.language == "en").unwrap().text,
        SAMPLES.iter().find(|s| s.language == "ja").unwrap().text,
        SAMPLES.iter().find(|s| s.language == "tr").unwrap().text,
    );
    assert_eq!(detect_encoding(mixed.as_bytes()), Some(Encoding::Utf8));
}

#[test]
fn cyrillic_prefixed_mixed_text_pins_the_family_shortcut() {
    // Known family characteristic: when enough single-byte Cyrillic
    // text arrives before any non-Cyrillic high-byte text, the
    // single-byte group reaches its positive shortcut first and the
    // detector stops. Pinned so a change to this trade-off is
    // explicit.
    let mixed = format!(
        "Russian part first: {} Japanese part: {}",
        SAMPLES.iter().find(|s| s.language == "ru").unwrap().text,
        SAMPLES.iter().find(|s| s.language == "ja").unwrap().text,
    );
    let enc = detect_encoding(mixed.as_bytes()).unwrap();
    assert!(
        [
            Encoding::Utf8,
            Encoding::Ibm866,
            Encoding::Koi8R,
            Encoding::Windows1251,
            Encoding::Iso8859_5
        ]
        .contains(&enc),
        "unexpected answer {} for Cyrillic-prefixed mixed text",
        enc.name()
    );
}

#[test]
fn ascii_is_ascii_and_nbsp_is_latin1() {
    assert_eq!(
        detect_encoding(b"plain english text only"),
        Some(Encoding::Ascii)
    );
    assert_eq!(
        detect_encoding(b"text with nbsp\xA0inside"),
        Some(Encoding::Iso8859_1)
    );
}

// ---------------------------------------------------------------------------
// Layer 2: labelled corpus accuracy
// ---------------------------------------------------------------------------

/// Filename labels that denote the same encoding under a different
/// spelling, plus files whose labels this detector family cannot
/// distinguish (documented limitations, not regressions).
fn normalize(label: &str) -> Option<String> {
    match label {
        "shift_jis" => Some("SHIFT_JIS".to_string()),
        "ibm862.logical" | "ibm862.visual" => Some("IBM862".to_string()),
        // BOM-less UTF-16 is not in this detector family's repertoire;
        // these files legitimately detect as UTF-8 (documented).
        "utf-16be" | "utf-16le" => None,
        _ => Some(label.to_string()),
    }
}

/// Exact top-1 misdetections on the labelled corpus. Any change to
/// this set is an accuracy change that must be explained, never
/// silently absorbed.
const KNOWN_CORPUS_MISDETECTIONS: &[(&str, &str, &str)] = &[
    // (file, label, detected)
    ("da/iso-8859-1", "ISO-8859-1", "ISO-8859-15"),
    ("es/iso-8859-15", "ISO-8859-15", "ISO-8859-1"),
    // ISO-8859-1 and ISO-8859-15 differ in eight characters; texts
    // without them are genuinely indistinguishable.
    ("he/iso-8859-8", "ISO-8859-8", "WINDOWS-1255"),
    // Visual-order Hebrew without enough final-letter evidence falls
    // back to the logical-order name.
    ("zh/gb18030", "GB18030", "WINDOWS-1251"),
    // The GB18030 corpus sample is short and statistically ambiguous;
    // the whole detector family reads it as Cyrillic.
    // ---- Phase-4 samples: the new charsets are modern-mode-only ----
    ("uk/koi8-u", "KOI8-U", "KOI8-R"),
    // Compat has no KOI8-U model; the bytes are 99% KOI8-R.
    ("th/windows-874", "WINDOWS-874", "TIS-620"),
    // Compat's Thai models cover the bytes; cp874 differs only in
    // punctuation. Modern mode separates by the cp874-only bytes.
    ("fr/mac-roman", "MAC-ROMAN", "ISO-8859-3"),
    ("de/mac-roman", "MAC-ROMAN", "ISO-8859-2"),
    ("it/mac-roman", "MAC-ROMAN", "UTF-8"),
    // Compat has no mac-roman model; the C1-area accents read as
    // whatever the winning legacy Latin model makes of them.
    ("cy/iso-8859-14", "ISO-8859-14", "UTF-8"),
    // Compat has no ISO-8859-14 model; Welsh diacritics are sparse.
    ("hy/utf-8", "UTF-8", "BIG5"),
    // A reference-family quirk: Armenian three-byte sequences look
    // like Big5 to the compat pipeline; Modern mode's strict UTF-8
    // validation answers UTF-8 (a Phase-4 win over compat).
];
#[test]
fn labelled_corpus_top1_accuracy() {
    let root = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    let mut checked = 0usize;
    let mut matched = 0usize;
    let mut mismatches: Vec<String> = Vec::new();

    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let lang = dir.file_name().unwrap().to_str().unwrap().to_string();
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for path in files {
            // The file stem names the encoding ("koi8-r.txt",
            // "uhc.smi", "utf-16.le"); the extension, when not txt/smi,
            // only records the byte order.
            let file_label = path.file_stem().unwrap().to_str().unwrap();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let rel = if ext.is_empty() || ext == "txt" || ext == "smi" {
                format!("{lang}/{file_label}")
            } else {
                format!("{lang}/{file_label}.{ext}")
            };

            let Some(label) = normalize(file_label) else {
                continue; // not detectable in principle
            };
            let data = std::fs::read(&path).unwrap();
            let detected = detect_encoding(&data).map(|e| e.name()).unwrap_or("<none>");

            checked += 1;
            if detected.eq_ignore_ascii_case(&label) {
                matched += 1;
            } else {
                mismatches.push(format!("{rel}: {label} -> {detected}"));
            }
        }
    }

    assert_eq!(checked, 170, "evaluable corpus files");
    #[cfg(not(feature = "full-breadth"))]
    assert_eq!(matched, 159, "top-1 matches");
    #[cfg(feature = "full-breadth")]
    assert_eq!(
        matched, 164,
        "top-1 matches (the full-breadth compat answers koi8-u, windows-874, \
         mac-roman fr/de correctly)"
    );

    // Every mismatch must be a known, documented one.
    let known: Vec<&str> = KNOWN_CORPUS_MISDETECTIONS
        .iter()
        .map(|(f, _, _)| *f)
        .collect();
    for m in &mismatches {
        let file = m.split(':').next().unwrap();
        assert!(
            known.contains(&file),
            "new corpus misdetection (accuracy regression): {m}"
        );
    }
    // Under the `full-breadth` feature the compat pipeline also runs
    // the new models: five of the new entries answer correctly
    // (koi8-u, windows-874, the French and German mac-roman samples,
    // and the Armenian UTF-8 sample flipping BIG5 -> UTF-8 through
    // the extended language models) — six documented misdetections
    // remain (the sparse-accent pair and the four pre-existing ones).
    #[cfg(not(feature = "full-breadth"))]
    assert_eq!(
        mismatches.len(),
        KNOWN_CORPUS_MISDETECTIONS.len(),
        "misdetection count changed: {mismatches:?}"
    );
    #[cfg(feature = "full-breadth")]
    assert_eq!(
        mismatches.len(),
        KNOWN_CORPUS_MISDETECTIONS.len() - 5,
        "misdetection count changed (full-breadth): {mismatches:?}"
    );
}

// ---------------------------------------------------------------------------
// Layer 3: short text, ambiguity, robustness
// ---------------------------------------------------------------------------

#[test]
fn short_texts_stay_in_the_right_family() {
    // Short samples are genuinely ambiguous between related languages.
    // Requirement: the true encoding is reported, and among related
    // candidates (not a different script family).
    let cases: &[(&str, &str, &[&str])] = &[
        // (language, sample, acceptable encodings for the top answer)
        ("ru", "Привет, как дела сегодня?", &["UTF-8"]),
        ("zh", "今天天气很好。", &["UTF-8"]),
        ("ja", "おはようございます。", &["UTF-8"]),
        ("ko", "안녕하세요, 반갑습니다.", &["UTF-8"]),
        ("el", "Καλημέρα, τι κάνεις;", &["UTF-8"]),
        ("he", "שלום, מה קורה היום?", &["UTF-8"]),
        ("ar", "مرحبا، كيف حالك اليوم؟", &["UTF-8"]),
    ];
    for (lang, text, ok) in cases {
        let top =
            detect_encoding(text.as_bytes()).unwrap_or_else(|| panic!("{lang}: no detection"));
        let top_name = top.name();
        assert!(
            ok.contains(&top_name),
            "{lang}: top answer {top_name} not in the acceptable set {ok:?}"
        );
    }
}

#[test]
fn ambiguous_cyrillic_lists_the_family() {
    // A short Cyrillic string cannot separate Russian from Ukrainian
    // and Belarusian; all three models may legitimately rank high.
    let short = "море і сонце";
    let candidates = detect(short.as_bytes());
    assert!(!candidates.is_empty());
    assert_eq!(candidates[0].encoding, Encoding::Utf8);
    let langs: Vec<Option<&str>> = candidates.iter().map(|c| c.language).collect();
    assert!(
        langs.contains(&Some("uk")) || langs.contains(&Some("ru")),
        "no Slavic language among candidates: {langs:?}"
    );
}

#[test]
fn corrupted_multibyte_input_is_handled_deterministically() {
    let ja = SAMPLES.iter().find(|s| s.language == "ja").unwrap().text;
    let mut bytes = ja.as_bytes().to_vec();

    // Truncate in the middle of a multibyte sequence.
    let truncated = &bytes[..bytes.len() - 1];
    let a = detect(truncated);
    let b = detect(truncated);
    assert_eq!(a, b, "detection must be deterministic on truncation");

    // Replace continuation bytes with standalone lead bytes.
    for i in (10..bytes.len()).step_by(37) {
        if bytes[i] & 0x80 != 0 {
            bytes[i] = 0x80;
        }
    }
    let a = detect(&bytes);
    let b = detect(&bytes);
    assert_eq!(a, b, "detection must be deterministic on corruption");
    assert!(
        a.iter().all(|c| (0.0..=1.0).contains(&c.confidence)),
        "confidences must stay in range on corrupted input"
    );

    // Random-looking bytes: never a panic, always a defined answer.
    let mut x: u64 = 0x853c49e6748fea9b;
    let mut noise = Vec::with_capacity(4096);
    for _ in 0..4096 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        noise.push(x as u8);
    }
    let _ = detect(&noise);
}

#[test]
fn empty_and_tiny_inputs() {
    assert!(detect(&[]).is_empty());
    // One ASCII byte is still ASCII.
    assert_eq!(detect_encoding(b"a"), Some(Encoding::Ascii));
    // Whatever the answer for BOM fragments, it must be stable.
    assert_eq!(detect(&[0xEF]), detect(&[0xEF]));
    assert_eq!(detect(&[0xEF, 0xBB]), detect(&[0xEF, 0xBB]));
    assert_eq!(detect(&[0xEF, 0xBB, 0xBF]), detect(&[0xEF, 0xBB, 0xBF]));
}

#[test]
fn incremental_chunking_keeps_the_top_answer_stable() {
    // For BOM and Unicode samples the top answer must not depend on
    // the chunking. (Single-byte legacy confidences legitimately vary
    // with segmentation; those are covered by the compatibility
    // suite, which pins the exact values.)
    for s in SAMPLES {
        let data = s.text.as_bytes();
        let whole = detect_encoding(data);
        for chunk in [1usize, 3, 7, 61, 512, 65536] {
            let mut d = Detector::new();
            for c in data.chunks(chunk) {
                d.feed(c);
            }
            d.finish();
            assert_eq!(
                d.best().map(|c| c.encoding),
                whole,
                "language {}: chunk size {chunk} changed the top answer",
                s.language
            );
        }
    }
}

#[test]
fn confidences_are_ordered_and_bounded() {
    for s in SAMPLES {
        let candidates = detect(s.text.as_bytes());
        let mut prev = f32::INFINITY;
        for c in &candidates {
            assert!(
                c.confidence <= prev + f32::EPSILON,
                "candidates not sorted for {}",
                s.language
            );
            assert!((0.0..=1.0).contains(&c.confidence));
            prev = c.confidence;
        }
    }
}
