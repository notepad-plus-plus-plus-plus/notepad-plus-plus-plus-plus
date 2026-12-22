//! Property tests over pseudo-random inputs (deterministic, no external
//! dependencies): no panics on arbitrary bytes, deterministic results,
//! chunk-schedule invariance where upstream guarantees it, and isolation
//! between detector instances (including concurrent use).

use encode_detect::{Detector, detect};

/// xorshift64* — small, deterministic, no deps.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn byte(&mut self) -> u8 {
        (self.next_u64() >> 33) as u8
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

fn gen_input(rng: &mut Rng) -> Vec<u8> {
    let n = rng.below(4000);
    let mode = rng.below(6);
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        match mode {
            0 => out.push(rng.byte()), // arbitrary bytes
            1 => out.push(if rng.below(4) == 0 {
                0xA0
            } else {
                rng.byte() & 0x7F
            }),
            2 => {
                // Mostly valid UTF-8 two-byte sequences.
                if rng.below(4) == 0 {
                    out.push(rng.byte());
                } else {
                    out.push(0xC0 | (rng.below(0x20) as u8));
                    out.push(0x80 | (rng.below(0x40) as u8));
                }
            }
            3 => out.push(if rng.below(2) == 0 {
                rng.byte() | 0x80
            } else {
                b' '
            }),
            4 => out.push(b"\x1b$B)C(A"[rng.below(5)]),
            _ => out.push(rng.byte() & 0x7F), // pure ASCII
        }
    }
    out
}

fn run_scheduled(data: &[u8], schedule: &[usize]) -> Vec<(String, Option<String>, f32)> {
    let mut d = Detector::new();
    let mut i = 0usize;
    let mut k = 0usize;
    while i < data.len() {
        let n = schedule[k % schedule.len()].max(1);
        d.feed(&data[i..(i + n).min(data.len())]);
        i += n;
        k += 1;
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
fn no_panic_on_arbitrary_input_and_schedules() {
    let mut rng = Rng::new(0xC0FFEE);
    for _ in 0..300 {
        let data = gen_input(&mut rng);
        // One-shot.
        let _ = detect(&data);
        // Random chunk schedule.
        let sched: Vec<usize> = (0..8).map(|_| rng.below(3000) + 1).collect();
        let _ = run_scheduled(&data, &sched);
        // Byte-at-a-time.
        let _ = run_scheduled(&data, &[1]);
        // Interleaved empty feeds and repeated end.
        let mut d = Detector::new();
        for chunk in data.chunks(97) {
            d.feed(b"");
            d.feed(chunk);
        }
        d.finish();
        d.finish();
        let _ = d.best();
    }
}

#[test]
fn results_are_deterministic() {
    let mut rng = Rng::new(0x5EED);
    for _ in 0..150 {
        let data = gen_input(&mut rng);
        let sched: Vec<usize> = (0..5).map(|_| rng.below(2000) + 1).collect();
        let a = run_scheduled(&data, &sched);
        let b = run_scheduled(&data, &sched);
        assert_eq!(a, b, "same input and schedule must give identical results");
    }
}

#[test]
fn reset_restores_fresh_state() {
    let mut rng = Rng::new(0xD00D);
    for _ in 0..100 {
        let first = gen_input(&mut rng);
        let second = gen_input(&mut rng);
        let mut d = Detector::new();
        d.feed(&first);
        d.finish();
        d.reset();
        // After reset the detector must behave exactly like a new one.
        let after_reset = {
            d.feed(&second);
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
                .collect::<Vec<_>>()
        };
        let fresh = {
            let mut d2 = Detector::new();
            d2.feed(&second);
            d2.finish();
            d2.candidates()
                .iter()
                .map(|c| {
                    (
                        c.encoding.name().to_string(),
                        c.language.map(|l| l.to_string()),
                        c.confidence,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(after_reset, fresh);
    }
}

#[test]
fn independent_instances_do_not_interfere() {
    let mut rng = Rng::new(0xBADC0DE);
    let inputs: Vec<Vec<u8>> = (0..24).map(|_| gen_input(&mut rng)).collect();
    // Interleave the detectors byte by byte so any shared state would
    // corrupt the results.
    let mut detectors: Vec<Detector> = inputs.iter().map(|_| Detector::new()).collect();
    let max_len = inputs.iter().map(|v| v.len()).max().unwrap_or(0);
    for i in 0..max_len {
        for (d, data) in detectors.iter_mut().zip(inputs.iter()) {
            if i < data.len() {
                d.feed(&data[i..i + 1]);
            }
        }
    }
    for d in detectors.iter_mut() {
        d.finish();
    }
    // Each must equal the isolated run with the *same* byte-at-a-time
    // schedule (chunking legitimately changes confidences, so the
    // schedule must be held fixed when comparing).
    for (d, data) in detectors.iter().zip(inputs.iter()) {
        let isolated = run_scheduled(data, &[1]);
        assert_eq!(d.n_candidates(), isolated.len());
        for (j, item) in isolated.iter().enumerate() {
            let c = &d.candidates()[j];
            assert_eq!(c.encoding.name(), item.0);
            assert_eq!(c.language, item.1.as_deref());
            assert_eq!(c.confidence.to_bits(), item.2.to_bits());
        }
    }
}

#[test]
fn concurrent_detectors_on_threads() {
    // Independent instances must be usable concurrently (each thread owns
    // its detector); results must match the same schedule run in isolation.
    let mut rng = Rng::new(0x7EA);
    let inputs: Vec<Vec<u8>> = (0..8).map(|_| gen_input(&mut rng)).collect();
    let expected: Vec<_> = inputs
        .iter()
        .map(|data| run_scheduled(data, &[37]))
        .collect();
    let handles: Vec<_> = inputs
        .into_iter()
        .zip(expected)
        .map(|(data, exp)| {
            std::thread::spawn(move || {
                let mut d = Detector::new();
                for chunk in data.chunks(37) {
                    d.feed(chunk);
                }
                d.finish();
                let got: Vec<(String, Option<String>, u32)> = d
                    .candidates()
                    .iter()
                    .map(|c| {
                        (
                            c.encoding.name().to_string(),
                            c.language.map(|l| l.to_string()),
                            c.confidence.to_bits(),
                        )
                    })
                    .collect();
                let want: Vec<(String, Option<String>, u32)> = exp
                    .iter()
                    .map(|c| (c.0.clone(), c.1.clone(), c.2.to_bits()))
                    .collect();
                got == want
            })
        })
        .collect();
    for h in handles {
        assert!(h.join().expect("thread must not panic"));
    }
}

#[test]
fn chunking_never_changes_the_ascii_family_decision() {
    // Upstream bug 101204 guarantees: the ASCII / ISO-8859-1 / high-byte
    // *family* decision is made at data_end, so no chunk schedule may
    // change whether the result is the ASCII shortcut.
    let mut rng = Rng::new(0xA5A5);
    for _ in 0..200 {
        let data = gen_input(&mut rng);
        if !data.is_empty() && data.iter().all(|&b| b < 0x80 && b != 0xA0) {
            let oneshot = detect(&data);
            let pieced = run_scheduled(&data, &[1]);
            assert_eq!(
                oneshot.first().map(|c| c.encoding.name()),
                pieced.first().map(|c| c.0.as_str()),
                "ASCII decision must be chunk independent"
            );
        }
    }
}

#[test]
fn no_unbounded_growth_from_empty_and_tiny_feeds() {
    // Feeding a long stream of zero-length and one-byte high-byte chunks
    // must terminate and produce a result (no infinite loops).
    let mut d = Detector::new();
    for _ in 0..50_000 {
        d.feed(b"");
    }
    for _ in 0..20_000 {
        d.feed(&[0xC3]);
    }
    d.finish();
    let _ = d.best();
}
