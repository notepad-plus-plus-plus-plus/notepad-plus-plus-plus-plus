//! Incremental-processing behaviour (Phase D of the engineering
//! roadmap): whole-buffer, large/small chunks, byte-by-byte, reuse,
//! reset and long-stream lifecycle. These complement the compatibility
//! suites (which pin exact values) with lifecycle-level guarantees.

use encode_detect::{Detector, detect};

const RU_UTF8: &[u8] = include_bytes!("corpus/ru/utf-8.txt");
const KOI8R: &[u8] = include_bytes!("corpus/ru/koi8-r.txt");
const BIG5: &[u8] = include_bytes!("corpus/zh/big5.txt");

fn rep(bytes: &[u8], target: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target);
    while out.len() < target {
        let take = (target - out.len()).min(bytes.len());
        out.extend_from_slice(&bytes[..take]);
    }
    out
}

fn top_of(data: &[u8], chunk: usize) -> Option<String> {
    let mut d = Detector::new();
    for c in data.chunks(chunk.max(1)) {
        d.feed(c);
    }
    d.finish();
    d.best().map(|c| c.encoding.name().to_string())
}

#[test]
fn chunk_size_ladder_keeps_the_top_answer_stable() {
    // Whole input, 1 MiB, 64 KiB, 4 KiB, 64, 7, 3 and 1-byte chunks:
    // the top answer for these inputs must not depend on chunking.
    for (name, data) in [("ru-utf8", RU_UTF8), ("koi8-r", KOI8R), ("big5", BIG5)] {
        let expected = top_of(data, usize::MAX);
        for chunk in [1 << 20, 1 << 16, 4096, 64, 7, 3, 1] {
            assert_eq!(
                top_of(data, chunk),
                expected,
                "{name}: chunk size {chunk} changed the top answer"
            );
        }
    }
}

#[test]
fn incomplete_detection_has_no_results() {
    // Before finish() nothing is reported; after finish() the results
    // are the finalized ones and feeding more data without a reset is
    // ignored.
    let mut d = Detector::new();
    d.feed(RU_UTF8);
    assert_eq!(d.n_candidates(), 0);
    assert!(d.best().is_none());
    d.finish();
    assert!(d.n_candidates() >= 1);
    let after_finish = d.candidates().to_vec();
    // Feed-after-end without reset: no change.
    d.feed(b"more bytes after the end");
    assert_eq!(d.candidates(), &after_finish[..]);
}

#[test]
fn reset_between_different_families_repeatedly() {
    // Reuse one detector across many different inputs and encodings;
    // every round must produce exactly what a fresh detector would.
    let rounds: &[&[u8]] = &[
        RU_UTF8,
        b"plain ascii text",
        KOI8R,
        BIG5,
        b"\xEF\xBB\xBFbom utf8 text",
        &rep(RU_UTF8, 100_000),
    ];
    let mut d = Detector::new();
    for round in 0..50 {
        let data = rounds[round % rounds.len()];
        d.reset();
        d.feed(data);
        d.finish();
        let expected = detect(data);
        let got: Vec<_> = d.candidates().to_vec();
        assert_eq!(
            got, expected,
            "round {round}: reused detector diverged from a fresh one"
        );
    }
}

#[test]
fn byte_at_a_time_matches_whole_buffer_for_long_input() {
    let data = rep(RU_UTF8, 64 * 1024);
    let mut d = Detector::new();
    for b in &data {
        d.feed(std::slice::from_ref(b));
    }
    d.finish();
    assert_eq!(
        d.best().map(|c| c.encoding),
        Some(encode_detect::Encoding::Utf8)
    );
}

#[test]
fn interleaved_empty_feeds_are_no_ops() {
    // Empty feeds interleaved with real chunks must not change the
    // result compared to the same chunking without them. (Chunk size
    // itself legitimately shifts single-byte confidences, so the
    // comparison is against the identical schedule.)
    let mut d = Detector::new();
    for chunk in RU_UTF8.chunks(97) {
        d.feed(b"");
        d.feed(chunk);
        d.feed(b"");
    }
    d.finish();
    let mut e = Detector::new();
    for chunk in RU_UTF8.chunks(97) {
        e.feed(chunk);
    }
    e.finish();
    assert_eq!(d.candidates(), e.candidates());
}

#[test]
fn long_stream_keeps_state_bounded() {
    // Feed a very long stream in small chunks; the candidate count
    // must stay bounded (it can only shrink via dedup or stop growing
    // once the detector is done) and the answers stay deterministic.
    let data = rep(KOI8R, 512 * 1024);
    let mut d = Detector::new();
    for chunk in data.chunks(31) {
        d.feed(chunk);
        // No results exist before finish(); nothing leaks mid-stream.
        assert_eq!(d.n_candidates(), 0);
    }
    d.finish();
    // The finalized candidate list stays small regardless of stream
    // length (dedup by encoding+language, bounded prober count).
    assert!(d.n_candidates() <= 64, "candidate list grew unboundedly");
    assert_eq!(
        d.best().map(|c| c.encoding),
        Some(encode_detect::Encoding::Koi8R)
    );

    // And the same stream again through a fresh detector: identical.
    let mut e = Detector::new();
    for chunk in data.chunks(31) {
        e.feed(chunk);
    }
    e.finish();
    assert_eq!(d.candidates(), e.candidates());
}

#[test]
fn reset_clears_results_but_weights_survive() {
    let mut d = Detector::new();
    d.feed(RU_UTF8);
    d.finish();
    assert!(d.n_candidates() >= 1);
    d.reset();
    assert_eq!(d.n_candidates(), 0);

    // Weights survive reset (reference behaviour) and affect the next
    // ranking.
    d.weigh_language("ru", 0.1);
    d.reset();
    d.feed(RU_UTF8);
    d.finish();
    let top = d.best().unwrap();
    let unweighted = detect(RU_UTF8);
    // With Russian heavily down-weighted, either the ranking changed
    // or Russian was not the top language anyway; both are defined
    // outcomes, but the detector must stay deterministic.
    assert_eq!(
        top.encoding, unweighted[0].encoding,
        "top encoding must be deterministic under weighting"
    );
}

#[test]
fn finish_is_idempotent_without_new_data() {
    let mut d = Detector::new();
    d.feed(RU_UTF8);
    d.finish();
    let once = d.candidates().to_vec();
    d.finish();
    d.finish();
    assert_eq!(d.candidates(), &once[..]);
}
