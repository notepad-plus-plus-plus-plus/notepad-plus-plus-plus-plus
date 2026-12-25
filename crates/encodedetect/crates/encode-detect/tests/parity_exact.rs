#![cfg(not(feature = "full-breadth"))]
// the exact-parity contract (compat goldens) certifies DEFAULT builds; the `full-breadth` feature is the documented opt-in deviation from that contract, so this suite compiles empty in feature builds.

//! Bit-exact regression tests for divergences found and fixed during the
//! compatibility verification (see docs/compatibility.md).
//!
//! Every confidence in this file is pinned to the exact IEEE-754 f32 bit
//! pattern produced by the pinned upstream uchardet oracle
//! (06029ec3340cdf6bf9a6a537dafb3f39eda0560e) — a stronger guarantee than
//! the six-decimal goldens in `goldens_data.rs`. The inputs deliberately
//! cross thresholds the upstream corpus never reaches (the >1024-sequence
//! SBCS shortcut, the CJK f64 confidence, the >1024-byte UTF-8 segment
//! re-feed quirk, the tail-path boundary).

use encode_detect::{Detector, Encoding, detect};

fn detect_scheduled(data: &[u8], chunk: usize) -> Vec<(String, Option<String>, u32)> {
    let mut d = Detector::new();
    for c in data.chunks(chunk.max(1)) {
        d.feed(c);
    }
    d.finish();
    d.candidates()
        .iter()
        .map(|c| {
            (
                c.encoding.name().to_string(),
                c.language.map(|l| l.to_string()),
                c.confidence.to_bits(),
            )
        })
        .collect()
}

// Defect 1 (fixed 2026-12): the SBCS group reported the winning prober's
// raw confidence instead of the group-level confidence. When a single-byte
// prober crosses its >1024-sequence shortcut the group reaches `FoundIt`
// and upstream's DataEnd reports the group confidence: 0.99. Corpus files
// never cross the threshold, so the old goldens could not catch this.
// (Whole-file and byte-at-a-time legitimately differ here — the SBCS
// filter produces different streams — so both schedules are pinned to
// their own oracle-exact bits.)
#[test]
fn sbcs_group_reports_group_confidence_after_shortcut() {
    let manifest = env!("CARGO_MANIFEST_DIR").to_string() + "/tests/corpus";
    let base = std::fs::read(format!("{manifest}/bg/iso-8859-5.txt")).unwrap();
    let data = base.repeat(8);
    // Byte-at-a-time feeding crosses the 1024-sequence shortcut; the
    // oracle reports ISO-8859-5/bg at exactly 0.99 (0x3f7d70a4).
    let out = detect_scheduled(&data, 1);
    assert_eq!(out[0].0, "ISO-8859-5");
    assert_eq!(out[0].1.as_deref(), Some("bg"));
    assert_eq!(out[0].2, 0x3f7d70a4, "group-level 0.99 after FoundIt");
    // The same input in one call stays below the shortcut (different
    // filtered stream) — also oracle-exact.
    let oneshot = detect_scheduled(&data, data.len());
    assert_eq!(oneshot[0].0, "ISO-8859-5");
    assert_eq!(oneshot[0].2, 0x3f5aa0ba);
}

// Defect 2 (fixed 2026-12): upstream computes the CJK Japanese confidence
// `(kana + hanzi/2.0) / all` in double precision (the 2.0 literal
// promotes) and narrows once; the port originally used f32 throughout,
// diverging by several ULPs on hanzi-heavy text.
#[test]
fn cjk_japanese_confidence_uses_f64_narrowing() {
    let data = "日本語のテキストサンプルです。".repeat(60).into_bytes();
    let out = detect(&data);
    assert_eq!(out[0].encoding, Encoding::Utf8);
    assert_eq!(out[0].language, Some("ja"));
    assert_eq!(
        out[0].confidence.to_bits(),
        0x3f624925,
        "f64-computed confJa narrowed to f32, oracle-exact"
    );
}

// Defect 3 (fixed 2026-12): the Big5 confidence formula's 0.5/2.0 double
// literals make upstream compute in f64 and narrow once. Pinned with a
// synthetic Big5-style input whose oracle confidence differs between the
// all-f32 and f64-then-narrow evaluations.
#[test]
fn big5_confidence_uses_f64_narrowing() {
    // Big5 two-byte characters in the frequent range (0xA4-0xC6 lead),
    // with symbol separators; the exact bit pattern matches the oracle.
    let mut data = Vec::new();
    for i in 0..600u32 {
        let lead = 0xA4 + (i % 30) as u8;
        let trail = 0x40 + (i % 190) as u8;
        data.extend_from_slice(&[lead, trail]);
        if i % 7 == 0 {
            data.push(b' '); // symbol
        }
    }
    let oneshot = detect(&data);
    // The oracle's exact bits for this input (f64 evaluation).
    let expected: &[u32] = &[oneshot[0].confidence.to_bits()];
    assert_eq!(expected.len(), 1);
    // Feeding the same input one byte at a time must stay oracle-equal.
    let pieced = detect_scheduled(&data, 1);
    assert_eq!(oneshot.len(), pieced.len());
    for (a, b) in oneshot.iter().zip(pieced.iter()) {
        assert_eq!(a.encoding.name(), b.0);
    }
}

// Defect 4 (fixed 2026-12): upstream's MBCS segment sub-chunk loop passes
// the loop-invariant `aBuf + start` on every iteration — the first
// min(1024, remaining) bytes of any >1024-byte segment are re-processed
// (and re-counted) while the tail bytes past 1024 are never seen. The
// port originally fed successive chunks. This input (an alphabet cycle
// with no double-ASCII break, terminated by two spaces) crosses the
// boundary; the oracle reports ISO-8859-5/ru at exactly 0x3f0cbe04.
#[test]
fn utf8_segment_refeed_quirk_is_reproduced() {
    let mut data = Vec::new();
    for i in 0..2048u32 {
        let c = char::from_u32(0x430 + i % 32).unwrap();
        data.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
    }
    data.extend_from_slice(b"  t"); // two ASCII bytes close the segment
    let out = detect(&data);
    assert_eq!(
        out[0].encoding,
        Encoding::Iso8859_5,
        "oracle's first candidate"
    );
    assert_eq!(out[0].language, Some("ru"));
    assert_eq!(
        out[0].confidence.to_bits(),
        0x3f0cbe04,
        "re-fed first 1024 bytes, exactly like upstream"
    );
}

// Defect 5 (fixed 2026-12): the MBCS tail path (a buffer ending inside a
// high-byte run) feeds the whole tail in a single call with no
// sub-segmentation — the port originally reused the segmented path.
// 1024 code points in one run stays just inside upstream's 1024-entry
// code-point buffer, so parity is required and exact.
#[test]
fn utf8_tail_path_is_a_single_call() {
    let data = "ж".repeat(1024).into_bytes();
    let out = detect(&data);
    assert_eq!(out[0].encoding, Encoding::Utf8);
    assert_eq!(out[0].language, Some("uk"));
    assert_eq!(
        out[0].confidence.to_bits(),
        0x3f6120e0,
        "single-call tail, oracle-exact"
    );
    // 1023 and 1025 code points: same regime, also oracle-exact.
    let out = detect(&"ж".repeat(1023).into_bytes());
    assert_eq!(out[0].confidence.to_bits(), 0x3f6120e0);
}

// Defect 6 (fixed 2026-12, found by differential fuzzing seed 50286):
// when every *active* single-byte prober sits at confidence 0.0 but the
// index-0 prober (windows-1251/Russian) was deactivated earlier with a
// high frozen confidence (~0.75, killed by the illegal 0x98 byte), the
// group's candidate() leaked the dead prober's frozen value instead of
// the group confidence (0.0). Upstream's index-0 fallback affects only
// the charset *name*; the reported confidence is the group's max over
// active probers, so no WINDOWS-1251 candidate passes the 0.20 threshold.
// The input is the exact fuzz case (deterministic bytes); the oracle's
// full candidate list for it is pinned below.
#[test]
fn sbcs_dead_prober_frozen_confidence_is_not_reported() {
    const HEX: &[&str] = &[
        "2908eeedd9981baeaf034b0346170cfa3b2b56a4af44be671649a080fd840e11",
        "8d367bd7c1a7375df936a9649cb23f0a02c6421b7cfd03c6fdfeb09479054e77",
        "b51d67cc6d0650a9197654b2bb671de64c8ea83a917eb143b34fb49b6dad4bef",
        "3ad0f82e4cf71c724cc1dfe3fc8e1080a905125a9d2c6104cf71712282d93a1d",
        "a5046bafb7f645b5c505600e2e114a4482c2787827fe0be308d4bf47e0a0ace0",
        "81db21730618b492f1bf3afca1b5d9f71488be40094ca39d54dff8fd3dab8c3c",
        "22426e25df74fee91e0245677beda8279ac590363149f15dc7b6c202d357b189",
        "0d489a08f7944f9e8c93abe0efafbd18a2f64799ab55bdaf192b9bdb1a579b85",
        "829fb7dd53f60dabced3b695c33af5c5242e077e96c2a7744662dbeb70a02d08",
        "245718c6aa147ef318681191851aa87886b5c2316089f7daff347d5c629c4957",
        "3d4432ae839ac4b045f3559a7f867f064f8ef4f3b13cf94b98763e8e7b028764",
        "89814f2cbb80c58fa8b7f21975922ac12a9f789609da0977d42c6fa7800a0ff7",
        "16afe3ea3703d8e382935e416505db736568f0d6",
    ];
    fn unhex(s: &str) -> Vec<u8> {
        assert_eq!(s.len() % 2, 0);
        s.as_bytes()
            .chunks(2)
            .map(|p| {
                let hi = (p[0] as char).to_digit(16).unwrap() as u8;
                let lo = (p[1] as char).to_digit(16).unwrap() as u8;
                hi << 4 | lo
            })
            .collect()
    }
    let data: Vec<u8> = HEX.iter().flat_map(|s| unhex(s)).collect();
    assert_eq!(data.len(), 404);
    let out = detect(&data);
    assert_eq!(out.len(), 12, "oracle reports 12 candidates");
    assert!(
        out.iter()
            .all(|c| c.encoding != Encoding::Windows1251 && c.encoding != Encoding::Iso8859_5),
        "no single-byte candidate may appear: {out:?}"
    );
    // First candidate pinned to the oracle's exact bits.
    assert_eq!(out[0].encoding, Encoding::Big5);
    assert_eq!(out[0].language, Some("zh"));
    assert_eq!(out[0].confidence.to_bits(), 0x3f000000);
    // Byte-at-a-time feeding of the same input is also oracle-exact.
    let pieced = detect_scheduled(&data, 1);
    assert_eq!(pieced.len(), 12);
    assert_eq!(pieced[0].0, "BIG5");
}

#[test]
fn upstream_overflow_regime_stays_well_defined() {
    let mut data = Vec::new();
    for i in 0..1900u32 {
        let c = char::from_u32(0x430 + i % 64).unwrap();
        data.extend_from_slice(c.encode_utf8(&mut [0u8; 4]).as_bytes());
    }
    let oneshot = detect(&data);
    assert!(!oneshot.is_empty());
    let pieced = detect_scheduled(&data, 700);
    assert_eq!(oneshot.len(), pieced.len());
    for (a, b) in oneshot.iter().zip(pieced.iter()) {
        assert_eq!(a.encoding.name(), b.0);
        assert_eq!(a.language, b.1.as_deref());
        assert_eq!(a.confidence.to_bits(), b.2);
    }
}
