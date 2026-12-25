//! Capacity and size pins (Phase 6, instalment 2).
//!
//! The fixed-capacity candidate buffers were sized by the static
//! model-table arithmetic (unit-tested in `src/candbuf.rs`: 47 UTF-8
//! language detectors + 7 MBCS SM probers + the single-byte group's
//! 8 modern entries + its winner + the shortcut = the 64-slot
//! capacity). This suite pins the *observed* traffic against it: the
//! corpus walk's maximum candidate counts (which catch a growth in
//! reported candidates long before the bound is threatened) and the
//! `Detector` instance size (which must not regress upward).

use encode_detect::Detector;

/// The fixed buffer capacity (`src/candbuf.rs`).
const MAX_CANDIDATES: usize = 64;

fn corpus_paths() -> Vec<std::path::PathBuf> {
    let corpus = format!("{}/tests/corpus", env!("CARGO_MANIFEST_DIR"));
    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let p = entry.unwrap().path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }
    walk(std::path::Path::new(&corpus))
}

#[test]
fn corpus_candidate_counts_stay_below_capacity() {
    let mut max_compat = 0;
    let mut max_modern = 0;
    let paths = corpus_paths();
    assert!(paths.len() > 150, "corpus walk saw {} files", paths.len());
    for path in &paths {
        let data = std::fs::read(path).unwrap();
        let compat = encode_detect::detect(&data);
        max_compat = max_compat.max(compat.len());
        let mut d = Detector::modern();
        d.feed(&data);
        d.finish();
        max_modern = max_modern.max(d.n_candidates());
    }
    // Exact pins: a delta here is a behaviour change in the reported
    // candidate lists — update the pin together with the change and
    // re-check the capacity arithmetic. The compat maximum differs
    // by feature state: the default build keeps the Phase-4 models
    // Modern-only; the `full-breadth` build adds them to compat too.
    if cfg!(feature = "full-breadth") {
        assert_eq!(max_compat, 43, "compat corpus maximum (full-breadth)");
    } else {
        assert_eq!(max_compat, 37, "compat corpus maximum");
    }
    // Modern mode always runs the full breadth.
    assert_eq!(max_modern, 51, "modern corpus maximum");
    assert!(max_modern < MAX_CANDIDATES, "the bound is threatened");
    assert!(
        max_compat < MAX_CANDIDATES,
        "the compat bound is threatened"
    );
}

#[test]
fn detector_size_stays_about_a_kib() {
    // 1472 bytes at 0.8.0 (1496 before the fixed stores landed):
    // the lazy buffers and the fixed weight store must not grow it.
    let size = std::mem::size_of::<Detector>();
    assert!(size <= 1536, "Detector grew to {size} bytes");
    // And the engine stays stack-cheap to move around.
    assert!(size >= 512, "Detector implausibly small at {size}");
}

#[test]
fn reset_then_candidates_matches_n_candidates_documented_quirk() {
    // The one documented divergence between candidates() and
    // n_candidates() after reset with weights active — re-verified
    // through the fixed stores.
    let mut d = Detector::new();
    let data = b"Der Fjord war eng, das Wetter aber schoen. Faesser rollten.";
    d.feed(data);
    d.finish();
    d.weigh_language("de", 2.0);
    assert!(!d.candidates().is_empty());
    let observed = d.candidates().len();
    d.reset();
    // n_candidates already reports the current (empty) detection...
    assert_eq!(d.n_candidates(), 0);
    // ...while the weighed view of the previous detection is still
    // observable (reference behaviour, documented in reset()).
    assert_eq!(d.candidates().len(), observed);
}
