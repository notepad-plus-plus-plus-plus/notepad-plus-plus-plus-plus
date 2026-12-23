# Compatibility and the divergence ledger

The library ships two behavioural contracts, and every intentional
difference between them is a **ledger row** in this file:

- **Classic mode** (the default, the C ABI, everything hosts load as
  `Lexilla.dll`): byte-exact reproduction of the reference lexer
  library, including its quirks, enforced by the differential fixtures,
  the vendored corpus, metadata conformance, and the ABI round trip.
  Classic mode never changes observably.
- **Refined mode** (the Rust-only `create_lexer_refined(name)` surface,
  planned as roadmap Phase 3): the reference's *documented intent*, with
  its defects fixed. Each divergence from classic behaviour must appear
  here before it ships, with a test pair proving both sides: classic ==
  the pinned bytes, refined == the documented improvement.

Rows are numbered and stable once published; new rows are appended.

## Ledger

### L1 — `bib` value-scan recursion (fixed outright; active since 0.2.0)

- **Lexer**: `bib` (first-party implementation — there is no runnable
  reference behaviour to preserve).
- **Reference behaviour**: `LexBibTeX.cxx` declares a local
  `IsAlphaNumeric(char)` that shadows lexlib's `IsAlphaNumeric(int)`
  and recurses into itself for every ASCII byte; the compiled reference
  segfaults on every `name = value` line. Verified empirically against
  the compiled 5.6.0 reference (all value shapes crash).
- **Our behaviour**: the non-recursive
  `crate::character_set::is_alpha_numeric` implements the documented
  intent.
- **Tests**: `lexers/bibtex.rs` `value_paths_do_not_recurse` (the crash
  input class), the firstparty corpus, `tests/upstream-examples/bib/`.

### L2 — `bib` fold-level over-read (fixed outright; active since 0.2.0)

- **Lexer**: `bib`.
- **Reference behaviour**: after the styling loop the lexer reads and
  writes the level of a line one past the document end; its own harness
  aborts on every input. A tolerant host swallows both accesses.
- **Our behaviour**: the tail is guarded (`current_line <= last_line`);
  the observable behaviour of a tolerant host is reproduced without
  performing the out-of-bounds access.
- **Tests**: value-free corpus documents byte-verified against the
  clamped reference oracle (styles and levels).

### L3 — `bib` CRLF comment close (fixed outright; active since 0.2.0)

- **Lexer**: `bib`.
- **Reference behaviour**: `%`-comments close only at `atLineEnd`,
  which for a CRLF pair is the `\n` — the `\r` stays comment-styled
  while the `\n` is default-styled. Untested upstream (BibTeX has no
  corpus).
- **Our behaviour**: comments close at either terminator, so CRLF
  pairs style consistently.
- **Tests**: the corpus CRLF mode (whole == CRLF-converted output).

### L4 — capacity clamps: fixed-size word and line buffers (Phase 3; audit complete, landed 0.4.0–0.5.0)

The reference lexers carry dozens of fixed-size stack buffers; a word
longer than the buffer is truncated (and then classified against the
keyword lists with its truncated prefix). Classic mode replicates the
truncation byte-for-byte wherever the differential fixtures exercise
it. **Refined mode grows instead of truncating** — but only where the
clamp is *observable*: the boundary fixtures decide, not intuition.

The classification, from the boundary fixtures generated through the
compiled reference:

- **Word/identifier buffers (100 / 250 / 260 / 1,000): not
  observable.** `erlang_word_buffer_boundary`, `au3_sendkey_boundary`,
  `tads3_word_buffer_boundary`,
  `visualprolog_word_buffer_boundary` and the pre-existing
  `tcmd_longword` all pass byte-exact, and the styles are uniform
  across the clamp positions: a truncated prefix cannot equal any
  keyword (keyword tables are short), so classification never
  diverges. These sites need **no refined branch** — the modes are
  observably identical, pinned by the fixtures.
- **The tcmd line buffer (16,384): observable.** `tcmd_longline`
  (17,000-byte lines) proves the reference stops styling a line at
  16,383 bytes — the tail of a `rem` comment line falls back to
  DEFAULT. Refined mode grows the buffer (a `Vec` in the scan loop)
  and colours the whole line: **landed in 0.4.0**.
- **The audit is complete (71 fixed-buffer sites, 0.5.0).** The
  1,000–1,024 class turned out to be two different shapes: `d`, `ecl`,
  `sas`, `coffeescript`, `powerpro`, `abl` (progress) and the
  100–512-byte sites collect *words* for prefix lookups (non-observable
  by construction; representatives pinned by
  `*_word_buffer_boundary` fixtures across every size class), while
  the `tex` and `metapost` interface-detection *lines* and the
  clarion *numeric-constant* buffer are observable:
  - `tex_interface_boundary` / `metapost_interface_boundary`: a late
    `interface=` marker on a >1,023-byte first line is cut off, so the
    whole document styles with the wrong keyword set. **Refined grows
    the detection line (landed 0.5.0).**
  - `clarion_numeric_buffer_boundary`: a decimal point past byte 511
    of a numeric constant is cut off, so a long real constant styles
    as an integer. **Refined sizes the buffer to the token (landed
    0.5.0).**
  - The remaining sites (clw's label/equate/statement buffers, raku's
    word collection, abaqus commands, the 100-class word sites) are
    prefix lookups or length-preserving skips — pinned, no branch.

Verified inventory of the ports (108 fixed-buffer sites; sizes
verified, `file:line` evidence recorded):

| Clamp class | Size | Sites (ports) | Notes |
| --- | ---: | --- | --- |
| Word/identifier buffers | 100 | `au3.rs` (5×), `vhdl.rs`, `tcl.rs`, `scriptol.rs`, `rebol.rs`, `raku.rs` (2×), + others below the cutoff | the classic 100-byte word buffer |
| Word buffers | 250–260 | `tads3.rs` (250), `tcmd.rs` (260 word + 16,384 line) | tcmd's line clamp is the largest anywhere |
| Small copy buffers | 256 | `mssql.rs`, `hollywood.rs`, `basic.rs`, `apdl.rs`, `abaqus.rs` | |
| Line/word buffers | 512 | `clw.rs` (4×) | |
| Line buffers | 1000–1024 | `sas.rs` (2×), `progress.rs`, `powerpro.rs`, `ecl.rs` (2×), `d.rs`, `coffeescript.rs`, `tex.rs`, `metapost.rs`, `visualprolog.rs` | |

**Discovered during the inventory — resolved by boundary fixture:**
the `erlang` port uses `current_view().to_vec()` where the reference
collects words into `char cur[100]` (`LexErlang.cxx:96`). The port is
unbounded, which looked like an unpinned divergence. The differential
suite now decides: the `erlang_word_buffer_boundary` fixture (120-byte
and 105-byte identifiers, generated through the compiled reference)
proves the port's output is byte-identical — the truncation never
reaches observable styling. No divergence exists; the fixture pins it
permanently.

### L5 — the Go digit-separator default (landed 0.4.0)

- **Lexer**: `cpp` (serving both `cpp` and Go hosts).
- **Reference and current behaviour**: `lexer.cpp.digit.separator`
  defaults to `'` (verified: `LexCPP.cxx:417` and our `cpp.rs` option
  default — parity kept). `'` is correct for C++ literals and wrong
  for Go, where the separator is `_`; Go hosts must set the property
  explicitly or digit separators are not highlighted.
- **Refined behaviour**: the refined-only alias
  `create_lexer_refined("go")` resolves to the cpp lexer with
  `lexer.cpp.digit.separator = "_"` applied through the ordinary
  (observable, overridable) property path — the exact default a Go
  host needs, without touching the pinned 139-name catalogue.
- **Tests**: `tests/refined.rs::refined_aliases_resolve_with_language_defaults`
  (the alias default equals the explicit property; the classic default
  breaks Go literals) and `refined_go_literal_is_one_number`.

### L6 — cpp inactive and sub-style names (landed 0.4.0)

- **Reference behaviour**: `LexerCPP::NameOfStyle` carries the upstream
  `// TODO: inactive and substyles` — style numbers with the inactive
  bit (+64) and sub-style numbers return empty names.
- **Refined behaviour**: real names — inactive base styles and
  sub-styles are named after their base style with the `inactive `
  prefix (the convention the port's `tags_of_style` already applies),
  fixing the TODO the reference itself ships.
- **Tests**: `tests/refined.rs::cpp_style_names_activate_in_refined_mode`
  (classic empty, refined named, including allocated sub-styles).

### L7 — verilog sub-style surface (no action; recorded)

Probed against the compiled reference (see
`lexers/verilog.rs::substyle_surface_matches_the_reference_probe`):
`GetSubStyleBases()` reads empty, every `AllocateSubStyles` call
returns -1, `SubStylesStart(0)` is -1 — the surface is vestigial
upstream, and the port's default surface is exactly that. No
divergence exists; this row records the investigation so it is never
re-done. Refined mode does not need to change it.

### L8 — strict property diagnostics (landed 0.4.0 for `cpp`; rollout per lexer)

- **Reference behaviour**: unknown property names are silently
  accepted (`property_set` returns -1 and the name is stored where
  lexers that read arbitrary properties can find it).
- **Refined behaviour**: unknown names are *reported* — the lexer
  records them and `unknown_properties()` returns them in order.
  Classic mode never records (the reference's silent behaviour is the
  pinned contract).
- **Status**: the surface (`Lexer5::unknown_properties`, default
  empty) is library-wide; the recording is implemented in `cpp` (the
  largest property surface, 15+ properties). Lexers adopt it as their
  refined branches land — the default keeps unadopted lexers honest
  (empty, like the reference).
- **Tests**: `tests/refined.rs::strict_property_diagnostics_in_refined_mode`
  (refined records in order; known names are not diagnostics; classic
  records nothing; unadopted lexers report empty in both modes).

### L9 — COBOL fold writes the level of line −1 (reference bug; tolerated, pinned)

- **Discovered** while measuring the head-to-head: folding any COBOL
  document from line 0 calls `SetLevel(-1, ...)`
  (`FoldCOBOLDoc`'s previous-header reset, `LexCOBOL.cxx`), which
  terminates Lexilla's own `TestDocument` with
  `vector::_M_range_check` (three COBOL fixtures crash the raw
  harness). The same fold-boundary bug class as L2.
- **The pinned contract**: a tolerant host ignores the write — the
  fixture generator's clamped document (already in `reference_dump`)
  and the Rust `TestDocument` both return `0x400` for out-of-range
  lines, so the differential fixtures pin the tolerant behaviour and
  the head-to-head harness measures the reference through the same
  clamp (`TolerantTestDocument` in `reference_bench.cpp`). No
  divergence exists; this row records the investigation and the
  evidence so it is never re-done.
- **Tests**: the differential suite over the COBOL fixtures
  (byte-exact through the clamped oracle), the head-to-head run with
  zero reference errors.

### L10 — metapost `interface=none` panicked the port (port bug; fixed outright 0.5.0)

- **Discovered by the L4 audit**: the port translated the reference's
  guarded secondary-keyword selection
  (`(extraInterface > 0) ? *keywordlists[extraInterface - 1] : kwEmpty`,
  `LexMetapost.cxx`) as an unguarded
  `self.keywords[(extra_interface - 1) as usize]` — with
  `interface=none` the index is `usize::MAX` and the port panicked
  (no fixture had ever covered the none path). The reference itself
  runs fine: the guard yields an *empty* secondary list while the
  primary list stays active.
- **Fix**: the `kwEmpty` guard is now mirrored; the port's output on
  an `interface=none` document is byte-identical to the compiled
  reference (verified against the oracle), and the new
  `metapost_interface_none` fixture pins the behaviour permanently.
- **Tests**: the differential suite over the new fixture; classic
  mode changed from *crash* to *oracle-exact* — the byte-exactness
  contract was restored, not broken.

## Test-pair discipline

Every row that activates refined-mode behaviour ships with:

1. a **classic pin**: a committed fixture (usually new, at the
   behaviour boundary) whose expected bytes come from the compiled
   reference — the divergence cannot regress classic mode;
2. a **refined assertion**: a test driving `create_lexer_refined`
   that fails unless the documented improvement is in effect.

The refined-mode surface itself (`create_lexer_refined`, one
implementation with per-divergence branch points, the C ABI stays
classic-only) landed in 0.4.0 and the audit completed in 0.5.0;
`tests/refined.rs` is the dual-test suite for every activated row.
The capacity-clamp row (L4) is complete: every observable clamp grows
in refined mode, every non-observable clamp is pinned by a boundary
fixture.
