# Roadmap

The strategic programme of record — the inspection of the mature
reference libraries (uchardet, chardetng, encoding_rs), the target
architecture and the phased work plan toward EncodeDetect 1.0 — is
[`roadmap-strongest.md`](roadmap-strongest.md). This file tracks the
near-term engineering backlog and the decisions made along the way.

Prioritized by user value and measurable benefit. Compatibility (the
`uchardet_*` interface and the bit-exact suites that protect it) is a
constraint on all of this work, not a goal in itself — changes that
would alter pinned behaviour go behind explicit opt-in modes.

## Performance

### Single-byte group throughput (highest value)

The 122-prober scan bounds every single-byte and CJK-adjacent
workload at 1–5 MB/s (`docs/benchmarks.md`). The information-theoretic
waste: most probers are dead on arrival for any given input — a
Cyrillic text is illegal in the Thai and Georgian models after a few
bytes — but the group still runs every active prober over every
filtered byte.

Idea worth prototyping: a **byte-legality pre-filter**. For each
charset, precompute which of the 256 byte values can occur in legal
text; a prober whose charset forbids a seen byte can be retired
without scoring. This must not change reported confidences for
probers that stay active, so it can only *remove* provably-NotMe
probers earlier than the confidence threshold would. If the early
retirement provably cannot change any reported candidate (only
confidences of already-losing probers), it may land inside the
compatibility contract; otherwise it becomes a fast mode. Measure
with the committed benchmark suite; verify with the differential
suite.

**Measured (2026-12) and rejected.** The premise overstates the
waste: a prober whose charset forbids a seen byte already breaks at
that byte — the ILL exit in the model prober's scan loop — and is
deactivated immediately, so legality pre-filtering can only save the
short prefix each dying prober scans before its first illegal byte.
Instrumenting the group over the corpus (five representative
workloads) counted dying-prefix scans at 0.09%–1.4% of total
prober-byte scans (e.g. ru/koi8-r: 489 of 35,657; de/windows-1252:
6 of 6,496). The cost is the ~112–118 **surviving** probers —
charsets whose legality domains cover the input (the Latin, Cyrillic
and Baltic families all define 0xA0–0xFF) — which legality cannot
retire at any point. No worthwhile speedup is available here; the
next real step would be survivor-scan cost (batched order lookups,
smarter layout), which is pinned bit-exact by the differential suite.
Kept on record so the idea is not re-litigated.

**Landed as Phase 6's first instalment (2026-12-24, v0.7.0)** — but the
measurement that decided *where* the survivor-scan cost actually is
came first: instrumenting the pipeline showed the single-byte
workloads' dominant cost was **not** the 122-prober scan (4% of a
windows-1252 detection) but the UTF-8 prober's language models — every
code point (including every ASCII byte) through up to 46 models, each
a binary search. The instalment: const-evaluated ASCII order tables
for every `LanguageModel` (compile-time data, zero construction cost,
exact replication of the search — including its duplicate-key
landing, verified by a pinned 46-model test) plus the hoisted,
four-byte-batched single-byte scan. Measured: windows-1252 2.8×,
euc-kr 1.85×, shift-jis 1.5×, koi8-r 1.24×, honest 0.88–0.96×
residuals on two corrupted-UTF-8-adjacent workloads
(`docs/benchmarks.md`); bit-exact (differential ABI re-run green —
375,931 lines identical; bake-off baseline check green). Remaining
Phase 6 rows: allocation-free finish and the `no_std` internals
swap.

### Detector creation cost

237 ns vs the reference's 64 ns (both sub-microsecond; low priority).
If it ever matters: pre-size the group probers or pool detectors.

### SIMD classification

The input classification already skips 8 bytes at a time with 64-bit
words (portable, safe Rust). Wider lanes would only matter for
inputs that are pure ASCII for megabytes — measured at ~13 GB/s
already. Not worth it until a real workload asks.

## Detection quality

### BOM-less UTF-16/UTF-32

~~Currently BOM-less UTF-16 legitimately detects as UTF-8 (family
behaviour, documented). A separately-enabled heuristic (null-byte
ratio + byte-pair parity) could offer it as an extra candidate
without touching the default path.~~ — **done (2026-12-23, v0.3.0,
Modern mode)**: `Detector::modern()` +
`set_bomless_utf16_32(true)`; NUL-ratio + residue-alignment
classification, `Method::Heuristic` provenance, confidence below the
BOM's 0.99 by construction, off by default and ignored in compat
mode.

Integration context (2026-12): the application's core crate
(`notepadrust/notepadrust`, `crates/core/src/encoding.rs` at the
develop head of that repository) carries its own NUL-parity heuristic
for exactly this disambiguation, applied only to input that failed
strict UTF-8 validation. A library-side opt-in here would let the
application drop that copy — which also argues for its confidence
semantics to be designed so a caller can keep distinguishing a
confident BOM hit from a heuristic guess. **That is the shipped
design**: the heuristic answer carries `Method::Heuristic` and a
sub-0.99 confidence, so the distinction survives the API boundary.

### Confidence calibration

~~Confidence is a ranking score, not a probability; users thresholding
at "0.9 means 90% sure" get wrong intuitions.~~ — **done
(2026-12-23, v0.3.0)**: `Candidate::calibrated_confidence()`
interpolates a committed monotone curve fit on 327 measured points
(corpus full + 512 B + fifteen independent samples;
`src/calibration.rs` records the fit and its honest limits,
`tests/calibration.rs` re-measures the same deterministic population
every run — the drift alarm). Compat-mode raw confidences are
unchanged and documented as such. The measured short-input caveat is
recorded: at 64-byte truncations raw 0.99 answers are only ~30 %
correct (a different regime, deliberately not fitted; Phase 5's
size-bucketed bake-off publishes per-bucket calibration).

### Ambiguous-encoding disambiguation

The known confusions — ISO-8859-1 ↔ ISO-8859-15, windows-1252 vs
the ISO charsets, Hebrew logical/visual on short samples, short
Cyrillic across ru/uk/be — are genuine information limits at the
byte level. **Modern mode (v0.3.0) ships the byte-evidence
tie-breaks** where distinguishing bytes exist: measured corpus
delta 152 → 153 top-1 (`es/iso-8859-15` fixed; exactly one changed
answer, pinned in `tests/modern.rs`). The honest residuals:

- `da/iso-8859-1` (detects as -15): no differentiator bytes in the
  sample — nothing to act on; genuinely indistinguishable.
- `he/iso-8859-8` (detects as WINDOWS-1255): the ISO-8859-8 entry is
  *rejected* by the statistical core on this sample, so no tie-break
  can promote it without breaking the "never promote what the core
  rejected" invariant; revisiting belongs to Phase 4/5 (better
  models, then the bake-off).
- `zh/gb18030` (detects as WINDOWS-1251): short, statistically
  ambiguous sample.
- Fraction bytes (¼ ½ ¾) are deliberately not ISO-8859-15
  differentiators — corpus `no/iso-8859-1.txt` uses ¾ legitimately
  (this is why the first tie-break cut regressed it before the
  differentiator set was corrected; the regression is now a pinned
  test).

## API and integration

- ~~Typed encoding registry (Phase 1 of the strategic roadmap)~~ —
  **done (2026-12-23, v0.2.0)**: `Encoding`/`Family` (50 values,
  `name()` = the exact compat strings), `for_label` WHATWG-style
  label resolution (~220 labels, WHATWG + IANA + iconv factual data,
  provenance in `THIRD-PARTY-NOTICES.md`), `Candidate::encoding` is
  typed and `detect_encoding` returns `Encoding` (documented 0.x
  breaking change; migration in `CHANGELOG.md`). C ABI and compat
  behaviour byte-identical (differential suite green).
- ~~`io::Read` adapter for streaming detection~~ — **done (2026-12)**:
  `detect_reader` (one-shot over any `Read`) and the `DetectingReader`
  adapter (detect the bytes read through it) landed in
  `crates/encode-detect/src/stream.rs`; Rust-side only, the C ABI is
  unchanged.
- ~~Hints and policy (Phase 3 of the strategic roadmap: region/TLD
  priors, allow/deny encoding sets, UTF-8 and ISO-2022-JP policies)~~ —
  **done (2026-12-23, v0.4.0)**: `Detector::modern_with_hints(&Hints)`
  with the reference-exact language-weight machinery reused, a
  first-party 20-region taxonomy + ccTLD→region table (provenance in
  `THIRD-PARTY-NOTICES.md` §6), prober-construction-level filter
  enforcement (denied encodings never run — instrumented tests), the
  answer-level mask guarantee, `Utf8Policy::Deny` legacy sniffing and
  `Iso2022JpPolicy::Deny`; CLI `--tld`/`--allow`/`--deny`. Measured
  effects pinned in `tests/hints.rs` (25 tests). Compat mode takes no
  hints; the differential ABI suite re-run green at 0.4.0. The C-ABI
  surface for hints is deferred to the Phase 7 `textdetect2_*`
  design, per the strategic roadmap's ABI-v2 sketch.
- ~~Breadth (Phase 4 of the strategic roadmap: the first-party model
  pipeline, KOI8-U/mac-roman/windows-874/ISO-8859-14, eight new
  language models)~~ — **done (2026-12-23, v0.5.0)**: the committed
  first-party pipeline `tools/fetch-corpus.py` → `tools/gen-lang-model.py`
  builds every new table from licence-clean Wikipedia text (CC-BY-SA,
  attribution recorded in `tools/corpus-src/SOURCES.json`; provenance in
  `THIRD-PARTY-NOTICES.md` §7; no upstream matrix read or reproduced).
  Four new charsets (54 reportable encodings in the typed registry) and
  eight new Unicode language models ship in Modern mode; compat gains
  them behind the opt-in `full-breadth` feature (a documented deviation,
  `docs/compatibility.md`) while default builds stay bit-exact (the
  differential ABI suite green on the default build). The models
  calibrate to each reference family's measured native level, so ties
  on byte-compatible text resolve by the reference's prober order and
  the new models win exactly where the reference models score lower or
  reject (TIS-620/ISO-8859-11/UTF-8 corpora unchanged; koi8-u,
  mac-roman and the cp874-punctuation sample flip to the new answers).
  14 corpus files + `tests/breadth.rs` (13 tests) pin the gates;
  honest limits documented: plain-Thai-byte streams without cp874
  punctuation stay TIS-620 (the family tie), and Armenian UTF-8
  answers BIG5 in compat (a reference-family quirk Modern mode's
  validation fixes).
- ~~The accuracy bake-off (Phase 5 of the strategic roadmap: the
  shared-corpus bake-off vs uchardet and chardetng)~~ — **done
  (2026-12-24, v0.6.0)**: `tools/detect-bench/` (the versioned
  474-file `manifest-v1.json` — the corpus plus 265 safe
  size-bucket truncations, 24 markup wrappers, 13 authored samples,
  per-file SHA-256 and documented accept sets; the satellite driver;
  the pinned out-of-tree oracles; `bench.py` scoring top-1/top-3 per
  family and bucket with confusions and latency). Results published
  in `docs/accuracy.md`: compat == uchardet answer-for-answer
  (85.2% each — the bit-exact contract at the accuracy level),
  modern 89.7% / 94.3% top-1 / top-3, best on every family and
  bucket; on chardetng's coverage subset 92.8% vs 88.3% (chardetng
  overall 55.3%: 184 of 474 files beyond what it can name). The CI
  gate (`.github/workflows/accuracy.yml`) enforces the committed
  `baseline-v1.json`: compat answers identical, no accuracy
  aggregate regression, manifest hash pinned (re-baselining is a
  deliberate reviewed act).
- ~~Phase-6 performance program, instalment 2 (allocation-free finish,
  no_std-ready internals)~~ — **done (2026-12-24, v0.8.0)**: the
  candidate pipeline's `Vec`s became lazily boxed 64-slot fixed
  buffers (capacity = the static model-table arithmetic; corpus maxima
  pinned at compat 37/43, modern 51), the Modern tie-break tables
  collect into stack arrays, the single-byte modern ranking is
  top-K-by-insertion (no driftsort scratch), and `enter_high_byte`
  retains the escape prober — the steady state is allocation-free
  end-to-end, pinned by the single-test counting-allocator suite in
  `encode-detect-ffi/tests/` (one test per binary: the global counter
  must see exactly the engine). The `HashMap<String, f32>` language
  weights became the fixed 49-slot store over the engine's static
  language table (`src/weights.rs`) — the core's last
  `std::collections` use; the remaining `no_std` surface is the
  `io`-adapter gating, which is Phase 7's `std` feature. Throughput
  unchanged within noise (documented honestly in
  `docs/benchmarks.md`); bit-exactness held (differential oracle
  IDENTICAL, bake-off baseline green).
- ~~Phase 7 of the strategic roadmap (platform and native reach)~~ —
  **done (2026-12-25, v0.9.0)**: the engine builds `#![no_std]` over
  `core` + `alloc` (`std` feature carries only the `io::Read`
  adapters and the CLI; the audit's `stream.rs` gate and the binary
  `required-features` landed exactly as planned), CI runs the full
  engine suite in the no-default-features configuration and
  cross-compiles `wasm32-unknown-unknown` per push; the WASM story is
  the committed zero-dependency example `examples/wasm` (own bump
  allocator, host tests, JS side). The native ABI v2 is live and
  frozen: seven additive `textdetect2_*` symbols — abi-version,
  id-space lookups both directions, and the one-shot
  `textdetect2_detect` with Modern-mode flags — over the stable,
  append-only `EncodingId` space; the SONAME policy decided (stays
  `.so.0` while purely additive), C and C++ v2 consumers in both
  native pipelines, and the full contract documented in
  `docs/compatibility.md` + `docs/integration.md`. Compat untouched:
  differential oracle IDENTICAL, bake-off baseline green.
- ~~Phase 9 of the strategic roadmap (the release-discipline
  finish, EncodeDetect 1.0)~~ — **done (2026-12-25, v1.0.0)**: the
  deterministic fuzz/soak harness `tools/fuzz` (zero-dependency,
  seeded, replayable; 510k campaign cycles across three seeds, zero
  violations, every raised finding settled by an oracle ruling
  against the pinned reference first — the six rulings: five
  documentation over-claims fixed, one soak-probe shape), the
  200k-cycle C-ABI soak (`c-tests/soak.c` via `ci/soak-abi.sh`,
  wired into the Native-ABI workflow), the coverage measurement as a
  committed script (`tools/coverage.sh`: 96.1% of the engine core),
  the API stability audit committed in `docs/compatibility.md`
  (`missing_docs`/`unreachable_pub` clean, MSRV 1.88, final feature
  flags, `#[must_use]` hardening), README claims re-based on the
  measured numbers, the CHANGELOG 1.0.0 entry, and the `v1.0.0` tag
  through `scripts/package-release.sh` after a fully green gate run.
- ~~Phase 8 of the strategic roadmap (the encoding_rs interop
  bridge)~~ — **done (2026-12-25, v0.10.0)**:
  `crates/encode-detect-encoding-rs`, an optional non-default
  workspace member (default builds link no third-party code; the
  engine's zero-dependency invariant untouched). The typed answers
  convert to the WHATWG encodings — `Some` for the shared subset,
  explicit `None` for the engine's extras (EUC-TW, Johab, VISCII,
  the IBM DOS pages, Georgian, endianness-unspecified UTF-16/32, the
  legacy escape suites) — via the `EncodingRsExt` extension trait and
  the `to_encoding_rs` free function (the roadmap's literal
  `impl From<Encoding> for &'static encoding_rs::Encoding` is barred
  by coherence — a foreign trait with a trait-object return type —
  so the total conversion ships as those); `decode`/`decode_with`
  delegate conversion to reviewed, pinned `encoding_rs` =0.8.44
  (WHATWG semantics), and `from_encoding_rs` maps their encodings
  back to the registry's canonical owners. The mapping is
  exhaustively pinned to the registry (no wildcard), the example
  workflow is a committed example + doctests, the bridge builds
  `no_std` and wasm32, CI covers both configurations, and the
  dependency review is recorded in `THIRD-PARTY-NOTICES.md` §9.
  The engine, FFI crates and C ABI are untouched: differential
  oracle IDENTICAL, bake-off baseline green.
- More language models / encodings as independently generated data
  (the data-table pipeline is generator-driven; new tables must come
  with provenance and licence review) — the Phase-4 set is done; the
  pipeline stands ready for further languages when corpora justify
  them.
- Optional parallel processing: not justified — detection is
  CPU-bound per stream and already early-exits; parallelism belongs
  to the caller (detectors are `Send`).

## `no_std` readiness audit (2026-12; input to Phase 7 of the
strategic roadmap)

Every `std::` / allocation surface in the engine crate
(`crates/encode-detect/src`), with the planned replacement. The core
detection modules (`sm.rs`, `chardist.rs`, `jpcntx.rs`,
`lang_detect.rs`, `latin1.rs`, `data/`) and all `Debug`/`PartialEq`
derives are already `core`-compatible (`mem::take` and
`slice::from_ref` are `core` too). The remainder:

| Use | Where | Plan |
| --- | --- | --- |
| `Vec` / `vec!` (group prober entries, activity bitsets, filter scratch, candidate lists, `detect()` return, code-point batches) | `sbcs.rs`, `mbcs.rs`, `esc.rs`, `universal.rs`, `prober.rs`, `lib.rs` | stays via `extern crate alloc` |
| `HashMap<String, f32>` + `String` (`Detector` language weights, `Hints` language weights) | `lib.rs`, `hints.rs` | replaced in Phase 6 by a fixed `(language-id, f32)` array bounded by the model set (also removes per-`weigh_language` allocation); `Hints` likewise becomes a fixed array (its other fields are already fixed-size data) |
| `stream.rs` (`detect_reader`, `DetectingReader`, `io::Read` doc links) | `lib.rs` re-export, `stream.rs` | behind a default-on `std` feature in Phase 7; the engine core builds without it |
| `DetectingReader`'s buffered `Read` plumbing | `stream.rs` | same as above |
| CLI binary (`src/bin/encode-detect.rs`: `env`, `fs`, `io`, `process`) | binary target | always std — binaries are not part of the library's `no_std` surface |

Net assessment: the engine is one Phase-6 swap (`HashMap` → fixed
array) plus one feature gate (`stream.rs`) away from `#![no_std]` +
`extern crate alloc`; nothing else in the detection core touches
`std`. — **Landed (v0.9.0)**: both steps executed as audited; the
engine crate is `#![no_std]` under `default-features = false`, and
this audit's table is now history.

## Non-goals

- Breaking the 12-symbol compatibility interface.
- Changing pinned behaviour outside explicitly opt-in modes.
- Dependencies in the engine crate.
