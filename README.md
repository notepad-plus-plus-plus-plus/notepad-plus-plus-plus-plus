# Rust.CED

**A native Rust character encoding detector for Notepad++++ — a
behaviour-compatible replacement for
[uchardet](https://gitlab.freedesktop.org/uchardet/uchardet).**

Rust.CED (Character Encoding Detection) detects the character encoding of
byte streams: Unicode formats, ISO-2022 escape charsets, multi-byte CJK
encodings and 35 single-byte legacy charsets across 40+ languages, with
per-candidate confidence and language identification. It is a from-scratch
Rust port of upstream uchardet's detection engine — no upstream code is
linked or executed — and reproduces upstream's behaviour candidate for
candidate, including its quirks.

## Project overview

Notepad++++ needs encoding detection when opening files. The C++
reference implementation used by the editor ecosystem is uchardet, itself
a descendant of the Mozilla Universal Charset Detector. Rust.CED replaces
that dependency with a first-party Rust library:

- same inputs → same encodings, languages and confidences as upstream
  uchardet (differentially verified, see *Testing*),
- memory-safe by construction (`#![forbid(unsafe_code)]`, zero
  dependencies),
- incremental/streaming or one-shot detection, reusable detectors,
- no dependency on the C/C++ implementation at build or run time.

## Design goals

| Goal | Status |
| --- | --- |
| Native Rust implementation, independent runtime | Done — no FFI, no upstream code at runtime |
| Accurate charset detection | Done — full candidate-level parity with upstream over the corpus |
| Historical behaviour preservation | Done — regression tests map to upstream commits |
| Memory safety | Done — `unsafe` forbidden; upstream heap-overflow input handled safely (see *Divergences*) |
| Predictable performance | Done — no allocations on the hot path per fed byte beyond prober state; benchmarked |
| Maintainable architecture | Done — probers separated by responsibility, generated data isolated |
| Cross-platform | Done — pure Rust, no OS-specific code; CI on Linux and Windows |
| Encoding names compatible with upstream/iconv | Done — exact strings, verified |

## Feature parity checklist

Every item below was *discovered from the upstream source*, not assumed,
and is implemented and covered by tests unless stated otherwise.

- [x] UTF-8 detection (state machine, confidence curve 0.5ⁿ → 0.99, >256
      multibyte-char shortcut)
- [x] UTF-16 detection (BOM; reported without endianness, like upstream)
- [x] UTF-32 detection (BOM LE/BE)
- [x] BOM recognition (`EF BB BF`, `FE FF`, `FF FE`, `FF FE 00 00`,
      `00 00 FE FF`; first non-empty chunk must be ≥ 3 bytes — upstream
      quirk preserved)
- [x] ASCII handling ("ASCII" result at 0.99, decided at end-of-input)
- [x] NBSP-only exception ("ISO-8859-1" for ASCII + 0xA0)
- [x] Multibyte encoding detection: Shift-JIS, EUC-JP, GB18030, UHC
      (EUC-KR content), Big5 (2022 category-counter prober), EUC-TW, Johab
- [x] Single-byte encoding detection: 120 sequence models over 35
      charsets (windows-1250/1251/1252/1253/1255/1256/1257/1258,
      ISO-8859-1/2/3/4/5/6/7/8/9/10/11/13/15/16, KOI8-R, IBM852/855/862/
      865/866, MAC-CENTRALEUROPE, MAC-CYRILLIC, CP737, GEORGIAN-ACADEMY,
      GEORGIAN-PS, TIS-620, VISCII)
- [x] Language models: 38 Unicode language models on the UTF-8 path
      (ar be bg ca cs da de el en eo es et fi fr ga he hi hr hu it ka lt
      lv mk mt no pl pt ro ru sk sl sr sv th tr uk vi) + the CJK
      script-count detector (ko/zh/ja)
- [x] Character frequency analysis (JIS, EUCKR, GB2312, EUCTW tables;
      Johab via composition conversion)
- [x] Japanese context analysis (hiragana 2-char sequences, 83×83 table)
- [x] Confidence scoring (exact upstream formulas, f32/f64 mixed
      precision reproduced bit-for-bit)
- [x] Candidate list API (multiple `(encoding, language, confidence)`
      results, sorted, deduplicated upstream-style)
- [x] Language weighting (`weigh_language`, `set_default_weight`;
      survives reset, like upstream)
- [x] Incremental input processing (segmentation with 2-byte lookahead,
      ≤1024-entry code-point flushes)
- [x] End-of-input handling (`data_end`; ASCII/ISO-8859-1 decided here —
      upstream bug 101204 fix)
- [x] Reset functionality (full state reset; weights retained)
- [x] Invalid input handling (illegal code points reject single-byte
      probers; invalid bytes reject Big5; state machines degrade to
      error states)
- [x] Escape charset detection (HZ-GB-2312, ISO-2022-CN, ISO-2022-JP,
      ISO-2022-KR)
- [x] Hebrew logical/visual decision (final-letter analysis; WINDOWS-1255
      vs ISO-8859-8) and IBM-862 logical/visual
- [x] Historical regression cases (see below)
- [x] Latin-1 prober — **ported but disabled, exactly like upstream**
      (upstream commit d6c5c26; not part of the default pipeline)
- [x] Multiple independent detector instances (no shared state)
- [ ] BOM-less UTF-16/UTF-32 detection — not attempted, matching
      upstream: known-broken upstream tests `ja:utf-16le`, `ja:utf-16be`
      (Japanese BOM-less UTF-16 detects as UTF-8) are reproduced as-is
- [ ] windows-1252 vs ISO-8859-1 disambiguation on identical byte
      sequences — impossible by construction (no 0x80–0x9F bytes); both
      implementations leave this to callers
- [x] Zero-length `handle_data` calls (no-ops, upstream issue #10)

### Known upstream misdetections, reproduced faithfully

These inputs are marked known-broken in upstream's own test suite;
Rust.CED reports exactly what upstream reports (the mission is
replacement parity, not silent "improvement"):

- `da/iso-8859-1` → ISO-8859-15, `es/iso-8859-15` → ISO-8859-1,
  `he/iso-8859-8` → WINDOWS-1255, `ja/utf-16le` & `ja/utf-16be` → UTF-8.
- `zh/gb18030` sample: best candidate WINDOWS-1251/mk (0.914), GB18030/zh
  remains in the candidate list — identical to upstream.

## Historical compatibility checklist

Each row is an upstream commit whose behaviour is pinned by a regression
test in `crates/rust-ced/tests/regression.rs`:

| Upstream commit | Behaviour preserved |
| --- | --- |
| 256d195 | `charset()` never panics; empty string on no detection |
| 0289c2a | "ASCII" distinguished from failure |
| 4c8316f | ASCII + NBSP → ISO-8859-1 |
| e5234d6 | UTF-16/UTF-32 names carry no endianness |
| dc371f3/41f3b75/9d92570 | iconv-compatible uppercase names |
| 157de1d | EUC-KR content reported as `UHC` |
| 98bf4d7 (bug 101204) | chunk-size independence of the ASCII decision |
| 5ef6016 | illegal code points reject single-byte probers |
| 6c7f32a (issue #10) | zero-length feeds are no-ops |
| 2a16ab2 | escape prober reports language |
| 5cf3c64 | reset clears shortcut results |
| a7c5a16/b00c85a/bed459c | confidence curves (distribution 0.7 cap, UTF-8 0.5ⁿ) |
| 0974920/cec8817/0fe51d3 | IBM-862 Hebrew, new Big5 prober, CP737 Greek |
| 7875272/d40e586 | Georgian and Catalan models |
| 9910941/baeefc0 (issues #33/#21) | code-point buffer flush semantics |
| ab1d2f1 | long character sequences |

The full audit — architecture, feature inventory, history and
known-broken list — is in [`docs/upstream-audit.md`](docs/upstream-audit.md).

### Divergences from upstream

Exactly one class of divergence is known, and it is deliberate:

**Upstream heap-buffer-overflow (found during this port, confirmed with
AddressSanitizer).** `nsMBCSGroupProber::HandleData`'s tail path feeds the
final high-byte run to the UTF-8 prober *without* the pre-flush and
sub-segment logic that upstream's issue-#33 fix added to the main feed
path. When the input ends inside a high-byte run with more than 1024
pending code points, upstream writes past its code-point buffer
(`nsUTF8Prober.cpp:83`) and corrupts the heap (it segfaults or corrupts
allocator state on such inputs; ASan-confirmed). Rust.CED routes the tail
through a bounds-safe single call and returns well-defined candidates
(regression test: `upstream_overflow_input_is_handled_safely`).

Every *deterministic* upstream quirk is reproduced instead of fixed,
including: the MBCS segment sub-chunk loop's re-feeding of the first
1024 bytes of any longer segment (upstream passes the loop-invariant
`aBuf + start` on every iteration — reproduced verbatim, see
`tests/parity_exact.rs`), the 39-duplicate candidate generation collapsed
by the collector's dedup, UTF-16/UTF-32 names without endianness, the
BOM first-chunk ≥3-byte requirement, the UTF-8 code-point accumulator
surviving invalid sequences, and the stale weighed-candidate list after
reset. Floating point matches upstream exactly, including its mixed
f32/f64 arithmetic (the Big5 and CJK-ja confidences are computed in f64
and narrowed once, like upstream's double literals force).

All other tested behaviour — every corpus file at 16 chunk schedules,
adversarial inputs, lifecycle and weighting sequences, 2500+ fuzz cases —
matches upstream **bit-for-bit** on candidate lists, ordering, languages
and confidences.

## Architecture

```
crates/rust-ced/src/
  lib.rs          public API: Detector, Candidate, detect()
  universal.rs    orchestration: BOM, input states, prober lifecycle,
                  data_end decisions (nsUniversalDetector)
  esc.rs          escape charset prober (nsEscCharsetProber)
  mbcs.rs         the 8 multi-byte probers + group with language
                  detection on the UTF-8 path (nsMBCSGroupProber et al.)
  sbcs.rs         122-entry single-byte group, Hebrew logical/visual
                  (nsSBCSGroupProber, nsSBCharSetProber, nsHebrewProber)
  chardist.rs     character frequency analysis (CharDistribution)
  jpcntx.rs       Japanese context analysis (JpCntx)
  lang_detect.rs  generic Unicode language + CJK detectors
  latin1.rs       disabled Latin-1 prober (ported for parity)
  sm.rs           coding state machine (nsCodingStateMachine)
  prober.rs       states, candidates, input filters
  data/           generated tables (see data/README.md): 11 state
                  machine models, 5 frequency tables, the hiragana
                  context table, 120 sequence models, 38 language models
  bin/cedetect.rs CLI mirroring the upstream uchardet tool
```

The detection engine owns no global state; a `Detector` is a
self-contained value. The CLI and any future Notepad++++ integration are
thin consumers of the library API.

## API

```rust
use rust_ced::{detect, Detector};

// One-shot:
let candidates = detect(bytes);            // Vec<Candidate>
candidates[0].encoding;                    // "UTF-8"
candidates[0].language;                    // Option<&str>, e.g. Some("ru")
candidates[0].confidence;                  // f32 in 0.0..=1.0

// Streaming:
let mut d = Detector::new();
d.handle_data(&chunk);                     // any number of calls; &[] is a no-op
d.data_end();                              // finalize
d.n_candidates(); d.encoding(i); d.language(i); d.confidence(i);
d.charset();                               // candidate 0, "" when unknown
d.reset();                                 // reuse (language weights persist)

// Ranking hints:
d.weigh_language("ru", 0.5);
d.set_default_weight(1.2);
```

Empty input reports no candidates (`charset()` = `""`). Encoding names
are iconv-compatible. Run `cargo doc --open` for the full documentation;
`cedetect --help` for the CLI.

## Testing

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --workspace --release
```

- **Differential parity (development time):** the upstream uchardet
  reference checkout is built as an oracle and compared candidate-by-
  candidate against Rust.CED over the committed corpus (upstream's test
  data, 158 files) — **158/158 exact matches** at the CLI's 64 KiB
  chunking, plus bit-exact agreement (exact f32 confidence bits, not
  six-decimal rounding) on the full corpus re-run at 16 chunk schedules
  (2528 comparisons), 3433 adversarial cases, lifecycle/weighting
  scripts and 2500+ seeded fuzz cases. Tooling and the full results:
  [`docs/parity-certification.md`](docs/parity-certification.md) (the
  upstream checkout is never a dependency).
- **Committed parity tests:** `tests/parity.rs` compares Rust.CED against
  the golden candidate lists (`tests/goldens_data.rs`, generated from the
  oracle) over `tests/corpus/` — runs in CI without the oracle;
  `tests/parity_exact.rs` pins oracle-exact IEEE-754 confidence bits for
  the threshold-crossing regimes the corpus never reaches.
- **Property tests:** `tests/properties.rs` — no panics on arbitrary
  bytes and schedules, deterministic results, reset isolation,
  independent and concurrent instances (seeded, dependency-free).
- **Regression tests:** `tests/regression.rs` pins the historical fixes
  listed above.
- **Unit tests:** engine internals (state machines, filters, order
  functions, confidence curves, prober counts).
- **Fixtures provenance:** `tests/corpus/` is upstream uchardet's test
  data (Mozilla tri-license; see `docs/upstream-audit.md` §6 and
  `src/data/README.md`).

## Current status

**Detection engine: complete for the upstream feature set** — all 8
multi-byte probers, all 122 single-byte group entries, 38 language
models, the CJK detector, escape detection and the candidate/weighting
API, with full bit-exact differential parity over the corpus and the
adversarial suite (see
[`docs/parity-certification.md`](docs/parity-certification.md) for the
independent verification). The CLI mirrors the upstream tool's modes
(`--verbose`, `--language`, `--weight`, multi-file `file: ` prefixes,
`--version`), plus `--chunk-size` as a differential-testing extension.

Not done / open:

- The project-wide **license choice** is still pending an operator
  decision; ported table provenance and upstream licence obligations are
  documented in `src/data/README.md`.
- The Latin-1 prober remains disabled (upstream parity).
- There is **no C ABI**: `rust-ced` is a Rust API. Consuming C/C++ code
  (or a drop-in `libuchardet` replacement) would need a separate FFI
  layer; nothing in this crate provides or claims binary compatibility
  with the upstream C library.
- Integration into the Notepad++++ application is deliberately out of
  scope for this repository.

## Build

```bash
cargo build --release          # library + cedetect CLI
cargo test                     # unit + parity + regression suites
BENCH=1 cargo bench            # timing harness (no criterion dependency)
```

Rust 1.88 or newer (verified MSRV; the crate declares `rust-version =
"1.88"`). No external dependencies; no `unsafe`.

## Performance

Measured against the upstream tool on identical inputs and the identical
64 KiB read schedule (release builds, same machine, 25 runs each):
comparable overall, with Rust.CED faster on Unicode-dominant input
(1.2–1.5x on UTF-8 and ASCII) and about 8–10% slower on inputs dominated
by the 122-prober single-byte group and the GB18030 state machines.
Detector instances are 1 KiB values; processing is in-place with bounded,
input-independent memory. Full numbers and methodology:
[`docs/parity-certification.md`](docs/parity-certification.md) §15.

## Relationship to upstream

Rust.CED is an independent implementation. It is not affiliated with the
uchardet project or the Mozilla Foundation. The numeric detection tables
are mechanical ports of upstream's generated tables and carry upstream's
attribution; all detection logic is original Rust code. See
[`docs/upstream-audit.md`](docs/upstream-audit.md) for the complete
engineering audit behind this port.
