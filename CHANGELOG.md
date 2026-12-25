# Changelog

All notable changes to this project are documented here. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the
versioning scheme is [Semantic Versioning](https://semver.org/).

## [1.0.0] — 2026-12-25

Syntax 1.0 — the Phase 9 release-discipline round. The classic engine's
compatibility surface is frozen: 139/139 reference lexers at byte-exact
parity, the Lexilla-compatible C ABI, refined mode, the property-campaign
wall, no_std/WASM, and the full host documentation programme.

### Added — release discipline

- **MSRV decision: 1.85.** `rust-version = "1.85"` is pinned in the
  workspace manifest — edition 2024's own minimum — and verified with
  the full engine suite, the whole-workspace check and the
  wasm32-unknown-unknown build on 1.85.0. CI re-checks the engine and
  its `no_std` build on every push.
- **Final campaign — the extended soak.** `PROPERTY_CAMPAIGN=extended`
  ran the whole catalogue with tripled document budgets, both feature
  sets, collecting every violation for adjudication against the
  compiled reference (probes built from the committed sources). The
  soak earned its keep:
  - **One port bug found and fixed** — `makefile`: the operator
    styling computed `start_line + i - 1` in unsigned arithmetic and
    panicked (debug) on a document whose very first byte is `:` or
    `=`. The reference's `Sci_PositionU` arithmetic wraps to -1 and
    its buffered `ColourTo` then takes the empty-range no-op; the fix
    passes the wrap through to our `colour_to`, which already models
    that behaviour — byte-exact on every input, defined on all of them.
  - **Two new measured exemptions** — `as` and `asm` (the reference
    assembler module's two profiles) are per-line-restart-unstable on
    extended-budget soup: one word styles `SCE_ASM_CPUINSTRUCTION` in
    a per-line restart but `SCE_ASM_IDENTIFIER` whole-file. The
    compiled reference diverges identically in position and direction
    (byte 689 / 2761, whole 0x05 vs per-line 0x06, one style diff
    each), and whole-file parity on both documents is exact — the
    port is reference-faithful both ways. They join
    `RESTART_EXEMPT_LEXERS` (62 measured members) with the full
    evidence in docs/exemption-audit.md and docs/compatibility.md.
  - **One genuine reference hang made terminating** — `modula` on a
    304-byte soup document: the reference's identifier scanner decides
    on the decoded character (`sc.ch`, a letter) but fills its buffer
    with raw bytes, so a multi-byte sequence yields a zero-length word
    and `Forward(0)` spins forever — the compiled reference hangs
    identically at the same byte (verified with `probe_per_line`;
    the campaign's watchdog kills it at 1800 s). Our port now advances
    one character when the word length is zero: defined, terminating,
    and byte-identical on every input where the reference terminates
    (the full default suite stays green, all fixtures byte-exact).
- **Scoreboard refreshed** (docs/roadmap-strongest.md §5/§6): the
  capability matrix now reflects the shipped state (142 lexers under
  `extended`, 577 reference fixtures, three-OS host verification, the
  campaign wall, the docs programme, the measured head-to-head), and
  every closed §6.2 gap is struck with its close date. The one
  honestly-open item left is Edit-side (`property_set` through the
  adapter, tracked with Edit).

## [0.13.0] — 2026-12-25

Roadmap Phase 5 instalment 5: `groovy` (the Groovy language) joins
the `extended` catalogue — the FIFTH and last of the declared
Phase 5 candidate set (dockerfile, hcl, swift, kotlin, groovy), at
the full ported-lexer evidence bar. The instalment also repairs a
latent defect the new lexer's restart reconstruction design
exposed in `kotlin`.

### Added — Phase 5, beyond the reference catalogue

- `groovy` (`SCLEX_GROOVY`, id 204): hard keywords (overridable
  word list 0) and modifiers, primitive types and soft keywords
  (word list 1: `public`, `static`, `int`, `it`, …), both
  case-sensitive with member-access gating (a word directly after
  `.` is never a keyword); `//` line comments, NESTED `/* … */`
  block comments with exact-depth back-scan restart reconstruction
  (the `/*/` overlap resolves in favour of the opener,
  atomically consumed) and the `#!` shebang; FIVE quoted string
  forms — single-quoted `'…'` (escapes, no interpolation),
  double-quoted GStrings `"…"` with `$name` templates that consume
  the DOTTED CHAIN (the Groovy grammar templates the qualified
  name, unlike Kotlin) and brace-depth, line-local `${ … }`
  (`\$` suppresses), triple-quoted `'''…'''` (escapes, no
  templates) and `"""…"""` (escapes, templates active) with
  mid-line closers and re-openers, opener tokens styled OPERATOR
  (the heredoc-opener discipline) and unterminated bodies covering
  the rest of the document; and slashy regex strings `/…/` —
  line-local (a documented first-party contract choice), `\/` the
  only escape, templates active, expression-position gated by a
  previous-significant-byte tracker recomputed within each line
  (division after `)`, `]`, `}`, identifiers, numbers, string
  closers and the `++`/`--` pairs; the `->` arrow (Groovy 4
  arrow-case bodies), every other operator byte and the
  `return`/`case`/`else`/`throw` keywords read as expression
  positions); dollar-slashy strings `$/…/$` lex as `$` operator
  plus a slashy (identical content highlighting). Annotations
  `@name`; cpp-convention numbers; style-gated stored-level brace
  folding with `fold.compact`. 23 unit tests including per-line
  restart convergence and full CRLF-twin equality, three
  hand-verified differential fixtures, firstparty metadata now
  five lexers.

### Fixed

- `kotlin`: raw-string restart reconstruction now uses a BALANCED
  back-scan over the `"""` windows (an OPERATOR-styled window is
  an opener — exact by construction; arriving with no unmatched
  closer in between means its string contains the restart
  position; a STRING-styled window is a closer the next opener
  going back pairs with; template bodies and comments are
  transparent). The previous nearest-triple rule mis-lexed a
  nesting case valid Kotlin allows: a raw string opened inside a
  `${ … }` template of an ENCLOSING raw string — after the inner
  string closed, the forward verification treated the inner
  opener as the enclosing string's closer and a per-line restart
  styled the enclosing string's remaining content as code.
  Covered by a new regression test
  (`raw_string_nested_in_template_restart`); groovy implements
  the generalized kind-separated form from the start.

### Changed

- The property campaign now runs 5184 cases under the `extended`
  feature (5148 + 36 for groovy's three fixtures — determinism,
  per-line-fresh, per-line-restart, three window sizes and CRLF
  checks, all green); the default configuration keeps the frozen
  reference streams at 5004.


## [0.12.0] — 2026-12-25

(Renumbered from 0.11.0: the Phase 8 docs
instalment landed as 0.11.0 first; two sessions shipped
simultaneously and the version numbers collided. A SECOND
simultaneous ship then collided again — the Kotlin instalment also
claimed 0.12.0 — so this release carries BOTH Phase 5 instalments 3
and 4, reconciled in the repair commit that also restored the Phase
8 files the Kotlin push had unknowingly overwritten.)

Roadmap Phase 5 instalments 3 and 4: `swift` (the Swift language)
and `kotlin` (the Kotlin language) join the `extended` catalogue —
the third and fourth first-party lexers beyond the reference, at
the full ported-lexer evidence bar. The instalments also close an
evidence-integrity hole the new lexers' campaign runs flushed out,
and the Kotlin campaign's first run caught three genuine defects
(fixed below).

### Added — Phase 5, beyond the reference catalogue

- `swift` (`SCLEX_SWIFT`, id 202): keywords case-sensitively
  (overridable word list 0) with member-access gating (a word
  directly after `.` is never a keyword) and a type-name starter set
  (word list 1); backtick-quoted identifiers; `//` line comments and
  `/* ... */` block comments NESTED per the Swift grammar with
  exact-depth back-scan restart reconstruction (delimiters consumed
  atomically, so the `/*/` overlap resolves in favour of the opener
  exactly like the Swift parser); single-line `"..."` strings with
  atomic escape skips (`\"` never closes, `\\(` keeps the paren
  literal) and line-local paren-depth `\( ... )` interpolation; raw
  strings `#+"..."#+` closing only on quote-plus-pounds with
  `\#( ... )` interpolation; multi-line `""" ... """` strings whose
  opener token styles OPERATOR (the hcl heredoc-opener discipline)
  so restarts reconstruct by styled back-scan, closing on the
  alone-on-a-line (indentation allowed) delimiter; `@attribute` and
  `#directive` tokens; the `#!` shebang at the document start;
  cpp-convention numbers (`1_000`, `0x1Fp2`, `1.5e-3`, `.5`); brace
  folding style-gated and derived per line from the previous line's
  stored level (restart- and window-safe by construction), with
  `fold.compact`.
- `kotlin` (`SCLEX_KOTLIN`, id 203): hard keywords (overridable word
  list 0) and soft keywords/modifiers (word list 1), case-sensitive
  with member-access gating (a word directly after `.` is always a
  member name); backtick-quoted identifiers; `//` line comments and
  `/* ... */` block comments NESTED per the grammar with exact-depth
  back-scan restart reconstruction (the `/*/` overlap resolves in
  favour of the opener, atomically consumed); single-line escaped
  strings with atomic escape skips (`\"` never closes, `\$`
  suppresses a template) and line-local `$name` / `${ ... }`
  templates (dots outside a simple template stay content, per the
  grammar); raw strings `""" ... """` with NO escape processing,
  templates still active, closing on `"""` anywhere (mid-line
  closers) — restart-safe by a NEAREST-TRIPLE back-scan: the nearest
  `"""` going back is either an opener (styled OPERATOR, verified
  forward to its closer) or a closer (styled STRING, outside),
  which also handles re-openers sitting mid-line inside an earlier
  string's content lines — a case line-based reconstruction cannot
  see; char literals; annotations and label references `@name`; the
  `#!` shebang; cpp-convention numbers; brace folding style-gated
  and derived per line from the previous line's stored level.

### Fixed — evidence integrity

- The property campaign now genuinely covers the `extended` tail:
  the loop iterated `catalogue.modules()` only (the frozen reference
  139), so not one campaign case (byte soup, truncation, CRLF,
  window, per-line restart) ever executed `dockerfile` or `hcl` —
  their 0.9.0/0.10.0 "full campaign coverage" claims were hollow
  (the differential fixtures DID run; the campaign did not). The
  loop now chains `extended_modules()`, keeping every reference
  index and seed stream byte-identical (the default run still
  reports 5004 cases) while the tail appends at 139, 140, 141 —
  5112 cases under the feature, all green on the first full run.

### Fixed — caught by the campaign's first kotlin run

- A multi-byte scan defect class shared by ALL first-party lexers:
  token scans counted BYTES (`get_relative_char`) but advanced by
  CHARACTERS (`forward_by` — character-based in UTF-8 documents), so
  look-ahead-then-jump tokens overshot their ends whenever a
  multi-byte character sat inside the span (kotlin:6 byte soup: an
  unterminated char literal swallowed `\n\r` and desynchronised
  every later restart). All affected scans (kotlin char literals
  and `${...}` templates; swift `\(...)`, raw `\#(...)` and ml
  interpolation; hcl `${...}` interpolation in strings and heredocs
  plus the heredoc delimiter scan; dockerfile's heredoc delimiter
  scan) now count the character starts in the scanned span (trail
  bytes 0x80-0xBF are continuations) and advance by that count —
  byte-exact in every encoding.
- A stale `raw_active` flag: the raw-string closer reset the state
  to DEFAULT but not the flag, so the NEXT single-line string lexed
  as raw (no escapes, templates active) — a whole-run-only
  divergence (kotlin:12 language soup).
- The raw-string restart reconstruction's line-based walk could not
  see re-openers sitting mid-line inside an earlier string's
  content lines (closer and fresh opener on one line —
  `... """ + """ ...`); replaced with the nearest-triple back-scan
  (kotlin:13 language soup).

### Evidence

34 unit tests across the two lexers, each incl. per-line restart
convergence and CRLF-twin equality; six hand-verified differential
fixtures (styles checked by semantic region, fold levels against
spec-derived arrays); firstparty metadata now four lexers; README
rows (generated table); SHA256SUMS regenerated; 5148 campaign cases
green under the feature; fmt and clippy -D warnings clean in all
three feature configurations; both no_std builds compile. Catalogue
count assertions track 143 modules under the feature; the C ABI
catalogue stays frozen at 139.



## [0.11.0] — 2026-12-25

Roadmap Phase 8 complete — host ergonomics and documentation (closes
#11). The repo now tells a host exactly how to embed the engine, on
both API surfaces, with claims that trace to committed artifacts.

### Added

- **`docs/integration.md`** — the Rust host guide: the `Document`
  trait (method groups, the defensive-host contract), creating and
  configuring a lexer, whole-file styling, the **incremental re-lex
  protocol** (the init-style rule: restart at the edited line's start
  seeded with the previous byte's style, line-state carry, fold from
  the edit onward), fold-level words, sub-styles, the instance and
  threading model.
- **`docs/abi.md`** — the C ABI guide: the eight protocol symbols
  with signatures and buffer rules, the 28-slot ILexer5 and 24-slot
  IDocument vtable orders, buffer lifetimes, linking artifacts per
  platform (`cdylib` + `staticlib`), drop-in usage from C, and the
  frozen-catalogue policy with the ABI-v2 pointer.
- **`docs/styles.md`** — the per-lexer style catalogue, GENERATED from
  the shipped `LexicalClass` arrays by `tools/gen_styles_md.py`
  (141 lexers, 1014 named styles, word lists and properties per
  lexer, first-party lexers marked). CI regenerates and diffs it.
- **`examples/rust-host/`** — a minimal Rust host as a workspace
  member: its own `Document` implementation (defensive, no panics), a
  whole-file highlight dump with style names, and an edit + re-lex
  demo of the incremental protocol. Compiled and run in CI on Linux,
  Windows and macOS.
- **`examples/c-host/`** — a minimal C host (load, create, lex,
  release): both vtables declared inline in `ILexer.h` order, no
  headers needed. Compiled with `-Wall -Wextra` (MSVC `/W4` on
  Windows) and run against the built library in CI on all three
  platforms.

### Changed

- The README per-lexer status table is now **generated**
  (`tools/gen_readme_table.py`; curated language notes live in
  `tools/readme_lexer_notes.py`): 131 rows in catalogue order, SCLEX
  ids parsed from `constants.rs`, and per-row measured suffixes
  (fixture counts, upstream-corpus docs, named-style counts) computed
  from the committed suite artifacts. The Status prose numbers are
  auto-refreshed the same way (577 reference fixture documents /
  1,154 expected files; 228 upstream documents in 61 directories —
  the previous 231/60 had drifted). CI regenerates and diffs, so the
  README can never silently diverge from the artifacts.
- Engine coverage measured (`tools/coverage.py`, `-C
  instrument-coverage`; full report at `bench/coverage-report.txt`):
  **89.2% line / 79.2% function** coverage of `crates/syntax/src`,
  128 of 139 files ≥ 80%. The misses are classified — `Lexer5`
  default-surface implementations (exercised through the C ABI tests
  instead), faithful ports of the reference's own dead branches (kept
  by the porting policy), and defensive host-fallback paths; no
  deletable dead code found.

## [0.10.1] — 2026-12-25

Contract repair and CI coverage for the extended catalogue.

### Fixed

- The enumerable C ABI surface is now PINNED to the frozen reference
  catalogue (`reference_count`), making the documented Phase 5
  freeze decision true in code: under the `extended` feature
  `GetLexerCount` reported the grown runtime catalogue (141) while
  the factory thunk table — generated from the frozen list — stopped
  at 139, an inconsistent surface that
  `abi_tests::factory_for_every_entry` failed on ("no factory for
  catalogue index 139"). `GetLexerCount`, `GetLexerName`,
  `GetLexerFactory` and index-based creation now serve exactly the
  reference's 139 in every build configuration; first-party lexers
  stay reachable by NAME through `CreateLexer` and by ID through
  `LexerNameFromID` (additive, non-enumerating reach — widening the
  enumerable surface remains an ABI v2 decision per
  `docs/abi-v2-decision.md`).
- clippy 1.101 repair: the new `almost_complete_range` lint fails
  the CI `-D warnings` gate on `hex.rs`'s five S-record record-type
  OR patterns; they are now exclusive byte ranges
  (`b'1'..=b'3'` etc.) with identical behaviour.

### Added

- The `extended` configuration is now CI-tested: the Linux job runs
  `cargo test --workspace --features extended` and the matching
  clippy gate (the feature that ships first-party lexers previously
  had no CI coverage at all), and the C ABI crate forwards the
  feature so its freeze contract is directly asserted —
  `abi_tests::extended_feature_does_not_widen_the_abi_catalogue`
  proves the runtime catalogue grows past 139 while the enumerable
  ABI stays pinned and `CreateLexer("hcl")` keeps working.

## [0.10.0] — 2026-12-25

Roadmap Phase 5 instalment 2: `hcl` (HashiCorp Configuration
Language, the Terraform language) joins the `extended` catalogue —
the second first-party lexer beyond the reference, at the full
ported-lexer evidence bar.

### Added — Phase 5, beyond the reference catalogue

- `hcl` (`SCLEX_HCL`, id 201): block types recognised case-sensitively
  at statement position (line start or after `{`/`}`; overridable word
  list 0 — resource/variable/output/module/provider/data/terraform/
  locals by default), value keywords anywhere (word list 1:
  true/false/null), `#` and `//` line comments plus `/* … */` block
  comments (restart-safe: a restart inside a block comment
  reconstructs it by scanning back for the nearest unmatched `/*` —
  a pure function of the bytes), single-line `"…"` strings with `\"`
  escapes (an unterminated quote styles to the line end, never across
  a restart boundary — the dockerfile discipline), `${…}`
  interpolation inside strings and heredocs (line-local), and
  `<<[-]DELIM` heredocs styled through the terminator line,
  restart-safe by the same styled back-scan reconstruction as
  `dockerfile`'s, with CRLF twins comparing content rather than
  terminators. Folding is brace-based and style-gated (only
  operator-styled braces count — braces inside strings, heredocs and
  comments never do), with each line's level derived from the
  previous line's STORED level word plus its own open/close delta —
  restart- and sliding-window-safe by construction — and
  `fold.compact` flagging blank lines.
- Evidence bar: three hand-verified fixtures in the differential
  manifest (blocks/nesting/folding, all three comment forms plus
  unterminated-string and embedded-comment edges, both heredoc forms
  with interpolation and a brace inside the body — styles verified by
  semantic region and fold levels exactly against spec-derived
  arrays), 12 unit tests including per-line restart convergence and
  full CRLF-twin style equality (a stricter bar than the campaign's
  own CRLF protocol), first-party metadata conformance
  (`lexerMetadata-firstparty.txt`, now two lexers), a README
  per-lexer row, SHA256SUMS regenerated, and full property-campaign
  coverage under the feature (5076 cases green; the campaign's
  language-soup and truncation documents splice the hcl fixtures).
- The lib.rs catalogue count assertions track 141 modules under the
  feature (139 reference + dockerfile + hcl); the C ABI catalogue
  stays frozen at the reference 139.

### Verified

- fmt, clippy `-D warnings` in BOTH feature configurations, 13 test
  binaries green in each, the campaign 0.75 s release, and both
  `no_std` builds (bare and `extended`) compile.

## [0.9.1] — 2026-12-25

The content-fed re-audit of every exemption ledger — the standing
evidence-integrity task since 0.9.0 — is COMPLETE
(docs/exemption-audit.md). The campaign got strictly stronger: nine
exemptions were removed and the checks they suppressed now run in
the default suite.

### Added

- `tools/build-probes.sh` — builds every reference probe from the
  committed `tools/*.cxx` sources. The audit found the prebuilt
  probe binaries were STALE: a pre-0.7.2 `probe_per_line` measured
  the seeded restart protocol instead of the campaign's fresh
  protocol and produced 59 false "reference stable / port bug"
  verdicts in the audit's first pass (DMIS doc #6: stale binary
  `0 level diffs`; the source-built probe measures `6 level diffs`
  — the reference is unstable there, the exemption honest). Probe
  binaries can no longer silently disagree with the probe contract
  in-tree.
- `@<path>` word-list loading for `tools/probe_crlf.cxx` (mirroring
  the other three probes) plus its committed build path — the audit
  drove it for 825 CRLF-twin replays.

### Changed — the campaign checks nine more lexers in full

- Removed from `RESTART_EXEMPT_LEXERS`: fsharp, inno, modula, perl,
  rust, scriptol — their bypass runs (all exemptions off, all 36
  cases each) collect zero violations, so the restart comparisons
  the ledger suppressed are restored to the default suite.
- Removed from `CRLF_SPLIT_EXEMPT_LEXERS`: fsharp, modula — same
  standard, on the CRLF twins.
- Removed from `WINDOW_EXEMPT_LEXERS`: cppnocase — zero violations
  with its window exemption bypassed. (`cpp` stays: its collected
  window violation ABORTS the reference itself,
  `std::out_of_range`, on the exact replay — see the ledger
  comment.)

### Verified — the whole ledger, honestly this time

- 93 lexer names swept with every skip list and exemption bypassed
  (`PROPERTY_CASE=<lexer> PROPERTY_COLLECT=1`); 1436 collected
  violation recipes replayed against the compiled Lexilla 5.6.0
  with the campaign's word-list CONTENTS, the fresh per-line
  protocol, byte-exact windows, and CRLF twins: 1358 replays
  diverge exactly like our port, 78 more abort inside the reference
  (`std::out_of_range` ×75, `std::length_error` ×3), and ZERO
  replays showed a stable reference where our port violates — no
  port bug was hiding behind any exemption. The full per-lexer
  evidence table (cases, phases, divergence maxima) is
  docs/exemption-audit.md.
- A third measurement-defect generation was found and closed during
  the audit: its first CRLF pass replayed the ORIGINAL document
  instead of the case's CRLF twin, under-measuring `\r`/`\n` splits
  until the campaign's twin transform was mirrored exactly. The
  replay driver now builds the twin.
- The `sorcins` ledger entry is real and re-confirmed (19 content-
  fed twin replays, every one splitting like our port) after an
  attempted removal failed the campaign — a wave-2 sweep had run
  the phantom name `sorcin`, matching no lexer, and made the entry
  look dead. Lesson recorded in the ledger: verify a name against
  the catalogue before declaring an entry dead.
- Full verification battery: fmt, clippy `-D warnings`, the release
  suite in both feature configurations (13 test binaries green
  each, campaign 0.75 s release / ~4 s debug), and both `no_std`
  builds (bare and `extended`) compile.

## [0.9.0] — 2026-12-24

Roadmap Phase 5 instalment 1: the `extended` feature opens the
catalogue beyond the reference (this batch independently converged
with the parallel session's 0.7.2/0.7.3 pin fixes — both found the
identical raku `valueAfter` and fortran `isPrevLine` root causes).

### Added — Phase 5, beyond the reference catalogue

- The opt-in `extended` feature: the default build keeps the exact
  reference catalogue (139, the observable C ABI contract); the Rust
  API appends first-party lexers after the frozen order through the
  new `Catalogue::new_const_extended` tail (const, OnceLock-free, as
  the Phase 7 no_std catalogue requires). First-party `SCLEX_*` ids
  allocate from 200 (the reference's highest is 142), documented in
  `constants.rs`.
- `dockerfile` (`SCLEX_DOCKERFILE`, id 200), the first first-party
  lexer, at the ported-lexer evidence bar: instructions
  case-insensitive at the first token of a logical line (overridable
  word list 0), `#` comments only at line start as Docker parses
  them, odd-trailing-backslash line continuations (even runs are
  escaped backslashes), single-line `"…"`/`'…'` strings, `$name` and
  `${name:-default}` variables, `--flag[=value]` parameters and the
  `AS` stage alias (word list 1), `<<[-]DELIM` heredocs styled
  through the terminator line — restart-safe by back-scan
  reconstruction over the styled bytes — and `FROM` stage folding
  with `fold.compact`.
- Evidence bar: three hand-verified fixtures in the differential
  manifest (byte-verified per style class), unit tests including
  per-line restart convergence, a 94.9 MB/s release throughput floor
  test, first-party metadata conformance
  (`lexerMetadata-firstparty.txt`, checked under the feature), a
  README per-lexer row, and full property-campaign coverage: the
  dockerfile documents pass every protocol check (determinism,
  per-line restart x2, sliding windows, CRLF) with
  campaign-generated configurations — 5040 cases green under the
  feature, 5004 without.

### Changed

- All three reference probes (`probe_per_line`, `probe_window`,
  `reference_dump`) accept `@<path>` word-list/props arguments
  loading file contents — campaign keyword lists are longer than some
  shells will pass as one argument. `probe_per_line.cxx` also
  regained its `props_has_fold` helper (the shipped binary had been
  built from an uncommitted tree).
- The campaign's exemption ledger carries an evidence-integrity
  annotation: the 0.7.1 adjudications fed keyword file PATHS to the
  probes (a harness-script defect — the raku:8 window verdict was
  corrected by a content-fed re-measure in the 0.7.3 batch); the
  content-fed re-audit of the rest of the ledger is the standing next
  convergence task.

## [0.8.0] — 2026-12-24

Roadmap Phase 7 (portability and reach), all four tasks landed:

- **`no_std` + `alloc` engine.** A `std` feature (default on) now
  gates the std conveniences; without it the engine is `no_std` +
  `alloc`. The 136 port files compile untouched in both modes
  (`extern crate alloc as std` keeps every `std::` path resolving;
  an `alloc_compat` glob supplies the bare `String`/`Vec`/`Box`/
  `ToString` the std prelude would). The global catalogue is a
  compile-time const slice — the `OnceLock` is gone and catalogue
  access is thread-safe by construction. `test_support` turned out
  alloc-clean and stays ungated; the Edit adapter's `Mutex` pins the
  `edit` feature to `std`.
- **WASM.** `crates/syntax-wasm`: the dependency-free
  `wasm32-unknown-unknown` example (bump allocator + trap panic
  handler confined to that crate — the engine keeps
  `forbid(unsafe_code)`), a generated one-fixture-per-lexer corpus
  (139 documents, `tools/gen_wasm_corpus.py`), a committed checksum
  table (`expected.txt`), a host parity test (`tests/wasm_parity.rs`)
  and a node harness (`tools/wasm_harness.js`). **wasm/host
  byte-parity: 139/139 lexers identical** (styles + fold levels +
  line states) — verified in CI on every push.
- **macOS CI.** A `macos-test` job mirrors the Linux job (fmt,
  clippy `-D warnings`, full tests, edit integration, the `.dylib`
  export check with Mach-O underscore tolerance, clang++ host
  round-trip, no_std build) on `macos-latest` (aarch64) and
  `macos-13` (x86_64).
- **ABI v2 decision recorded** (`docs/abi-v2-decision.md`): deferred
  with binding triggers (extended catalogue, refined-mode C demand,
  ENGINE-2 config stabilization) and binding constraints
  (additivity, typed mode flags, capability-announcing catalogue
  extension points, a frozen ABI suite from day one).

Differential battery byte-unchanged; the full workspace suite,
the no_std build and clippy `-D warnings` on both feature sets all
green.

## [0.7.3] — 2026-12-24

- **raku:8 — the last campaign pin — resolved; KNOWN_BUGS is empty.**
  The restart divergence was a genuine port bug: the C++ raku
  character sets use the reference's deprecated 4-argument
  `CharacterSet(base, set, size_)` constructor (the `0x80` is the
  ignored `size_`; `valueAfter` defaults to false), which the port
  mistranslated as `value_after=true` — every non-ASCII byte became
  a word/sigil/twigil/operator/special-var character. With the
  reference's actual setting, a word byte following a multi-byte
  character classifies as a standalone word, byte-identical to the
  reference (only raku uses that constructor form; audited).
- The same case's sliding-window divergence (first at byte 136:
  REGEX vs REGEX_VAR) is reference-faithful — the compiled reference
  diverges identically on the same window (`probe_window`: 2 style
  diffs, first at 136) — raku joined `WINDOW_EXEMPT_LEXERS`; the pin
  and its repro are removed.
- The property campaign now runs with zero pinned port bugs: every
  finding is either fixed (this release, 0.7.2, 0.7.1) or carries
  probe-measured reference-faithfulness evidence.

## [0.7.2] — 2026-12-24

- **fortran fold stability fix (campaign pins 29/31/32).** The
  `FoldFortranDoc` port reset `prev_word` at every line end but not
  `is_prev_line` — the reference resets both (`strcpy(prevWord, "");
  isPrevLine = false;`). A per-line restart's fold walks from the
  rewound line with the flag set; without the reset it stays set, so
  the `else if` / `else where` / `case` / `default` constructs'
  `levelCurrent--` (guarded by `!isPrevLine`) never fired and the
  line kept its pre-adjustment level (repro: EOF-truncations ending
  on `else if` — whole 0x400 vs per-line 0x401 while the compiled
  reference is stable). Whole-file walks start with the flag clear,
  so the differential battery is byte-unchanged; the three KNOWN_BUGS
  entries and their repro are removed.
- Probe repair: `tools/probe_per_line.cxx` lost its `props_has_fold`
  helper in the 0.7.1 merge union — the file did not compile; restored
  verbatim from the pre-merge lineage.
## [0.7.1] — 2026-12-24

Roadmap Phase 4 convergence (merged from two parallel batches): the
property campaign runs GREEN over all 139 lexers — 4896 deterministic
cases, every invariant check executed (no-panic, determinism,
per-line restart x2, sliding window, CRLF), zero violations
(`PROPERTY_COLLECT=1` re-verification), ~4 s in a debug build. Four
genuine port bugs fixed on the way (all probe-verified against the
compiled reference, all byte-unchanged on the differential battery),
one new port bug pinned with a repro, two campaign harness bugs
fixed, and the exemption ledger rebuilt from the campaign's own
configured cases. The dart/diff window livelocks pinned since 0.6.0
dissolved with the accessor repair (the skip list is empty); the
coffeescript/DMIS/ecl/eiffelkw/escript/f77 restart pins were
re-adjudicated as reference-faithful with the keyword CONTENTS fed to
the probes (the original adjudications had fed file paths) and moved
to the measured exemption sets. Un-pinning fortran surfaced a
previously-masked port bug — its EOF-truncation documents (#29, #31,
#32) leave the last line's fold level one step deeper per-line than
whole-file where the compiled reference is stable — now pinned with a
campaign-replication repro (`fortran_per_line_restart_bug`) alongside
the raku:8 pin (a one-byte word-classification divergence, also
probe-verified against a stable reference, with its order-dependence
diagnostic recorded).

Engine fixes (each verified against the compiled Lexilla 5.6.0):

- **`edifact` on truncated documents panicked** (campaign case
  `edifact:14`, an 8-byte `UNA:+.? ` EOF-truncation). Root cause: the
  Phase 6 step 2 right-sized style buffer still discriminated
  `colour_to`'s two write paths with the fixed 4000-byte
  `BUFFER_SIZE`, so a 9-byte UNA run on a short document overflowed
  the right-sized buffer. `colour_to` now checks the actual buffer
  capacity, and the direct-write path FLUSHES the pending bytes first —
  without that flush the direct write landed at the document's stale
  `end_styled` and repainted the document from the last flush
  position (this second defect corrupted every whole-file run with a
  single run longer than the remaining buffer — it masqueraded as 22
  `nimrod` restart violations before the flush was added).
- **`x12` styling aborted on negative lengths.** The port faithfully
  reproduces the reference's `pos_finish - t.pos` arithmetic, which
  goes negative when a re-lex window ends before the scanned ISA
  header; the reference's `std::string::replace` then throws
  `std::length_error` and ABORTS the reference harness (measured:
  `probe_per_line` exit SIGABRT — a reference self-defect). The
  ready-made host now keeps OUR no-panic promise: negative lengths
  write nothing, positive lengths clamp at the document end exactly
  like the reference's growable string.
- **`nncrontab` desynchronised on `%`/string transitions.** Three C++
  `break`s (exit the switch, fall to the loop's `i++`) had been
  translated as bare `continue`s in a `while` loop whose `i += 1` is
  the tail — each `continue` consumed a character without advancing
  `i`, shifting every subsequent style position. The whole-file run
  styled the second `%`-environment of the campaign's `nncrontab:4`
  document as default where the reference (and our fixed port) styles
  it as environment. The differential fixture battery caught the
  regression immediately and pinned the correct bytes.
- **`lot` folds missed the `LexerModule::Fold` rewind.** The
  reference's classic-module fold wrapper moves the fold span back
  one line before calling the folder; the LOT port was the one
  classic-with-folder lexer of the 64 missing it (a per-line re-fold
  of a document whose last line has no terminator left the last
  line's fold level at base while the whole-file run left it one
  level deep — campaign case `lot:20`, probe-verified stable in the
  reference exactly because of the rewind).

Campaign harness fixes (the campaign is part of the shipped test
surface, so its own bugs are test-suite bugs):

- **`make_config` could hang the campaign forever** on a lexer that
  declares exactly one property (`lua`, `dart`, `diff`, `escseq`,
  `markdown`, `nix`, `x12`, `zig`): the "1-2 random declared
  properties" draw demands `n` DISTINCT indices from a one-element
  pool whenever the coin comes up 2. First hit: `lua:11`, which
  silently blocked every collect-mode enumeration from lexer #68 on
  (the watchdog's progress made it look like a `lua:10` hang). The
  draw is now clamped AFTER the `below(2)` flip, preserving the rng
  stream and every previously-generated document byte-for-byte.
- The collect-mode summary honours `PROPERTY_SHOW` (default 12).
- `PROPERTY_LEXER_RANGE=<from>:<to>` bisects prefix-dependent
  behaviour without running all 139 lexers.
- `PROPERTY_TRACE` line-level tracing removed (the watchdog's
  progress plus `PROPERTY_CASE` pinpoint hangs better).

New pinned port bug (tracked, not yet fixed):

- `raku:8` — a whole-vs-per-line-restart divergence at exactly one
  byte (a word classified FUNCTION in the per-line run, DEFAULT in
  the whole run) where the reference is stable. The repro also
  documented the diagnostic lead: the divergence is order-dependent
  (a second run of the identical case in the same process passes),
  pointing at shared state in the raku/word-list path.

Probe tooling (committed, built against the vendored 5.6.0):

- `tools/probe_per_line.cxx` and `tools/probe_window.cxx` now accept
  the campaign's full configuration (up to 9 word-list slots, the
  property string) and respect a `fold=` property when present
  instead of force-setting `fold=1`.
- `tools/probe_levels.cxx` (new): runs the reference whole-file and
  per-line and prints both fold-level arrays unconditionally — the
  tool that exposed the reference's `LexerModule::Fold`
  one-line-back wrapper as the reason its per-line protocol is
  stable where a naive reading of `FoldLotDoc` says it should not
  be.

Exemption ledger rebuilt from measured evidence: every exemption in
`CRLF_SPLIT_EXEMPT_LEXERS` (58 lexers), `RESTART_EXEMPT_LEXERS` (60),
`FOLD_LEVEL_EXEMPT_LEXERS` (abaqus, indent), `WINDOW_EXEMPT_LEXERS`
(cpp, cppnocase, latex) now carries the 2026-12-24 classification
round: every failing campaign case was re-run against the compiled
reference with the campaign's exact document, CRLF twin, word lists
and properties. 406 of the 438 originally-collected violations were
measured reference-faithful instabilities; 22 were port bugs (4 fixed
in this release, 1 pinned, the rest dissolved once the accessor
flush defect was repaired); 10 were the reference's own abort class.
## [0.7.0] — 2026-12-24

Roadmap Phase 6, step 8 AND the Phase 6 closure
(`docs/benchmarks.md`, "Phase 6, step 8"). Behaviour-preserving (the
table is generated from the range table itself and a test asserts
every entry matches the binary search) and re-verified byte-exact by
the differential suite.

- The per-byte Unicode lookup. `categorise_character` ran a binary
  search over the whole Unicode range table (~12 comparisons) per
  byte, exactly like the reference's `CategoriseCharacter` with
  `std::lower_bound`. A 128-entry ASCII table makes it one load for
  ASCII; the reference still pays its search. Callers in word walks:
  visualprolog, julia, haskell, raku.
- Interleaved head-to-head: aggregate **0.982x -> 1.016x**
  (same-code re-run 0.995x), ours 91.0 -> 93.3-94.4 MB/s, wins
  19 -> 21-23, visualprolog **0.847x -> 2.003-2.019x**
  (`word_buffer_boundary` 49 -> 167 MB/s on the micro bench).
- **Phase 6 closed at parity.** The full-tree aggregate reads
  0.995-1.016x across same-code runs, from 0.75x when the phase
  began. Eight steps: read-path inlining, per-call costs, memcmp word
  lookups, two word-allocation sweeps, the per-byte multi-byte call,
  per-word kilobyte memsets, and the ASCII category table. The
  remaining sub-0.9 tail (the small-document fixed-cost class, the
  bouncy errorlist, haskell/julia/raku at 0.86-0.89x) is documented
  in `docs/benchmarks.md`, not chased.

## [0.6.6] — 2026-12-24

Roadmap Phase 6, step 7 (`docs/benchmarks.md`, "Phase 6, step 7").
Behaviour-preserving (callers stop at the returned length) and
re-verified byte-exact by the differential suite.

- Per-word kilobyte memsets. `GetCurrent` zero-fills its whole
  destination before copying the word (parity with the reference's
  `GetRange` memset) and callers scan for the NUL. New
  `get_current_len` / `get_current_lowered_len` copy the word,
  NUL-terminate it and return the length; nine 1000-byte-buffer sites
  converted (visualprolog, d, ecl x2, sas x2, coffeescript).
  progress keeps the zero-filled form deliberately: its fold reads
  bytes past the word length and the reference's zeroed tail is what
  those reads compare against.
- The CI gate gained an absolute floor (0.75x): a lexer measuring at
  or above 0.75x on the runner is never a confident regression,
  whatever the baseline read. tcmd's 33KB subset case reads
  0.74-0.86 on the runner against 0.9-2.0 locally; a 1.96x local
  baseline made the 0.55 relative threshold mathematically
  unreachable (the step-6 CI failed on it twice while its aggregate
  read a healthy 0.992-1.049). Real slides still fail both checks and
  the aggregate gate covers collective drift.
- The A/B pair's baseline run caught the reference 4.4% slow
  (1.049x inflated); ours stayed flat (92.2 -> 91.5 MB/s). Converted
  lexers: sas 1.06x -> 1.23x, ecl 0.97x -> 1.04x. The aggregate
  sits in the 0.99-1.05 band across steps 6-7 measurements.

## [0.6.5] — 2026-12-24

Roadmap Phase 6, step 6 (`docs/benchmarks.md`, "Phase 6, step 6").
Behaviour-preserving (an ASCII byte is one byte wide with the same
value the multi-byte query returns) and re-verified byte-exact by the
differential suite.

- The per-byte multi-byte call. The harness document reports UTF-8
  (like the reference's own test document), so
  `StyleContext::get_next_char` paid a dynamic
  `get_character_and_width` call for every byte of pure-ASCII text.
  Three lines read the next byte inline from the accessor window; only
  a non-ASCII lead byte (0x80+) pays the dynamic query now. The
  reference still pays its virtual call per byte.
- Interleaved head-to-head: aggregate **0.901x -> 0.987x** (0.985x on
  the same-code re-run), ours 82.5 -> 91.1-91.4 MB/s (+10.5%), median
  0.861 -> 0.923-0.935, wins 14 -> 20-21. Movers: ihex 0.96x ->
  1.72x, fsharp 0.92x -> 1.32x, cpp 0.81x -> 1.17x, indent 0.44x ->
  0.80x, avs 0.53x -> 0.88x, nix 0.64x -> 0.90x, tehex, PL/M,
  abaqus, edifact +0.2x. The subset baseline reads 1.026x — the first
  above-parity gate reading.
- The machinery in isolation: a bare `forward()` walk measured
  138 -> 176 MB/s (+27%).

## [0.6.4] — 2026-12-24

Roadmap Phase 6, step 5 (`docs/benchmarks.md`, "Phase 6, step 5").
Every change is behaviour-preserving and re-verified byte-exact by the
differential suite; the before/after numbers are an interleaved A/B
pair on one machine state.

- The last word allocations. Nineteen more lexers (asm, caml, csound,
  d, eiffel, fortran, inno, kix, matlab, metapost, mmixal, pov, r,
  rebol, ruby, smalltalk, spice, verilog, vhdl) built a lossy
  `String` (sometimes two: word + `word[1..]`) per word for compares,
  sub-style lookups or lexer state; all compare bytes now.
  ruby's `prev_word` state and collectors became `Vec<u8>`; matlab's
  fold keyword collector pushes bytes.
- Interleaved head-to-head: aggregate **0.894x -> 0.936x** (ours
  83.0 -> 84.2 MB/s), median 0.829 -> 0.847. Movers are exactly the
  converted lexers: powerpro 0.96x -> 1.70x, scriptol 0.74x ->
  1.05x, phpscript 1.55x -> 1.85x, eiffel 0.76x -> 1.03x, lout and
  hollywood +0.18x, COBOL and eiffelkw +0.17x, octave, matlab, r,
  ruby, spice +0.12-0.14x.
- Two silent sweep-rename bugs were caught by the audit before
  shipping (vhdl's folded-keyword lookups checking the wrong buffer,
  pov's directive check comparing the whole segment); both now use
  their own local word, and the differential suite re-ran green.

## [0.6.3] — 2026-12-23

Roadmap Phase 6, step 4 (`docs/benchmarks.md`, "Phase 6, step 4").
Every change is behaviour-preserving and re-verified byte-exact by the
differential suite; the before/after numbers are an interleaved A/B
pair on one machine state.

- The word paths stop allocating. Twelve lexers' pure keyword lookups
  (ada, asm, asn1, caml, forth, gap, inno, lisp, lout, mmixal, ps,
  sas) passed a lossy `String` per word to `in_list_str`; they now
  pass the word bytes to `in_list` (the reference compares raw bytes;
  ASCII keywords never match non-ASCII bytes, so the observable
  behaviour is identical).
- ada's three `Vec::new()`-then-push word builders became a
  stack-inline `SmallWord` (64 bytes inline, heap spill with identical
  behaviour for longer words); cmake/cobol/bash compare bytes via new
  `equal_case_insensitive_bytes`/`in_list_bytes` helpers; apdl's fold
  token, avs's `classify`, basic's keyword loop and visualprolog's
  word path dropped their per-word allocations.
- Interleaved head-to-head: A/B pairs on two boxes read 0.883x ->
  0.899x (previous sandbox) and 0.890x -> 0.894x (this box, with a
  0.880-0.894x same-code band); ours flat at 82.4 MB/s, median
  0.819 -> 0.829, wins 9 -> 14. Movers replicating on both boxes:
  ada 0.697x -> 0.898x, lisp 0.685x -> 0.827x, gap 0.704x -> 0.810x,
  cmake 0.610x -> 0.728x, clarion 0.626x -> 0.744x (plus SML
  0.51x -> 0.78x, ecl 0.94x -> 1.21x, zig 0.85x -> 1.06x on the
  previous box).
- The run-to-run noise band is documented in `docs/benchmarks.md`:
  identical code swung sinex 2.36x to 1.50x, r 1.01x to 0.68x, nimrod
  +0.0x to -0.4x and errorlist 0.61x to 0.89x across runs, and the
  aggregate ratio's same-code band (+-0.014x) is wider than this
  step's aggregate effect — so the record quotes pairs, medians, win
  counts and the per-lexer movers that replicate across boxes.

## [0.6.2] — 2026-12-23

Roadmap Phase 6, step 3 (`docs/benchmarks.md`, "Phase 6, step 3").
Every change is behaviour-preserving and re-verified byte-exact by the
differential suite; the before/after numbers are an interleaved A/B
pair on one machine state.

- The accessor byte readers (`char_at`, `safe_get_char_at`) keep only
  two compares and one index in their hot bodies; the refill moved to
  a `#[cold]` never-inlined tail. Previously the refill branch kept
  the readers out of per-byte read loops — every lexer paid a call per
  byte read. `StyleContext`'s per-byte methods carry `#[inline]` like
  the reference's header class (dropping `forward_set_state`'s hint
  alone cost clarion 17%).
- `WordList::in_list` compares with one length check + `memcmp` after
  truncating at the first NUL — the exact C-string semantics of the
  reference overload the hot lexers call.
- errorlist, html, metapost and raku searched substrings through
  per-position slice comparisons; they now scan for the first byte
  (autovectorised) and `starts_with`, like `string_view::find`.
  errorlist's recogniser runs ~10 substring tests per line:
  0.489x -> 0.887x.
- Interleaved head-to-head: aggregate **0.839x -> 0.887x** (ours
  77.9 -> 82.4 MB/s), median 0.780 -> 0.825, wins 6 -> 8; tcmd
  0.681x -> 1.037x (wins), errorlist 0.489x -> 0.887x, ihex/srec now
  win, xml 1.05x -> 1.38x, ruby 0.620x -> 0.809x, python
  0.936x -> 0.984x. Thirty lexers gain more than 0.1x; a band of
  about nineteen moves down 0.05-0.22x with the new code layout and
  is documented as such.

## [0.6.1] — 2026-12-23

Roadmap Phase 6, step 2 (`docs/benchmarks.md`, "Phase 6, step 2").
Every change is behaviour-preserving and re-verified byte-exact by the
differential suite; the before/after numbers come from a back-to-back
head-to-head pair.

- `LexAccessor::new` right-sizes both buffers to the document (the
  reference keeps them on the C++ stack): the 8 KiB of heap
  pre-zeroing per `lex()` call is gone, which tripled the tiny-document
  lexers (null 0.104x -> 0.355x, indent 0.114x -> 0.377x). The sizing
  lives entirely in the cold constructor: a first attempt that grew
  the buffers lazily inside `fill`/`colour_to` cost up to 16% on
  per-byte lexers through codegen alone, so those bodies keep their
  exact reference shapes.
- errorlist, props, diff, makefile, escseq and yaml reuse one line
  buffer per colourise call (`get_range_into_vec`) instead of a fresh
  `Vec` per line; errorlist's Microsoft-prefix test compares bytes
  instead of building a lossy `String` per line.
- Back-to-back head-to-head: aggregate **0.817x -> 0.841x** (ours
  76.1 -> 77.7 MB/s), median 0.762 -> 0.793, wins 4 -> 6; props
  0.485x -> 0.821x, diff 0.503x -> 0.896x, makefile 0.721x -> 1.011x
  (now wins), escseq 0.671x -> 0.836x, yaml 0.583x -> 0.756x.

## [0.6.0] — 2026-12-23

Roadmap Phase 4 machinery, reconciled onto the 0.5.1 lineage: the
property/stability campaign over all 139 lexers, the reference's own
instability surface measured for the first time, and the erlang
capacity clamp re-classified as observable (ledger L4 corrected).

- `tests/property_engine.rs`: the deterministic fuzz/stability
  campaign — per (lexer, document) pair over generated byte soup,
  language soup, EOF truncations and CRLF twins it asserts no-panic,
  no-hang (watchdog + progress channel), byte-determinism,
  whole-file == per-line restart, sliding-window re-lex and the CRLF
  discipline. Every failure reproduces from its printed seed
  (`PROPERTY_CASE=<lexer>:<doc>` re-runs one case). Runs `#[ignore]`d
  while the pinned convergence targets below are open.
- Probe tools committed: `tools/reference_stability_survey.py`,
  `tools/probe_per_line.cxx`, `tools/probe_window.cxx` — the
  measured basis for every exemption (44 lexers split `\r`/`\n`
  styles in the reference; the restart/window-unstable sets).
- Never-reproduce host fixes, classic mode observably unchanged:
  `TestDocument` line-state clamps (the COBOL/abaqus one-past
  reads), partial-UTF-8 EOF reads as NUL, `colour_to`'s assert
  aligned with the reference's shipped NDEBUG contract, and the cpp
  task-marker scan bounded at EOF (the reference loops forever).
- erlang: the `char cur[100]` truncation restored at all three
  classification sites (atoms, doc comments, preprocessor) —
  probed through the compiled reference, the truncation IS
  observable when a truncation prefix matches a crafted keyword
  (both corners pinned by the `erlang_capacity_clamp_cur100`
  fixture); refined mode grows instead. The L4 "not observable"
  claim is corrected with the measurements.
- Pinned convergence targets (L11): 7 restart-unstable port bugs
  (`coffeescript`, `DMIS`, `ecl`, `eiffelkw`, `escript`, `f77`,
  `fortran`) and 3 bounded-range hangs (`dart`, `diff`, `escseq`),
  each with a committed repro; the campaign converges by fixing
  them and removing their entries.
- The roadmap phase log is de-conflicted (a committed merge artifact
  had left contradictory rows for Phases 2/3/6).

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
