# Changelog

All notable changes to EncodeDetect are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the
project is pre-1.0, so minor-version bumps may carry breaking Rust API
changes (the C ABI never breaks additively-see below).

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
