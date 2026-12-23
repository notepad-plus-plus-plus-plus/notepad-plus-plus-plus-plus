//! Confidence calibration: mapping the raw ranking score to an
//! empirical accuracy estimate.
//!
//! The engine's raw `confidence` is a *ranking score*, not a
//! probability — "0.9" does not mean "90 % sure". Calibrated confidence
//! is: the empirical frequency with which a compat-mode top-1 answer
//! of that raw score was the correct encoding, measured on the
//! labelled corpus and the independent samples of
//! `tests/calibration.rs`, fit as a monotone piecewise-linear curve.
//!
//! [`calibrated_confidence`](crate::Candidate::calibrated_confidence)
//! interpolates the committed curve. The calibration is refit
//! (re-measured and re-committed) whenever accuracy-relevant work
//! lands; `tests/calibration.rs` re-measures the same deterministic
//! population every run and fails when the committed curve no longer
//! matches the empirical buckets within a tolerance band, so drift is
//! visible.
//!
//! Fit 2026-12 (detector 0.3.0) over 327 points: the 156-file labelled
//! corpus at full length and truncated to 512 B, plus fifteen embedded
//! independent samples (ten UTF-8 sentences, one windows-1252 byte
//! string, and the four BOM forms of one sentence). Measured buckets:
//! raw 0.75 → 0.861 correct (n=36), 0.86 → 0.979 (n=189),
//! 0.97 → 0.970 (n=67), 0.99 → 1.000 (n=21); below 0.70 the corpus
//! provides almost no data (five points in total, all correct — n too
//! small to claim much), so that region of the curve is deliberately
//! conservative interpolation between "no answer" (the 0.20 reporting
//! threshold) and the first well-measured bucket.
//!
//! Scope and honest limits:
//!
//! * **Short inputs are a different regime and are not fitted.** At
//!   64-byte truncations the same corpus measures 0.692 overall top-1
//!   and — the number that matters — raw ≥ 0.99 answers are only
//!   0.300 correct there: a short input makes the statistical core
//!   confidently wrong more often than right. The committed curve
//!   deliberately represents realistic (full/half-kilobyte) feeding;
//!   `calibrated_confidence()` therefore over-estimates on very short
//!   inputs, which the [`Method`](crate::Method) provenance and this
//!   note make explicit. Phase 5's bake-off publishes per-size-bucket
//!   calibration instead.
//! * The fit is over **compat-mode top-1** answers; for lower-ranked
//!   candidates `calibrated_confidence()` is an upper-bound estimate,
//!   not the probability that that specific candidate is the answer.
//! * Modern mode routes the same raw scores through the same map; a
//!   [`Method::Bom`](crate::Method) or
//!   [`Method::ValidatedUtf8`](crate::Method) answer at raw 0.99
//!   measured 100 % correct in the fitted population, while the
//!   BOM-less UTF-16/32 heuristic has no labelled samples yet — its
//!   [`Method::Heuristic`](crate::Method) provenance is the honest
//!   signal until Phase 5's corpus covers it.

/// The calibration curve knots: `(raw confidence, calibrated
/// confidence)`, strictly increasing in both columns, interpolated
/// piecewise-linearly. Below the first knot the map returns the first
/// knot's value; above the last, the last value.
///
/// Anchored on the measured bucket means (see the module
/// documentation for the population); the sub-0.70 region is
/// conservative interpolation over a data-poor interval.
static KNOTS: &[(f32, f32)] = &[
    (0.20, 0.00),
    (0.30, 0.05),
    (0.40, 0.10),
    (0.50, 0.20),
    (0.60, 0.35),
    (0.70, 0.55),
    (0.75, 0.86),
    (0.86, 0.97),
    (0.96, 0.98),
    (0.99, 0.99),
    (1.00, 1.00),
];

/// Map a raw ranking confidence to its calibrated accuracy estimate.
pub(crate) fn calibrated(raw: f32) -> f32 {
    let raw = raw.clamp(0.0, 1.0);
    if raw <= KNOTS[0].0 {
        return KNOTS[0].1;
    }
    for w in KNOTS.windows(2) {
        let (lo, lo_val) = w[0];
        let (hi, hi_val) = w[1];
        if raw <= hi {
            let t = (raw - lo) / (hi - lo);
            return lo_val + t * (hi_val - lo_val);
        }
    }
    KNOTS[KNOTS.len() - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_is_monotone_and_bounded() {
        let mut prev = -1.0;
        for &(raw, cal) in KNOTS {
            assert!(cal >= prev, "not monotone at {raw}");
            assert!((0.0..=1.0).contains(&cal));
            prev = cal;
        }
        let mut prev = -1.0;
        for i in 0..=100 {
            let v = calibrated(i as f32 / 100.0);
            assert!(v >= prev, "map not monotone at {}", i);
            assert!((0.0..=1.0).contains(&v));
            prev = v;
        }
    }

    #[test]
    fn knots_map_to_their_values() {
        for &(raw, val) in KNOTS {
            assert!((calibrated(raw) - val).abs() < 1e-6, "knot {raw}");
        }
        // Below the reporting threshold there is no answer at all.
        assert_eq!(calibrated(0.10), KNOTS[0].1);
    }
}
