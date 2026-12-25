#![cfg(not(feature = "full-breadth"))]
// the upstream-parity contract certifies DEFAULT builds against the reference's frozen candidate lists; the `full-breadth` feature is the documented opt-in deviation from exactly that contract, so the parity suites compile empty in feature builds.

//! Differential parity test against the committed golden expectations.
//!
//! The corpus under `tests/corpus/` is upstream uchardet's test data and
//! the goldens in `goldens_data.rs` were produced by running the upstream
//! implementation (the oracle) over exactly these files. This test feeds
//! each file through EncodeDetect with the same 64 KiB chunking the upstream
//! CLI uses and requires the full candidate list — encoding, language and
//! confidence — to match.

mod goldens_data;

use encode_detect::Detector;

const BUFFER_SIZE: usize = 65536;

fn detect_file(path: &str) -> Vec<(String, Option<String>, f32)> {
    let data = std::fs::read(path).unwrap();
    let mut d = Detector::new();
    for chunk in data.chunks(BUFFER_SIZE) {
        d.feed(chunk);
    }
    d.finish();
    d.candidates()
        .iter()
        .map(|c| {
            (
                c.encoding.name().to_string(),
                c.language.map(|l| l.to_string()),
                c.confidence,
            )
        })
        .collect()
}

#[test]
fn full_corpus_matches_upstream_candidate_lists() {
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    let mut checked = 0usize;

    for (rel, expected) in goldens_data::GOLDENS {
        let path = format!("{manifest}/{rel}");
        let mine = detect_file(&path);

        let expected: Vec<(&str, &str, f32)> = expected
            .split('\n')
            .filter(|l| !l.is_empty())
            .map(|l| {
                let mut it = l.splitn(3, '|');
                let enc = it.next().unwrap();
                let lang = it.next().unwrap();
                let conf: f32 = it.next().unwrap().parse().unwrap();
                (enc, lang, conf)
            })
            .collect();

        assert_eq!(
            mine.len(),
            expected.len(),
            "{rel}: candidate count differs\n  expected: {expected:?}\n  mine:     {mine:?}"
        );
        for (i, (m, e)) in mine.iter().zip(expected.iter()).enumerate() {
            assert_eq!(
                m.0, e.0,
                "{rel}: candidate {i} encoding: expected {}, got {}",
                e.0, m.0
            );
            let expected_lang = if e.1 == "-" { None } else { Some(e.1) };
            assert_eq!(
                m.1.as_deref(),
                expected_lang,
                "{rel}: candidate {i} language"
            );
            assert!(
                (m.2 - e.2).abs() < 1e-6,
                "{rel}: candidate {i} confidence: expected {}, got {}",
                e.2,
                m.2
            );
        }
        checked += 1;
    }
    assert_eq!(checked, 158, "corpus file count");
}

#[test]
fn known_upstream_misdetections_are_reproduced() {
    // These are upstream's known-broken cases (skipped by upstream's own
    // CTest). The mission is behavioural parity, so EncodeDetect must report
    // exactly what upstream reports, not what the filename says.
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    for (rel, expected_first) in [
        ("da/iso-8859-1.txt", "ISO-8859-15"),
        ("es/iso-8859-15.txt", "ISO-8859-1"),
        ("he/iso-8859-8.txt", "WINDOWS-1255"),
        ("ja/utf-16be.txt", "UTF-8"),
        ("ja/utf-16le.txt", "UTF-8"),
        // GB18030 sample: upstream's best candidate is WINDOWS-1251/mk;
        // GB18030 remains in the candidate list.
        ("zh/gb18030.txt", "WINDOWS-1251"),
    ] {
        let mine = detect_file(&format!("{manifest}/{rel}"));
        assert_eq!(
            mine[0].0, expected_first,
            "{rel}: upstream reports {expected_first} here"
        );
        if rel == "zh/gb18030.txt" {
            assert!(
                mine.iter()
                    .any(|c| c.0 == "GB18030" && c.1.as_deref() == Some("zh")),
                "GB18030/zh must still appear among the candidates"
            );
        }
    }
}
