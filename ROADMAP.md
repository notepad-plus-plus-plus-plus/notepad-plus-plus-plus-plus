# notepadrust-syntax — The Roadmap to Surpass Scintilla

| | |
| --- | --- |
| **Status** | Adopted working plan. Living document — update per phase review. |
| **Date** | 2026-12-23 |
| **Reference inspected** | Scintilla `rel-5-7-0` (hg `d514f026a734`, released 2026-12-04): 74 core files, 40,020 lines in `src/`, plus platforms, docs, tests. Lexilla 5.6.x (the bundled, byte-exact ported reference; upstream cross-checked where noted): 125 lexer files, 139 catalogue names, 33 lexlib support files. |
| **Scope of this document** | The `notepadrust/Syntax` repository: the lexical engine (lexing, styling, folding, lexer configuration, lexer-facing ABI). Document/undo/selection/search are the `notepadrust/Edit` repository's domain; widgets and rendering are the application's. Section 9 defines the contracts we owe those layers and explicitly lists what is *not* ours to build. |
| **Prime directive** | The goal is **not** to reproduce Scintilla's quirks and bugs 1:1. The goal is to beat them in every corner: every recurring Scintilla bug class must be structurally impossible in our library, not merely absent today. |

---

## 1. Mission

Build the strongest syntax-highlighting engine in existence — the library that any editor (ours first, any other host second) plugs in when correctness, breadth, performance, and verifiability of lexing/styling/folding matter.

"Strongest" is defined measurably in section 2. The strategic pillars:

1. **Never lose the floor.** Today we hold a verified byte-exact port of the entire Lexilla catalogue — more verified than upstream itself. That floor (breadth + compatibility + verification) is never traded away for engine work.
2. **Fix the root causes, not the symptoms.** Scintilla's 27-year bug history (section 4.4) traces to a handful of structural decisions. We replace those decisions (section 6), which kills whole bug classes by construction.
3. **Verification is the product.** Every claim in this roadmap has an acceptance gate with a number attached. A feature without a differential, property, or conformance test does not ship.
4. **Exceed, don't match.** Where Scintilla has acknowledged gaps it calls "To Do" or "unlikely to do" (pattern styling, lexer composition, stream folding, user-defined languages), those are our roadmap deliverables (Phases 4–5).

---

## 2. Success criteria — the measurable end-state

The head-to-head ledger we commit to, against Scintilla 5.7.0 + Lexilla 5.6 as a single reference:

| Axis | Reference (verified) | Our target at roadmap completion |
| --- | --- | --- |
| Language breadth | 125 lexer files / 139 catalogue names | 125/139 preserved via the compatibility engine, **plus** ≥5 languages Lexilla does not have, shipped declaratively |
| Lexer test coverage | 62 of 139 names have example tests (45%); 65 of 125 files have **zero** tests | **100%** of catalogue names under differential + property suites |
| Verification automation | Scintilla has **no CI at all**; Lexilla CI covers 62 lexers, no edit-based tests, no DBCS, no invalid UTF-8, no perf gates | CI on Linux + Windows + macOS running: differential fixtures, upstream corpus, metadata conformance, C ABI conformance via a real C++ host on every platform, incremental-edit property suites, invalid-input corpora, fold-structure invariants, variance-aware perf gates, time-budgeted fuzz campaign |
| Style model | 1 style byte per character, hard 256-style ceiling, substyle/extended-style offset workarounds | Unbounded `u32` style IDs over span (run) storage; per-byte materialization only at compatibility boundaries |
| Lex restart state | One style byte at `start-1` + one `int` per line + hidden mutable lexer-object state; restarts only at line starts | Typed, serializable, comparable checkpoint state; restart at any checkpoint; convergence detection stops re-lexing when downstream state matches |
| Folding | Per-line `int`: 12-bit level (max 4095) + 2 flag bits; hand-written folder per lexer; folklore quality | Typed fold tree (unbounded depth, kinds, labels, stream folds) + declarative fold configurations; compatibility shim reproduces classic levels exactly |
| Configuration | Untyped string property bag; discovery = "searching the source code of lexers for GetProperty"; keyword semantics per-lexer folklore; silent drops | Schema-validated, typed, introspectable configuration for 100% of lexers; machine-readable style metadata for 100% of lexers; errors reported, never silently dropped |
| Unicode | Byte positions throughout; lexer UTF-8 correctness accidental; invalid bytes surfaced as `0xDC80+byte` sentinels; DBCS ad hoc | UTF-8-only engine core over a character-stream API; invalid bytes surface as typed tokens; DBCS handled by lossless boundary conversion (EncodeDetect); char↔byte position mapping layer |
| Concurrency | Official guidance: creating instances on different threads "should be avoided"; styling blocks the UI thread; no cancellation | Pure `&self` engine, `Send + Sync` by construction, host-scheduled with budgets/cancellation, snapshot-based reads; zero interior mutability without atomics |
| Derived-state transactionality | "Styling information is not stored in undo actions" (their own Design.html) | Engine emits span/fold/state deltas per edit; host can fold them into undo transactionally |
| Memory safety | 27 years of crash fixes; C++ with manual lifetime management | `unsafe` confined to the C ABI shim; all parsing on validated input; fuzzed |
| Performance | No gates, reference timings from "2 GHz Athlon" for eyeballing | Benchmarks with artifacts on every merge; variance-aware gates; whole-document throughput ≥ reference on priority languages; incremental re-lex windows in single-digit µs |

Each row is auditable at any time from CI artifacts. Section 4.3 documents how the reference numbers were established.

---

## 3. Where we stand today (all numbers CI-verified)

The `develop` branch today, as of commit `cdfa6c3` (CI run 51198887783, green on Linux and Windows):

**Breadth.** All 125 upstream lexer files ported — 139 catalogue names. Every lexer produces byte-identical styles and fold levels to the compiled C++ Lexilla reference.

**Verification (5 layers, all in CI, Linux + Windows):**
1. **1,109 differential fixtures** — generated by running the real C++ reference (`tools/reference_dump.cpp`) over a battery of documents; `cargo test` verifies byte-exactness with no C++ toolchain needed.
2. **231 upstream corpus documents** (the Lexilla example suite with its 462 `.styled`/`.folded` goldens, mirrored), whole-document and per-line, LF and CRLF.
3. **Metadata conformance** — the catalogue's lexer/style metadata diffs clean against upstream `lexerMetadata.txt`.
4. **ABI battery + real C++ host round-trip** — Rust-fabricated ABI tests plus an actual C++ consumer program compiled and run against our `syntax-cabi` on both CI platforms, exercising `CreateLexer` → `Lex`/`Fold` → style/fold byte equality.
5. **Edit-integration differential** — `SCI_COLOURISE`-equivalent style/fold bytes produced through the Edit crate's document/`LexState` equal the reference-document bytes for the same text (styles carried across the crate boundary, not just in-crate).

Plus: benchmarks (17 cases with JSON artifacts on every merge; whole-document lexing ~54 MB/s aggregate on a CI-class runner; 5-line re-lex window 1–3 µs = 0.0–18% of full-document cost, median +33% runner variance band documented in README), a 76/81-test workspace suite (default / `edit` feature), `clippy -D warnings` in both configurations, and a zero-dependency default build. The `edit` feature provides a one-way adapter implementing Edit's `LexerInstance` over any catalogue lexer.

**Honest gaps today:** the engine is a faithful *port* — it inherits Lexilla's architecture, which is Scintilla's architecture (section 6): per-byte styling, one-`int`-per-line state, line-granular restarts, string properties, no cancellation, fold levels as 12-bit ints. We are byte-exact equals of the reference on a far stronger verification foundation — but we are not yet *structurally better*. That is what this roadmap changes.

---

## 4. The reference: Scintilla 5.7.0 + Lexilla 5.6, inspected

### 4.1 What their 40,020 core lines do (architecture)

Scintilla's core is a document-editor component in three layers:

- **Data structures** — `CellBuffer` (gap buffer `SplitVector<char>` for bytes, a parallel `SplitVector<char> style` with **one style byte per character byte**; undo history stores "only the characters - not the formatting", CellBuffer.cxx:531), `RunStyles`/`SparseVector`/`Partitioning` (sparse run structures used for decorations and change-history editions — *not* for lexer styles), `PerLine` (per-line stores: markers, **fold levels as `SplitVector<int>`**, lexer line states, annotations, tab stops).
- **Document** — `Document` (3,640 lines): text + line index + watchers + styling dispatch. Lexing is a *pull* protocol: views call `EnsureStyledTo(pos)`; `Document` tracks an `endStyled` watermark that edits clamp backward (`ModifiedAt`), and re-lexes from `LineStartPosition(GetEndStyled())` by calling the attached `ILexer5`'s `Lex` then `Fold` — seeded by exactly one byte: `styleStart = StyleAt(start-1)` (Document.cxx:76–102, verified directly). A `performingStyle` flag guards reentrancy ("fold points are discovered while performing styling and the folding code looks for child lines which may trigger styling").
- **Editor/view stack** — `Editor` (9,155 lines, ~470 SCI messages), `ScintillaBase` (lexer bridge via `LexState` + autocomplete/calltips), `EditView`/`MarginView`/`PositionCache` (rendering, layout caching, fold-margin glyphs), `ViewStyle` (**`basicStyleSize = 256`** — the 8-bit style byte is the hard ceiling; "extended styles" above 255 exist only as offset channels for margins/annotations), `Selection`, `ContractionState` (fold *visibility* — view state, correctly separated from levels).

The lexer side (Lexilla) is a separate library since 5.0: `ILexer5` + 33 `lexlib` support files (`LexAccessor`, `StyleContext`, `WordList`, `PropSetSimple`, `OptionSet`, `SubStyles`, `SparseState`, `CharacterSet`, `CharacterCategory`, …) + 125 lexer files implementing hand-written state machines that write **style bytes per position** and **fold-level ints per line** through the `IDocument` write interface.

The critical fact for our design: **the only lexer-coupled object in the entire view stack is `LexState`**. Everything downstream consumes four flat products — a style byte per position, an `int` level per line, an `int` state per line, and marker/indicator/annotation overlays. A host that produces better versions of those products (plus deltas) can replace Scintilla's whole styling pipeline without touching rendering.

### 4.2 The consumption contract (what any Scintilla-compatible host reads)

- Style bytes: per-position probes (`StyleAt`, `StyleIndexAt`), bulk extraction (`GetStyleRange` into per-line layout copies, `SCI_GETSTYLEDTEXT` interleaved — deprecated as "not safe for huge documents"), change notification via `SC_MOD_CHANGESTYLE` + a style clock.
- Styling triggers: `EnsureStyledTo` / `SCN_STYLENEEDED` (container styling: "Scintilla will always ask to style whole lines"), `SCI_COLOURISE` (synchronous poke), idle-styling modes with time budgets (0.005–0.02 s per batch).
- Fold levels: `GetFoldLevel`, `GetLastChild`/`GetFoldParent`/`GetHighlightDelimiters` (which trigger "progressively larger" styling blocks: 1.2× growth), `SC_MOD_CHANGEFOLD` with `foldLevelNow/foldLevelPrev`. Level semantics: 12-bit number (max 4095), `WHITEFLAG`, `HEADERFLAG`.
- Per-line lexer state: `GetLineState`/`SetLineState` — a single `int` per line.
- Styling timing: lazy pull, time-budgeted, view-driven; a lexer must tolerate being called for arbitrary `[start,end)` with only the pre-call style byte and line states as seeds.

### 4.3 Their verification story (the baseline we must exceed)

Verified by direct inspection (Scintilla `rel-5-7-0`, Lexilla upstream test tree):

- **Scintilla has no CI at all.** No workflow files of any kind exist in the tree; tests run only on developer machines.
- Scintilla tests: ~53 headless Catch2 unit cases (16 files, ~2,000 assertions) over internal data structures (buffers, undo, runs, partitions, selection, geometry — *not* styling, *not* the editor, *not* lexers); 256 functional `unittest` methods that drive the real Windows DLL through a **live GUI window** (Windows-only, never automated); 9 performance tests that print timings with zero thresholds; 12 Win32 marshalling tests (the only place DBCS text is asserted, at the API layer); a GTK-only `.gir` golden diff (the only golden file in the project).
- Lexilla tests (the strongest part of the ecosystem, run on CI on 3 OSes): 11 lexlib unit cases; `TestLexers` — 231 example documents with `.styled`/`.folded` goldens covering **62 of 139 lexer names (45%)**; whole-vs-per-line and LF-vs-CRLF self-consistency; ILexer5 contract smoke tests; style-metadata golden check.
- **65 of 125 lexer files have zero example tests**, including LexHaskell, LexLisp, all three LexBasic variants, LexHex, LexEiffel, LexTeX, LexNull. Untested sibling modules exist even in covered files (`xml`, `phpscript`, `cppnocase`).
- Not tested **anywhere** in their ecosystem: incremental re-lex after edits or undo/redo, DBCS lexing (their own `TestDocument` hardcodes UTF-8 and carries literal `// TODO: invalid UTF-8` comments), invalid-UTF-8 lexing, folding after edits, fold-contraction behaviour, bidirectional text, IME composition, rendering/layout, performance thresholds, fuzzing, threading.

For scale: we already run 1,109 byte-exact differential fixtures plus the 231-document corpus on every push, on two platforms. Their strongest single dimension (Lexilla's goldens) is a subset of what we already do; every other dimension in the list above is currently open — Phase 7 closes all of them.

### 4.4 Their recurring bug taxonomy (27 years of release notes, classified)

 Fifteen recurring classes, each traced to a structural root cause. These are the bugs our design must make impossible — the full class-by-class table with our fixes is section 7.

1. **Fold-state corruption after edits near folds** — fold levels (document data) and contraction state (view data) maintained by separate subsystems that must be reconciled after every edit; deleting/cutting near folds "could lead to text being irretrievably hidden" (1.39–3.7.3, recurring for ~15 years).
2. **Per-lexer folding logic bugs** — every folder is a hand-written state machine; Fortran (features removed over bugs: 3.4.0), VHDL hang (3.5.4), JSON resume level (3.7.1), Python final line (2.28), SQL (2.23/3.2.3), Matlab (4.0.0/4.0.2 rewrites).
3. **UTF-8/DBCS byte-vs-character bugs** — the document is a raw byte array; every algorithm decodes defensively and each got it wrong at least once (1.75, 1.79, 4.1.0, 5.1.1, 5.5.7 …).
4. **IME/composition bugs** — 104 history mentions; composition is a foreign overlay that doesn't fit the insert/undo model (indicator slots 32–35 reserved just for IME rendering).
5. **Undo coalescing heuristics + non-transactional derived state** — coalescing guesses intent (1.24, 1.37, 1.75); styles/folds/indicators are not stored in undo actions, so everything else must re-sync after undo/redo and periodically fails (5.5.9 "Fix lexing after undo at end of document"; 5.4.2→5.4.3 an undo memory optimization broke redo within one release).
6. **Style staleness / incremental edge cases** — the `endStyled` watermark + line-restart protocol + hidden lexer-object state produce stale or wrong styles in corners (3.5.0, 3.6.7, 3.3.2, 4.2.2's 1024-char limit bug).
7. **The 8-bit style byte ceiling** — indicator bits lived in style bytes until 1.74, substyles (3.4.0) exist only because of the ceiling, extended-style offsets paper over it; the limit is baked into every structure.
8. **Rectangular selection & virtual space** — an emulation over a linear selection model; six-at-once bug fixes in 2.02, then 2.10, 3.2.0, 3.5.0, 5.5.8, 5.7.0.
9. **Line ends** — CRLF is two bytes (styles can mismatch across it: 4.3.3), caret can't go between CR and LF, Unicode line ends need option + per-lexer opt-in; `SCI_CONVERTEOLS` regressions as late as 5.6.1.
10. **Large documents / long lines** — crash fixes for 64K (1.49) and 8000-char (3.2.4) lines; 2 GB default ceiling requiring `SC_DOCUMENTOPTION_TEXT_LARGE`; `SCI_GETSTYLEDTEXT` deprecated as "not safe for huge documents"; uniform line height "for performance".
11. **Threading** — official guidance (5.4.2): creating instances on different threads "should be avoided"; their own new multithreaded wrap raced in 5.6.4→5.6.6.
12. **Platform-layer drift** — GDI vs DirectWrite vs Pango/Qt/CoreText each re-implement text drawing/IME/clipboard; DBCS display broken in D2D mode for years (3.3.1/3.3.2); a13y crashes 3.7.2–3.7.4.
13. **Configuration strings** — untyped property bags; property discovery is literally "searching the source code of lexers"; names were inconsistent until a convention was defined in 1.67; silent drops of unknown properties.
14. **Annotation / marker / indicator bookkeeping** — line-attached metadata against a shifting line array; end-of-document off-by-ones repeatedly (3.4.0 annotations deleted on wrong line, 3.0.3 annotation crash, 3.2.3 indicator hang, 3.5.7 marker delete performance).
15. **Bidirectional text** — still "experimental and incomplete" after 5 years (4.1.0 → 5.7.0); virtual space documented as broken with bidi.

**Meta-class: memory safety.** 168+ crash-fix entries across the history, from buffer overruns (1.22, 1.59) to a macOS scroll crash fixed in 5.7.0 itself. This is a C++ codebase problem we simply do not have — but only if we keep `unsafe` confined to the ABI shim and fuzz the parsing paths (Phase 7).

### 4.5 Their own acknowledged gaps (ScintillaToDo, unfixed as of 5.7.0)

Quoted from `doc/ScintillaToDo.html`: "good folding for languages that inherited poor folding from another language's folding code"; "simple pattern based styling"; different-height lines "based upon tallest text" (a view-layer restriction); "composition of lexing for mixed languages … by combining lexers"; "stream folding which could be used to fold up the contents of HTML elements". The first, second, fourth, and fifth are **lexer-engine items** and are delivered by Phases 4 and 5 of this roadmap. The third is a view-layer item (Section 9, Edit-side requirement). Their "unlikely to do" list is empty of anything we want.

### 4.6 Their documented hard limits (exact numbers)

- 256 styles (byte 0–255); predefined 32–39; extended styles above 255 via `SCI_ALLOCATEEXTENDEDSTYLES`; substyles contiguous, freed only all-at-once, typically 64.
- 44 indicators (0–43: lexers 0–7, containers 8–31, IME 32–35, change history 36–43); 32 markers; 5 margins (0–4); 9 keyword lists (0–8).
- Fold level: 12-bit number (0–4095) + `WHITEFLAG` + `HEADERFLAG` in a 32-bit per-line int.
- Positions are **bytes** ("'character' normally refers to a byte"); 2 GB default document limit; character indexes "only supported for UTF-8 documents"; `SCI_POSITIONRELATIVE` past end returns magic `0`.
- Invalid UTF-8 surfaces as `0xDC80+byteValue` sentinels, "not valid Unicode code points"; non-regex DBCS search is always case-sensitive; `SCI_GETWORDCHARS` "will not return meaningful values for 0x80 and above" in multibyte encodings.
- Property strings: case-sensitive keys where "extra spaces … are significant"; zero-length values "do nothing"; keyword semantics "entirely up to the lexer".
- Undo collects "until memory runs out"; styles/folds not in undo; uniform line height from the tallest style.

---

## 5. Capability map — every Scintilla class, file by file, and our disposition

Dispositions: **PORTED** = byte-exact in `notepadrust-syntax` today; **ENGINE-2** = superseded by the v2 engine (section 6); **EDIT** = belongs to the `notepadrust/Edit` repository (contract defined, work not ours); **APP** = application/view layer; **N/A** = not applicable to our stack.

### 5.1 Core `src/` — 74 files, 40,020 lines

| Scintilla file (lines) | Role | Disposition |
| --- | --- | --- |
| `Document.cxx/.h` (3,640+750) | Text, line index, watchers, styling dispatch (`endStyled` watermark, `EnsureStyledTo`, `ModifiedAt`) | **ENGINE-2** contract; host side is **EDIT**; our `edit_adapter` + `test_support` implement the lexer-facing half today |
| `CellBuffer.cxx/.h` (1,382+226) | Gap buffer, per-byte style vector, undo history hookup; "only the characters - not the formatting" | **EDIT**; per-byte styling replaced by **ENGINE-2** spans; style-in-undo contract → section 9 |
| `RunStyles.cxx` (326) | Sparse run-length value store (used for decorations/editions, *not* lexer styles) | **ENGINE-2** — the span store is our native answer; classic port kept for reference semantics |
| `SplitVector.h` (334), `Partitioning.h` (238), `SparseVector.h` (224) | Gap buffer + step-pending partitions + sparse positional values | **EDIT** (their text storage); **ENGINE-2** designs its own span index informed by these |
| `PerLine.cxx/.h` (553+130) | Per-line stores: markers, fold levels (`SplitVector<int>`), lexer line states, annotations, tab stops | Levels + line states are lexer products: **ENGINE-2** (checkpoints + fold tree supersede); markers/annotations/tab stops are **EDIT** |
| `ContractionState.cxx` (421) | Fold visibility/display mapping (view state, correctly separated) | **EDIT** — separation preserved in our design |
| `ChangeHistory.cxx` (503), `UndoHistory.cxx` (645) | Undo actions (text only); change editions for the margin | **EDIT**; our per-edit deltas make styling transactional-capable (section 9) |
| `CharacterCategoryMap.cxx` (4,385) + `CharacterType.h` | Unicode general categories (17.0.0) + UAX #31 identifiers + ASCII predicates | **PORTED** (byte-exact: `character_category*.rs`, `character_set.rs`) |
| `UniConversion.cxx/.h` (458) | UTF-8 encode/decode helpers | **PORTED** (runtime + `test_support`) |
| `CharClassify.cxx/.h` | Word/whitespace/punctuation classification (default sets) | **PORTED** semantics; **ENGINE-2** supersedes with category-based classification |
| `DBCS.cxx/.h` (134) | DBCS lead/trail tables for cp932/936/949/950/1361 | Boundary conversion → EncodeDetect + **ENGINE-2** UTF-8-only core (section 6.9) |
| `CaseConvert.cxx` (798) + `CaseFolder.cxx` | Embedded Unicode case tables (generated) | Classic: byte-exact ASCII folding **PORTED**; full Unicode case → **ENGINE-2** need (case-insensitive lexers over non-ASCII, section 6.8) |
| `ScintillaBase.cxx/.h` (1,169+109) | Lexer bridge (`LexState`), autocomplete, calltips, context menu | Lexer bridge = **PORTED** counterpart (`edit_adapter`, `syntax-cabi` host tests); autocomplete/calltips = **APP** |
| `Editor.cxx/.h` (9,155+761) | The editing engine: ~470 SCI messages, styling orchestration (`StyleAreaBounded`, idle budgets) | **EDIT**/**APP**; the styling-orchestration protocol is replaced by **ENGINE-2** host scheduling |
| `EditView.cxx` (2,889) | Text painting, run segmentation (`BreakFinder`), indicators, fold lines | **APP**; consumes our spans via the v2 layout API (section 6.10) |
| `MarginView.cxx` (526) | Margins, fold glyphs (`FoldingMark`), line numbers | **APP**; fed by our fold tree |
| `PositionCache.cxx` (1,245) | Line layouts, position cache, special representations | **APP**; v2 span queries designed to serve layout (`spans_in(range)`) |
| `ViewStyle.cxx/.h` (811+261) + `Style.cxx/.h` | Visual style definitions — `basicStyleSize = 256`, the byte ceiling | **APP**; our metadata registry feeds it; byte ceiling gone in **ENGINE-2** |
| `LineMarker.cxx` (601), `Indicator.cxx` (328), `XPM.cxx` (328) | Marker/indicator/image rendering | **APP** |
| `Selection.cxx` (629) | Multi-selection, rectangle emulation, virtual space | **EDIT** |
| `RESearch.cxx` (935) | POSIX-lite regex NFA (search only) | **EDIT** (search is Edit's domain; already being made incremental there) |
| `AutoComplete.cxx` (313), `CallTip.cxx` (352) | UX widgets | **APP** |
| `KeyMap.cxx` (176) | Key bindings | **APP** |
| `Geometry.cxx/.h`, `Position.h`, `Platform.h` | Types + platform abstraction | **APP** |
| `EditModel.cxx/.h` (192+119) | Shared editor state (braces, hotspots, contraction handle) | **EDIT**/**APP** |
| `UniqueString.cxx`, `ElapsedPeriod.h`, `Debugging.h` | Utilities | N/A |
| `EditThreads.h` (via `RunThreads.h`) | Worker-thread pool for layout | **APP**; our engine is host-scheduled instead |

### 5.2 `lexlib/` — 33 files (the lexer support library — our direct counterpart)

**PORTED — all of it**, byte-exact, as the classic runtime in `crates/syntax/src/`:

`CatalogueModules` → `lexer_module.rs` catalogue (125 files / 139 names); `LexerBase`/`LexerSimple`/`DefaultLexer`/`LexerModule` → `lexer_module.rs`; `LexAccessor` → `lex_accessor.rs`; `Accessor` → legacy path in the same module; `StyleContext` → `style_context.rs`; `WordList` → `word_list.rs`; `InList` → `in_list.rs`; `CharacterSet` → `character_set.rs`; `CharacterCategory` → `character_category.rs` (+ generated table); `PropSetSimple` → `prop_set.rs`; `OptionSet` → `option_set.rs`; `SparseState` → `sparse_state.rs`; `SubStyles` → `sub_styles.rs`; `StringCopy` → Rust string safety by construction.

Disposition going forward: **frozen in maintenance** (parity fixes only, when upstream moves), superseded for new work by **ENGINE-2**'s typed API.

### 5.3 Lexers — 125 files / 139 names

**PORTED — 100%, byte-exact, 1,109 differential fixtures.** Upstream's own test coverage of these is 45% (62/139 names, 65 files with zero tests) — ours is 100%. Going forward: priority languages migrate to v2 implementations (Phase 2–3), each gated by differential parity against this port + the C++ reference; the remainder stay served by the classic engine until migrated. Nothing ever leaves the catalogue.

### 5.4 `include/` — the public contracts

- `ILexer.h` (ILexer1–5), `Sci_Position.h` — the lexer ABI: **PORTED** as `syntax-cabi` (Lexilla drop-in: `CreateLexer`, `LexerNameFromID`, `GetLexerCount`/`Name`/`Factory`), verified by a real C++ host on Linux + Windows CI.
- `Scintilla.h` / `.iface` / `ScintillaMessages` / `ScintillaTypes` / `ScintillaStructures` — the editor message API: **EDIT**/APP; only the styling/folding subset concerns us (section 4.2).
- `ScintillaCall.h`, `ScintillaWidget.h` — host bindings: **APP**.

### 5.5 Platforms (`win32/` 14 files, `gtk/` 8, `cocoa/` 10, `qt/` 4) and `test/`

Platform widgets: **APP** (not in our stack). Tests: superseded wholesale by our verification suite (section 4.3 vs section 3).

### 5.6 What this map says

Of Scintilla's ~70k core+lexer lines, the **lexical half is already ours and better-verified**; the document half is Edit's; the rendering half is the app's. The single highest-leverage engineering target is the one class of their code that everything else merely *consumes*: the styling/folding model itself (per-byte styles, watermark protocol, per-line ints, string config). Replacing that model — while keeping byte-exact compatibility as an output format — is Phases 1–4.

---

## 6. Target architecture — Syntax 2.0 ("ENGINE-2")

### 6.0 The one-sentence model

> The engine becomes a **pure function**: `(text snapshot, configuration, checkpoint states, range, budget) → (style spans, fold tree, updated checkpoints, deltas)` — with **typed state**, **unbounded styles**, **convergence detection**, and **no hidden mutable state** — while the byte-exact classic engine remains the compatibility floor and the differential oracle.

### 6.1 The twelve structural fixes

Each pillar names the Scintilla weakness it removes (taxonomy §4.4, limits §4.6):

**P1 — Span styling, unbounded style IDs.** Styles are `u32` IDs over run-length **spans**, never per-byte. The 256 ceiling, substyle contiguity, extended-style offsets, indicator-bit history, and "GETSTYLEDTEXT not safe for huge documents" all die at once. Span storage targets O(log n) point queries, O(k + log n) range reads (k = runs in range), bulk-append for whole-document passes. Style byte materialization exists **only** at compatibility boundaries (Lexilla ABI, classic output) and is measured to cost no more than per-byte writes do today.

**P2 — Typed checkpoint state.** Every lexer declares its state type: `Clone + PartialEq + Serialize + Send + 'static`. The engine stores states sparsely at checkpoints (`SparseState` generalized). Deep states (C++ `#ifdef` inactive-code tracking, LaTeX nesting, HTML context stacks) become fully captured and comparable — replacing "one `int` per line + hidden lexer-object fields". States are versioned blobs, so hosts can persist them per file and restore on reopen (Scintilla cannot express this at all).

**P3 — Restart at any checkpoint.** No line-start-only protocol, no `endStyled` watermark exposed to hosts. Edits invalidate a computed interval; re-lex resumes at the nearest preceding checkpoint at any position. Line-anchored states remain available as a compatibility mode for the classic engine.

**P4 — Convergence detection.** Because states are `PartialEq`, incremental re-lex runs until the state at a downstream checkpoint equals the previously stored one, then **stops and declares the remainder unchanged**. Classic engines re-style to whatever end the host asked for. This is the single biggest incremental-work win available, and it is impossible in Scintilla's design (state not comparable, not fully captured).

**P5 — Pure engine, host-scheduled.** The engine is `&self`, `Send + Sync`, no interior mutability without atomics, no threads of its own. Lexing takes a **budget** (time/byte quota, cancellation flag) and returns **resumable** progress: `(styled_upto, next_checkpoint)`. Hosts schedule (UI thread with slices, worker thread, viewport-first then background — their idle-styling modes become trivial policies on top). Scintilla's thread guidance ("should be avoided") and UI-thread hangs become a non-topic.

**P6 — Transactional deltas.** Every engine call returns the exact **delta** (changed span ranges, fold-tree diffs, checkpoint updates). Hosts can apply, mirror, and — with Edit-side support — fold into undo. This is the fix for their root admission "Styling information is not stored in undo actions": derived state becomes transactional *data*, not a side effect to be re-synced.

**P7 — Typed fold trees + declarative folding.** Folding becomes a **tree of regions** (start, end, kind, optional label), unbounded depth, no 12-bit ceiling, no flag bits — whitespace/header are data, not bits. Most classic folders are bracket/keyword/indent counters; v2 replaces per-lexer folklore with **declarative fold configurations** (keywords that open/close, bracket pairs, indent sensitivity), falling back to the classic folder for exactness during migration. Stream folds (their ToDo #5: HTML element contents) fall out of region ranges naturally. A shim reproduces classic SC_FOLDLEVEL ints exactly where a host wants them.

**P8 — Schema-validated configuration.** Properties become typed descriptors (name, type, default, range, description) published by every lexer — OptionSet made universal and mandatory. Unknown or out-of-range settings produce **errors**, never silent drops. Keyword lists get declared names and semantics, not positional folklore ("HTML set 3 = Python" — a fact currently only in source comments). Style metadata (id, name, description, tags) becomes complete for 100% of lexers and machine-readable.

**P9 — UTF-8 core, typed invalidity.** The engine consumes validated UTF-8 through a character-stream API; invalid bytes surface as an `Invalid(byte)` token — a typed error, not a `0xDC80` sentinel codepoint. DBCS documents are converted at the boundary (lossless, via EncodeDetect) instead of leaking 1990s code-page semantics into every algorithm. A char↔byte position mapping layer serves hosts with byte-facing APIs. Every lexer runs the same decoding — UTF-8 correctness stops being accidental.

**P10 — Lexer composition.** Embedded languages (HTML containing JS/CSS/PHP; ASP inside COBOL; SQL in template strings) become **first-class compositions**: a composite lexer delegates ranges to sub-lexers, with state = the composite of sub-states. TheirToDo #4, plus the fix for the 2,400-line HTML mega-lexer where five languages' keyword sets are positional folklore.

**P11 — Declarative PatternLexer.** A rules-based engine (keyword sets with styles, simple block/escape constructs, bracket awareness) for config formats and simple languages — authorable **without Rust**, as data. This delivers their ToDo #2 and unlocks what Scintilla has never had in-core: user-defined languages (the feature Notepad++ bolted on as UDL at the app layer). New languages Lexilla lacks (verified absent: graphql, hcl/terraform, just, protobuf, thrift, solidity, mojo, gleam, prisma) ship as declarative data — breadth grows without porting burden.

**P12 — Verification supremacy.** The engine is born with the test harness: differential vs classic + C++ reference, incremental-property suites (any edit sequence → re-lex result == from-scratch result), invalid-input corpora, fold-structure invariants, perf gates, fuzz campaigns. Section 8 encodes this per phase; the baseline to beat is section 4.3.

### 6.2 Crate layout (indicative; final naming is Phase-1 work)

```
notepadrust/Syntax
├── crates/syntax            # the classic engine (today's crate) — maintenance mode,
│   │                        #   byte-exact Lexilla parity, the oracle; never removed
│   ├── src/lexers/          # 125 lexer ports (139 names)
│   └── src/{word_list,style_context,...}.rs   # lexlib runtime (frozen)
├── crates/syntax-engine/    # NEW — v2: SourceText, StyleSink, spans, states,
│   │                        #   checkpoints, convergence, budgets, fold trees,
│   │                        #   config schema, PatternLexer, CompositeLexer
│   └── ...                  #   zero dependencies, no_std-friendly core where practical
├── crates/syntax-cabi/      # Lexilla-compatible C ABI (drop-in) + future v2 ABI
└── tools/                   # generators (existing) + state-extraction tooling (Phase 3)
```

Routing lives in the catalogue facade: ask v2 first; fall back to the classic engine per lexer name. The catalogue is the compatibility guarantee — no name ever stops resolving.

### 6.3 The engine interface (design targets, not final signatures)

```rust
/// Host's immutable view over text. Cheap to clone/snapshot; may wrap
/// Edit's document or a plain buffer in tests.
pub trait SourceText {
    fn len_bytes(&self) -> usize;
    fn slice_bytes(&self, range: Range<usize>) -> &[u8];      // validated UTF-8
    fn line_span(&self, line: usize) -> Range<usize>;
    fn line_count(&self) -> usize;
    fn position_map(&self) -> &dyn PositionMap;                // char<->byte
}

/// Sink receives styles/folds as spans; never per-byte.
pub trait StyleSink {
    fn style(&mut self, range: Range<usize>, style: StyleId); // StyleId = u32
    fn fold(&mut self, region: FoldRegion);
    fn decoration(&mut self, kind: DecorationKind, range: Range<usize>, value: u32);
}

pub trait Lexer2: Send + Sync {
    fn id(&self) -> &'static str;
    fn config_schema(&self) -> &'static ConfigSchema;          // P8
    /// Pure: lex `range`, seeded by `state`; emit through `sink`;
    /// return progress + updated state (never mutates self).
    fn lex(&self, text: &dyn SourceText, range: Range<usize>,
           seed: &LexStateBlob, sink: &mut dyn StyleSink,
           budget: &mut Budget) -> Step<Self::Progress>;
    fn decode_state(&self, blob: &LexStateBlob) -> Box<dyn AnyState>; // P2, versioned
    // folds derived from spans via declarative FoldConfig (P7), or classic shim
}
```

Design rules: object-safe by default (catalogue over `dyn Lexer2`); states are erased-but-typed blobs (`AnyState: Clone + PartialEq + Serialize`); every public type `Send + Sync`; `Budget` carries a deadline/token checked at safe loop boundaries (every buffer refill, every line).

### 6.4 Compatibility strategy — "the floor never drops"

1. **Classic stays authoritative for parity.** All 1,109 fixtures + 231-doc corpus keep running against the classic engine on every push, forever.
2. **v2 ships behind routing.** A lexer "moves to v2" only when its v2 implementation passes the full differential suite (v2 == classic == C++ reference) plus the incremental property suite on that lexer's fixtures and corpora.
3. **Byte-exact outputs remain available**: `style_byte_at(pos)`, `fold_level_ints(line)` shims materialize v2 spans into classic formats for Lexilla-ABI hosts and Edit's current byte-based API — measured, so compatibility costs are visible.
4. **Upstream tracking.** When Lexilla releases (5.7+), the classic engine absorbs changes via the existing regen tools first (parity restored), then v2 picks them up differentially. The tracking procedure is mechanical because our tools already generate from the C++ sources.

### 6.5 What deliberately stays Scintilla-shaped

Nothing user-visible: only the **output formats** (style bytes 0–255, SC_FOLDLEVEL ints, the ILexer5 ABI, `IDocument` write protocol) are preserved as compatibility shims. Internals are replaced wholesale. Where Scintilla output itself encodes a bug we will not reproduce (e.g. fold-level quirks of a specific folder), the v2 tree exposes the correct structure and the shim emits classic bytes only for classic-mode hosts — differences documented, never silent.

### 6.6–6.12 The remaining pillars in one line each

- **6.6 Threading:** no locks in the engine; hosts share snapshots; tests run the whole catalogue multi-threaded under a race detector (Phase 7) — the bug class 11 fix.
- **6.7 Budgets:** every lexer loop checks the budget; resumable by construction; UI-thread slices are a host policy — bug class 10's hang fix.
- **6.8 Unicode:** one decoding layer for all lexers; category-based word classification everywhere; Unicode-aware case-insensitive keywords for nocase lexers (today they are ASCII-only in places — verified limitation to fix, not preserve); grapheme-cluster-aware segmentation for the position map (their own `Document::SafeSegment` TODO).
- **6.9 DBCS:** conversion at the boundary; the engine never sees raw DBCS; round-trip tests per code page (932/936/949/950/1361).
- **6.10 Layout-facing API:** `spans_in(range)`, `style_at`, `fold_regions_in` — designed so a host's layout cache keys on span revisions instead of a style clock.
- **6.11 Error model:** typed errors with positions; no magic numbers (`POSITIONRELATIVE`'s magic 0 does not survive).
- **6.12 Versioning:** state blobs and config schemas are versioned; deprecations follow the repo's semver policy (section 8, Phase 6).

---

## 7. Bug-beating table — every recurring class, structurally fixed

| # | Scintilla bug class (evidence) | Root cause in their design | Our structural fix | Proof / gate |
| --- | --- | --- | --- | --- |
| 1 | Fold corruption after edits near folds (1.39→3.7.3, recurring) | Levels (document) and contraction (view) reconciled by hand after each edit | Fold tree is *derived* from spans by a pure function; visibility is host state over an immutable tree; edits → delta → re-derive | Fold-structure invariant suite: any edit sequence, re-derivation == from-scratch (Phase 4 gate) |
| 2 | Per-lexer folding bugs (Fortran/VHDL/JSON/Matlab/SQL) | Hand-written folders, folklore semantics, no fold tests | Declarative fold configurations + shared derivation engine; classic folders kept only as shims | Differential parity on all fixtures + fold invariants per lexer (Phases 2–4 gates) |
| 3 | UTF-8/DBCS byte-vs-char bugs (27 years) | Raw byte array; every consumer decodes defensively | One validated UTF-8 decoding layer for the whole engine; typed invalid bytes; DBCS converted at boundary | Invalid-UTF-8 + DBCS corpora in CI from Phase 2; fuzz in Phase 7 |
| 4 | IME composition bugs (104 mentions) | Composition foreign to insert/undo model | Not ours alone: our engine is pure/snapshot-based so a host can treat tentative text as a layer; contract defined in section 9 for Edit | Coordination requirement; snapshot API tested under concurrent reads (Phase 1) |
| 5 | Undo coalescing + non-transactional derived state (5.5.9, 5.4.2→5.4.3) | "Only the characters - not the formatting" in undo | Engine returns deltas per edit; host folds them into undo | Delta determinism tests: same edit sequence → identical deltas (Phase 1 gate) |
| 6 | Style staleness / incremental edge cases (3.5.0, 3.6.7, 4.2.2) | Watermark + line-restart + hidden lexer state | Typed full checkpoint state, any-position restart, convergence detection | Incremental property suite: randomized edit sequences, re-lex == from-scratch, ≥10k sequences/lexer (Phase 1–2 gates) |
| 7 | 256-style ceiling + substyle/offset hacks | Style byte per character is the storage atom | `u32` styles over spans; substyles become namespaces | API test: 10,000 distinct styles round-trip; no offset channels (Phase 1 gate) |
| 8 | Rectangular selection / virtual space (2.02×6, 5.7.0) | Selection modeled as (anchor, caret) pairs | Edit-domain; our contract: positions are character-based via the position map | Section 9 coordination; char-position API conformance (Phase 6) |
| 9 | Line-end handling (CRLF split styles 4.3.3, ConverEOLs 5.6.1) | CR/LF as two raw bytes; per-lexer line-end opt-ins | Line breaks are line-index facts; spans never straddle a CR/LF split — styles are span-atomic; Unicode line ends uniform, no lexer involvement | Line-end matrix in the property suite: LF/CRLF/CR/NEL/LS/PS × all v2 lexers (Phase 2 gate) |
| 10 | Large docs / long lines (1.49, 3.2.4, 2GB) | Monolithic buffer + per-byte styling + sync styling | 64-bit positions (usize), span storage, budgeted resumable lexing | Benchmarks: 1 GiB documents in the suite; budget interruption at any boundary must resume exactly (Phases 1, 7) |
| 11 | Threading races (5.6.4→5.6.6, "should be avoided") | Shared mutable state, global platform state | Pure `&self` engine, `Send + Sync`, zero locks; hosts snapshot | Multi-threaded test run under thread-sanitizer in CI (Phase 7); by-construction review (Phase 1) |
| 12 | Platform drift (D2D DBCS 3.3.1–3.3.2, a11y crashes) | Each port re-implements text stack | Library has no platform code at all; ABI is pure C; hosts own rendering | ABI conformance via real C++ host on 3 OSes, already running (extend: macOS in Phase 6) |
| 13 | Untyped config strings, folklore keywords | String property bags, no schema | Typed, validated, introspectable schema; errors not drops | Schema conformance test: 100% of lexers describe all options; invalid values rejected with positions (Phase 2–3 gates) |
| 14 | Annotation/marker/indicator bookkeeping | Line-attached metadata vs shifting line arrays | Engine never owns line-attached metadata; decorations are span-based and derived; markers/annotations are host data via Edit contract | Not reproducible by construction; contract test suite with Edit (section 9) |
| 15 | Bidi "experimental and incomplete" (4.1.0→5.7.0) | Geometry assumes x = Σ preceding widths | Out of lexer scope (Edit/app); our spans expose the run boundaries a bidi-aware layout needs, including directional attributes where the language defines them (P1 span payloads) | Coordination note; span API ships run boundaries from Phase 1 |
| 16 | **Meta: memory safety (168+ crash fixes)** | C++ with manual lifetime management | Rust; `unsafe` only in the C ABI shim; parsing on validated input | `#![forbid(unsafe_code)]` in engine crate; fuzz campaign clean (Phase 7) |

---

## 8. Phases, work items, and acceptance gates

Phases are sequential in dependencies but their tails overlap. Each gate is binary and CI-enforced; a phase is not done until its gate is green. Sizes are honest estimates in engineering sessions, not promises of duration.

### Phase 0 — Baseline & charter (DONE)

Everything in section 3, plus this document. Gate: roadmap merged, CI green.

### Phase 1 — ENGINE-2 core (est. 15–25 sessions)

**Work.** `crates/syntax-engine`: `SourceText`/`PositionMap`, `StyleSink`, span store (point/range/bulk ops, benchmarked), typed state blobs + checkpoint index, the incremental engine (seed → lex range → progress + delta) with **convergence detection**, `Budget`/cancellation, fold-tree data model + derivation skeleton, config schema types. Pilot bindings: `null` and `errorlist` (stateless), `bash` (simple states), `cpp` (deep states, substyles) as the state-model stress tests — wired through a classic-bridge so they reuse the existing lexer bodies first (validation), with true v2 reimplementations arriving in Phase 2.

**Gate 1.**
- Property suite: randomized edit sequences (seeded, ≥10k per pilot lexer) — incremental re-lex result **equals** from-scratch result, including convergence cutoffs.
- Span store: O(log n) point query, O(k + log n) range read asserted in benches; delta determinism (same sequence ⇒ identical bytes) asserted.
- Budget: interruption at any iteration boundary resumes exactly; no allocation inside hot loops measured worse than classic per-byte path.
- Zero dependencies; `#![forbid(unsafe_code)]`; `clippy -D warnings`; full classic suites still green (floor intact).

### Phase 2 — Priority languages on v2 (est. 20–35 sessions)

**Work.** True v2 implementations with typed states for the languages users actually edit, in order: `cpp` (+`cppnocase`), `python`, `rust`, `json`, `yaml`, `toml`, `markdown`, `sql`, `bash` (full), `html`/`xml` (structure first; composition completes in Phase 5), `css`, `javascript`-as-part-of-html, `diff`, `props`/`ini`, `makefile`. Each: config schema published, declarative fold config, state blob types. DBCS + invalid-UTF-8 corpora added for every migrated language (boundary conversion via EncodeDetect in tests). Edit adapter v2 prototype: span API fed into Edit's document.

**Gate 2.**
- ≥15 priority catalogue names served by v2; each passes: full differential parity (v2 == classic == C++ on all its fixtures + corpus docs), the incremental property suite, DBCS round-trip, invalid-UTF-8 corpus, fold invariants.
- Line-end matrix (LF/CRLF/CR/NEL/LS/PS) green on all v2 names.
- Schema conformance: every migrated lexer describes 100% of its options; invalid values produce typed errors.
- Benchmarks report v2 vs classic side by side on every case; no whole-document regression beyond the documented noise band.

### Phase 3 — Breadth migration (est. 30–50 sessions)

**Work.** Mechanical state-extraction tooling in `tools/` (like the existing generators: parse classic line-state usage → emit typed state enums + checkpoint glue), then batches of ~20 lexers per pass, each batch through Gate-2-style checks scaled to batch size. Lexers whose states resist extraction stay on the classic engine — explicitly listed, never silently dropped. Catalogue routing reaches v2-first for the majority.

**Gate 3.** ≥80% of the 139 names v2-served with all Phase-2 checks; 100% still served (v2 or classic) with zero fixture regressions across the full 1,109-fixture suite; the holdout list published in this file's phase log.

### Phase 4 — Fold model v2 (est. 10–20 sessions)

**Work.** Full declarative fold configuration (bracket/keyword/indent modes); fold-tree derivation with labels + kinds; **stream folds** (region ranges beyond line granularity) with the HTML-element demo; classic-level shim (tree → SC_FOLDLEVEL ints) proven byte-exact against classic folders; repair of the known-bad folders (Fortran do-labels — features upstream *removed* over bugs; VHDL; Matlab; SQL variants) with proper models, differentially validated where their behavior was correct and documented where we deliberately diverge from a bug.

**Gate 4.** Fold invariants (nesting validity, no orphans, edit-consistency) on all v2 lexers; shim conformance on all fixtures; stream-fold demo in `examples/`; their ToDo items #1 and #5 closed.

### Phase 5 — Composition & PatternLexer (est. 15–25 sessions)

**Work.** `CompositeLexer` (range delegation, composite state), hypertext re-built as html+js+css+php composition differentially validated against the classic mega-lexer; `PatternLexer` engine + declarative format + validation; first declarative languages shipped — verified-absent-from-Lexilla candidates: `graphql`, `hcl`/`terraform`, `just`, `protobuf`, `thrift`, with the list extendable by data alone. User-defined-language authoring documentation.

**Gate 5.** Composite hypertext parity suite green (byte-exact vs classic on the hypertext corpus + fixtures); ≥3 new languages shipped, each with fixture suites of their own; PatternLexer configs validated against their schema at load; their ToDo items #2 and #4 closed.

### Phase 6 — Interop & adoption hardening (est. 10–15 sessions)

**Work.** v2 C ABI (versioned); macOS CI added (Linux + Windows + macOS, all running the C++ host round-trip); docs.rs-quality API documentation; machine-readable style/config metadata registry for 100% of the catalogue; state-blob format documentation + stability tests; semver and deprecation policy charter.

**Gate 6.** Three-platform CI green including ABI conformance; metadata conformance 100%; docs complete enough for an outside host to integrate without reading our source; versioned-state compatibility test (blobs from previous releases still decode).

### Phase 7 — Peak verification & 1.0 (est. 15–30 sessions)

**Work.** Seeded differential fuzz campaign (Rust v2 vs classic vs compiled C++ reference on generated corpora; time-budgeted in CI, on-demand long runs documented); multi-threaded whole-catalogue test under race detection; variance-aware perf gates (in-run medians; regression flagged only beyond the documented ±50% runner band, triggering a re-run protocol, not a blind fail); final security review of the ABI shim.

**Gate 7 (roadmap completion).** Fuzz campaign clean over a documented aggregate budget; all prior gates green; the section 2 ledger audited row by row from CI artifacts; **1.0** tagged.

---

## 9. Ecosystem coordination (out of this repo, required by this plan)

We are the lexical engine; the bugs in Scintilla's document and view layers have their fixes in `notepadrust/Edit` and the application. This section is the contract we owe them — items here are *their* work, tracked here so the architecture stays coherent.

**To Edit (document/undo/selection/search):**
1. **Transactional derived state** — accept our per-edit span/fold/state deltas into undo actions, closing their "not the formatting" admission. (Phases 1–2 deliver deltas; Edit owns folding them in.)
2. **Span-native styling storage** — replace per-byte style arrays with span mirrors; layout caches key on our span revisions instead of a style clock.
3. **Character-based position APIs** over the byte-position map we provide; atomic line-break tokens (CR/LF splits never get two styles — their bug 4.3.3); uniform Unicode line ends with no lexer involvement.
4. **IME composition as a first-class tentative transaction** over our snapshot API (their 104-mention bug class).
5. **Geometry-aware selection** (rectangle/virtual space as coordinates, not emulation) — their 2.02-fix-class; host-side.
6. **Snapshot-based background reads** for host-scheduled lexing threads.

**To the application:** adopt Edit + Syntax per the repo dependency policy (the pending main-repo swap this library exists to unblock); rendering consumes our spans/fold-tree APIs directly rather than byte-materializing.

**From us to them, guaranteed by this plan:** pure `&self` engine, `Send + Sync`, no threads; budgeted/resumable lexing; typed deltas; versioned state blobs; documented error model; stable semver post-1.0.

## 10. Risks and mitigations

| Risk | Mitigation |
| --- | --- |
| v2 parity drift (v2 output differs from classic in a corner) | v2 ships only behind per-lexer differential gates; classic remains the permanent oracle; every divergence is either fixed or documented in the phase log — never silent |
| 125-lexer migration stalls halfway | The classic engine is a *floor*, not a liability: partial v2 coverage is shippable at every point (routing falls back); Phase 3 tooling makes batches mechanical; holdouts are listed, not hidden |
| Upstream Lexilla releases force rework | Classic absorbs changes first via regen tools (established workflow); v2 then picks them up differentially; upstream tracking is a procedure, not a scramble |
| Span store underperforms per-byte on real files | Benchmarked from Phase 1 against the classic path with the noise band documented; bulk-append path mirrors classic complexity; fallback: materialize-at-boundary stays measured |
| Big design document rots | Phase log below is the only mutable section; every phase review re-audits the section 2 ledger against CI artifacts; superseded items are struck, never deleted silently |
| Scope creep into Edit/app territory | Section 11 is explicit; coordination items carry no estimates in this repo and block nothing here |

## 11. Non-goals (explicit)

- No widget, rendering, platform, or windowing code — ever. The library ends at the ABI and the Rust API.
- No editor features (autocomplete, calltips, folding UI, printing) — host domains.
- No regex engine — search is Edit's (already being made incremental there); our PatternLexer is a styling-rules engine, not a general regex.
- No goal to reproduce Scintilla output *bugs* byte-exactly where v2 exposes a better answer — classic mode preserves them for hosts that need them; differences are documented (section 6.5).
- No dynamic plugin loading / no new runtime dependencies — zero-dependency core stays; languages ship as data (PatternLexer) or code (in-crate).
- No threading inside the library — hosts schedule.

---

## Appendix A — Scintilla inventory (dispositions)

Fully specified in section 5. Summary of scale: 74 core files (40,020 lines) + 33 lexlib files + 125 lexer files + 10 public headers + 4 platform suites (~28,000 lines) + docs. Disposition totals: **PORTED** — 125 lexers, 33 lexlib equivalents, the ILexer5 ABI, Unicode/category tables; **ENGINE-2** — the styling/folding/config model (this roadmap); **EDIT** — document, undo, selection, search, contraction, decorations; **APP** — editor shell, views, margins, markers, autocomplete/calltips, platforms; superseded — their test suite (by ours, section 4.3).

## Appendix B — Current verification ledger (CI-enforced, run `cdfa6c3`)

1,109 differential fixtures (byte-exact vs C++ reference) · 231 upstream corpus documents (whole + per-line, LF + CRLF) · metadata conformance vs `lexerMetadata.txt` · Rust-fabricated ABI battery · real C++ host round-trip, Linux + Windows · Edit-integration differential · 76 default / 81 edit-feature tests · `clippy -D warnings` both configurations · release build · 17-case benchmark suite with per-merge artifacts · runner-variance band documented (−7%…+49%, median +33%).

## Appendix C — Phase log (update at every phase review)

| Phase | Status | Notes |
| --- | --- | --- |
| 0 — Baseline & charter | **Complete** (2026-12-23) | 5 verification layers green; roadmap adopted |
| 1 — ENGINE-2 core | Not started | First milestone: pilot property suite on `null`, `errorlist`, `bash`, `cpp` |
| 2 — Priority languages | Not started | Order fixed in section 8 |
| 3 — Breadth migration | Not started | Tooling first |
| 4 — Fold model v2 | Not started | Depends on Phase 2 fold configs |
| 5 — Composition & PatternLexer | Not started | Hypertext parity is the keystone test |
| 6 — Interop & adoption | Not started | macOS CI lands here |
| 7 — Peak verification & 1.0 | Not started | Fuzz budget to be fixed at gate 6 |





