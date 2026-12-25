# encode-detect-fuzz — the deterministic fuzz/soak harness

Zero-dependency, seeded, reproducible fuzz campaign over every public
surface of the engine. This is the roadmap §12.9 artifact ("fuzz corpus
extended over every new surface; zero panics, zero UB") and the §10.4
safety measurement: committed, rerunnable, and honest about what it
asserts.

## Why not cargo-fuzz / libfuzzer?

The repository's policy is zero third-party code, including dev
tooling, wherever a first-party driver is sufficient (roadmap §8.4's
exception is used sparingly — the bake-off oracles are comparison
references and version-pinned). A deterministic soak cannot replace
coverage-guided mutation for depth-per-CPU-minute, and that trade-off
is accepted deliberately:

* **Reproducibility beats depth.** `--seed S` replays byte-for-byte;
  a CI failure is rerunnable locally with the exact same inputs, and a
  violation dumps the failing bytes for `--replay`.
* **Invariants over coverage.** The harness asserts documented,
  test-pinned contracts (no panic, determinism, ranking, registry
  totalities, filter semantics), not coverage percentages. Coverage is
  measured separately (roadmap §10.5).
* **No nightly, no sanitizers, no deps.** It runs anywhere the engine
  does, including CI on both OSes.

## Usage

```sh
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
    --cycles 200000                 # the default campaign
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
    --cycles 5000000 --seed 0xC0FFEE # an extended campaign segment
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
    --list-targets                   # the nine targets
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
    --only chunking --cycles 50000  # one target only
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- \
    --replay fuzz-failures/seed-1-cycle-41.bin
```

Exit code 0 = zero violations; a violation prints the target, cycle,
seed, invariant, input preview, and saves the bytes for replay.

## Targets

| Target | Surface | Key invariants |
| --- | --- | --- |
| `whole-compat` | `detect`, `detect_encoding` | ranking, bounds, agreement |
| `whole-modern` | `Detector::modern` (+ opt-in BOM-less heuristic) | same, plus calibrated bounds |
| `determinism` | `detect` twice, fresh `Detector`, double `finish` | bit-exact equality; second-finish contract |
| `chunking` | random feed schedules | schedule determinism, empty-feed no-ops, feed-after-finish ignored |
| `reuse` | `reset()` cycles | reused detector == fresh detector, exactly |
| `registry` | `Encoding::from_id/id/name/labels/from_name/for_label` | total round-trips, junk lookups |
| `hints` | `Hints` allow/deny/policies/TLD/regions | filters actually filter |
| `weights` | `weigh_language`, `set_default_weight` | weighed ranking contract, garbage weights never panic |
| `stream` | `detect_reader`, `DetectingReader` | one-block bit-identity, tee property |

Inputs come from ten generator families (noise, ASCII, high-bit, valid
UTF-8, BOM-prefixed, NUL-structured, escape-heavy, corpus mutations,
large buffers, odd/even pairs) driven by the seeded PRNG.

## Findings log (Phase 9 campaign, seed 0x20261225)

The campaign's first 200k-cycle run surfaced five findings — **zero
engine bugs; every one was verified bit-exact against the pinned
uchardet oracle and settled as a documentation or invariant-scope
correction**:

1. **Cycle 41 — double `finish()` re-appends language-less answers.**
   A BOM input (UTF-16, no language) re-reports on every `finish()`;
   language-carrying candidates re-deduplicate. The pinned reference
   does exactly the same (`data_end` twice: n=1 → n=2, identical
   rows). The `finish()` doc over-claimed idempotency; now precise.
2. **Cycle 122 — chunk-schedule dependence of the top answer.** A
   mutated ISO-2022-JP input answers BIG5 (0.4016) whole-buffer and
   ISO-2022-JP (0.99) under a growing chunk schedule. The reference
   flips identically on the same bytes. The cross-schedule top-answer
   invariant was removed; the crate docs were corrected.
3. **Cycle 1182 — region-prior confidences exceed 1.0.** `Hints`
   region priors are language weights; multiplied confidences
   (1.1 observed) are the reference's weigh semantics. The
   `Candidate::confidence` field doc now says so.
4. **Cycle 2134 — the reference's own formulas exceed 1.0.** The
   oracle reports ISO-8859-6 at 1.0010 for a 4-byte escape input —
   bit-exact with this engine. Confidence bounds in the harness are
   non-negative/finite, and the campaign reports the observed maximum.
5. **Cycle 22883 — Phase-4 model confidence 1.0408 (Modern mode).**
   The first-party windows-874 Thai model's formula overflows 1.0 the
   same way the reference's models do. Same resolution: no upper-bound
   assertion; the observed maximum is tracked and reported.

Each finding's failing input was kept and oracle-verified with a
paired C probe against `libuchardet` at the pinned revision
(`06029ec3340cdf6bf9a6a537dafb3f39eda0560e`) before any decision.

## CI and the campaign ledger

CI (ci.yml) runs a 50k-cycle campaign on every push, on both Linux and
Windows. The Phase 9 pre-1.0 extended campaign (recorded for the
CHANGELOG and the roadmap §12.9 artifact):

| Segment | Seed | Cycles | Violations | Notes |
| --- | --- | --- | --- | --- |
| 1 | 1 | 170,000 | 0 | 540 s, 315 cycles/s |
| 2 | 0x7A11C0 | 170,000 | 0 | 538 s, 316 cycles/s |
| 3 | 0xF00DCAFE | 170,000 | 0 | 545 s, 312 cycles/s |
| dev runs | 0x20261225 | 240,000+ | 0 | invariant-tuning iterations |
| C ABI soak | 0x20261225 | 200,000 | 0 | `ci/soak-abi.sh`, 5 patterns |

**510,000 campaign cycles across three seeds (~27 minutes), zero
violations, maximum observed confidence 1.0526316** (the first-party
Thai model's formula overflow — same family as the reference's own
1.0010, see finding 5). Every violation the campaign ever raised was
resolved with an oracle ruling before release; none remain open.
