# Changelog

All notable changes to EncodeDetect are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the
project is pre-1.0, so minor-version bumps may carry breaking Rust API
changes (the C ABI never breaks additively-see below).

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
