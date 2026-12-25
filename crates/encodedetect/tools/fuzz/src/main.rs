//! EncodeDetect fuzz/soak harness — the Phase 9 safety driver.
//!
//! A deterministic, zero-dependency fuzz campaign over every public
//! surface of the engine: whole-buffer detection (compat and
//! Modern), incremental feeding with random chunk schedules, detector
//! reuse, the encoding registry, the hints API, language weighting
//! and the `std` streaming adapters. Every cycle derives its input
//! from a seeded xorshift PRNG, so a run is exactly reproducible:
//! `--seed S` replays byte-for-byte, and a violation dumps the
//! failing input for `--replay`.
//!
//! This is deliberately NOT libfuzzer/cargo-fuzz: the repository's
//! policy is zero third-party code even in dev tooling where a
//! first-party driver is enough, and a deterministic soak gives the
//! roadmap §12.9 artifact — "zero panics, zero UB, demonstrated by a
//! committed, reproducible run". The trade-off is documented in
//! `tools/fuzz/README.md`: coverage-guided mutation would explore
//! deeper per CPU-minute, but the invariant set here is over
//! *contracts*, not coverage.
//!
//! The invariants asserted are the documented, test-pinned
//! contracts only (docs and the engine crate docs):
//!
//! * no panic on any input, ever (`#![forbid(unsafe_code)]` means no
//!   UB is even expressible in the engine);
//! * candidates are sorted by descending confidence, confidences
//!   are finite and non-negative — the reference's own prober
//!   formulas exceed 1.0 (oracle-verified 1.0010; first-party
//!   models 1.0408 in Modern mode) and the campaign reports the
//!   observed maximum; `calibrated_confidence()` stays in
//!   `[0.0, 1.0]`, names non-empty;
//! * `detect()`/`detect_encoding()` agree with each other; the
//!   whole pipeline is bit-exact deterministic (same bytes, same
//!   chunks → identical lists); interleaved empty feeds are no-ops;
//!   feeds after `finish()` are ignored; `reset()` returns the
//!   detector to fresh-detection state (a reused detector equals
//!   a fresh one, exactly);
//! * registry totalities: every id resolves and round-trips, every
//!   name and every WHATWG label resolves back to the same encoding;
//! * allow/deny hint filters actually filter;
//! * the streaming adapters stay well-formed, tee the bytes through
//!   unchanged, and a one-block source is bit-identical to the
//!   one-shot answer.
//!
//! Run it:
//!
//! ```text
//! cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
//!     --cycles 200000            # the CI-scale campaign
//! cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
//!     --cycles 5000000 --seed 7  # an extended campaign
//! ```

#![forbid(unsafe_code)]

use std::io::Read;
use std::time::Instant;

use encode_detect::{
    Candidate, DetectingReader, Detector, Encoding, Hints, Iso2022JpPolicy, Utf8Policy, detect,
    detect_encoding, detect_reader,
};

/// Corpus seeds: real single- and multi-byte text plus the authored
/// adversarial samples. Generators mutate these to stay near the
/// interesting regions of the input space instead of pure noise.
const SEEDS: &[&[u8]] = &[
    include_bytes!("../../../crates/encode-detect/tests/corpus/ru/koi8-r.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/ru/utf-8.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/zh/big5.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/ja/shift_jis.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/ja/iso-2022-jp.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/ja/euc-jp.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/el/iso-8859-7.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/th/windows-874.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/de/windows-1252.txt"),
    include_bytes!("../../../crates/encode-detect/tests/corpus/he/iso-8859-8.txt"),
    include_bytes!("../../../tools/detect-bench/samples/authored/mixed-ru-el-ko.bin"),
    include_bytes!("../../../tools/detect-bench/samples/authored/mojibake-utf8-as-1251.bin"),
];

/// The BOMs the engine recognizes; a generator prepends one at random.
const BOMS: &[&[u8]] = &[
    &[0xEF, 0xBB, 0xBF],
    &[0xFF, 0xFE],
    &[0xFE, 0xFF],
    &[0xFF, 0xFE, 0x00, 0x00],
    &[0x00, 0x00, 0xFE, 0xFF],
];

/// Two-letter TLD bytes to poke `Hints::tld()` with (some resolve to
/// regions, some do not — both must be safe).
const TLDS: &[&[u8]] = &[
    b"ru", b"jp", b"de", b"uk", b"gr", b"tr", b"zz", b"toolong", b"x",
];

// ---------------------------------------------------------------------
// Deterministic PRNG (xorshift64*) — first-party, ~10 lines, no deps.
// ---------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 16) as u32
    }

    /// A value in `0..n` (n must be non-zero).
    fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n.max(1)
    }

    fn boolean(&mut self) -> bool {
        self.next_u64() & 1 == 1
    }

    /// A small non-negative weight in `[0.0, 2.0)` — sane ranking
    /// multipliers keep the weighed confidences in a sane range.
    fn weight(&mut self) -> f32 {
        (self.below(2000) as f32) / 1000.0
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------
// Input generation
// ---------------------------------------------------------------------

/// Generates one input, choosing among ten families that target the
/// engine's distinct code paths: raw noise, ASCII, high-bit garbage,
/// valid UTF-8, BOM-prefixed, NUL-structured (BOM-less UTF-16 bait),
/// ISO-2022 escape garbage, corpus mutations, big buffers and
/// odd/even-pair patterns.
fn gen_input(rng: &mut Rng) -> Vec<u8> {
    let len = rng.below(2048) as usize;
    match rng.below(10) {
        0 => (0..len).map(|_| rng.next_u64() as u8).collect(),
        1 => (0..len).map(|_| b' ' + (rng.below(95) as u8)).collect(),
        2 => (0..len).map(|_| 0x80 + (rng.below(128) as u8)).collect(),
        3 => gen_utf8(rng, len),
        4 => {
            let mut v: Vec<u8> = (*rng.pick(BOMS)).to_vec();
            v.extend((0..len).map(|_| rng.next_u64() as u8));
            v
        }
        5 => (0..len)
            .map(|i| if i % 2 == 0 { rng.next_u64() as u8 } else { 0 })
            .collect(),
        6 => {
            let mut v: Vec<u8> = Vec::with_capacity(len + 8);
            v.push(0x1B);
            v.push(*rng.pick(&[b'$', b'(', b')', 0x24]));
            v.extend((0..len).map(|_| rng.next_u64() as u8));
            v
        }
        7 => mutate_seed(rng),
        8 => (0..16 * 1024 + (len * 8))
            .map(|_| rng.next_u64() as u8)
            .collect(),
        _ => (0..len)
            .map(|i| {
                if i % 2 == 0 {
                    0
                } else {
                    b'a' + (rng.below(26) as u8)
                }
            })
            .collect(),
    }
}

/// Random valid UTF-8 (surrogate-free), exercising the validation
/// and UTF-8 prober paths.
fn gen_utf8(rng: &mut Rng, len: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(len * 4);
    while v.len() < len {
        let cp = rng.below(0x10_0000);
        if (0xD800..0xE000).contains(&cp) {
            continue; // surrogates are not scalar values
        }
        let c = char::from_u32(cp as u32).unwrap_or('x');
        let mut buf = [0u8; 4];
        v.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
    }
    v
}

/// Clone a corpus seed and apply a few random mutations: byte flips,
/// insertions, deletions, truncation or a splice of two seeds.
fn mutate_seed(rng: &mut Rng) -> Vec<u8> {
    let mut v: Vec<u8> = (*rng.pick(SEEDS)).to_vec();
    let n = rng.below(9);
    for _ in 0..n {
        if v.is_empty() {
            v.push(rng.next_u64() as u8);
            continue;
        }
        match rng.below(5) {
            0 => {
                let i = rng.below(v.len() as u64) as usize;
                v[i] = rng.next_u64() as u8;
            }
            1 => {
                let i = rng.below(v.len() as u64 + 1) as usize;
                v.insert(i, rng.next_u64() as u8);
            }
            2 => {
                let i = rng.below(v.len() as u64) as usize;
                let cut = rng.below((v.len() - i) as u64 + 1) as usize;
                v.drain(i..i + cut);
            }
            3 => v.truncate(rng.below(v.len() as u64 + 1) as usize),
            _ => {
                let other = rng.pick(SEEDS);
                let take = rng.below(other.len() as u64 + 1) as usize;
                let at = rng.below(v.len() as u64 + 1) as usize;
                let tail = v.split_off(at.min(v.len()));
                v.extend_from_slice(&other[..take]);
                v.extend(tail);
            }
        }
    }
    v
}

// ---------------------------------------------------------------------
// Invariant checks
// ---------------------------------------------------------------------

/// Cycle context carried into every target for violation reporting.
struct Ctx {
    seed: u64,
    cycle: u64,
    target: &'static str,
}

impl Ctx {
    fn fail(&self, msg: impl Into<String>, input: &[u8]) -> Violation {
        Violation {
            target: self.target,
            msg: msg.into(),
            input: input.to_vec(),
            seed: self.seed,
            cycle: self.cycle,
        }
    }
}

/// The candidate-list contract: ranked, non-negative, finite,
/// named. The upper bound is deliberately NOT asserted at 1.0:
/// the pinned reference's own prober formulas overflow it (the
/// oracle reports ISO-8859-6 at 1.0010 on a 4-byte escape input,
/// bit-exact with this engine), and the Phase-4 first-party
/// models overflow similarly (windows-874 at 1.0408 observed in
/// Modern mode). The campaign tracks the observed maximum
/// instead — see the summary output — so the envelope stays
/// visible rather than falsely pinned.
fn check_candidates(ctx: &Ctx, cands: &[Candidate], input: &[u8]) -> Result<(), Violation> {
    let mut prev = f32::INFINITY;
    for c in cands {
        if c.confidence > prev {
            return Err(ctx.fail(
                format!(
                    "candidates not sorted by descending confidence at {}: {} then {}",
                    c.encoding.name(),
                    prev,
                    c.confidence
                ),
                input,
            ));
        }
        if !c.confidence.is_finite() || c.confidence < 0.0 {
            return Err(ctx.fail(
                format!("confidence not finite/non-negative: {}", c.confidence),
                input,
            ));
        }
        note_max_confidence(c.confidence);
        let calibrated = c.calibrated_confidence();
        if !(0.0..=1.0).contains(&calibrated) {
            return Err(ctx.fail(
                format!("calibrated_confidence out of [0,1]: {calibrated}"),
                input,
            ));
        }
        if c.encoding.name().is_empty() || c.encoding.canonical_name().is_empty() {
            return Err(ctx.fail("empty encoding name", input));
        }
        if let Some(lang) = c.language
            && lang.is_empty()
        {
            return Err(ctx.fail("empty language code", input));
        }
        prev = c.confidence;
    }
    Ok(())
}

/// A weaker check for *weighed* rankings, where the reference
/// legitimately lets multiplied confidences leave `[0,1]`: ranking
/// order and name validity still hold.
fn check_weighed(ctx: &Ctx, cands: &[Candidate], input: &[u8]) -> Result<(), Violation> {
    let mut prev = f32::INFINITY;
    for c in cands {
        if c.confidence > prev {
            return Err(ctx.fail("weighed list not sorted", input));
        }
        if c.encoding.name().is_empty() {
            return Err(ctx.fail("empty encoding name in weighed list", input));
        }
        prev = c.confidence;
    }
    Ok(())
}

fn top_answer(cands: &[Candidate]) -> Option<(Encoding, Option<&'static str>)> {
    cands.first().map(|c| (c.encoding, c.language))
}

/// The largest confidence seen during the campaign (bit-stored in
/// an atomic so the stat needs no plumbing through the target
/// functions). Read once at summary time.
static MAX_CONF: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn note_max_confidence(c: f32) {
    use std::sync::atomic::Ordering;
    if !c.is_finite() || c < 0.0 {
        return;
    }
    let mut current = MAX_CONF.load(Ordering::Relaxed);
    loop {
        let seen = f32::from_bits(current);
        if c <= seen {
            return;
        }
        match MAX_CONF.compare_exchange_weak(
            current,
            c.to_bits(),
            Ordering::Relaxed,
            Ordering::Relaxed,
        ) {
            Ok(_) => return,
            Err(now) => current = now,
        }
    }
}

// NOTE: same_top is deliberately unused by the campaign after the
// Phase 9 finding (cycle 122): cross-schedule top-answer equality
// is not reference-preserved for adversarial input. It stays for
// future single-schedule comparisons.
#[allow(dead_code)]
fn same_top(
    ctx: &Ctx,
    a: &[Candidate],
    b: &[Candidate],
    input: &[u8],
    what: &str,
) -> Result<(), Violation> {
    if top_answer(a) != top_answer(b) {
        return Err(ctx.fail(
            format!(
                "{what}: top answer changed ({:?} vs {:?})",
                top_answer(a),
                top_answer(b)
            ),
            input,
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Invariant bodies (shared by the campaign loop and --replay)
// ---------------------------------------------------------------------

fn whole_invariants(ctx: &Ctx, data: &[u8], modern: bool, bomless: bool) -> Result<(), Violation> {
    if !modern {
        let cands = detect(data);
        check_candidates(ctx, &cands, data)?;
        if detect_encoding(data) != cands.first().map(|c| c.encoding) {
            return Err(ctx.fail("detect_encoding disagrees with detect()", data));
        }
    } else {
        let mut d = Detector::modern();
        if bomless {
            d.set_bomless_utf16_32(true);
        }
        d.feed(data);
        d.finish();
        check_candidates(ctx, d.candidates(), data)?;
    }
    Ok(())
}

fn determinism_invariants(ctx: &Ctx, data: &[u8]) -> Result<(), Violation> {
    let first = detect(data);
    let second = detect(data);
    if first != second {
        return Err(ctx.fail("detect() not deterministic on identical input", data));
    }
    let mut d = Detector::new();
    d.feed(data);
    d.finish();
    if d.candidates() != first.as_slice() {
        return Err(ctx.fail(
            "fresh Detector disagrees with detect() over same bytes",
            data,
        ));
    }
    // finish() again without new data re-runs the finalize pass
    // exactly like the reference's second data_end (verified
    // bit-exact against the pinned uchardet during the Phase 9
    // campaign): language-carrying candidates re-deduplicate, so
    // the invariant is the documented one — the top answer and the
    // well-formedness of the list survive; language-less answers
    // may legitimately be re-appended as duplicates.
    d.finish();
    if top_answer(d.candidates()) != top_answer(&first) {
        return Err(ctx.fail("second finish() changed the top answer", data));
    }
    let mut prev = f32::INFINITY;
    for c in d.candidates() {
        if c.confidence > prev || !c.confidence.is_finite() || c.confidence < 0.0 {
            return Err(ctx.fail("second finish() broke the list contract", data));
        }
        prev = c.confidence;
    }
    Ok(())
}

fn chunking_invariants(ctx: &Ctx, rng: &mut Rng, data: &[u8]) -> Result<(), Violation> {
    // One random schedule of the buffer, expressed as chunk lengths.
    // Large inputs use coarser steps: the per-feed overhead of
    // byte-granular schedules would dominate the cycle budget
    // without changing what the schedule exercises (boundary
    // crossings at every scale still occur).
    let step_cap = if data.len() > 8192 { 64 } else { 6 };
    let mut chunks: Vec<usize> = Vec::new();
    let mut left = data.len();
    while left > 0 {
        let take = (1 + rng.below(step_cap) as usize).min(left);
        chunks.push(take);
        left -= take;
    }
    // (a) the same schedule twice: identical candidate lists.
    let run = |empties: bool| -> Vec<Candidate> {
        let mut d = Detector::new();
        let mut off = 0;
        for &len in &chunks {
            if empties {
                d.feed(b"");
            }
            d.feed(&data[off..off + len]);
            off += len;
            if empties {
                d.feed(b"");
            }
        }
        d.finish();
        d.candidates().to_vec()
    };
    let a = run(false);
    let b = run(false);
    if a != b {
        return Err(ctx.fail("same chunk schedule gave different results", data));
    }
    // (b) interleaved empty feeds are no-ops.
    let c = run(true);
    if a != c {
        return Err(ctx.fail("interleaved empty feeds changed the result", data));
    }
    // (c) The top answer is NOT asserted across schedules: the
    // Phase 9 campaign proved (cycle 122, seed 539365925) that a
    // mutated ISO-2022-JP input flips BIG5→ISO-2022-JP between a
    // whole-buffer feed and a chunked feed — and the pinned
    // reference flips the same way, bit-exact (verified against
    // the oracle). Cross-schedule top-answer equality is not a
    // reference-preserved contract for adversarial input.
    // (d) feeding after finish() is ignored.
    let mut d = Detector::new();
    let mut off = 0;
    for &len in &chunks {
        d.feed(&data[off..off + len]);
        off += len;
    }
    d.finish();
    let frozen = d.candidates().to_vec();
    d.feed(b"tail bytes after the end");
    if d.candidates() != frozen.as_slice() {
        return Err(ctx.fail("feed after finish changed the results", data));
    }
    Ok(())
}

fn reuse_invariants(ctx: &Ctx, a: &[u8], b: &[u8]) -> Result<(), Violation> {
    let mut d = Detector::new();
    d.feed(a);
    d.finish();
    if d.candidates() != detect(a).as_slice() {
        return Err(ctx.fail("reused detector round 1 diverged from fresh", a));
    }
    d.reset();
    if d.n_candidates() != 0 {
        return Err(ctx.fail("n_candidates() not 0 right after reset", a));
    }
    d.feed(b);
    d.finish();
    if d.candidates() != detect(b).as_slice() {
        return Err(ctx.fail("reused detector round 2 diverged from fresh", b));
    }
    Ok(())
}

fn stream_invariants(ctx: &Ctx, data: &[u8]) -> Result<(), Violation> {
    let got = detect_reader(std::io::Cursor::new(data))
        .map_err(|e| ctx.fail(format!("detect_reader I/O error: {e}"), data))?;
    check_candidates(ctx, &got, data)?;
    // A source within one 64 KiB block is fed as a single whole
    // buffer, so the streamed answer is bit-identical to the
    // one-shot detect(); beyond one block the multi-chunk schedule
    // legitimately varies (see the crate docs — the same
    // reference-verified chunking boundary as the campaign's
    // finding at cycle 122).
    if data.len() <= 64 * 1024 {
        let whole = detect(data);
        if got != whole {
            return Err(ctx.fail(
                "detect_reader not bit-identical to detect() for a one-block source",
                data,
            ));
        }
    }

    // The Read adapter sees the same bytes pass through it. Its
    // chunk boundaries are the caller's buffer sizes (read_to_end
    // grows 32→64→128…), a legitimately different schedule —
    // well-formedness and the tee property are the contract here.
    let mut reader = DetectingReader::new(std::io::Cursor::new(data));
    let mut sink = Vec::new();
    reader
        .read_to_end(&mut sink)
        .map_err(|e| ctx.fail(format!("DetectingReader read error: {e}"), data))?;
    if sink != data {
        return Err(ctx.fail("DetectingReader altered the bytes", data));
    }
    reader.finish();
    check_candidates(ctx, reader.candidates(), data)?;
    Ok(())
}

fn registry_invariants(ctx: &Ctx) -> Result<(), Violation> {
    // Discover the id space through the public API.
    let mut all: Vec<Encoding> = Vec::new();
    let mut id = 0u32;
    while let Some(e) = Encoding::from_id(id) {
        if e.id() != id {
            return Err(ctx.fail(format!("id round-trip broke at {id}"), &[]));
        }
        all.push(e);
        id = id.saturating_add(1);
        if id > 4096 {
            return Err(ctx.fail("id space grew past 4096 (loop guard)", &[]));
        }
    }
    if all.is_empty() {
        return Err(ctx.fail("empty id space", &[]));
    }
    let mut ids: Vec<u32> = all.iter().map(|e| e.id()).collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.len() != all.len() {
        return Err(ctx.fail("duplicate ids in the registry", &[]));
    }
    for e in &all {
        if e.name().is_empty() || e.canonical_name().is_empty() {
            return Err(ctx.fail("empty registry name", &[]));
        }
        if Encoding::from_name(e.name()) != Some(*e) {
            return Err(ctx.fail(format!("from_name({}) not total", e.name()), &[]));
        }
        let labels = e.labels();
        if labels.is_empty() {
            return Err(ctx.fail(format!("{} has no labels", e.name()), &[]));
        }
        for label in labels {
            if Encoding::for_label(label.as_bytes()) != Some(*e) {
                return Err(ctx.fail(format!("label {label:?} not resolve to {}", e.name()), &[]));
            }
        }
        // No-panic surfaces with no observable contract:
        let _ = e.family();
        let _ = e.is_ascii_compatible();
    }
    Ok(())
}

fn hints_invariants(ctx: &Ctx, rng: &mut Rng) -> Result<(), Violation> {
    let data = gen_input(rng);
    let utf8_deny = !rng.boolean();
    let mut hints = Hints::new();
    // Random region/TLD and policies — configuration only, no crash.
    hints.tld(rng.pick(TLDS));
    hints.utf8_policy(if !utf8_deny {
        Utf8Policy::Allow
    } else {
        Utf8Policy::Deny
    });
    hints.iso_2022_jp(if rng.boolean() {
        Iso2022JpPolicy::Allow
    } else {
        Iso2022JpPolicy::Deny
    });
    let deny_utf8 = utf8_deny;
    let mut d = Detector::modern_with_hints(&hints);
    d.feed(&data);
    d.finish();
    // Region priors are language weights under the hood, so the
    // multiplied confidences may legitimately exceed 1.0 (the same
    // reference-inherited weigh semantics); ranking and names are
    // the contract for this view.
    check_weighed(ctx, d.candidates(), &data)?;

    // Random allow/deny sets, then assert the filter actually filters.
    let sample = |rng: &mut Rng, k: u64| -> Vec<Encoding> {
        (0..k)
            .filter_map(|_| Encoding::from_id(rng.next_u32()))
            .collect()
    };
    if rng.boolean() {
        // Allow list (never empty): every candidate is allowed or the
        // 7-bit ASCII answer (a documented subset exception).
        let k = 1 + rng.below(8);
        let mut allowed = sample(rng, k);
        if allowed.is_empty() {
            allowed.push(Encoding::from_id(0).expect("id 0 resolves"));
        }
        let mut hints = Hints::new();
        hints.allow(&allowed);
        let mut d = Detector::modern_with_hints(&hints);
        d.feed(&data);
        d.finish();
        check_candidates(ctx, d.candidates(), &data)?;
        for c in d.candidates() {
            if !allowed.contains(&c.encoding) && c.encoding != Encoding::Ascii {
                return Err(ctx.fail(format!("allow list leaked {}", c.encoding.name()), &data));
            }
        }
    } else {
        // Deny list: no denied encoding ever answers.
        let k = rng.below(8);
        let denied: Vec<Encoding> = sample(rng, k)
            .into_iter()
            .filter(|e| *e != Encoding::Ascii)
            .collect();
        if denied.is_empty() {
            return Ok(());
        }
        let mut hints = Hints::new();
        hints.deny(&denied);
        let mut d = Detector::modern_with_hints(&hints);
        d.feed(&data);
        d.finish();
        check_candidates(ctx, d.candidates(), &data)?;
        for c in d.candidates() {
            if denied.contains(&c.encoding) {
                return Err(ctx.fail(format!("deny list leaked {}", c.encoding.name()), &data));
            }
        }
    }
    if deny_utf8 {
        // A denied UTF-8 policy suppresses the UTF-8 answer entirely.
        let mut hints = Hints::new();
        hints.utf8_policy(Utf8Policy::Deny);
        let mut d = Detector::modern_with_hints(&hints);
        d.feed(&data);
        d.finish();
        for c in d.candidates() {
            if c.encoding == Encoding::Utf8 {
                return Err(ctx.fail("UTF-8 denied policy leaked UTF-8", &data));
            }
        }
    }
    Ok(())
}

fn weights_invariants(ctx: &Ctx, rng: &mut Rng) -> Result<(), Violation> {
    let data = gen_input(rng);
    let mut d = Detector::new();
    // Sane multipliers keep the weighed ranking well-behaved; unknown
    // and random codes must both be accepted without a panic.
    let known = encode_detect::LANGUAGE_CODES;
    let code = if rng.boolean() {
        (*rng.pick(known)).to_string()
    } else {
        let n = rng.below(8) as usize;
        (0..n)
            .map(|_| (b'a' + rng.below(26) as u8) as char)
            .collect()
    };
    d.weigh_language(&code, rng.weight());
    d.set_default_weight(rng.weight());
    d.feed(&data);
    d.finish();
    check_weighed(ctx, d.candidates(), &data)?;

    // Determinism under weighting: identical reruns agree.
    let first = d.candidates().to_vec();
    d.reset();
    if d.n_candidates() != 0 {
        return Err(ctx.fail("n_candidates() not 0 after reset (weights)", &data));
    }
    d.feed(&data);
    d.finish();
    if d.candidates() != first.as_slice() {
        return Err(ctx.fail("weighted rerun diverged", &data));
    }

    // Garbage weights: negative, NaN and huge — no-panic only.
    let mut d = Detector::new();
    for w in [f32::NEG_INFINITY, f32::NAN, f32::INFINITY, -1.0, 1e30] {
        d.weigh_language("ru", w);
    }
    d.feed(&data);
    d.finish();
    let _ = d.candidates();
    Ok(())
}

// Read back helpers are unneeded: the caller mirrors its own coin
// flips when an invariant needs them.

// ---------------------------------------------------------------------
// Violations, targets, the campaign loop
// ---------------------------------------------------------------------

struct Violation {
    target: &'static str,
    msg: String,
    input: Vec<u8>,
    seed: u64,
    cycle: u64,
}

type Target = fn(&mut Rng, &Ctx) -> Result<(), Violation>;

const TARGETS: &[(&str, Target)] = &[
    ("whole-compat", |rng, ctx| {
        whole_invariants(ctx, &gen_input(rng), false, false)
    }),
    ("whole-modern", |rng, ctx| {
        let bomless = rng.boolean();
        whole_invariants(ctx, &gen_input(rng), true, bomless)
    }),
    ("determinism", |rng, ctx| {
        determinism_invariants(ctx, &gen_input(rng))
    }),
    ("chunking", |rng, ctx| {
        let data = gen_input(rng);
        chunking_invariants(ctx, rng, &data)
    }),
    ("reuse", |rng, ctx| {
        let a = gen_input(rng);
        let b = gen_input(rng);
        reuse_invariants(ctx, &a, &b)
    }),
    ("registry", |_rng, ctx| registry_invariants(ctx)),
    ("hints", |rng, ctx| hints_invariants(ctx, rng)),
    ("weights", |rng, ctx| weights_invariants(ctx, rng)),
    ("stream", |rng, ctx| stream_invariants(ctx, &gen_input(rng))),
];

struct Args {
    cycles: u64,
    seed: u64,
    replay: Option<String>,
    only: Option<String>,
    list_targets: bool,
    json: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        cycles: 200_000,
        seed: 0x2026_1225,
        replay: None,
        only: None,
        list_targets: false,
        json: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("missing value for {flag}"));
        match flag.as_str() {
            "--cycles" => args.cycles = value()?.parse().map_err(|e| format!("{e}: {flag}"))?,
            "--seed" => {
                let raw: String = value()?;
                let parsed = if let Some(hex) = raw.strip_prefix("0x") {
                    u64::from_str_radix(hex, 16)
                } else {
                    raw.parse()
                }
                .map_err(|e| format!("{e}: {flag}"))?;
                args.seed = parsed;
            }
            "--replay" => args.replay = Some(value()?),
            "--only" => args.only = Some(value()?),
            "--list-targets" => args.list_targets = true,
            "--json" => args.json = true,
            other => return Err(format!("unknown flag: {other}")),
        }
    }
    Ok(args)
}

fn usage() -> ! {
    eprintln!(
        "usage: encode-detect-fuzz [--cycles N] [--seed S|0xHEX] [--only TARGET] \
         [--replay FILE] [--list-targets] [--json]"
    );
    std::process::exit(2);
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("error: {msg}");
            usage();
        }
    };
    if args.list_targets {
        for (name, _) in TARGETS {
            println!("{name}");
        }
        return;
    }

    if let Some(path) = args.replay {
        let data = std::fs::read(&path).unwrap_or_else(|e| {
            eprintln!("error: cannot read {path}: {e}");
            std::process::exit(2);
        });
        let ctx = Ctx {
            seed: args.seed,
            cycle: 0,
            target: "replay",
        };
        let mut rng = Rng::new(args.seed);
        let mut rrng = Rng::new(args.seed);
        let checks = [
            ("whole-compat", whole_invariants(&ctx, &data, false, false)),
            ("whole-modern", whole_invariants(&ctx, &data, true, true)),
            ("determinism", determinism_invariants(&ctx, &data)),
            ("chunking", chunking_invariants(&ctx, &mut rrng, &data)),
            ("stream", stream_invariants(&ctx, &data)),
        ];
        for (_, res) in checks {
            if let Err(v) = res {
                report_violation(&v, &path);
                std::process::exit(1);
            }
        }
        // Configuration-space targets run once on the derived stream.
        for (name, target) in TARGETS {
            let ctx = Ctx {
                seed: args.seed,
                cycle: 1,
                target: name,
            };
            if let Err(v) = target(&mut rng, &ctx) {
                report_violation(&v, &format!("{path} ({name})"));
                std::process::exit(1);
            }
        }
        println!("replay: {path} clean ({} bytes)", data.len());
        return;
    }

    let started = Instant::now();
    let mut rng = Rng::new(args.seed);
    let target_ids: Vec<usize> = match args.only.as_deref() {
        Some(wanted) => {
            let found = TARGETS
                .iter()
                .position(|(name, _)| *name == wanted)
                .unwrap_or_else(|| {
                    eprintln!("error: unknown target {wanted}; use --list-targets");
                    usage();
                });
            vec![found]
        }
        None => (0..TARGETS.len()).collect(),
    };
    let mut counts = [0u64; TARGETS.len()];
    for cycle in 0..args.cycles {
        let idx = target_ids[rng.below(target_ids.len() as u64) as usize];
        let (name, target) = TARGETS[idx];
        let ctx = Ctx {
            seed: args.seed,
            cycle,
            target: name,
        };
        if let Err(v) = target(&mut rng, &ctx) {
            report_violation(&v, "<generated>");
            std::process::exit(1);
        }
        counts[idx] += 1;
    }
    let elapsed = started.elapsed().as_secs_f64();
    if args.json {
        let targets: Vec<String> = TARGETS
            .iter()
            .zip(counts)
            .map(|((name, _), c)| format!("\"{name}\":{c}"))
            .collect();
        println!(
            "{{\"cycles\":{},\"seed\":{},\"violations\":0,\"seconds\":{:.3},\"targets\":{{{}}}}}",
            args.cycles,
            args.seed,
            elapsed,
            targets.join(",")
        );
    } else {
        println!("fuzz: {} cycles, seed {}", args.cycles, args.seed);
        for ((name, _), c) in TARGETS.iter().zip(counts) {
            println!("  {name:<14} {c}");
        }
        println!(
            "fuzz: 0 violations in {elapsed:.1}s ({:.0} cycles/sec)",
            args.cycles as f64 / elapsed.max(1e-9)
        );
        let seen = f32::from_bits(MAX_CONF.load(std::sync::atomic::Ordering::Relaxed));
        println!("fuzz: max confidence observed: {seen}");
    }
}

fn report_violation(v: &Violation, source: &str) {
    eprintln!(
        "VIOLATION in target {} at cycle {} (seed {}): {}",
        v.target, v.cycle, v.seed, v.msg
    );
    let preview = &v.input[..v.input.len().min(64)];
    eprintln!(
        "  input ({} bytes): {}",
        v.input.len(),
        hex_preview(preview)
    );
    eprintln!("  source: {source}");
    if !v.input.is_empty() {
        let dir = std::path::Path::new("fuzz-failures");
        let _ = std::fs::create_dir_all(dir);
        let file = dir.join(format!("seed-{}-cycle-{}.bin", v.seed, v.cycle));
        match std::fs::write(&file, &v.input) {
            Ok(()) => eprintln!(
                "  saved to {}; replay with: --replay {}",
                file.display(),
                file.display()
            ),
            Err(e) => eprintln!("  (could not save dump: {e})"),
        }
    }
}

fn hex_preview(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{b:02X}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_per_seed() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_ne!(Rng::new(1).next_u64(), Rng::new(2).next_u64());
    }

    #[test]
    fn rng_below_respects_bounds() {
        let mut rng = Rng::new(7);
        for _ in 0..1000 {
            assert!(rng.below(8) < 8);
        }
        // n == 0 is guarded into a single bucket.
        assert_eq!(rng.below(0), 0);
    }

    #[test]
    fn generators_stay_bounded_and_utf8_valid() {
        let mut rng = Rng::new(99);
        for _ in 0..200 {
            let data = gen_input(&mut rng);
            assert!(data.len() <= 16 * 1024 + 2047 * 8);
        }
        // The utf8 generator must produce valid UTF-8 specifically.
        for _ in 0..50 {
            let data = gen_utf8(&mut rng, 512);
            assert!(std::str::from_utf8(&data).is_ok());
        }
    }

    #[test]
    fn mutate_seed_keeps_a_prefix_lineage() {
        // Seeds are at most ~2.5 KiB; a splice of two plus inserts
        // can at most roughly double that.
        let mut rng = Rng::new(1234);
        for _ in 0..100 {
            let v = mutate_seed(&mut rng);
            assert!(v.len() <= 5200);
        }
    }

    #[test]
    fn smoke_campaign_300_cycles_is_clean() {
        let mut rng = Rng::new(0x2026_1225);
        for cycle in 0..300 {
            let idx = rng.below(TARGETS.len() as u64) as usize;
            let (name, target) = TARGETS[idx];
            let ctx = Ctx {
                seed: 0x2026_1225,
                cycle,
                target: name,
            };
            target(&mut rng, &ctx).unwrap_or_else(|v| {
                panic!("smoke violation in {name} at cycle {cycle}: {}", v.msg)
            });
        }
    }
}
