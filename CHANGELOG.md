# Changelog

All notable changes to this project are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the
versioning scheme is [Semantic Versioning](https://semver.org/).

## [0.5.1] — 2026-12-23

Roadmap Phase 6, step 1: the first measured performance batch
(`docs/benchmarks.md`, "Phase 6, step 1"). Every change is
behaviour-preserving and re-verified byte-exact by the differential
suite.

- The style flush no longer copies the 4,000-byte buffer per flush
  (one allocation + copy removed per flush of every lexer); the
  segment fill and `set_style_for` write vectorised.
- The word-class identifier path no longer builds lossy `String`s (and
  a heap `Vec` in python) per identifier for keyword lookups — byte
  slices go straight to `WordList::in_list` (python, bash, html, cpp,
  ruby, r, lua, gdscript); `WordClassifier::value_for` is byte-keyed
  like the reference's `ValueFor(const char *)`.
- The line-fill loops of tcmd, batch and sinex read each byte once
  instead of twice (the `AtEOL` re-read is gone; lookahead only for
  `\r`).
- Head-to-head on the 589-case tree: aggregate **0.753× → 0.817×**
  (ours 69.7 → 75.5 MB/s), median 0.719 → 0.752, verdicts
  2W/11T/125L → 5W/19T/114L; tcmd 0.471× → 0.704×, python 0.737× →
  0.902×, batch and sinex now win outright.

## [0.5.0] — 2026-12-23

Roadmap Phase 3 complete: the capacity-clamp audit and the last
refined divergences (`docs/roadmap-strongest.md`,
`docs/compatibility.md` rows L1–L10).

### Added

- **The L4 capacity-clamp audit is complete** — all 71 fixed-buffer
  sites classified on evidence: twelve new boundary fixtures
  (generated through the compiled reference) pin the word/identifier
  classes (100/250/256/512/1,000) as *non-observable* — a truncated
  prefix cannot match a short keyword table — so they need no refined
  branch; the audit found the *observable* remainder:
  - **tex and metapost**: the `interface=` detection reads the first
    line into a 1,024-byte buffer, so a late marker leaves the whole
    document styled with the wrong keyword set. Refined mode grows
    the detection line (`tex_interface_boundary`,
    `metapost_interface_boundary` pin the classic bytes; the refined
    halves are in `tests/refined.rs`).
  - **clarion**: the numeric-constant buffer is 512 bytes, so a
    decimal point past byte 511 styles a long real constant as an
    integer. Refined mode sizes the buffer to the token
    (`clarion_numeric_buffer_boundary`).
- **`tests/refined.rs` grows to 10 tests** — the three new dual pairs
  plus the existing seven.
- **Ledger row L10 — a port bug the audit exposed**: `metapost` with
  `interface=none` panicked the port (the reference's `kwEmpty` guard
  was translated as an unguarded `keywords[usize::MAX]` index). Fixed
  against the compiled oracle — the none path is now byte-identical
  to the reference and pinned by the new
  `metapost_interface_none` fixture. Classic mode changed from crash
  to oracle-exact, restoring the byte-exactness contract.

### Changed

- Version 0.4.0 → 0.5.0. Head-to-head refreshed for the 576-fixture
  tree: 589 cases, aggregate **0.75×**, 2 wins / 11 ties / 125 losses,
  median 0.72 (`docs/benchmarks.md`); the SHA-256 canary covers 1,936
  inputs.

## [0.4.0] — 2026-12-23

Roadmap Phase 3, first landing: the refined-mode surface and the
evidence-based divergences (`docs/roadmap-strongest.md`,
`docs/compatibility.md` rows L1–L9).

### Added

- **`create_lexer_refined(name)`** (Rust-only; the C ABI stays
  classic-only): a lexer in `Mode::Refined` — the reference's
  documented intent with its defects fixed. `Lexer5::set_mode`
  (default no-op) selects it; lexers without divergences ignore the
  mode entirely. Refined-only language aliases resolve
  wrong-for-the-language defaults without touching the pinned
  catalogue: `create_lexer_refined("go")` is the cpp lexer with
  `lexer.cpp.digit.separator = "_"` applied through the ordinary,
  overridable property path (upstream Issue #401).
- **First refined divergences, each with a dual test pair**
  (`tests/refined.rs`): the tcmd line buffer grows instead of cutting
  lines at 16,383 bytes (the only clamp class the boundary fixtures
  prove observable — a `rem` comment's tail no longer falls back to
  DEFAULT); cpp's inactive (+64) and sub-style numbers get real
  `name_of_style`/`description_of_style` answers (the reference ships
  a TODO there); strict property diagnostics — refined cpp records
  unknown property names, exposed via `Lexer5::unknown_properties()`
  (library-wide default empty; classic never records).
- **Boundary fixtures for every capacity-clamp class**
  (`erlang_word_buffer_boundary` already in, plus
  `au3_sendkey_boundary`, `tads3_word_buffer_boundary`,
  `visualprolog_word_buffer_boundary`, `tcmd_longline`): generated
  through the compiled reference, they *classify* the clamps — the
  word/identifier classes (100/250/260/1,000) are proven
  non-observable (truncated prefixes never match short keyword
  tables), so no refined branch is needed; the 16,384-byte tcmd line
  clamp is the observable one. Regeneration stayed byte-deterministic;
  the SHA-256 canary covers 1,910 inputs.
- **Third reference-bug record (L9)**: folding any COBOL document from
  line 0 calls `SetLevel(-1)` and terminates Lexilla's own
  TestDocument (`vector::_M_range_check`) — the same fold-boundary
  class as the BibTeX over-read. The fixture generator's clamped
  document and the Rust TestDocument both tolerate it (the pinned
  contract); `reference_bench.cpp` now measures the reference through
  the same `TolerantTestDocument`, so the head-to-head covers all 576
  cases with zero reference errors.
- **Ledger of record**: `docs/compatibility.md`, rows L1–L9.

### Changed

- Version 0.3.0 → 0.4.0. Head-to-head numbers refreshed for the
  563-fixture tree: 576 cases, aggregate **0.76×**, 3 wins / 16 ties /
  119 losses, median 0.74 (`docs/benchmarks.md`).
- Repo hygiene: a stray core dump (from a dev-time reference crash)
  was untracked and `core` is gitignored.

## [0.3.0] — 2026-12-23

Roadmap Phase 2 — the measured head-to-head (`docs/roadmap-strongest.md`).

### Added

- **Head-to-head benchmark harness**: `tools/reference_bench.cpp`
  times one case through the compiled C++ reference with exactly the
  Rust bench's methodology (warm-state pass, adaptive warm-up,
  batched median, five-line re-lex window, same JSON schema, `-O2`
  build); `benches/lexing.rs` gained `--fixtures` (all 555 manifest
  cases through one shared measurement core), `--dump-cases`, and
  `--no-tiled` modes; `tools/head_to_head.py` drives both engines over
  the same committed documents
  and merges per case (572 on the landed tree: 559 fixtures + 13
  corpus cases). Corpus-mode output is unchanged.
- **`docs/benchmarks.md`**: methodology (machine, compilers, flags,
  release-profile `lto = "thin"` disclosure), calibrated variance
  discipline, and the first full per-lexer table — no smoothing.
  The honest headline: **aggregate 0.78×** (reference 80.9 MB/s vs
  ours 64.2 over 131,542 bytes), 4 wins / 13 ties / 120 losses of 137
  lexers, and the per-lexer ratios cluster tightly (median 0.74): the
  gap is systematic, not algorithmic — the first Phase 6 target.
  Re-lex windows are equivalent on both sides (33.8% vs 31.2% median
  share).
- **CI `head-to-head` job**: fetches the pinned reference tree
  (release asset `reference-lexilla-5-6-0`, sha256-verified — the
  exact snapshot the fixtures were generated from), runs the subset
  shape, gates against `bench/head-to-head-baseline.json`
  (aggregate 0.75× headroom while the baseline is recorded on the
  development container; per-lexer 0.55× for lexers with ≥2 KB of
  documents, calibrated on measured small-fixture drift), and
  uploads the results as artifacts. The reference never becomes a
  dependency of anything shipped; the minimal Scintilla headers the
  reference build needs are vendored under `tools/reference-headers/`
  with the upstream license.
- `bench/head-to-head.json`: the full 572-case measurement record.

### Changed

- Version 0.2.0 → 0.3.0.

## [0.2.0] — 2026-12-23

Roadmap Phase 0 (hygiene and baselines) and Phase 1 (catalogue
completion) from `docs/roadmap-strongest.md`, landed together.

### Added

- **`bib` (BibTeX) lexer** — the catalogue is complete: 139 of 139
  upstream names. First-party port of the reference's documented
  behaviour with two upstream defects fixed rather than reproduced:
  the value-scan `IsAlphaNumeric` self-recursion (the compiled
  reference segfaults on every `name = value` line, so the lexer has
  never been verifiable by upstream's own harness) and the fold-level
  read/write one line past the document end. The `%`-comment close
  also happens at `\r` so CRLF line-ending pairs style consistently.
  Evidence: a first-party corpus in the upstream `TestLexers` format
  (`tests/upstream-examples/bib/`, three documents, hand-verified
  expected outputs — value-free documents are byte-verified against
  the compiled reference through the clamped harness), unit tests,
  and metadata conformance (`bib` row included).
- **PropertyNames parity layer** — `tests/property_names.txt` golden
  dumped from the compiled C++ reference via
  `tools/property_names_dump.cpp`, checked order-exact for all 139
  lexers (`tests/property_names.rs`). Empirical result: the ports
  were already conformant; the suspected ordering divergence was
  unverified, and the earlier plan to "sort the names" would have
  created one. The surface is now pinned.
- **Byte-integrity canary** — `tests/SHA256SUMS` over all 1,879
  byte-exact test inputs (fixtures, corpus, metadata snapshot,
  goldens), generated by `tools/gen_integrity_manifest.py` and
  verified by `tests/integrity.rs` together with a
  `.gitattributes`-pattern path-rot guard and
  fixtures/manifest coherence.
- `cppnocase` differential fixture (the case-insensitive C++
  variant previously had no dedicated coverage): 555 fixture
  documents total.
- `regen_catalogue.py` is now self-contained: the full 139-module
  upstream registration table is embedded (extracted from the
  reference `Lexilla.cxx` + per-lexer module definitions), duplicate
  keys and stale module names are gone, and the tool doubles as a
  porting checklist (it refuses to run when a table row has no
  module file). Regeneration also purges stale catalogue-name
  assertion runs left by earlier regenerations.
- Verilog sub-style surface pin test: the reference's surface is
  vestigial (`GetSubStyleBases()` empty, every allocation refused,
  verified by probe), and the port's default behaviour is exactly
  that; `lexers/verilog.rs` now asserts it stays that way.

### Fixed

- `.gitattributes` binary guards pointed at the pre-rename
  `crates/lexilla` paths and protected nothing; they now guard
  `crates/syntax/tests/` (and the canary proves it).
- `tools/generate_fixtures.py` wrote fixtures to the dead
  `crates/lexilla` path; regeneration would have silently landed
  nowhere. Now writes to `crates/syntax/tests/fixtures/`.
- `tools/reference_dump.cpp` self-identified with the stale
  "Lexilla-RS" project name.
- The C++ host round-trip expected a hardcoded 138-entry catalogue;
  now 139.
- Documentation truth-pass: README fixture/corpus/catalogue counts
  (555 fixtures / 139 names / 231 corpus documents), the stale
  22-name catalogue list in `lib.rs`, the broken
  `crate::lexer::Lexer5` doc link in `constants.rs`, the
  nonexistent `tests/word_list.rs` pointer, and the
  `lvRelease5`/`dvRelease4` verification note in the C ABI docs.

### Changed

- Version 0.1.0 → 0.2.0.

### Reconciled follow-up (same release)

Two parallel Phase 0/1 landings existed for a few hours (this branch and
an out-of-tree batch); this commit reconciles them onto one tree,
keeping each landing's strongest artefact:

- **First-party corpus expanded and asserted**: 13 documents in
  `tests/firstparty-examples/bib/` (every entry form, the three
  documented value shapes, quote/brace nesting incl. the inner-quote
  case, `@string`, parens, comments incl. the escaped `%`/`@`, the
  empty and no-trailing-newline shapes) with the per-document
  hand-derivation recorded in `VERIFICATION.md`; two corners are
  byte-verified against the compiled reference on a clamped host
  (empty document → level `0x1400`; plain documents → base levels +
  white-flagged implicit line). `tests/firstparty.rs` asserts the
  catalogue/metadata identity, byte-exact whole-document output,
  per-line restart convergence and CRLF/LF equivalence — and the
  crash-input representative. The shipped `bibtex.rs` passes all of
  it unchanged.
- **Verilog `PrimaryStyleFromStyle` fixed**: the reference masks the
  `activeFlag` (0x40) off *any* style; the port returned styles
  unchanged. Now masked like the reference, and the probe test
  extends to the full measured sub-style surface (distance 0x40,
  unallocated `StyleFromSubStyle` echoing).
- **Metadata property comparison made order-exact** (the snapshot's
  own order == `PropertyNames()` definition order); complements the
  whole-catalogue `property_names` golden with per-lexer, per-property
  types and descriptions.
- **Edit property gap closed** (coordinated): Edit 0.2.0 (`3ac52fd`)
  adds `LexerInstance::property_set`/`property_get` (upstream
  `ILexer5::PropertySet`/`PropertyGet` semantics; `LexState`
  forwarders; `SCI_SETPROPERTY` marks the document modified from the
  reported first-modification position; `SCI_GETPROPERTY`/`INT`
  consult the instance first). The `edit` adapter surfaces the pair
  (the workspace pins `3ac52fd`) and the integration tests prove the
  values take effect end to end.
- **`cppnocase` fixtures**: three more direct pairs (basic,
  mixed-case keyword lists, folding) — 558 total, all pre-existing
  pairs regenerated byte-identical through the compiled reference.
- The byte-integrity canary now covers the first-party corpus (its
  documentation files excluded), and CI additionally verifies the
  `.gitattributes` binary guards *resolve* in effect via
  `git check-attr` on a fresh checkout.

## [0.1.0] — 2026-12-22

Initial release: the full reference catalogue minus `bib` (138 of 139
names), byte-exact against the compiled C++ reference over 554
differential fixture documents, the vendored 231-document upstream
corpus (three run modes), metadata conformance, an independent C++
host round trip on the C ABI (Linux and Windows CI), and the
17-case benchmark suite with per-merge artifacts.
