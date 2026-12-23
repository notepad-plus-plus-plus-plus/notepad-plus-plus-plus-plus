//! Hints and policy: the Phase 3 acceptance suite.
//!
//! Every test below is justified by measured behaviour on the
//! labelled corpus (the roadmap's acceptance bar for Phase 3):
//! the region/TLD priors (including the language flip they cause on
//! a genuinely ambiguous sample), the allow/deny encoding filter
//! (denied encodings never run and never answer — verified through
//! behaviour and by the in-module instrumentation tests of the
//! groups), the UTF-8 legacy-sniffing policy, the ISO-2022-JP
//! posture, the honest-silence cases, and the guarantee that hints
//! never touch compat answers.

use encode_detect::{Detector, Encoding, Hints, Method, Region, Utf8Policy, detect};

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

fn hinted_detect(data: &[u8], hints: &Hints) -> Vec<encode_detect::Candidate> {
    let mut d = Detector::modern_with_hints(hints);
    d.feed(data);
    d.finish();
    d.candidates().to_vec()
}

fn conf_of(cands: &[encode_detect::Candidate], encoding: Encoding) -> Option<f32> {
    cands
        .iter()
        .find(|c| c.encoding == encoding)
        .map(|c| c.confidence)
}

// ------------------------------------------------------------ tables ----

#[test]
fn tld_region_classification() {
    // The bake-off-level agreement: the same input TLD maps to the
    // region defaults a region-aware detector expects (chardetng's
    // .cn → Simplified, .tw → Traditional, … — same classification,
    // EncodeDetect's own taxonomy and profile data).
    assert_eq!(Region::from_tld(b"cn"), Some(Region::SimplifiedChinese));
    assert_eq!(Region::from_tld(b"tw"), Some(Region::TraditionalChinese));
    assert_eq!(Region::from_tld(b"hk"), Some(Region::TraditionalChinese));
    assert_eq!(Region::from_tld(b"jp"), Some(Region::Japan));
    assert_eq!(Region::from_tld(b"kr"), Some(Region::Korea));
    assert_eq!(Region::from_tld(b"ru"), Some(Region::Cis));
    assert_eq!(Region::from_tld(b"ua"), Some(Region::Cis));
    assert_eq!(Region::from_tld(b"gr"), Some(Region::Greece));
    assert_eq!(Region::from_tld(b"tr"), Some(Region::Turkey));
    assert_eq!(Region::from_tld(b"il"), Some(Region::Israel));
    assert_eq!(Region::from_tld(b"vn"), Some(Region::Vietnam));
    assert_eq!(Region::from_tld(b"th"), Some(Region::Thailand));
    assert_eq!(Region::from_tld(b"ge"), Some(Region::Georgia));
    assert_eq!(Region::from_tld(b"pl"), Some(Region::CentralEurope));
    assert_eq!(Region::from_tld(b"lt"), Some(Region::Baltic));
    // Generic TLDs carry no prior:
    assert_eq!(Region::from_tld(b"com"), None);
    assert_eq!(Region::from_tld(b"org"), None);
}

#[test]
fn hints_builder_is_fluent_and_inspectable() {
    let mut hints = Hints::new();
    hints
        .weigh_language("ru", 0.1)
        .set_region(Region::Cis)
        .tld(b"ru")
        .deny(&[Encoding::Utf8])
        .utf8_policy(Utf8Policy::Deny);
    assert_eq!(hints.region(), Some(Region::Cis));
    hints.clear_region();
    assert_eq!(hints.region(), None);
    // An unknown TLD leaves the region unchanged (deliberate):
    hints.set_region(Region::Greece);
    hints.tld(b"com");
    assert_eq!(hints.region(), Some(Region::Greece));
}

// ------------------------------------------------------- no-op guards ----

#[test]
fn empty_hints_equal_modern_mode() {
    // No hints must be exactly Modern mode: same answers, confidences
    // and order (the mask is all-true and no weights are active).
    for file in [
        "ru/koi8-r.txt",
        "zh/big5.txt",
        "ja/shift_jis.txt",
        "el/cp737.txt",
    ] {
        let data = corpus(file);
        assert_eq!(
            modern_detect(&data),
            hinted_detect(&data, &Hints::new()),
            "{file}"
        );
    }
}

#[test]
fn compat_mode_is_untouched_by_the_hints_api() {
    // Compat detectors take no hints by construction (there is no
    // compat-with-hints entry point); the compat answers themselves
    // are byte-identical to the one-shot API, pinned by the other
    // suites — this test pins the mode contract:
    let data = corpus("ru/koi8-r.txt");
    let mut d = Detector::new();
    assert_eq!(d.mode(), encode_detect::Mode::Compat);
    d.feed(&data);
    d.finish();
    assert_eq!(d.best().unwrap().encoding_name(), "KOI8-R");
    assert_eq!(
        d.best().unwrap().encoding_name(),
        detect(&data)[0].encoding_name()
    );
}

// ----------------------------------------------------- region priors ----

#[test]
fn cis_prior_flips_the_ambiguous_short_cyrillic_sample() {
    // The known genuinely ambiguous sample: unhinted, the best
    // language on "Утро в маленьком портовом городе" is Ukrainian
    // (the reference's own ranking); the .ru TLD prior flips the
    // language to Russian without changing the UTF-8 answer.
    let short_ru = "Утро в маленьком портовом городе".as_bytes();
    let plain = modern_detect(short_ru);
    assert_eq!(plain[0].encoding, Encoding::Utf8);
    assert_eq!(plain[0].language, Some("uk"));

    let mut hints = Hints::new();
    hints.tld(b"ru");
    let hinted = hinted_detect(short_ru, &hints);
    assert_eq!(hinted[0].encoding, Encoding::Utf8);
    assert_eq!(hinted[0].language, Some("ru"));
    // The encoding answer never changed — only the language ranking
    // tilted, exactly what a prior is for.
    assert_eq!(plain[0].encoding, hinted[0].encoding);
}

#[test]
fn region_prior_separates_the_greek_tie() {
    // Measured: unhinted, ISO-8859-7 and WINDOWS-1253 tie exactly
    // (0.8522764) on the Greek corpus; the Greece prior separates
    // them (ISO-8859-7 0.98438 vs WINDOWS-1253 0.97500), tilting the
    // tie toward the region-typical encoding.
    let data = corpus("el/iso-8859-7.txt");
    let plain = modern_detect(&data);
    let iso = conf_of(&plain, Encoding::Iso8859_7).unwrap();
    let w12 = conf_of(&plain, Encoding::Windows1253).unwrap();
    assert_eq!(iso, w12, "unhinted: the measured tie");

    let mut hints = Hints::new();
    hints.set_region(Region::Greece);
    let hinted = hinted_detect(&data, &hints);
    let iso_h = conf_of(&hinted, Encoding::Iso8859_7).unwrap();
    let w12_h = conf_of(&hinted, Encoding::Windows1253).unwrap();
    assert!(iso_h > w12_h, "prior separates the tie");
    assert!((iso_h - 0.98437923).abs() < 1e-4, "measured lift {iso_h}");
    assert!((w12_h - 0.97500414).abs() < 1e-4, "measured lift {w12_h}");
    assert_eq!(hinted[0].encoding, Encoding::Iso8859_7);
}

#[test]
fn region_prior_separates_the_thai_tie() {
    // Measured: TIS-620 and ISO-8859-11 tie unhinted (0.7265004);
    // the Thailand prior lifts TIS-620 (0.83111644) above
    // ISO-8859-11 (0.82312495).
    let data = corpus("th/tis-620.txt");
    let plain = modern_detect(&data);
    assert_eq!(
        conf_of(&plain, Encoding::Tis620).unwrap(),
        conf_of(&plain, Encoding::Iso8859_11).unwrap(),
        "unhinted: the measured tie"
    );

    let mut hints = Hints::new();
    hints.set_region(Region::Thailand);
    let hinted = hinted_detect(&data, &hints);
    assert!(
        conf_of(&hinted, Encoding::Tis620).unwrap()
            > conf_of(&hinted, Encoding::Iso8859_11).unwrap()
    );
    assert_eq!(hinted[0].encoding, Encoding::Tis620);
}

#[test]
fn region_priors_lift_region_typical_answers() {
    // The priors must lift the region-typical top answer's
    // confidence (measured values, profile-pinned) without changing
    // the encoding — for a spread of regions.
    let cases: &[(&str, Region, Encoding, f32, f32)] = &[
        // (corpus file, region, expected top, unhinted conf, hinted conf)
        ("ko/uhc.smi", Region::Korea, Encoding::Uhc, 0.7, 0.8085),
        (
            "ja/shift_jis.txt",
            Region::Japan,
            Encoding::ShiftJis,
            0.7,
            0.8085,
        ),
        (
            "ar/windows-1256.txt",
            Region::ArabWorld,
            Encoding::Windows1256,
            0.8299726,
            0.95861834,
        ),
        (
            "he/windows-1255.txt",
            Region::Israel,
            Encoding::Windows1255,
            0.81161934,
            0.94634813,
        ),
        (
            "lt/iso-8859-13.txt",
            Region::Baltic,
            Encoding::Iso8859_13,
            0.8897731,
            0.98088574,
        ),
        (
            "vi/windows-1258.txt",
            Region::Vietnam,
            Encoding::Windows1258,
            0.6443253,
            0.7371082,
        ),
        (
            "tr/iso-8859-9.txt",
            Region::Turkey,
            Encoding::Iso8859_9,
            0.8718824,
            0.9974334,
        ),
    ];
    for &(file, region, expected, plain_conf, hinted_conf) in cases {
        let data = corpus(file);
        let plain = modern_detect(&data);
        assert_eq!(plain[0].encoding, expected, "{file}: unhinted top");
        assert!((plain[0].confidence - plain_conf).abs() < 1e-4, "{file}");

        let mut hints = Hints::new();
        hints.set_region(region);
        let hinted = hinted_detect(&data, &hints);
        assert_eq!(
            hinted[0].encoding, expected,
            "{file}: top unchanged by prior"
        );
        assert!(
            (hinted[0].confidence - hinted_conf).abs() < 1e-4,
            "{file}: measured lift {}, expected {hinted_conf}",
            hinted[0].confidence
        );
    }
}

#[test]
fn tld_prior_lifts_the_region_typical_cjk_ranking() {
    // A truncated Simplified-Chinese sample is ambiguous junk to the
    // single-byte models (the honest state of the statistics); the
    // .cn prior measurably lifts the GB18030 reading — rank 3 → 2
    // and confidence 0.7 → 0.8014 — which is exactly the region
    // default a .cn-aware detector applies to the same input.
    let gb = corpus("zh/gb18030.txt");
    let short: Vec<u8> = gb[..gb.len().min(300)].to_vec();
    let plain = modern_detect(&short);
    let rank_plain = plain
        .iter()
        .position(|c| c.encoding == Encoding::Gb18030)
        .unwrap();

    let mut hints = Hints::new();
    hints.tld(b"cn");
    let hinted = hinted_detect(&short, &hints);
    let rank_hinted = hinted
        .iter()
        .position(|c| c.encoding == Encoding::Gb18030)
        .unwrap();
    assert!(
        rank_hinted < rank_plain,
        "rank improves: {rank_hinted} < {rank_plain}"
    );
    assert!(
        conf_of(&hinted, Encoding::Gb18030).unwrap() > conf_of(&plain, Encoding::Gb18030).unwrap()
    );
    assert!((conf_of(&hinted, Encoding::Gb18030).unwrap() - 0.80135995).abs() < 1e-4);
}

#[test]
fn region_weights_survive_reset() {
    // The region language weights ride the reference-exact weighing
    // machinery, so they survive reset like user weights do.
    let short_ru = "Утро в маленьком портовом городе".as_bytes();
    let mut hints = Hints::new();
    hints.set_region(Region::Cis);
    let mut d = Detector::modern_with_hints(&hints);
    d.feed(short_ru);
    d.finish();
    let first = *d.best().unwrap();
    d.reset();
    assert_eq!(d.n_candidates(), 0);
    d.feed(short_ru);
    d.finish();
    assert_eq!(d.best().unwrap().language, first.language);
    assert_eq!(d.best().unwrap().encoding, first.encoding);
}

// --------------------------------------------------- encoding filter ----

#[test]
fn allow_list_restricts_the_answer_set() {
    // Allowing only windows-1251 on its own corpus sample leaves
    // exactly windows-1251 candidates; unhinted, the richer Modern
    // list also carries MAC-CYRILLIC and others.
    let data = corpus("ru/windows-1251.txt");
    let plain = modern_detect(&data);
    assert!(plain.iter().any(|c| c.encoding != Encoding::Windows1251));

    let mut hints = Hints::new();
    hints.allow(&[Encoding::Windows1251]);
    let hinted = hinted_detect(&data, &hints);
    assert!(!hinted.is_empty());
    assert!(hinted.iter().all(|c| c.encoding == Encoding::Windows1251));
    assert_eq!(hinted[0].encoding, Encoding::Windows1251);
    assert_eq!(hinted[0].language, Some("ru"));
    assert!(
        (hinted[0].confidence - 0.8636415).abs() < 1e-4,
        "the winner's own confidence is unchanged"
    );
}

#[test]
fn deny_removes_exactly_the_denied_answer() {
    // Denying KOI8-R on the koi8-r corpus removes KOI8-R from the
    // candidate list; the rest of the ranking survives (measured:
    // the UTF-8 statistical readings of these bytes then lead).
    let data = corpus("ru/koi8-r.txt");
    assert_eq!(modern_detect(&data)[0].encoding, Encoding::Koi8R);

    let mut hints = Hints::new();
    hints.deny(&[Encoding::Koi8R]);
    let hinted = hinted_detect(&data, &hints);
    assert!(hinted.iter().all(|c| c.encoding != Encoding::Koi8R));
    assert!(!hinted.is_empty());
    assert_ne!(hinted[0].encoding, Encoding::Koi8R);
}

#[test]
fn allow_cannot_promote_a_rejected_encoding() {
    // The filter removes competition; it never promotes an encoding
    // the statistical core rejected. The Shift-JIS state machine
    // rejects the Cyrillic sample outright (NotMe — its confidence
    // is dead), so allowing only Shift-JIS answers nothing. (A
    // merely *weak* reading like Big5's 0.43 on the same bytes does
    // survive an allow list — the filter is honest about scores,
    // not a promoter.)
    let data = corpus("ru/windows-1251.txt");
    let mut hints = Hints::new();
    hints.allow(&[Encoding::ShiftJis]);
    let hinted = hinted_detect(&data, &hints);
    assert!(hinted.is_empty());

    // UTF-16 without a BOM is unreachable by construction:
    let koi = corpus("ru/koi8-r.txt");
    let mut hints2 = Hints::new();
    hints2.allow(&[Encoding::Utf16]);
    assert!(hinted_detect(&koi, &hints2).is_empty());
}

#[test]
fn empty_allow_list_reports_nothing() {
    let data = corpus("ru/koi8-r.txt");
    let mut hints = Hints::new();
    hints.allow(&[]);
    assert!(hinted_detect(&data, &hints).is_empty());
    // Pure ASCII too:
    assert!(hinted_detect(b"hello", &hints).is_empty());
}

#[test]
fn hebrew_allow_iso8859_8_only_is_honest_silence() {
    // The Hebrew sample's final-letter statistics decide logical
    // (WINDOWS-1255); the answer-level filter then drops the
    // landing-on-denied name rather than lying about the direction.
    // Empty is the honest answer.
    let data = corpus("he/windows-1255.txt");
    assert_eq!(modern_detect(&data)[0].encoding, Encoding::Windows1255);

    let mut hints = Hints::new();
    hints.allow(&[Encoding::Iso8859_8]);
    let hinted = hinted_detect(&data, &hints);
    assert!(hinted.is_empty());
}

// ------------------------------------------------------- policies ----

#[test]
fn utf8_policy_deny_sniffs_legacy_content() {
    // Valid UTF-8 that would answer UTF-8 unhinted falls through to
    // the legacy statistical ranking when UTF-8 is denied — the
    // legacy-content sniffing posture (measured: the French sample's
    // top becomes an IBM865/ISO Latin reading).
    let fr = "Café au lait déjà vu, s'il vous plaît.".as_bytes();
    assert_eq!(modern_detect(fr)[0].encoding, Encoding::Utf8);

    let mut hints = Hints::new();
    hints.utf8_policy(Utf8Policy::Deny);
    let hinted = hinted_detect(fr, &hints);
    assert!(hinted.iter().all(|c| c.encoding != Encoding::Utf8));
    assert!(!hinted.is_empty(), "the legacy ranking answers instead");
}

#[test]
fn utf8_bom_denied_falls_through_to_legacy() {
    // A denied UTF-8 BOM must not shortcut the answer (and must not
    // be re-reported through any other name): the bytes fall through
    // to the legacy statistical ranking.
    let bom = b"\xEF\xBB\xBF\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE";
    assert_eq!(modern_detect(bom)[0].method, Method::Bom);

    let mut hints = Hints::new();
    hints.utf8_policy(Utf8Policy::Deny);
    let hinted = hinted_detect(bom, &hints);
    assert!(hinted.iter().all(|c| c.encoding != Encoding::Utf8));
    assert!(hinted.iter().all(|c| c.method != Method::Bom));
    assert!(!hinted.is_empty());
}

#[test]
fn utf32_bom_denied_is_not_rereported_as_utf16() {
    // The four-byte UTF-32LE BOM pattern with UTF-32 denied is
    // suppressed entirely — it must not be laundered into a UTF-16
    // answer (the pattern is UTF-32 evidence).
    let bom32 = b"\xFF\xFE\x00\x00\x61\x00\x00\x00";
    assert_eq!(modern_detect(bom32)[0].encoding, Encoding::Utf32);

    let mut hints = Hints::new();
    hints.deny(&[Encoding::Utf32]);
    let hinted = hinted_detect(bom32, &hints);
    assert!(hinted.iter().all(|c| c.encoding != Encoding::Utf32));
    assert!(
        hinted.iter().all(|c| c.encoding != Encoding::Utf16),
        "no UTF-16 laundering"
    );
}

#[test]
fn ascii_stays_allowed_under_utf8_deny() {
    // ASCII is a subset of every legacy charset; denying UTF-8 does
    // not forbid the pure-7-bit answer.
    let mut hints = Hints::new();
    hints.utf8_policy(Utf8Policy::Deny);
    let hinted = hinted_detect(b"plain ascii text", &hints);
    assert_eq!(hinted[0].encoding, Encoding::Ascii);
}

#[test]
fn nbsp_with_iso8859_1_denied_reports_nothing() {
    // ASCII + NBSP is ISO-8859-1 evidence; with ISO-8859-1 denied
    // the detector reports nothing rather than claiming ASCII over
    // the NBSP byte.
    let mut hints = Hints::new();
    hints.deny(&[Encoding::Iso8859_1]);
    let hinted = hinted_detect(b"text with nbsp\xA0inside", &hints);
    assert!(hinted.is_empty());
}

#[test]
fn iso_2022_jp_policy() {
    // Unhinted, the ISO-2022-JP corpus answers ISO-2022-JP (0.99,
    // the escape machine's positive). With the policy denied the
    // machine never runs, and the undetected-escape fallback
    // honestly answers ASCII (Method::Heuristic).
    let data = corpus("ja/iso-2022-jp.txt");
    assert_eq!(modern_detect(&data)[0].encoding, Encoding::Iso2022Jp);

    let mut hints = Hints::new();
    hints.iso_2022_jp(encode_detect::Iso2022JpPolicy::Deny);
    let hinted = hinted_detect(&data, &hints);
    assert_eq!(hinted[0].encoding, Encoding::Ascii);
    assert_eq!(hinted[0].method, Method::Heuristic);
}

#[test]
fn bomless_heuristic_respects_the_filter() {
    // The opt-in BOM-less UTF-16 heuristic answers only when its
    // encoding is allowed: with UTF-16 denied the heuristic stays
    // silent (the input then falls to the statistical ranking).
    let le: Vec<u8> = b"BOM-less text here".iter().flat_map(|&c| [c, 0]).collect();
    let mut hints = Hints::new();
    hints.deny(&[Encoding::Utf16]);
    let mut d = Detector::modern_with_hints(&hints);
    d.set_bomless_utf16_32(true);
    d.feed(&le);
    d.finish();
    assert!(d.candidates().iter().all(|c| c.encoding != Encoding::Utf16));
}

// --------------------------------------------------- semantics edges ----

#[test]
fn prior_boosted_confidence_stays_a_ranking_score() {
    // Language weights are the reference-exact machinery: a boost
    // can legitimately carry confidence above 1.0 (the reference's
    // own weighing does exactly this); the calibrated mapping then
    // reports its top estimate.
    let short_ru = "Утро в маленьком портовом городе".as_bytes();
    let mut hints = Hints::new();
    hints.set_region(Region::Cis);
    let hinted = hinted_detect(short_ru, &hints);
    assert!(hinted[0].confidence > 1.0);
    assert_eq!(hinted[0].calibrated_confidence(), 1.0);
}

#[test]
fn explicit_language_weight_overrides_the_region_prior() {
    // The caller's word wins: setting a weight for the same
    // language after the region replaces the prior for it.
    let short_ru = "Утро в маленьком портовом городе".as_bytes();
    let mut hints = Hints::new();
    hints.set_region(Region::Cis);
    hints.weigh_language("ru", 0.0);
    let hinted = hinted_detect(short_ru, &hints);
    // Russian is annihilated; Ukrainian resurfaces as the answer's
    // language (it was the unhinted winner).
    assert_ne!(hinted[0].language, Some("ru"));
    assert_eq!(hinted[0].encoding, Encoding::Utf8);
}

#[test]
fn denied_encoding_never_appears_across_the_corpus() {
    // Sweep: for a spread of corpus samples, denying the sample's
    // true encoding removes exactly that answer everywhere.
    let cases: &[(&str, Encoding)] = &[
        ("ru/koi8-r.txt", Encoding::Koi8R),
        ("ru/windows-1251.txt", Encoding::Windows1251),
        ("el/iso-8859-7.txt", Encoding::Iso8859_7),
        ("tr/iso-8859-9.txt", Encoding::Iso8859_9),
        ("zh/big5.txt", Encoding::Big5),
        ("ja/shift_jis.txt", Encoding::ShiftJis),
        ("ko/uhc.smi", Encoding::Uhc),
    ];
    for &(file, encoding) in cases {
        let data = corpus(file);
        let mut hints = Hints::new();
        hints.deny(&[encoding]);
        let hinted = hinted_detect(&data, &hints);
        assert!(
            hinted.iter().all(|c| c.encoding != encoding),
            "{file}: denied {encoding:?} must never be reported"
        );
    }
}
