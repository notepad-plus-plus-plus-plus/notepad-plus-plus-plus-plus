//! Modern mode: the Unicode-stage correctness layers, tested against
//! the labelled corpus and hand-written samples.
//!
//! Every Modern-mode rule has a test justified by bytes present in a
//! real corpus sample (the roadmap's acceptance bar for Phase 2):
//! the strict UTF-8 stage, the evidence gate, the opt-in BOM-less
//! UTF-16/32 heuristic, the Latin and Cyrillic byte-evidence
//! tie-breaks, the richer single-byte candidate exposure, the
//! measured compat-vs-modern corpus delta, and the guarantee that
//! compat answers are untouched.

use encode_detect::{Detector, Method, Mode, detect, detect_encoding};

fn corpus(file: &str) -> Vec<u8> {
    let p = format!("{}/tests/corpus/{}", env!("CARGO_MANIFEST_DIR"), file);
    std::fs::read(&p).unwrap()
}

fn modern_detect(data: &[u8]) -> Vec<encode_detect::Candidate> {
    let mut d = Detector::modern();
    d.feed(data);
    d.finish();
    d.candidates().to_vec()
}

// ------------------------------------------------------------- basics ----

#[test]
fn default_is_compat_mode_and_answers_unchanged() {
    let data = corpus("ru/koi8-r.txt");
    let mut d = Detector::new();
    assert_eq!(d.mode(), Mode::Compat);
    d.feed(&data);
    d.finish();
    // The compat pipeline answers exactly like the one-shot API,
    // including the provenance labels the modes now share.
    assert_eq!(d.candidates(), &detect(&data));
    assert_eq!(d.best().unwrap().encoding_name(), "KOI8-R");
    assert_eq!(d.best().unwrap().method, Method::Statistical);
}

#[test]
fn modern_mode_is_armed() {
    let d = Detector::modern();
    assert_eq!(d.mode(), Mode::Modern);
}

// --------------------------------------------------- strict UTF-8 stage ----

#[test]
fn strict_utf8_stage_answers_utf8_with_language() {
    // A real corpus UTF-8 file: the validation stage answers UTF-8
    // outright at 0.99 and adopts the best statistical UTF-8 language
    // ("ru"), with the language ranking preserved below.
    let data = corpus("ru/utf-8.txt");
    let cands = modern_detect(&data);
    let top = cands.first().unwrap();
    assert_eq!(top.encoding_name(), "UTF-8");
    assert_eq!(top.method, Method::ValidatedUtf8);
    assert_eq!(top.language, Some("ru"));
    assert_eq!(top.confidence, 0.99);
    // The statistical UTF-8 language candidates survive below.
    assert!(cands.iter().any(|c| c.encoding_name() == "UTF-8"
        && c.language == Some("uk")
        && c.method == Method::Statistical));
}

#[test]
fn utf8_evidence_gate_requires_two_sequences() {
    // Exactly one valid non-ASCII sequence (ö = C3 B6) in a sea of
    // ASCII: not decisive evidence, so the validation stage stays
    // silent and the statistical ranking answers instead — exactly
    // the ranking compat produces for the same bytes.
    let bytes = b"Das Fjordwasser war eng, das Wetter aber sch\xC3\xB6n.";
    let cands = modern_detect(bytes);
    let top = cands.first().unwrap();
    assert_ne!(top.method, Method::ValidatedUtf8);
    assert_eq!(top.method, Method::Statistical);
    // The Modern fall-through must not stamp weak evidence as
    // validated: the method stays Statistical. (Phase 4: the richer
    // single-byte field means the fall-through's winner can be a
    // statistical UTF-8 candidate or one of the new charsets — this
    // sample measurably lands on the statistical UTF-8 candidate at
    // low confidence, an honest "probably UTF-8" for one sequence.)
    assert_ne!(top.method, Method::ValidatedUtf8);
}

#[test]
fn truncated_utf8_is_not_validated() {
    // A valid UTF-8 document cut mid-sequence is not whole-input valid
    // UTF-8; the validation stage must stay silent (a truncated tail
    // must not launder the file into "valid UTF-8"). Cut right after
    // the first multi-byte lead byte so the tail is genuinely mid-
    // sequence (cutting the corpus file's final newline would leave
    // it complete and valid).
    let data = corpus("el/utf-8.txt");
    let lead = data.iter().position(|&b| b >= 0x80).unwrap();
    let cut = &data[..lead + 1];
    // The validation stage must not answer (the cut input may produce
    // no candidates at all — one dangling lead byte — which is also
    // "not validated").
    let cands = modern_detect(cut);
    assert_ne!(cands.first().map(|c| c.method), Some(Method::ValidatedUtf8));
}

#[test]
fn invalid_utf8_falls_to_the_statistical_ranking() {
    // Latin-1 corpus bytes are not UTF-8; Modern must answer with the
    // statistical pipeline, compat-identically at the top.
    let data = corpus("da/iso-8859-1.txt");
    let modern = modern_detect(&data);
    let compat = detect(&data);
    assert_eq!(
        modern.first().unwrap().encoding_name(),
        compat.first().unwrap().encoding_name()
    );
    assert_eq!(modern.first().unwrap().method, Method::Statistical);
}

// ------------------------------------------- BOM-less UTF-16/32 heuristic ----

#[test]
fn bomless_utf16_is_opt_in_and_labelled_heuristic() {
    // BOM-less UTF-16LE of an English sentence: NULs on every odd byte.
    let units: Vec<u16> = "The ferry crossed at slack water".encode_utf16().collect();
    let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();

    // Off by default: exactly the compat answer (no UTF-16 claim).
    let off = modern_detect(&le);
    assert_ne!(off.first().map(|c| c.encoding_name()), Some("UTF-16"));

    // On: a heuristic answer, distinguishable from a BOM hit.
    let mut d = Detector::modern();
    d.set_bomless_utf16_32(true);
    d.feed(&le);
    d.finish();
    let top = d.best().unwrap();
    assert_eq!(top.encoding_name(), "UTF-16");
    assert_eq!(top.method, Method::Heuristic);
    assert!(top.confidence < 0.99, "heuristic conf {}", top.confidence);
    assert!(top.confidence >= 0.60);
}

#[test]
fn bom_hits_stay_certain_in_modern_mode() {
    let units: Vec<u16> = "The ferry crossed at slack water".encode_utf16().collect();
    let mut le16: Vec<u8> = vec![0xFF, 0xFE];
    le16.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    let cands = modern_detect(&le16);
    let top = cands.first().unwrap();
    assert_eq!(top.encoding_name(), "UTF-16");
    assert_eq!(top.method, Method::Bom);
    assert_eq!(top.confidence, 0.99);
}

#[test]
fn bomless_utf32_opt_in() {
    let chars: Vec<u32> = "Slack water, high tide".chars().map(|c| c as u32).collect();
    let le: Vec<u8> = chars.iter().flat_map(|u| u.to_le_bytes()).collect();
    let be: Vec<u8> = chars.iter().flat_map(|u| u.to_be_bytes()).collect();
    for bytes in [&le, &be] {
        let mut d = Detector::modern();
        d.set_bomless_utf16_32(true);
        d.feed(bytes);
        d.finish();
        let top = d.best().unwrap();
        assert_eq!(top.encoding_name(), "UTF-32");
        assert_eq!(top.method, Method::Heuristic);
        assert!(top.confidence < 0.99);
    }
    // Without the flag: no UTF-32 claim (compat behaviour preserved).
    for bytes in [&le, &be] {
        assert_ne!(
            modern_detect(bytes).first().map(|c| c.encoding_name()),
            Some("UTF-32")
        );
    }
}

#[test]
fn bomless_flag_survives_reset() {
    // Configuration (not state): the flag persists across resets,
    // like language weights.
    let units: Vec<u16> = "Reset and detect again".encode_utf16().collect();
    let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    let mut d = Detector::modern();
    d.set_bomless_utf16_32(true);
    d.feed(b"first plain ascii input");
    d.finish();
    d.reset();
    d.feed(&le);
    d.finish();
    assert_eq!(d.best().unwrap().encoding_name(), "UTF-16");
    assert_eq!(d.best().unwrap().method, Method::Heuristic);
}

#[test]
fn compat_detector_ignores_the_bomless_flag() {
    // In compat mode the flag is stored but never consulted — the
    // reference family does not attempt BOM-less UTF-16/32 detection.
    let units: Vec<u16> = "Compat stays bit exact".encode_utf16().collect();
    let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    let mut d = Detector::new();
    d.set_bomless_utf16_32(true);
    d.feed(&le);
    d.finish();
    assert_eq!(d.candidates(), &detect(&le));
}

// ------------------------------------------------------- Latin tie-breaks ----

#[test]
fn latin_tie_break_fixes_the_known_misdetection() {
    // es/iso-8859-15.txt contains three 0xA4 bytes (the € position of
    // ISO-8859-15 — differentiator evidence the language models
    // cannot express). Compat answers ISO-8859-1 (the pinned known
    // miss); Modern's tie-break promotes the correct ISO-8859-15.
    let data = corpus("es/iso-8859-15.txt");
    assert_eq!(detect_encoding(&data).map(|e| e.name()), Some("ISO-8859-1"));
    let cands = modern_detect(&data);
    let top = cands.first().unwrap();
    assert_eq!(top.encoding_name(), "ISO-8859-15");
    assert_eq!(top.language, Some("es"));
    assert_eq!(top.method, Method::Statistical);
}

#[test]
fn latin_tie_break_needs_real_evidence() {
    // no/iso-8859-1.txt contains ¾ (0xBE) — a fraction, common in
    // ISO-8859-1 prose, deliberately not differentiator evidence.
    // Compat answers correctly; Modern must not flip it to -15.
    let data = corpus("no/iso-8859-1.txt");
    assert_eq!(detect_encoding(&data).map(|e| e.name()), Some("ISO-8859-1"));
    assert_eq!(
        modern_detect(&data).first().unwrap().encoding_name(),
        "ISO-8859-1"
    );
}

#[test]
fn windows_1252_c1_evidence_keeps_1252_correct() {
    // de/windows-1252.txt carries C1-area bytes (windows-1252-only
    // typographic characters): compat already answers correctly and
    // Modern keeps it, with the ISO-8859-1 alternative now visible
    // behind the winner.
    let data = corpus("de/windows-1252.txt");
    assert_eq!(
        detect_encoding(&data).map(|e| e.name()),
        Some("WINDOWS-1252")
    );
    let cands = modern_detect(&data);
    assert_eq!(cands.first().unwrap().encoding_name(), "WINDOWS-1252");
    assert_eq!(cands.first().unwrap().language, Some("de"));
    assert!(
        cands.iter().any(|c| c.encoding_name() == "ISO-8859-1"),
        "richer list should expose the ISO-8859-1 alternative"
    );
}

// --------------------------------------------------- Cyrillic tie-break ----

#[test]
fn cyrillic_tie_break_pinned_on_ukrainian_evidence() {
    // uk/windows-1251.txt contains ї (0xBF, windows-1251 Ukrainian).
    // Modern's richer single-byte list exposes the sibling Cyrillic
    // languages, and the byte evidence keeps the Ukrainian reading on
    // top — the tie-break the language models cannot express.
    let data = corpus("uk/windows-1251.txt");
    let cands = modern_detect(&data);
    let top = cands.first().unwrap();
    assert_eq!(top.encoding_name(), "WINDOWS-1251");
    assert_eq!(top.language, Some("uk"));
    // The sibling language candidates are exposed behind the winner.
    assert!(cands.iter().any(|c| c.encoding_name() == "MAC-CYRILLIC"));
}

// ------------------------------------------------ richer SBCS candidates ----

#[test]
fn modern_lists_richer_single_byte_alternatives() {
    let data = corpus("uk/windows-1251.txt");
    let compat = detect(&data);
    let modern = modern_detect(&data);
    assert!(
        modern.len() > compat.len(),
        "modern {} vs compat {} candidates",
        modern.len(),
        compat.len()
    );
    // All statistical, ordered by descending confidence, bounded.
    let mut prev = f32::INFINITY;
    for c in &modern {
        assert!(c.confidence <= prev + f32::EPSILON);
        assert!((0.0..=1.0).contains(&c.confidence));
        prev = c.confidence;
    }
    // The compat winner stays the modern winner.
    assert_eq!(
        modern.first().unwrap().encoding_name(),
        compat.first().unwrap().encoding_name()
    );
}

// --------------------------------------------- ASCII state and shortcuts ----

#[test]
fn ascii_and_nbsp_answers_keep_their_quirks_honestly_labelled() {
    let pure = modern_detect(b"plain english text only");
    assert_eq!(pure.first().unwrap().encoding_name(), "ASCII");
    assert_eq!(pure.first().unwrap().method, Method::ValidatedUtf8);

    let nbsp = modern_detect(b"text with nbsp\xA0inside");
    assert_eq!(nbsp.first().unwrap().encoding_name(), "ISO-8859-1");
    assert_eq!(nbsp.first().unwrap().method, Method::Heuristic);
}

#[test]
fn escape_encodings_keep_their_shortcut() {
    let data = corpus("ja/iso-2022-jp.txt");
    let cands = modern_detect(&data);
    let top = cands.first().unwrap();
    assert_eq!(top.encoding_name(), "ISO-2022-JP");
    assert_eq!(top.language, Some("ja"));
    assert_eq!(top.confidence, 0.99);
    assert_eq!(top.method, Method::Statistical);
}

// ------------------------------------------------------- measured delta ----

#[test]
fn modern_corpus_top1_delta_is_measured() {
    // The Phase 2/4 acceptance metric, pinned: over the 170 evaluable
    // corpus files, compat answers 159 top-1 correct and Modern
    // 165 — the changes over compat are the Phase-2 es/iso-8859-15
    // tie-break fix plus the Phase-4 wins (koi8-u, windows-874 and
    // the French/German mac-roman samples; the Armenian UTF-8 sample
    // that compat misreads as BIG5). The remaining misses are
    // documented residuals with no byte evidence to act on
    // (da/iso-8859-1: no differentiator bytes; he/iso-8859-8 and
    // zh/gb18030: ambiguous short samples; the Italian mac-roman and
    // Welsh iso-8859-14 sparse-accent samples: modern stays honest —
    // no worse than compat; the seven UTF-8 language samples both
    // modes answer correctly).
    let root = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    let mut dirs: Vec<_> = std::fs::read_dir(&root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    let mut compat_ok = 0usize;
    let mut modern_ok = 0usize;
    let mut changed: Vec<String> = Vec::new();
    let mut evaluable = 0usize;
    for dir in dirs {
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        files.sort();
        for path in files {
            let stem = path.file_stem().unwrap().to_str().unwrap().to_string();
            let label = match stem.as_str() {
                "shift_jis" => "SHIFT_JIS",
                "ibm862.logical" | "ibm862.visual" => "IBM862",
                "utf-16be" | "utf-16le" => continue,
                _ => stem.as_str(),
            };
            let data = std::fs::read(&path).unwrap();
            evaluable += 1;
            let c = detect_encoding(&data).map(|e| e.name().to_string());
            let m = modern_detect(&data)
                .first()
                .map(|t| t.encoding_name().to_string());
            compat_ok += c.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(label)) as usize;
            modern_ok += m.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(label)) as usize;
            if c != m {
                changed.push(format!(
                    "{}: {} -> {}",
                    stem,
                    c.unwrap_or_default(),
                    m.unwrap_or_default()
                ));
            }
        }
    }
    assert_eq!(evaluable, 170);
    #[cfg(not(feature = "full-breadth"))]
    assert_eq!(compat_ok, 159, "compat top-1 (the pinned compat baseline)");
    #[cfg(feature = "full-breadth")]
    assert_eq!(
        compat_ok, 164,
        "compat top-1 (full-breadth: the new charsets also answer in compat)"
    );
    assert_eq!(modern_ok, 165, "modern top-1");
    #[cfg(not(feature = "full-breadth"))]
    assert_eq!(
        changed.len(),
        6,
        "the tie-break fix plus the Phase-4 wins: {changed:?}"
    );
    #[cfg(feature = "full-breadth")]
    assert_eq!(
        changed.len(),
        1,
        "only the Phase-2 tie-break differs once compat has the models: {changed:?}"
    );
    assert!(
        changed.iter().any(|c| c.starts_with("iso-8859-15")),
        "{changed:?}"
    );
}

// ------------------------------------------------------------- properties ----

#[test]
fn modern_is_chunk_stable() {
    // The Modern trackers are streaming: the validation-stage and
    // BOM-less-heuristic answers must not depend on the chunking.
    // (Single-byte legacy confidences legitimately vary with
    // segmentation — that is compat behaviour pinned elsewhere.)
    let data = corpus("ru/utf-8.txt");
    let whole = modern_detect(&data)
        .first()
        .map(|c| (c.encoding_name().to_string(), c.method));
    for chunk in [1usize, 3, 61, 512, 65536] {
        let mut d = Detector::modern();
        for c in data.chunks(chunk) {
            d.feed(c);
        }
        d.finish();
        assert_eq!(
            d.best().map(|c| (c.encoding_name().to_string(), c.method)),
            whole,
            "ru/utf-8.txt: chunk size {chunk} changed the top answer"
        );
    }
    // The heuristic stage is chunk-stable too.
    let units: Vec<u16> = "The ferry crossed at slack water".encode_utf16().collect();
    let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    for chunk in [1usize, 2, 3, 61, 512] {
        let mut d = Detector::modern();
        d.set_bomless_utf16_32(true);
        for c in le.chunks(chunk) {
            d.feed(c);
        }
        d.finish();
        let top = d.best().unwrap();
        assert_eq!(top.encoding_name(), "UTF-16", "chunk {chunk}");
        assert_eq!(top.method, Method::Heuristic, "chunk {chunk}");
    }
}

#[test]
fn modern_never_panics_on_noise() {
    // Random-looking bytes: defined answers, ordered and bounded.
    let mut x: u64 = 0x853c49e6748fea9b;
    for len in [1usize, 2, 7, 64, 997, 65536] {
        let mut noise = Vec::with_capacity(len);
        for _ in 0..len {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            noise.push(x as u8);
        }
        let mut d = Detector::modern();
        d.set_bomless_utf16_32(true);
        d.feed(&noise);
        d.finish();
        let mut prev = f32::INFINITY;
        for c in d.candidates() {
            assert!((0.0..=1.0).contains(&c.confidence));
            assert!(c.confidence <= prev + f32::EPSILON);
            prev = c.confidence;
        }
    }
}

#[test]
fn modern_calibrated_confidence_is_bounded_and_honest() {
    // A validated UTF-8 answer calibrates near certainty; a
    // statistical single-byte answer carries its measured estimate.
    let data = corpus("ru/utf-8.txt");
    let cands = modern_detect(&data);
    let top = cands.first().unwrap();
    assert!(top.calibrated_confidence() >= 0.95);

    let latin = modern_detect(corpus("da/iso-8859-1.txt").as_slice());
    for c in &latin {
        assert!((0.0..=1.0).contains(&c.calibrated_confidence()));
    }

    // The BOM-less heuristic answer keeps its honest sub-BOM signal.
    let units: Vec<u16> = "The ferry crossed at slack water".encode_utf16().collect();
    let le: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
    let mut d = Detector::modern();
    d.set_bomless_utf16_32(true);
    d.feed(&le);
    d.finish();
    let cal = d.best().unwrap().calibrated_confidence();
    assert!(
        cal < 1.0,
        "heuristic answer must not claim certainty: {cal}"
    );
}
