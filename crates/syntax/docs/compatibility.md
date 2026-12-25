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

## 0.7.0: the campaign convergence round (2026-12-24)

Four port bugs fixed, all probe-verified against the compiled
Lexilla 5.6.0 reference and all byte-unchanged on the 559-fixture
differential battery:

1. **edifact / the accessor's two write paths.** Phase 6 step 2
   right-sized `LexAccessor`'s style buffer but left `colour_to`
   discriminating its buffered fill vs direct write with the fixed
   `BUFFER_SIZE`: any single style run longer than the remaining
   document overflowed the buffer (a panic — campaign case
   `edifact:14`) or, with the first repair attempt, landed the
   direct write at a stale `end_styled` and repainted the document
   from the last flush position. The direct-write path now flushes
   the pending bytes first, restoring the reference's invariant that
   the direct write always runs with an empty buffer.
2. **x12 / negative style lengths.** The reference's
   `SetStyleFor(pos_finish - t.pos, ...)` arithmetic goes negative on
   re-lex windows that end before the scanned ISA header, and its
   `std::string::replace` then aborts the harness with
   `std::length_error` (measured — a reference self-defect, like the
   `bib` self-recursion). Our ready-made host keeps the no-panic
   promise: negative lengths write nothing, positive lengths clamp at
   the document end like the reference's growable string. The
   observable contract on such inputs is OUR deterministic output;
   the reference has none to match.
3. **nncrontab / `continue` vs `break`.** Three C++ `break`s in
   `ColouriseNncrontabDoc`'s STRING/ENVIRONMENT states were ported as
   bare `continue`s in a `while` loop whose `i += 1` is the tail —
   each one consumed a character without advancing `i`, desyncing
   every later style position. The differential battery caught the
   fix's correctness at the byte level (`%`-environments inside
   strings, `expected` byte 154).
4. **lot / the classic fold-span rewind.** `LexerModule::Fold` moves
   the fold span back one line before calling the folder; LOT was the
   one classic-with-folder lexer of 64 whose port lacked the
   `fold_rewind_span` wrapper (and the `fold` property gate). Its
   per-line restart now reproduces the reference's stability.

New measured facts about the reference (probe tools committed):

- `LexerModule::Fold`'s one-line-back wrapper is why the reference's
  per-line protocol is fold-stable for lexers whose folder's last
  action depends on the following line: the line-4 call's epilogue
  styles line 5, and the line-5 call re-folds from line 4 (exposed by
  `tools/probe_levels.cxx` on `lot`).
- The reference's `LengthToNonWordChar` sizes its word buffer with
  `sizeof(s)` where `s` is a `char *` — 7 bytes, not the 100 the
  callers allocate. Our raku port uses the real buffer size; the
  difference is observable only for classification of words longer
  than 7 bytes and needs a measured decision (the campaign's raku
  findings are pinned separately).
- With filled word lists the reference's own instability surface is
  much wider than the earlier six-soup survey measured: 406 of 438
  collected campaign violations reproduced in the reference, across
  37 lexers. The exemption ledger (`docs` in
  `tests/property_engine.rs`) now records the campaign-configured
  evidence per lexer.

  Resolved 2026-12-25 (0.9.1): the 0.7.1 batch's adjudications had
  been measured with keyword-file PATHS as literal word lists (a
  harness-script defect, found during the 0.7.2 raku re-adjudication).
  The content-fed re-audit re-measured all 1007 campaign-failing
  ledger cases against the compiled reference with the campaign's
  real keyword contents: zero verdicts flipped (every entry hides a
  reference instability, not a port bug), 35 assert-abort cases
  re-verified under `-DNDEBUG` (all diverge), and seven unused
  exemptions were removed (fsharp, inno, modula, perl, rust,
  scriptol, cppnocase) — the campaign wall is tighter and still
  green.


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
  observable *with short keyword tables*.** `erlang_word_buffer_boundary`,
  `au3_sendkey_boundary`, `tads3_word_buffer_boundary`,
  `visualprolog_word_buffer_boundary` and the pre-existing
  `tcmd_longword` all pass byte-exact, and the styles are uniform
  across the clamp positions: with the short lists a truncated
  prefix cannot equal any keyword, so classification never
  diverges. (The erlang 100-byte classification sites are the
  measured exception — a truncation prefix CAN be made to match and
  the clamp becomes observable; see the erlang finding below. The
  port truncates there in classic mode, so the fixtures and the
  refined branch coexist with this bullet.)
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
the `erlang` port used `current_view().to_vec()` where the reference
collects words into `char cur[100]` (`LexErlang.cxx`). The first
boundary probe (`erlang_word_buffer_boundary`, short keyword tables)
showed byte-identical output — but that is only the *short-list*
corner: **the truncation is observable.** Probed through the
compiled reference with crafted keyword lists, both classification
paths diverge when a truncation prefix matches:

- The *atom* path: a 99-byte keyword and a 103-byte atom whose
  first 99 bytes are that keyword — the reference truncates the
  atom to 99 bytes, matches, and styles the whole atom KEYWORD;
  the unbounded port saw the full 103 bytes, missed, and styled
  ATOM.
- The *doc-comment* path: the segment restarts AT the `@` (not
  after it), so the truncated token is `@` + 98 tag bytes — with
  that 99-byte word in slot 4 the reference matches and styles
  the whole tag COMMENT_DOC; the unbounded port missed it.

The `erlang_capacity_clamp_cur100` fixture pins both corners
byte-exact against the compiled reference, and the port now
truncates in classic mode at all three `cur[100]` sites (atoms,
doc comments, preprocessor) while refined mode grows — the same
observable-clamp rule as tcmd/tex/clarion. Dual tests:
`tests/refined.rs::erlang_cur100_capacity`,
`::erlang_doc_comment_cur100_capacity`.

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

### L11 — the property/stability engine and the measured reference surface (Phase 4; landed 0.6.0)

The campaign (`tests/property_engine.rs`) generates, for every one of
the 139 catalogue lexers, a deterministic corpus (byte soup, language
soup spliced from the lexer's own fixtures, EOF truncations, CRLF
twins) and asserts, per (lexer, document) pair: no panic, no hang
(watchdog + progress channel), byte-determinism, whole-file ==
per-line restart, sliding-window re-lex, and the CRLF discipline —
the upstream `TestLexers.cxx`/`TestCRLF` protocols, run for the first
time over *all* lexers rather than the examples the reference ships.
Every case is reproducible from its printed seed
(`PROPERTY_CASE=<lexer>:<doc>` re-runs one case; `PROPERTY_SEED`
re-seeds the campaign).

Building it fixed outright (never-reproduce rule, classic mode
unchanged observably):

- `TestDocument` line-state reads/writes past the line array clamp to
  the base state / are dropped (the reference's UB, removed; found by
  the COBOL/abaqus families).
- A document ending in a partial multi-byte sequence reads missing
  continuation bytes as NUL (found by the UTF-8 soup documents).
- `LexAccessor::colour_to`'s `debug_assert` was stricter than the
  reference's shipped NDEBUG contract (edifact on truncated
  documents, virtual-end styling) — removed, the buffer logic is
  bounds-guarded either way.
- The cpp task-marker scan is bounded at EOF (the reference grows the
  marker and loops forever on a document that ends inside a comment
  word — the same never-reproduce class as its 2024–26 endless-loop
  fixes; inputs that terminate before EOF are byte-identical).

It also measured, for the first time, **the reference's own
instability surface** (all lists measured against the compiled
Lexilla 5.6.0; probe tools committed under `tools/`):

- 44 lexers style the `\r` of a `\r\n` pair differently from its
  `\n` on adversarial input (`reference_stability_survey.py`; the
  reference's own `TestCRLF` discipline holds only over its example
  corpus). The campaign's `\r`/`\n` same-style check is skipped for
  them; everything else still runs.
- Many lexers' reference implementations are per-line-restart-unstable
  or window-unstable on adversarial input (`probe_per_line.cxx`,
  `probe_window.cxx`; e.g. cpp's preprocessor activity state styles a
  window starting inside an inactive region as active). Restart and
  window comparisons are skipped for exactly the measured set; the
  runs themselves (no-panic, no-hang, determinism) still execute.
- `as` and `asm` (the two profiles of the reference's assembler
  module) joined the measured restart set during the 1.0
  final-campaign extended soak (2026-12-25): the extended budget
  generated documents (`as:6`, `asm:28`, master seed
  `0x005eed1390000001`) where one word styles
  `SCE_ASM_CPUINSTRUCTION` in a per-line restart but
  `SCE_ASM_IDENTIFIER` whole-file (as: byte 689; asm: byte 2761 of a
  3150-byte document). The compiled reference — fed the exact
  documents and the campaign's real keyword contents — diverges
  identically in both position and direction (whole `0x05` vs
  per-line `0x06`; `0 state diffs, 0 level diffs, 1 style diffs`
  over 138/313 lines), and whole-file parity on both documents is
  exact (our port vs `reference_dump`: 0 style bytes differ of
  1272/3150). The default campaign's documents never expose it; the
  extended soak does, and the exemption is measured, not assumed.

The campaign's convergence state (2026-12-24, after the first
collect run and the re-adjudication):

- **Restart pins: none.** The entire original restart list
  (`coffeescript`, `DMIS`, `ecl`, `eiffelkw`, `escript`, `f77`,
  `fortran`) plus `freebasic` (a find that surfaced once the earlier
  failures were fixed) were re-adjudicated as reference-faithful:
  re-measured with `probe_per_line` over each campaign case's own
  failing document and the campaign's own keyword-list contents, the
  compiled reference diverges on every one (2/6/1/4/1/254/69 diffs
  respectively; coffeescript's two style diffs are byte-identical to
  ours). The original "reference is stable" classifications had fed
  the probe keyword-file PATHS instead of contents — nothing matched,
  the reference trivially agreed with itself. All of them now sit in
  the measured reference-unstable sets; fortran's restart checks pass
  in our port and its CRLF twin stays covered by the CRLF-split list.
- **Engine fix:** `LexAccessor::colour_to` panicked on documents
  shorter than its buffer (the buffer is allocated
  `min(len_doc, 4000)` but the guards tested the 4000 constant) when
  a styled segment crossed the document end — the reference's NDEBUG
  virtual-end styling (repro: `edifact:14`, an 8-byte truncated `UNA`
  header). The guards now test the buffer's actual capacity and the
  test host clamps `set_style_for`/`set_styles` to the document end.
- **Hangs: none.** The original three (`dart`'s window re-lexes, the
  `diff` CRLF twin, `escseq`'s soup splice) were all FIXED by the
  `colour_to` capacity fix above — the bounded-window paths had
  livelocked on the same buffer/guard mismatch that panicked. `escseq`
  and `lua` (a find from the 2026-12-24 collect run) were re-adjudicated
  as reference-faithful restart instabilities (2 style / 13 line-state
  diffs against the reference) and joined the measured exemption sets.
  `markdown:2` never reproduced standalone — every campaign phase
  passes instantly and clean; its 600-second "hang" in the first
  collect run was CPU starvation from concurrent full-tree g++ probe
  builds (lesson: never adjudicate hangs on a box you are compiling
  on).

Every original convergence target is resolved: zero pinned port bugs
remain. The campaign's open state is now only what the unignored run
itself reports.

**0.7.3 (2026-12-24): raku:8 — the last pin — resolved; KNOWN_BUGS
is empty.** The restart divergence was a genuine port bug: the port
mistranslated the C++ `CharacterSet(base, set, 0x80)` deprecated
4-argument constructor (third parameter = the ignored
asserted-equal-to-N `size_`) as `value_after=true`, making every
non-ASCII byte a word/sigil/twigil/operator/special-var character in
raku (only raku uses that constructor form in the reference). With
`value_after=false` — the reference's actual setting — the whole-file
lex classifies a word byte following a multi-byte character as a
standalone word, byte-identical to the reference. The case's
remaining sliding-window divergence (first at byte 136: REGEX vs
REGEX_VAR) is reference-faithful — the compiled reference diverges
identically on the same window (`probe_window`: 2 style diffs, first
at 136) — and raku joined `WINDOW_EXEMPT_LEXERS` with the probe
evidence. Zero pinned port bugs remain.

**0.7.2 (2026-12-24): the surfaced fortran fold pin is FIXED.**
`FoldFortranDoc`'s port reset `prev_word` at each line end but not
`is_prev_line` (the reference resets both), so a per-line restart's
rewound walk never re-armed the `else if`/`else where`/`case`/
`default` level adjustment (campaign fortran:29/31/32 — EOF
truncations ending on such a construct; whole 0x400 vs per-line
0x401, reference stable). One-line fix; whole-file walks were
correct all along, so the differential battery is unchanged. The
dart/diff/escseq-era `KNOWN_BUGS` entries are gone; raku:8 remains
the single pinned port bug (order-dependent, shared-state lead).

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
