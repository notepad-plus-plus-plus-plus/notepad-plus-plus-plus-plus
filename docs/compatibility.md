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

### L4 — capacity clamps: fixed-size word and line buffers (Phase 3)

The reference lexers carry dozens of fixed-size stack buffers; a word
longer than the buffer is truncated (and then classified against the
keyword lists with its truncated prefix). Classic mode replicates the
truncation byte-for-byte wherever the differential fixtures exercise
it. **Refined mode grows instead of truncating** — every clamp below
goes, in one systematic pass, each with a boundary fixture added to the
differential suite first (a word one byte longer than the buffer) so
the classic truncation is pinned before the refined behaviour diverges
from it.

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

### L5 — the Go digit-separator default (Phase 3)

- **Lexer**: `cpp` (serving both `cpp` and Go hosts).
- **Reference and current behaviour**: `lexer.cpp.digit.separator`
  defaults to `'` (verified: `LexCPP.cxx:417` and our `cpp.rs` option
  default — parity kept). `'` is correct for C++ literals and wrong
  for Go, where the separator is `_`; Go hosts must set the property
  explicitly or digit separators are not highlighted.
- **Refined behaviour**: the per-language correct default — the lexer
  consults the catalogue name it was created under and defaults `_`
  for the Go configuration. The property still overrides.
- **Tests**: property-suite pair (classic default `'` pinned; refined
  `go` default `_`).

### L6 — cpp inactive and sub-style names (Phase 3)

- **Reference behaviour**: `LexerCPP::NameOfStyle` carries the upstream
  `// TODO: inactive and substyles` — style numbers with the inactive
  bit (+64) and sub-style numbers return empty names.
- **Refined behaviour**: real names ("inactive X", sub-style names from
  the sub-style metadata), fixing the TODO the reference itself ships.
- **Tests**: metadata comparison stays classic-exact; a refined-mode
  test asserts the new names.

### L7 — verilog sub-style surface (no action; recorded)

Probed against the compiled reference (see
`lexers/verilog.rs::substyle_surface_matches_the_reference_probe`):
`GetSubStyleBases()` reads empty, every `AllocateSubStyles` call
returns -1, `SubStylesStart(0)` is -1 — the surface is vestigial
upstream, and the port's default surface is exactly that. No
divergence exists; this row records the investigation so it is never
re-done. Refined mode does not need to change it.

## Test-pair discipline

Every row that activates refined-mode behaviour ships with:

1. a **classic pin**: a committed fixture (usually new, at the
   behaviour boundary) whose expected bytes come from the compiled
   reference — the divergence cannot regress classic mode;
2. a **refined assertion**: a test driving `create_lexer_refined`
   that fails unless the documented improvement is in effect.

The refined-mode surface itself (`create_lexer_refined`, one
implementation with per-divergence branch points, the C ABI stays
classic-only) is Phase 3 proper; this ledger is its contract.
