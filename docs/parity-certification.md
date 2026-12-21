# TextDetect Parity Certification

**Independent verification and replacement certification for
`notepad-plus-plus-plus-plus/TextDetect` against upstream uchardet.**

This document records an adversarial, evidence-based verification pass
performed 2026-12-21. Every number below was produced by an actual
command run during the pass; nothing is carried over from earlier reports
without being re-established. The verification tooling (differential
driver, fuzzers, table verifiers, oracle harnesses) lives outside the
repository next to the pinned upstream reference checkout; §18 records
how to rebuild all of it.

## Verdict

**CERTIFIED — FUNCTIONALLY COMPLETE WITH DOCUMENTED DIFFERENCES.**

All upstream functionality is implemented and verified. Everywhere
upstream behaviour is defined and deterministic, differential testing
found **bit-exact agreement** (exact IEEE-754 f32 confidence bits,
candidate lists, ordering, languages) on every one of **13,480**
differential cases (26,960 detector executions). The remaining
differences are (1) the intentional handling of an upstream
memory-safety defect whose regime has *no defined* upstream behaviour to
match, and (2) the absence of a C ABI (the crate is a Rust API). No
unexplained behavioural difference remains. Details and exact counts
below.

---

## 1. Commits under test

- **TextDetect:** `4522d8dd31fc3bfee5e46e5ebd7ae73e3eaadc62` (branch
  `develop`; the certification document itself is committed on top and
  adds no code).
- **Upstream uchardet:** `06029ec3340cdf6bf9a6a537dafb3f39eda0560e`
  (`v0.0.8-104-g06029ec`, 2025-08-08). Full-history clone (389 commits,
  not shallow); verified equal to `origin/master` at verification time.
  The checkout is a build-time oracle only — never a dependency of, nor
  committed to, TextDetect.
- Baseline at the start of this pass: `09cbb78` (the previously reported
  implementation), working tree clean.

## 2. Complete component inventory (independently established)

Every count below was re-derived by reading the pinned upstream sources,
not taken from prior documentation.

| Component | Upstream | TextDetect | Status |
| --- | --- | --- | --- |
| MBCS group prober slots | 8 (UTF-8, SJIS, EUC-JP, GB18030, EUCKR→reports `UHC`, Big5, EUC-TW, Johab) | 8, same order | Fully ported and verified |
| Coding state machines in use | 7 MBCS + 4 escape = 11 exported (a 12th, `GB2312SMModel`, is upstream dead code) | 11 (dead one excluded, as upstream effectively does) | Fully ported and verified |
| SBCS group entries | 122 (121 single-byte probers + 1 Hebrew prober) | 122, same order | Fully ported and verified |
| Sequence models | 120 defined, 119 used (`Iso_8859_8HebrewModel` unused) | 120 carried, incl. the unused one | Fully ported and verified |
| Unicode language models | 38 (+1 CJK detector = 39 language slots on the UTF-8 path) | 38 + CJK, same detector order | Fully ported and verified |
| Frequency tables | 5 (JIS 4368, EUCKR 2352, EUCTW 5376, GB2312 3760, Johab 11172) + 3 Johab composition tables | all present | Fully ported and verified |
| Hiragana context table | 83×83 | 83×83 | Fully ported and verified |
| Hebrew logical/visual analysis | final-letter scores, ±5 threshold, ±0.01 model distance, IBM862 pair reports `IBM862` directly | same | Fully ported and verified |
| Latin-1 prober | compiled but disabled (upstream comment) | ported, disabled | Parity by construction |
| Public API functions | 12 C functions (1 deprecated) | equivalent Rust API (see §13) | Functionally equivalent; no C ABI |
| Encoding names emitted | 35 SBCS + UTF-8/16/32, ASCII, ISO-8859-1, SHIFT_JIS, EUC-JP, GB18030, UHC, BIG5, EUC-TW, Johab, HZ-GB-2312, ISO-2022-CN/JP/KR | identical strings | Verified (names test + goldens) |
| `keepEnglishLetter` flags | 80 true / 40 false across the 120 models (ignored by the group filter) | 80/40, carried | Verified |

## 3. Generated model verification

A purpose-built verifier (`ced_verify_all_tables.py`) parsed **the
upstream sources directly** (not the previous C++ dump) and compared
every generated Rust table value-for-value:

- **357 table checks, 348,744 individual values — all match.**
- 120/120 sequence models: char-to-order map (256 values each),
  precedence matrix (freq²each), freq count, typical ratio, charset
  name, language name, keep flag.
- 38/38 language models: code-point order pairs, precedence matrix,
  freq/very-freq counts and ratios, low-freq order and ratio, table
  size.
- 5/5 frequency tables + 3/3 Johab composition tables (hex literals
  resolved).
- 11/11 SM models: class table (256, unpacked from `PCK4BITS`),
  state table, char-length table, class factor, name.
- The dump-tool comparison from the previous session was also re-run
  against a freshly built dump from the pinned revision: identical.

## 4. Corpus comparison (full candidate lists, exact bits)

The 158 committed corpus files were first verified **byte-identical** to
the pinned upstream `test/` directory (`cmp` over all 158 files: 0
differences). Each file was then run through both implementations via
the exact-bit harness at **16 chunk schedules** (whole file, 1, 2, 3, 5,
7, 16, 64, 100, 333, 1024, 4096, 65536, an irregular pattern, an
alternating 1024/1 pattern, and a per-file seeded random pattern):

- **Corpus files checked: 158/158.**
- **Chunk-schedule comparisons: 2528/2528 exact matches** (candidate
  count, ordering, encodings, languages, and confidence compared as raw
  f32 bit patterns — not the six-decimal `%f` rounding of the CLI).
- The committed goldens (`tests/goldens_data.rs`) were re-verified
  transitively: `tests/parity.rs` (goldens == TextDetect, 158/158) plus
  the live-oracle corpus run (TextDetect == oracle) together establish
  goldens == oracle for every file.

## 5. Candidate-level differential results (beyond the corpus)

**Adversarial suite — 3,433 cases:**

- Input-size boundaries (0, 1, 2, 3, 5 bytes; 1023/1024/1025 ASCII and
  code-point boundaries; 70 KB inputs), byte patterns (pure ASCII,
  high-byte, 256-byte cycle, repeated/alternating, invalid UTF-8,
  overlong forms, surrogates, out-of-range code points, truncated
  multibyte, bad continuations, mixed encodings, full and partial BOMs,
  complete and incomplete escape sequences), encoding coverage (every
  corpus file also fed ×8-repeated at 5 schedules), language coverage
  (per-language UTF-8 samples, CJK ko/zh/ja/mixed, ambiguous
  short samples), each at 5 schedules plus 1–11 cut-point schedules.
- **Exact matches: 3361. Upstream-UB regime (see §10): 72.
  Unexplained mismatches: 0.**

**Lifecycle suite — 19 cases:** repeated `data_end`, feeding after
end-of-data, reset + reuse, BOM-shortcut + reset, empty feeds
interleaved, reuse after malformed input, language weighting before/
between/after end, default-only weighting, reweighting across reset,
unknown-language weights, end-without-data, mid-stream reports, escape
then high-byte transitions, BOM first-chunk quirks. **19/19 exact.**

**Differential fuzzing — 7,500 cases** (deterministic seeds 1–500,
1000–2999, 50000–52999, 200000–201999; 14 structured input classes ×
random chunk schedules × random lifecycle operations):

- **7,500/7,500 exact matches after fixes.**
- Fuzzing **found one real defect** (seed 50286: a deactivated
  single-byte prober's frozen confidence leaked through the index-0
  fallback — see §11), which was fixed and pinned by a regression test
  before the final clean runs recorded here.

**Totals: 13,480 differential cases, 26,960 detector executions,
13,408 exact matches, 72 upstream-UB classifications, 0 unexplained
differences.**

## 6. Chunking equivalence

Chunk schedules compared (all above suites combined): whole-file, 1, 2,
3, 4, 5, 7, 16, 64, 97, 100, 333, 700, 1024, 1025, 2048, 4096, 65536,
irregular ([5,1,17,3,64,7,128,2,33,9]), alternating (1024/1),
alternating big/small, seeded-random sizes (1–300), and every cut point
1–11 on adversarial inputs. The ASCII/ISO-8859-1 family decision is
chunk-independent everywhere (upstream bug 101204 semantics), and every
other observable is schedule-dependent **identically on both sides** —
including the SBCS filter statistics and the MBCS segment/tail split,
which legitimately vary with chunking.

## 7. Reproduced upstream quirks (parity, not fixes)

- The MBCS sub-segment loop's **re-feed quirk** (loop-invariant
  `aBuf + start`): the first min(1024, remaining) bytes of a >1024-byte
  segment are re-processed and re-counted; bytes past 1024 are never
  seen. Pinned bit-exact by
  `tests/parity_exact.rs::utf8_segment_refeed_quirk_is_reproduced`.
- SM probers and Big5 receive whole segments in single calls.
- The 39-duplicate candidate generation for non-Unicode MBCS probers,
  collapsed by the collector dedup.
- BOM only on the first non-empty chunk and only if ≥3 bytes (≥4 for
  UTF-32 forms); a 1–2-byte first chunk permanently disables BOM
  detection.
- UTF-16/UTF-32 results without endianness; `UHC` (not EUC-KR);
  iconv-style uppercase names; Big5 `0xA3` reserved-range quirk.
- The five known-broken upstream tests (`ja:utf-16le`, `ja:utf-16be`,
  `es:iso-8859-15`, `da:iso-8859-1`, `he:iso-8859-8`) reproduce
  upstream's actual outputs, and the `zh/gb18030` sample's
  WINDOWS-1251/mk misdetection is reproduced with GB18030/zh retained
  in the list.
- Mixed-precision arithmetic (f64-then-narrow for Big5 and CJK-ja
  confidences and the language detectors' `fabs` factors; f32
  elsewhere), the UTF-8 accumulator surviving invalid sequences, the
  0/0→NaN path, 0.01 confidence floors, stale weighed-candidate list
  after reset, and weights surviving reset.

## 8. Adversarial/boundary summary

Adversarial cases executed: **3,433** (plus 7,500 fuzz cases). Every
failure encountered during development was reduced to a minimal
reproducer, root-caused against the upstream source, fixed, and pinned
(see §11). The final state has zero unexplained differences.

## 9. Fuzzing and property results

- Differential fuzz executions: **7,500** (deterministic seeds; scripts
  include random feeds/schedules/lifecycle ops). Post-fix result: 0
  mismatches, 0 upstream-UB hits in the fuzz classes.
- In-crate property tests (`tests/properties.rs`, seeded xorshift, no
  dependencies), passing in debug and release: no panics over 300
  arbitrary inputs × 4 schedules (including 20,000 one-byte high-byte
  feeds and 50,000 empty feeds — no infinite loops); bit-identical
  determinism for identical input+schedule; `reset()` restores
  fresh-detector state exactly; 24 interleaved instances produce
  byte-identical results to isolated runs; 8 threads running detectors
  concurrently produce isolated-identical results; ASCII-family
  decision chunk-invariance.
- Memory safety: `#![forbid(unsafe_code)]`, zero `unsafe` blocks, zero
  runtime dependencies. No out-of-bounds access is possible by
  construction; the one upstream overflow class is handled safely
  (§10).

## 10. Upstream memory-safety defect (the intentional divergence)

**Upstream heap-buffer-overflow WRITE**, independently reproduced and
confirmed during this pass:

- Location: `nsUTF8Prober.cpp:83` (write) via `nsMBCSGroupProber.cpp`
  tail path (`if (keepNext)` block, lines 376–414).
- Trigger: a `handle_data` call ending inside a high-byte run while
  more than 1024 code points are pending, such that pending + tail
  length > 1024 — e.g. one continuous >1024-code-point run fed in a
  single call, or ≥1023 isolated ASCII code points followed by a
  4-code-point run.
- Confirmation: ASan build of the pinned upstream reports
  `heap-buffer-overflow WRITE of size 4`; the uninstrumented oracle
  **segfaults (SIGSEGV)** on larger cases and hits
  `double free or corruption` (glibc abort) on others. Upstream
  behaviour in this regime is undefined — there is no defined output to
  be compatible with.
- Boundaries measured: pending + tail ≤ 1024 code points → upstream is
  well-defined and TextDetect matches it **bit-for-bit** (verified at
  1020/1022/1023/1024/1025/1026 code points — the last two already
  writing past the buffer upstream, non-crashing by heap layout luck,
  still matching); ≥1030 → upstream crashes.
- TextDetect: single-call tail with a pre-flush; well-defined candidates,
  chunk-stable within the regime (pinned by
  `tests/parity_exact.rs::upstream_overflow_regime_stays_well_defined`).
- Differential cases classified into this regime: **72** (adversarial
  suite; e.g. whole-file feeds of 1100/2048/5000-code-point runs, the
  70 KB single-space-separated text, 1023-ASCII+4-code-point inputs).

This is a safety improvement, not a parity defect; it is the **only**
behavioural divergence class.

## 11. Confirmed TextDetect defects found by this verification (all fixed)

1. **SBCS group confidence after the FoundIt shortcut** — `candidate()`
   reported the winning prober's raw confidence instead of the
   group-level 0.99. Invisible to the corpus (no corpus file crosses the
   1024-sequence shortcut). Found by the adversarial suite (×8 corpus
   files at 1-byte feeding).
2. **SBCS dead-prober frozen confidence leak** — when every active
   prober sits at 0.0, the index-0 fallback (which upstream uses only to
   name the charset) leaked the deactivated prober 0's frozen ~0.75
   confidence as the candidate. Found by differential fuzz seed 50286.
3. **CJK Japanese confidence precision** — computed all-f32; upstream
   computes `hanzi/2.0` in f64 and narrows once. Several-ULP divergence
   on hanzi-heavy text (e.g. `0x3f6207c5` vs the correct `0x3f624925`).
4. **Big5 confidence precision** — same f64-then-narrow issue
   (upstream's `0.5`/`2.0` double literals).
5. **BIG5 candidate ordering** — emitted after EUC-TW/Johab instead of
   upstream slot 5 (between EUCKR and EUC-TW); equal-confidence ties
   could order differently.
6. **MBCS segment feeding shape** — SM probers were sub-chunked at 1024
   (upstream: one call per segment), the UTF-8 sub-segment loop fed
   successive chunks instead of re-feeding the segment head (missing the
   upstream re-feed quirk), and the tail path reused segment logic
   instead of upstream's single call.

Confirmed Rust defects: **6** (all fixed, each with a pinned regression
test in `tests/parity_exact.rs` or the fixed code path; the full
differential suite was re-run clean after the final change). The CLI
additionally gained upstream's multi-file `file: ` prefix, `-w/--weight`
(all argument forms), `-v/--version` and `--` handling.

## 12. Remaining parity gaps

**None known.** After the fixes above, 13,408/13,408 non-UB differential
cases match bit-exactly. The 72 UB-regime cases cannot have a parity
target (upstream undefined). BOM-less UTF-16/32 detection is not
attempted — matching upstream, which also does not detect it (its own
known-broken tests).

## 13. API compatibility assessment

- The Rust API exposes the full functional surface of upstream's 12 C
  functions: `handle_data` (zero-length no-op), `data_end`, `reset`
  (weights persist), `n_candidates`, `encoding(i)`, `language(i)`,
  `confidence(i)`, `charset()` (deprecated equivalent), plus the one-shot
  `detect()`. `uchardet_new`/`uchardet_delete` map to construction/Drop.
- Candidate ordering, confidence reporting thresholds (0.3 candidate /
  0.20 reporting), language weighting and default weighting (including
  the upstream quirk that a default-only weight does not activate the
  weighed list) behave identically — verified in the lifecycle suite.
- Ownership/lifetimes: `&'static str` encodings/languages; no global
  state; instances are independent values usable concurrently
  (thread test). Large input: bounded, input-independent memory.
- **There is no C ABI** *(accurate for the certified engine commit
  `4522d8d`; superseded — see the addendum below)*. A C consumer would
  need a separate FFI layer. For a Rust consumer the engine is a
  drop-in functional replacement.
- External consumption verified: an out-of-tree crate
  (`rust-harness`) drives the complete lifecycle through the **public
  API only** (it is the differential twin used for every result above).

## 14. Platform and build results

- Linux (this verification environment, x86-64): `cargo fmt --all --
  --check` clean; `cargo clippy --workspace --all-targets
  --all-features -- -D warnings` clean; `cargo test --workspace
  --all-targets` — 55 tests green (20 unit, 2 golden-parity, 7
  exact-bit parity, 7 property, 18 regression, 1 doctest) in debug and
  release; `cargo build --workspace --release` clean; `cargo doc
  --no-deps` clean.
- Windows: exercised via the repository CI (GitHub Actions,
  `ubuntu-latest` + `windows-latest` matrix: fmt, clippy, tests,
  release build). No platform-specific code exists in the crate (pure
  Rust, no OS calls in the library; the CLI uses only std).
- MSRV: declared `rust-version = "1.88"` — **verified**: 1.88.0 builds
  and passes all tests; 1.85.0 fails (let-chains), so 1.88 is the true
  floor. CI tracks stable.
- Dependencies: **zero** (runtime and dev). No network, no codegen, no
  environment assumptions at build or run time; the upstream C++
  implementation is not required in any form.

## 15. Performance comparison

Same machine, identical inputs, identical 64 KiB read schedule, release
builds both sides (upstream `g++ -O2`, Rust `cargo release`), 25 timed
runs each after warmup, tools alternated:

| input | size | uchardet ms | textdetect ms | ratio | textdetect MB/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| ascii | 495,000 B | 1.38 | 1.18 | 1.17x | 420.0 |
| utf8-cyrillic | 402,000 B | 1.35 | 0.89 | 1.52x | 452.5 |
| utf8-cjk | 324,000 B | 1.18 | 0.83 | 1.42x | 390.5 |
| utf8-latin-mix | 252,000 B | 3.71 | 2.78 | 1.33x | 90.6 |
| windows-1251 (legacy SBCS) | 114,000 B | 19.28 | 20.88 | 0.92x | 5.5 |
| gb18030 | 44,000 B | 14.87 | 16.31 | 0.91x | 2.7 |
| big5 | 5,440 B | 2.54 | 2.46 | 1.03x | 2.2 |
| mixed high bytes | 500,000 B | 26.26 | 26.45 | 0.99x | 18.9 |

Overall: **0.98x (statistical parity)**. TextDetect is 1.2–1.5x faster on
Unicode-dominant input and ~8–10% slower on inputs dominated by the
122-prober single-byte group and the GB18030 state machines. In-process
benchmarks (`BENCH=1 cargo bench`): ASCII ~850 MB/s; UTF-8 Cyrillic
~37 MB/s (38 language models); detector reuse saves ~26% versus
new+drop; byte-at-a-time feeding costs ~2.2x versus one-shot (8,600
`handle_data` calls). Memory: `size_of::<Detector>() = 1056` bytes;
peak RSS flat at ~2.8 MB regardless of input size (measured on a 748 KB
input) — no allocation growth with input.

## 16. Intentional divergences (complete list)

1. **Upstream overflow regime** (§10): where upstream's behaviour is
   undefined (heap write overflow → crash/corruption), TextDetect returns
   well-defined candidates. 72 differential cases fall in this regime;
   everywhere else is bit-exact.
2. **No C ABI** (§13): Rust API only; not a binary-compatible
   `libuchardet` replacement.
3. The CLI keeps `--chunk-size` as an extra flag (upstream always reads
   64 KiB blocks, which remains the default).

## 17. Unresolved issues

None blocking certification. Not part of this certificate: the pending
project-wide license decision (provenance documented in
`src/data/README.md`), the disabled Latin-1 prober (upstream parity),
and Notepad++++ application integration (out of scope for this
repository).

## 18. Reproducing the verification

Environment: pinned upstream checkout at `06029ec` (full clone of
`https://gitlab.freedesktop.org/uchardet/uchardet`); Rust stable
(1.100.1 during the pass); g++ with AddressSanitizer available.

1. Build the exact-bit oracle harness (line protocol: `f <hex>` feed,
   `e` end, `r` reset, `w <lang> <f32>`/`d <f32>` weights, `?` report
   `enc|lang|f32-bits`, `x` exit):
   `g++ -O2 -std=c++11 -I<upstream>/src -o oracle_exact oracle_exact.cpp
   <upstream>/src/*.cpp <upstream>/src/LangModels/*.cpp` (exclude
   `src/tools/`; rebuild the ASan twin with `-fsanitize=address -O1`).
2. Build the Rust twin: a crate depending on `textdetect` via path,
   implementing the same protocol through the public API
   (`work/ced/rust-harness` in the verification environment).
3. Run the drivers (Python 3, no deps): `ced_diff_driver.py corpus|adv|
   life`, `ced_fuzz_diff.py <n> <seed0>`, `ced_verify_all_tables.py`,
   `ced_perf.py`.
4. In-repo: `cargo fmt --all -- --check && cargo clippy --workspace
   --all-targets --all-features -- -D warnings && cargo test --workspace
   --all-targets && cargo build --workspace --release`.
5. MSRV: `rustup toolchain install 1.88.0 && cargo +1.88.0 test
   --workspace`.

Every count in this document comes from these commands run against
`4522d8d` (TextDetect) and `06029ec` (upstream).

---

## Addendum (post-certification): C ABI layer

This certification covers the **Rust API** of the detection engine at
commit `4522d8d` — the engine is unmodified since. A subsequent change
added a **C ABI layer** (`crates/ced-cabi`) exposing upstream uchardet's
twelve public symbols as a drop-in native `libuchardet` replacement.
That layer has its own, separate verification and documentation:

- Scope of this document: **Rust API parity** of the engine (all
  counts above refer to it). The engine still passes its full suite
  unchanged, including the goldens-based parity tests in CI.
- C ABI verification: **ABI-level differential** against the same
  pinned upstream revision (`06029ec`): 383,182 output lines
  (18,950 scenarios, 364,232 candidate-level observations — 158-file
  corpus, 33 encoding samples, 41 adversarial inputs at ~120
  chunking/weighting/lifecycle schedules each) byte-identical between
  the upstream shared library and TextDetect's shared library, on Linux
  and Windows CI; 29,681 C + 13 C++ consumer checks; exported-symbol
  set equality (exactly the 12 upstream symbols); CMake install +
  external consumer verification.
- Intentional, documented ABI-level divergences (defined null-pointer
  behaviour instead of upstream's undefined behaviour; full-length
  processing of >4 GiB inputs; panic containment) are listed in
  [`docs/c-abi.md`](c-abi.md) — none of them affect any input for
  which upstream behaviour is defined.
- Details, methodology and reproduction commands:
  [`docs/c-abi.md`](c-abi.md) and `ci/abi-linux.sh` /
  `ci/abi-windows.ps1`.


---

## Addendum (2026-12): TextDetect restructure re-verification

After the project was renamed to TextDetect and the native surface was
restructured (engine crate `textdetect`; shared FFI layer
`textdetect-ffi`; two native libraries `textdetect-capi`
(=`libtextdetect`, primary + compatibility symbols) and
`uchardet-compat` (=`libuchardet`, the 12 upstream symbols)), the full
verification battery was re-run against the same pinned upstream
revision:

- Rust suite: 82 tests (engine, FFI, both native wrappers), fmt and
  clippy clean; doc-tests for the redesigned public Rust API.
- ABI-level differential: **383,182 output lines byte-identical**
  (6,141 synthetic + 33,957 samples + 343,084 corpus) — the identical
  total as the original certification, reproduced with the
  restructured libraries.
- Consumers: 29,650 checks through the primary `textdetect_*` API +
  29,681 checks through the `uchardet_*` compatibility API + C++
  consumers for both.
- The engine's detection behaviour is unchanged by the restructure;
  the differential re-run is the evidence, not an assumption.

Reproduction: `bash ci/abi-linux.sh` (Linux) / `pwsh ci/abi-windows.ps1`
(Windows); both run in CI on every push to `develop`/`main`.
