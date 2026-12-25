# Changelog

> **Historical record.** This file documents the encoding engine's
> releases while it was a standalone project (final version 1.0.0).
> Since the repository consolidation the engine is an internal
> subsystem of NotepadRust and shares the workspace's single version
> line (0.1.0); changes now appear in the repository's unified release
> notes, not here. The entries below are preserved unchanged. The
> workspace's unified version does not reset the C ABI's compatibility
> guarantees documented below; the ABI surface is verified by the
> Native-ABI workflow.

All notable changes to EncodeDetect are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Since
1.0 the public Rust API and the C ABI are stable: additions are
additive (enum variants extend, encoding ids append, no renaming, no
renumbering), and any breaking change would require a new major
version.

## [1.0.0] — 2026-12-25

Phase 9 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **the
release-discipline phase — the eleven-box Definition of Done (§12) is
ticked and 1.0 is tagged.**

### Added

- **`tools/fuzz/` — the deterministic fuzz/soak harness** (roadmap
  §10.4): a zero-dependency, seeded, reproducible campaign over every
  public surface — whole-buffer detection (compat and Modern),
  incremental chunk schedules, detector reuse, the encoding registry,
  the hints API, language weighting and the streaming adapters. Nine
  targets, ten input-generator families, `--seed/--cycles/--only/
  --replay` for byte-exact replay, in-crate self-tests, and a README
  with the findings log and the campaign ledger. CI runs a 50k-cycle
  campaign on every push on both OSes.
- **The Phase 9 campaign: 510,000 cycles across three seeds (~27
  minutes), zero violations** (plus 200k dev-run cycles during
  invariant tuning), with the maximum observed confidence 1.0526316 —
  the first-party Thai model's formula overflow, the same family as
  the reference's own 1.0010. The six findings the campaign raised
  were all resolved by an oracle ruling against the pinned uchardet
  before release — five documentation over-claims (double-`finish`
  re-appending language-less answers; cross-schedule top-answer
  dependence on adversarial escape input; region-prior confidences
  beyond 1.0; the reference's own 1.0010 formula overflow; the
  Phase-4 models' 1.0408) and one soak-probe shape (a zero-length
  feed is a no-op even for a NULL handle). Every one is now precisely
  documented where it was over-claimed; the engine was bit-exact with
  the oracle in all six rulings.
- **`c-tests/soak.c` + `ci/soak-abi.sh` — the 200k-cycle C-ABI
  soak**: the v1 handle API, the v2 one-shot and id/name/label
  tables, weighting, lifecycle quirks and the committed sample
  table, driven by a seeded PRNG with contract assertions
  throughout (error-code sets, id ranges, bit-exact determinism
  across two fresh handles). Runs in the Native-ABI workflow on
  Linux on every push.
- **`tools/coverage.sh` — the §10.5 measurement, reproducible**:
  llvm-tools instrumented run of the engine's full test suite,
  per-module and total line coverage. Measured at 1.0:
  **96.1% of the engine core** (3,910 of 4,069 instrumented lines;
  the deliberately dormant reference-parity `latin1` module is the
  main uncovered island, 61.8%).
- **API stability audit** (roadmap Phase 9 "API review"): the
  `missing_docs`/`unreachable_pub` lints pass with zero warnings on
  the engine and the bridge; the audit table (surface inventory,
  since-versions) is committed in
  [docs/compatibility.md](docs/compatibility.md); `#[must_use]` now
  hardens the pure lookups (`detect`, `detect_encoding`,
  `Encoding::{from_id, from_name, for_label, name, canonical_name,
  id, family, labels, is_ascii_compatible}`,
  `Candidate::{encoding_name, calibrated_confidence}`).
- **AGENTS.md verification block** now pins the full Phase 9 gate:
  fuzz-clippy, harness tests, the 200k-cycle campaign and the ABI
  soak, alongside the existing differential pipeline.

### Fixed (documentation over-claims, oracle-verified)

- `Detector::finish`'s doc claimed plain idempotency; the precise
  behaviour is now documented (language-carrying candidates
  re-deduplicate, language-less answers re-append — the reference's
  own second `data_end`, differential-pinned).
- The crate-level API-model bullet and `detect_reader`'s doc claimed
  chunk-schedule independence of the answer; both now state the
  true, oracle-verified scope (one-block sources are bit-identical;
  adversarially mixed escape input can flip the top answer between
  schedules exactly like the pinned reference).
- `Candidate::confidence`'s field doc claimed a hard `[0, 1]`
  interval; it now states the weighed-view multiplication semantics
  and the reference-inherited formula overflows.
- The README's streaming bullet carried the same over-claim; fixed
  with the rest.

### Unchanged (verified)

- The compat pipeline, the differential oracle suite (6,141 /
  33,957 / 375,931 lines IDENTICAL), the bake-off baseline, the
  ABI symbol sets (24 + 7 + 12), the SONAMEs, and the engine's
  zero-dependency `#![forbid(unsafe_code)]` invariants.

## [0.10.0] — 2026-12-25

Phase 8 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **the
`encoding_rs` interop bridge** — detection stays ours, conversion
stays theirs.

### Added

- **`crates/encode-detect-encoding-rs`** — the optional bridge crate,
  a workspace member but **not** a default member: default workspace
  builds link zero third-party code, and the engine's
  zero-runtime-dependency invariant is untouched (the roadmap §8
  invariant holds). It links one reviewed, pinned dependency:
  `encoding_rs = "=0.8.44"` (Apache-2.0 OR MIT, Mozilla — the Rust
  implementation of the WHATWG Encoding Standard; dependency review
  recorded in `THIRD-PARTY-NOTICES.md` §9).
- **The total conversion** — the typed `Encoding` answers mapped onto the WHATWG encodings: `Some` for the whole
  shared subset, explicit `None` for the engine's extras (EUC-TW,
  Johab, VISCII, the IBM DOS code pages, Georgian,
  endianness-unspecified UTF-16/32, the legacy escape suites —
  encodings the WHATWG standard does not define). Shipped as the
  `EncodingRsExt` extension trait (`to_encoding_rs()`,
  `decode_with()`) plus the `to_encoding_rs` free function: the
  roadmap sketch's literal `impl From<Encoding> for &'static
  encoding_rs::Encoding` is barred by coherence (a foreign trait
  with a trait-object return type) — the mapping itself is exactly
  the specified one. The WHATWG label-table decisions are encoded
  and doctested: `ISO-8859-1` → `windows-1252`, `ISO-8859-9` →
  `windows-1254`, `ISO-8859-11`/`TIS-620` → `windows-874`,
  `UHC` → `EUC-KR`, ASCII → `UTF-8` (lossless strict superset).
  The match is exhaustive over the registry with no wildcard — a
  registry extension is a compile error in the bridge, the same
  pin the FFI id-space suites apply.
- **`decode(encoding, bytes)`** — the conversion delegation:
  the WHATWG `decode` semantics with a byte-order mark overriding
  the detection, malformed input becoming U+FFFD, and the returned
  `had_errors` flag reporting it. `None` exactly for the extras.
- **`from_encoding_rs(&'static encoding_rs::Encoding)`** — the
  reverse direction: their encodings (label lookups, other
  detectors, headers) mapped back to the registry's canonical
  owners, so they can feed the engine's own APIs (hint allow/deny
  lists). Documented repertoire collapses: `windows-1252` →
  `Windows1252` (not the `ISO-8859-1` alias), `windows-874` →
  `Windows874`, `windows-1254` → `Iso8859_9`, `GBK` →
  `Gb18030`, `ISO-8859-8-I` → `Windows1255` (logical Hebrew).
- **The example workflow, committed**: `examples/decode-file.rs` in
  the crate — file bytes → `detect_encoding()` → typed `Encoding` →
  bridge → decode → display (`cargo run -p
  encode-detect-encoding-rs --example decode-file -- <file>`), plus
  the crate's doctests.
- **CI proof**: the bridge's tests run in the default and
  no-default-features configurations on both operating systems, and
  it cross-compiles to `wasm32-unknown-unknown` alongside the engine
  (the bridge is `no_std` over `core` + `alloc`; `encoding_rs` is
  `no_std` with its default `alloc` feature).
- Consumer documentation: the bridge section in
  [`docs/integration.md`](docs/integration.md), the README feature
  bullet, and the dependency review in
  [`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md) §9.

### Unchanged (verified)

The engine, the FFI crates and the published C ABI are untouched by
this change: the differential ABI oracle re-run IDENTICAL (synthetic
6,141 / samples 33,957 / corpus 375,931 lines), the bake-off
baseline check green (compat answers identical, the published
modern-mode numbers hold), and the whole existing test matrix passes
(231 default + 183 full-breadth + 181 no_std engine tests + 19
doctests, plus the bridge's 8 tests + 4 doctests). All crates bump to
0.10.0 with their cross-crate pins.

## [0.9.0] — 2026-12-25

Phase 7 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **platform
and native reach** — the `no_std` engine build with the WASM story,
and the additive, frozen native ABI v2.

### Added

- **The `no_std` engine build**: the engine crate is
  `#![cfg_attr(not(feature = "std"), no_std)]` over `core` + `alloc`
  alone under `default-features = false`. The `std` feature (default
  on) now carries exactly the conveniences the audit
  (`docs/roadmap.md`) earmarked: the `io::Read` streaming adapters
  (`src/stream.rs`, feature-gated) and the CLI binary
  (`required-features = ["std"]`, as is the timing bench). The
  detection core — compat and Modern mode, every model — is one
  implementation in both builds; the full engine test suite runs
  unchanged in the no-default-features configuration (CI, both
  OSes), and CI cross-compiles `wasm32-unknown-unknown` (release)
  on every push.
- **The WASM story, committed** (`examples/wasm`): a standalone,
  wasm-pack-free, zero-dependency example module — a five-export
  C-ABI wrapper (`detect_encoding` → stable id,
  `detect_encoding_confidence`/`detect_encoding_method`,
  `encoding_name`, `id_count`), its own 64-KiB bump allocator and
  panic handler (the entire `no_std`-cdylib substrate), host-side
  tests of the same target-independent logic, and the JavaScript
  that instantiates and drives the module (README). The release
  module, engine included, is ~350 KiB.
- **The native ABI v2** — seven additive `textdetect2_*` symbols on
  `libtextdetect`, designed once and frozen like v1
  (`TEXTDETECT2_ABI_VERSION = 2`; the twenty-four v1 symbols
  untouched):
  - `textdetect2_abi_version`, `textdetect2_id_count` — feature
    detection and the id-space size (54 today);
  - `textdetect2_id_name` / `textdetect2_id_label` /
    `textdetect2_name_id` / `textdetect2_label_id` — the stable,
    append-only `EncodingId` space with both lookup directions
    (exact-spelling names, WHATWG-folded labels), NULL-safe,
    process-lifetime static pointers;
  - `textdetect2_detect` — the one-shot: one buffer and a flag word
    in, the ranked `textdetect2_result_t` rows out (up to the
    capacity; the full count returned; `out_cap == 0` sizes the
    buffer; `-1` on invalid arguments). `flags == 0` is the compat
    pipeline — bit-exact with the v1 handle API over the same
    bytes; `TEXTDETECT2_FLAG_MODE_MODERN` (with the Modern-only
    UTF-8 / ISO-2022-JP policy and BOM-less UTF-16/32 flags) runs
    Modern mode. Every result row carries the encoding id, the
    static language pointer, the confidence and the provenance code
    (`TEXTDETECT2_METHOD_*`).
  - The engine side: `Encoding::id()` / `Encoding::from_id()` (the
    id space is the registry's declaration order, round-trip
    test-pinned) and `LANGUAGE_CODES` as the public static table.
  - Rust pin suites in `encode-detect-ffi` / `encode-detect-capi`
    lock the static C-string tables against the engine registry; C
    and C++ consumer tests (`c-tests/test_abi_v2.c` / `.cpp`) are
    built by both native CI pipelines (Linux gcc/g++, Windows cl).
- **Documentation**: `docs/integration.md` gains the "Rust without
  std", "WebAssembly" and "ABI v2" consumer sections;
  `docs/compatibility.md` documents the v2 symbol table, the
  id/flag/method contracts, and the **SONAME policy decided with
  v2**: `libtextdetect.so.0` stays while the surface stays purely
  additive (a major bump would gate on re-running the full
  differential suites). `libtextdetect` now exports 31 symbols
  (12 v1 + 7 v2 + 12 compat), asserted in both pipelines.
  `docs/benchmarks.md` records the Phase-7 footprint: the wasm32
  `no_std` rlib (1,711,066 B) and the shipped example module
  (358,403 B — engine, wrapper and allocator included, the whole
  122-model engine at ~350 KiB).

### Compatibility (unchanged)

The compat answer set, the twenty-four v1 symbols and their
semantics, the SONAMEs, and the uchardet drop-in contract are
untouched — see Verification.

### Verification

Bit-exactness held: the differential ABI oracle re-run — synthetic
6,141 / samples 33,957 / corpus 375,931 lines IDENTICAL, all native
consumers (v1 and v2, C and C++) green; the bake-off baseline check
green (compat answers identical, no accuracy movement); fmt +
clippy `-D warnings` clean across the workspace and the example;
**231 tests** (default workspace) + **181** in the `no_std`
configuration + **183** with `full-breadth` + 19 doctests + the
example's 4 green; zero new dependencies (the WASM example is
dependency-free by design).

## [0.8.0] — 2026-12-24

Phase 6 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **the
performance program, second instalment** — the allocation-free finish
and the `no_std`-ready internals, measured and bit-exact.

### Changed

- **Fixed-capacity candidate storage** (`src/candbuf.rs`): every
  candidate list in the pipeline — the engine's output buffer, the
  detector's reported store and its weighed view — moved from `Vec`s
  to lazily boxed 64-slot buffers, capacity justified by the static
  model-table arithmetic (47 language detectors + 7 MBCS probers +
  the single-byte group's 8 modern entries + winner + shortcut;
  unit-tested against the sum, and pinned against the observed corpus
  maxima: compat 37 (43 with `full-breadth`), modern 51). After the
  first detection primes the buffers, any number of
  feed/finish/reset cycles allocate **zero times** — pinned by the
  single-test counting-allocator suite
  (`encode-detect-ffi/tests/engine_alloc_free.rs`, deliberately one
  test per binary so the global counter sees exactly the engine) across
  eleven workloads in four modes (compat, modern, hinted, weighed).
- **The fixed language-weight store** (`src/weights.rs`): the
  `HashMap<String, f32>` weights became a flat 49-slot store over the
  engine's static language-name table — the `no_std` core's last
  `std::collections` dependency is gone. Reference semantics pinned:
  unknown languages activate the weighed view but never match a
  candidate (the unreachable-hash-entry behaviour), `set_default_weight`
  alone never activates it, weights survive resets.
- **Allocation-free finish paths**: the Modern tie-break tables collect
  into fixed stack arrays (the old `Vec<&str>`s were four heap
  allocations per Modern finish); the single-byte modern ranking
  selects its top entries by insertion instead of a full `sort_by`
  (the driftsort scratch was the last per-cycle heap allocation, 6 KB
  per finish on single-byte workloads); `enter_high_byte` resets and
  retains the escape prober instead of dropping it, so warm detectors
  switching between escape-containing and high-byte workloads never
  reconstruct it.
- `Detector::new()` now performs one construction allocation (196 B,
  the fixed weight store) where the empty `HashMap` allocated none;
  documented in `docs/benchmarks.md` alongside the full re-measured
  allocation table. `size_of::<Detector>()` is 1,472 bytes.

### Measured

Throughput unchanged within run-to-run noise (same-harness A/B at
0.7.0 vs 0.8.0: utf8-russian 6 899 → 6 921 MB/s, ascii
13 597 → 13 543, euc-jp 4 322 → 4 233; the finish path runs once per
buffer, so its de-allocation does not move whole-buffer numbers). The
win is the steady state: zero allocations per cycle, bounded and
input-independent memory, and the streaming-reuse pattern
(feed/finish/reset forever) at no heap cost. See
`docs/benchmarks.md` — "The Phase-6 allocation-free finish".

### Verification

Bit-exactness held through every change: the differential ABI oracle
re-run — synthetic 6,141 / samples 33,957 / corpus 375,931 lines
IDENTICAL, all native consumers green; the bake-off baseline check
green (compat answers identical, no accuracy movement); fmt + clippy
`-D warnings` clean; **219 tests** (both feature states) + 18
doctests green; zero new dependencies.

## [0.7.0] — 2026-12-24

Phase 6 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **the
performance program, first instalment** — the single-byte survivor-scan
fast path, measured and bit-exact.

### Changed

- **Direct ASCII order tables** (the measured hot spot of the whole
  single-byte pipeline): the UTF-8 prober feeds every code point —
  including each ASCII byte — through up to 46 language models, each
  doing a binary search over its sorted codepoint table; Latin-language
  text is overwhelmingly ASCII and every model's range covers the ASCII
  letters, so those searches dominated. Every `LanguageModel` now
  carries `ascii_orders: &'static [i32; 128]`, const-evaluated at
  compile time by `lang_detect::ascii_orders` — an exact replication of
  the binary search (including its landing on duplicate codepoint keys
  such as the Turkish dotted-I pair, a subtlety the pinned
  verification test caught). The runtime hot loop indexes the table
  for code points below 128; construction cost is unchanged (the tables
  are compile-time data; detector create-only stays at 47 ns).
- **The single-byte survivor scan tightens**: the 122-model scan's
  loop invariants are hoisted and the byte orders look up four at a
  time so the table loads issue together ahead of the per-byte update
  chain; buffers below ~32 bytes keep the plain per-byte loop (the
  batch code costs more than it saves there).

### Measured (same harness, same machine — `docs/benchmarks.md`)

windows-1252 (the archetypal Latin single-byte workload) **1.2 →
3.3–3.4 MB/s (2.8×)**; euc-kr 1.85×; shift-jis 1.5×; adversarial
1.55×; big5 1.3×; koi8-r 1.24×; gb18030 1.17×; random 1.29×; short
corpus files 1.14–1.3×. Honest residuals: the corrupted-UTF-8-adjacent
workloads (invalid-utf8 at 64 KiB, short-utf8-russian) measure
0.88–0.96× — branch-prediction dilution on irregular byte patterns,
documented alongside. The bake-off latency re-measured: compat vs
uchardet is now 4.1× at 64 B / 2.7× at 64 KiB per file
(`docs/accuracy.md` §2.4).

### Verification

Bit-exactness held through the hot-loop changes: the differential ABI
oracle re-run — corpus **375,931 lines IDENTICAL**, all native
consumers green; the bake-off baseline check green (compat answers
identical, no accuracy movement); fmt + clippy `-D warnings` clean;
207 tests + 18 doctests green (both feature states); zero new
dependencies. A pinned test walks all 46 models × 128 ASCII code
points asserting the tables equal the binary search they replace.

### Notes

- The Phase-6 rows *allocation-free finish* (fixed-capacity candidate
  storage) and *no_std-ready internals* (the `HashMap` weights swap)
  remain open; this instalment is the measured fast path the roadmap's
  ≥2× single-byte target was about.

## [0.6.0] — 2026-12-24

Phase 5 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **the
accuracy bake-off** — the measured claim engine for "the strongest
encoding-detection library".

### Added

- **`tools/detect-bench/`** — the versioned bake-off harness
  (roadmap §9): the manifest, the drivers, the scoring, the CI gate.
  - `make-samples.py` expands the 172-file labelled corpus with 265
    safe size-bucket truncations (64 B / 512 B / 4 KiB / 64 KiB cuts
    at encoding-aware boundaries), 24 markup wrappers (HTML / XML /
    markdown / plain text, no encoding declarations in the markup), 3
    authored mixed-script documents, 2 mojibake artefacts and 8
    adversarial inputs; `make-manifest.py` freezes everything in
    `manifest-v1.json` (474 files, per-file SHA-256, expected label,
    documented accept sets, origin).
  - `driver/` — the satellite Rust driver (compat / modern /
    modern+bomless per file, ranked top-3 plus median timings;
    zero dependencies beyond the engine itself). The pinned reference
    oracles build out-of-tree: `tools/build-oracle.sh` (uchardet at
    the differential-suite revision) and
    `tools/build-chardetng-oracle.sh` (chardetng 1.0.0 with the
    committed wrapper source) — comparison harnesses stay dev-time
    tooling, never engine dependencies.
  - `bench.py` — one harness, four engines: EncodeDetect compat and
    modern, uchardet (driven through its public C API, 64 KiB feeds
    exactly like its CLI) and chardetng (the matching unsupervised
    posture: ISO-2022-JP allowed, UTF-8 allowed, no TLD prior).
    Top-1 and top-3 accuracy overall, per family and per bucket;
    confusion counts; median latency per bucket; chardetng's
    out-of-coverage files reported as a measured property, not a
    scoring gift.
- **`docs/accuracy.md`** — the published bake-off: methodology,
  results tables, the lead/tie/trail analysis and every residual loss
  individually documented with its cause. Headline (baseline v1,
  474 files): compat 85.2% and uchardet 85.2% with *identical*
  answers — the bit-exact contract visible at the accuracy level;
  **modern 89.7% top-1 / 94.3% top-3**, the best on every family and
  every size bucket; on chardetng's own coverage subset modern scores
  92.8% vs chardetng's 88.3%, while chardetng's overall 55.3%
  reflects the 184 manifest files it cannot name at all. The opt-in
  BOM-less UTF-16/32 heuristic is measured as the recovery path for
  the six universal-miss BOM-less UTF-16 entries.
- **CI regression gate** (`.github/workflows/accuracy.yml`): builds
  both pinned oracles and runs the bake-off against the committed
  `tools/detect-bench/baseline-v1.json` — compat answers must be
  identical (the bit-exact contract), no compat/modern accuracy
  aggregate may regress, and a manifest change fails the run
  (re-baselining is a deliberate, reviewed act).

### Notes

- No engine changes in this release — Phase 5 is the measurement
  programme; every engine improvement it measures shipped in
  0.2.0–0.5.0. Zero new dependencies in every shipped crate.

## [0.5.0] — 2026-12-23

Phase 4 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **breadth**
— the first-party model pipeline and the union-coverage encodings.

### Added

- **The first-party model generator** (`tools/gen-lang-model.py`,
  committed, reproducible): builds SBCS `SequenceModel` and Unicode
  `LanguageModel` tables from licence-clean Wikipedia plain text
  collected by the committed `tools/fetch-corpus.py` (CC-BY-SA 4.0,
  per-article attribution recorded in
  `tools/corpus-src/SOURCES.json`; provenance in
  `THIRD-PARTY-NOTICES.md` §7). The method is EncodeDetect's own —
  case-folded unigram-rank classes (with the charset's
  Latin-1-differentiating letters force-included), PMI-bucketed
  bigram categories calibrated against the reference's measured
  native-text density, ratio facts measured on a held-out third of
  the source with an exact Python replica of the engine's counting —
  no upstream uchardet matrix was read or reproduced.
- **Four new single-byte charsets** (modern mode always; the compat
  pipeline behind the opt-in `full-breadth` cargo feature — a
  documented deviation, see `docs/compatibility.md`):
  **KOI8-U** (Ukrainian), **MAC-ROMAN** (French, German, Italian
  models — the WHATWG `macintosh`), **WINDOWS-874** (Thai, the
  WHATWG canonical name) and **ISO-8859-14** (Welsh/Celtic). Four new
  `Encoding` variants with WHATWG/iconv label coverage; the registry
  grows to 54 values.
- **Eight new Unicode language models** (modern mode always; compat
  behind `full-breadth`): Armenian, Kazakh, Azerbaijani, Mongolian,
  Basque, Galician, Indonesian, Welsh — the UTF-8 language report
  grows from 38 to 46 models, all with corpus samples and tests.
- **`full-breadth` cargo feature**: default builds stay bit-exact
  with the pinned uchardet reference (the differential ABI suite
  runs on default builds); enabling it grows the compat answer set
  with the new models (CI runs the feature build's tests too).
- **Corpus**: 14 new labelled samples under `tests/corpus/`, all cut
  from the **held-out third** of their source text (the tests measure
  detection, not memorisation) — the cp874 sample is small and
  punctuation-dense (the Thai charsets share all script bytes; only
  the cp874-only punctuation separates, and a full-size window
  dilutes it below the control-character penalty that flips the
  answer); the six new-charset files otherwise take the
  high-byte-densest windows. `tests/breadth.rs` (10 tests) pins the
  gates: each winning charset answered on its own sample, each new
  language identified, the compat contracts (new charsets never
  reported by default, compat language set unchanged), chunked-feed
  stability and determinism.
- **Honest residuals, measured and pinned** (the roadmap's
  "every loss documented" rule): the **Italian mac-roman** and
  **Welsh ISO-8859-14** single-byte models stay silent on typical
  text — those languages' diacritics are 0.3–1% of letters, so a
  realistic corpus cannot gather the single-byte evidence the
  reference's decade-tuned models assume (900 KB of Welsh source was
  measured; the unseen-pair tail stays at ~18%); their conservative
  calibration keeps them from stealing reference files (measured:
  looser floors flipped `it/iso-8859-3` and a Latin-1 corpus file),
  and the **Indonesian** language model runs in the reference
  models' razor-thin Latin pack (sv/eo score ~0.97 on any Latin
  text; our model sits within 0.005 — present as a top-3 candidate,
  never a promised win the data cannot support).
- The `full-breadth` feature build behaves measurably differently in
  compat (five more corpus samples answer correctly, including the
  Armenian UTF-8 sample flipping BIG5 → UTF-8 through the extended
  language models); the compat-contract suites (parity, exact parity)
  compile empty in feature builds — they certify the default build
  the differential ABI suite pins.

### Changed

- The calibration corpus grew from 156 to 170 evaluable files (355
  fit points); the committed curve **refit** for the moved buckets
  (0.70 → 0.837 measured n=43, 0.99 → 0.893 n=28 — the 0.99 knot
  stays near-certainty for BOM answers while the bucket's binomial
  interval absorbs the mixed population) and `tests/calibration.rs`
  now scales its bucket tolerance with each bucket's own 95%
  interval (the sub-0.70 buckets hold ≤ 10 points and are
  noise-dominated).

### Compatibility

- Default builds: bit-exact behaviour unchanged — the new models
  activate in compat only behind `full-breadth`; the differential
  ABI suite re-run green (the new corpus files are answered
  identically by the reference oracle and default compat).
- Default builds: the differential ABI oracle re-run green over the
  grown 172-file corpus — **IDENTICAL, zero differences** — so the
  compat contract held through the Phase-4 additions (the new
  corpus files answered identically by the reference oracle and
  default compat).
- The new models' honest limits are measured, pinned and documented
  (see the residuals above): sparse-accent single-byte languages
  (Italian mac-roman, Welsh ISO-8859-14) stay silent rather than
  guess; the winning charsets answer on evidence-bearing samples
  (KOI8-U, windows-874, mac-roman French/German) and all eight new
  language models compete at or above the reference models' level on
  their own text.

## [0.4.0] — 2026-12-23

Phase 3 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **hints
and policy** — prior-informed Modern-mode detection. Compat mode
still takes no hints (the compatibility contract); every hint lands
behind `Detector::modern_with_hints`.

### Added

- **`Hints`** — the caller-knowledge builder handed to
  `Detector::modern_with_hints(&hints)`:
  - **language weights** (`weigh_language`) — today's machinery,
    reused, with its survives-reset semantics; an explicit weight
    overrides the region prior for that language;
  - **region priors** (`set_region` / `Region`) — a first-party
    20-region taxonomy sized to the engine's model coverage, each
    with a mild language- and encoding-multiplier profile
    (measured lifts pinned in tests: the Greek ISO-8859-7 vs
    windows-1253 tie separates toward the region-typical charset,
    Turkey's ISO-8859-9 rises 0.872→0.997, Korea's UHC
    0.70→0.809, Israel's windows-1255 0.812→0.946, …);
  - **TLD convenience** (`tld(b"ru")`) — a first-party
    two-letter-ccTLD→region table (IANA identifiers as factual
    data; taxonomy and profiles first-party, provenance recorded in
    `THIRD-PARTY-NOTICES.md`); generic TLDs carry no prior;
  - **allow / deny encoding sets** — the encoding filter the
    reference detector keeps internal-only, finally public:
    denied encodings never run (their probers are skipped at
    construction — SBCS entries start inactive, MBCS slots and
    escape machines are masked), which also makes a filtered
    single-byte scan cheaper, and an answer-level filter guarantees
    denied encodings are never reported (not even via a BOM or a
    Hebrew logical/visual decision landing on a denied name);
  - **UTF-8 policy** (`Utf8Policy::Deny`) — the legacy-content
    sniffing posture (chardetng parity): valid UTF-8 falls through
    to the legacy statistical ranking instead of answering UTF-8;
    ASCII stays allowed (it is a subset of every legacy charset);
  - **ISO-2022-JP policy** (`Iso2022JpPolicy::Deny`) — the email
    vs Web posture: the ISO-2022-JP machine never runs.
- **`Region`** — public taxonomy enum with `from_tld` and `name()`.
- CLI: `--tld XX`, `--allow NAMES`, `--deny NAMES` (each implies
  `--modern`; names resolve as iconv spellings or WHATWG labels).
- `tests/hints.rs` — 25 integration tests: the TLD region-default
  classification (bake-off level), the measured prior lifts and
  tie-separations, the .ru prior flipping the genuinely ambiguous
  short Cyrillic sample's language (uk→ru) without changing the
  UTF-8 answer, filter enforcement and honest-silence cases
  (NBSP with ISO-8859-1 denied reports nothing; Hebrew
  allow-ISO-8859-8-only reports nothing), the UTF-32-BOM
  no-laundering rule, and the sweep that a denied encoding never
  appears anywhere in the candidate list. The engine-internal
  instrumentation tests (SBCS entries never fed, MBCS slots never
  run, escape machines never fire) live in the group modules.

### Semantics (documented honestly)

- Priors are multipliers on the statistical ranking only; the
  provenance-certain answers (BOM, validated UTF-8) are not
  multiplied. A region boost can carry a weighed confidence above
  1.0 exactly like the reference's own language weights; the
  calibrated mapping then reports its top estimate.
- An allow list cannot promote an encoding the core rejected; a
  denied UTF-8 BOM is suppressed entirely (the four-byte UTF-32
  pattern is never re-reported as UTF-16).
- `N_ENCODINGS` became `pub(crate)` (internal only).

### Compatibility (unchanged)

- The C ABI and compat-mode detection behaviour are byte-identical
  (the hint mask defaults to all-allowed, which reproduces today's
  paths exactly); the differential ABI suite re-run for this
  release: 383,182 lines IDENTICAL against the pinned uchardet
  reference — zero differences.
- The `new()` group-prober constructors are now test-only
  (production always passes an explicit mask; behaviour unchanged).

## [0.3.0] — 2026-12-23

Phase 2 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): **Modern
mode**, the Unicode-stage correctness layers — an opt-in decision
pipeline layered on the same statistical core. The default pipeline is
unchanged compat mode; every accuracy-affecting improvement ships
behind `Detector::modern()`.

### Added

- `Mode` (`Compat` default / `Modern`) and `Detector::modern()` —
  arms the Modern stages; compat answers never change.
- `Method` provenance on every candidate — `Bom`, `ValidatedUtf8`,
  `Statistical`, `Heuristic` — so a certain BOM hit stays
  distinguishable from a heuristic guess or a statistical ranking.
- **Strict whole-input UTF-8 validation stage**: valid UTF-8 with at
  least two non-ASCII sequences answers `UTF-8` outright (0.99,
  `ValidatedUtf8`) with the statistical language adopted onto the
  answer; truncated-at-end and single-sequence inputs honestly fall
  through to the statistical ranking.
- **Opt-in BOM-less UTF-16/32 heuristic**
  (`set_bomless_utf16_32(true)`): NUL-ratio plus residue-alignment
  classification, reported as `Method::Heuristic` below the BOM's
  0.99; off by default, survives resets, ignored in compat mode.
- **Byte-evidence tie-breaks** for the pairs the language models
  provably cannot separate (both charsets' order maps collapse the
  differing bytes into the same model class):
  - ISO-8859-15 vs ISO-8859-1: the five prose-rare differentiator
    bytes (the fraction positions ¼ ½ ¾ are deliberately *not*
    differentiators — corpus `no/iso-8859-1.txt` legitimately uses ¾),
  - windows-1252 vs the ISO Latin-1 family: C1-area typographic
    bytes (windows-1252-only by definition),
  - short Cyrillic samples: language-distinctive letters (ї є ґ і ў ќ
    ѓ …) promoting the right sibling language per charset.
- **Richer single-byte candidates**: Modern mode exposes the SBCS
  group's top entries (not just its winner), so the alternatives
  behind the answer are visible to callers and to the tie-breaks.
- **Calibrated confidence**: `Candidate::calibrated_confidence()`
  maps the raw ranking score to its measured empirical accuracy
  (piecewise-linear curve fit on 327 points: the labelled corpus at
  full length and 512 B plus fifteen independent samples;
  `src/calibration.rs` records the fit, `tests/calibration.rs`
  re-measures the population every run as the drift alarm). The
  measured short-input caveat is documented: at 64-byte truncations
  raw 0.99 answers are only ~30 % correct there, so the curve
  deliberately represents realistic feeding and the docs say so.
- `tests/modern.rs` — 22 Modern-mode integration tests, every rule
  justified by bytes present in a real corpus sample; the measured
  corpus delta is pinned: compat 152/156 top-1, Modern 153/156, the
  single changed answer the `es/iso-8859-15` tie-break fix.

### Changed (breaking, Rust API only)

- `Candidate` gained a `method: Method` field (struct-literal
  construction sites need updating; field *reads* are unaffected —
  the same kind of 0.x break as 0.2.0's typed `encoding`).

### Fixed

- Modern trackers now observe bytes fed after the compat pipeline's
  mid-stream shortcut (`done`): with chunked feeds the reference
  pipeline routinely stops early, and the whole-input validator
  previously missed the tail (found by the Modern chunk-stability
  test; compat behaviour is untouched — the observe is a no-op
  without Modern state).

### Compatibility (unchanged)

- The C ABI (`textdetect_*`, `uchardet_*`): symbol set, strings,
  SONAME and behaviour are byte-identical; the differential ABI suite
  re-run for this release: synthetic 6,141 + samples 33,957 +
  corpus 343,084 lines IDENTICAL against the pinned uchardet
  reference — zero differences.
- Detection behaviour, confidences, candidate ordering in compat
  mode: unchanged (the compat decision tree was extracted verbatim
  into `compat_data_end`; the golden parity and differential suites
  re-verified).
- Known corpus misdetections: unchanged in compat mode (152/156);
  Modern mode fixes `es/iso-8859-15` (documented tie-break) and
  honestly preserves the rest.

## [0.2.0] — 2026-12-23

Phase 1 of the mastery roadmap
([`docs/roadmap-strongest.md`](docs/roadmap-strongest.md)): the typed
encoding registry.

### Added

- `Encoding`: a first-party, dependency-free typed enum of the 50
  encodings the detector can report, with
  - `name()` — the exact iconv-compatible compat string the stringly
    typed API returned (quirks preserved: `UHC`, `BIG5`, `SHIFT_JIS`,
    endianness-less `UTF-16`/`UTF-32`),
  - `canonical_name()` — the WHATWG-preferred (or IANA-preferred)
    spelling,
  - `labels()` and `for_label(label)` — WHATWG-style label (alias)
    resolution following the WHATWG *get an encoding* algorithm
    (ASCII-whitespace trim + ASCII lower-casing), covering the WHATWG
    label list for shared encodings plus IANA/iconv aliases for the
    encodings the WHATWG registry does not carry,
  - `family()` (`Unicode`/`Mbcs`/`Sbcs`/`Escape`), `is_ascii_compatible()`,
    `from_name()` (exact compat-name lookup), `Display`, and
    `Encoding::ALL`.
- `Candidate::encoding_name()` — the one-line migration helper
  returning the compat name string.
- Label-data provenance entry in `THIRD-PARTY-NOTICES.md` (WHATWG
  Encoding Standard label list, IANA charset registry, iconv alias
  data — factual data; no third-party code).
- Binary-size baseline and `no_std` readiness audit in
  `docs/benchmarks.md` / `docs/roadmap.md` (Phase 0 of the mastery
  roadmap, recorded 2026-12).

### Changed (breaking, Rust API only)

- `Candidate::encoding` changed from `&'static str` to `Encoding`.
- `detect_encoding` returns `Option<Encoding>` instead of
  `Option<&'static str>`.

**Migration** (0.1 → 0.2): string comparisons
`candidates[0].encoding == "UTF-8"` become typed comparisons
`candidates[0].encoding == Encoding::Utf8`, or
`candidates[0].encoding_name() == "UTF-8"` /
`candidates[0].encoding.name()` when a string is required. Every
compat string is unchanged — `encoding.name()` is character-for-
character the string the 0.1 API returned, so stringly-typed data
(oracle goldens, C ABI output, CLI output) is unaffected.

### Compatibility (unchanged)

- The C ABI (`textdetect_*`, `uchardet_*`): symbol set, strings,
  SONAME and behaviour are byte-identical (the FFI layer prints
  `Encoding::name()`, the same strings as before); the differential
  golden suite passes unchanged.
- Detection behaviour, confidences, candidate ordering: unchanged
  (compat mode is untouched; the registry is a result-type change,
  not an engine change).

## [0.1.0] — 2026-12-22

Initial public layout of the repository: the full detection engine
(Unicode, CJK multi-byte, 35 single-byte charsets, escape encodings)
with per-candidate confidences, language identification and weighting,
incremental and `io::Read` streaming detection, the `textdetect_*` C
API, the drop-in `uchardet_*` compatibility library, CMake and
pkg-config packaging, the 158-file corpus, accuracy/incremental/
property/regression suites and the bit-exact golden parity suite
against the pinned uchardet reference.
