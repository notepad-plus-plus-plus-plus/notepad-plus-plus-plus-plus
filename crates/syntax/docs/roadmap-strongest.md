# The mastery roadmap: the strongest lexical-analysis engine

Status: **adopted programme of record** (2026-12, unified edition). This
document is the engineering programme for NotepadRust's lexical engine
(`notepadrust-syntax`): what "the strongest lexical analysis and
syntax-highlighting engine" means, measured; how the reference compares
against ours, class by class and file by file; the final architecture we
are building toward; and the phased work programme that gets us there.
The engine is an internal subsystem of the NotepadRust application; the
programme exists to serve the application's highlighting quality, not as
an independent product plan.

Two reference inspections back this document, both performed against
source trees at the operator's archive: **Lexilla 5.6.0** (the direct
behavioural reference for this library: 125 lexer files / 139 registered
modules, 33 lexlib support files, its test system and protocol) and
**Scintilla 5.7.0** (`rel-5-7-0`, hg `d514f026a734`, released 2026-12-04:
the editor Lexilla was extracted from — 74 core files, 40,020 lines in
`src/`, plus platforms, docs, and its test suite), inspected because it
is the library the project followed to maturity and because its design
defines the host contract our engine must exceed. Every file of both
references has a disposition in this document (their catalogue in §3,
Scintilla's 74-file map in Appendix A).

The programme has **two tracks with one floor**. The **1.0 track**
(Phases 0–9) completes the strongest possible *classic-architecture*
lexer library: full catalogue, measured head-to-head performance,
quirk-freedom within the frozen protocol, property-proven stability,
portability to `no_std`/WASM, and the documentation discipline of a
first-party product. The **2.0 track** (Phases 10–14, the ENGINE-2
architecture of §7.7) supersedes the classic *model itself* — span
styling with unbounded style IDs, typed checkpoint state, restart at any
position with convergence detection, budgeted host-scheduled lexing,
transactional deltas, typed fold trees, lexer composition, and a
declarative PatternLexer — because "strongest" must eventually mean
structurally beyond what the reference protocol can express. The classic
engine is the compatibility floor and the differential oracle for every
step of the 2.0 track: **the floor never drops.**

The goal is **not** to become a 1:1 replica of the reference — its bugs
and quirks are its own. The goal is to beat it in every corner:
everything it does correctly, we match byte-for-byte and prove with a
pinned oracle; everything it does wrong, we either make structurally
impossible, inherited fixed, test against, or fix outright in an
opt-in refined mode or the 2.0 engine. Nothing new we build may
introduce a quirk of our own.

Everything asserted here is either verified against source (named files,
the vendored reference tree, or the compiled-reference fixture oracle)
or measured by a committed harness. Where a claim is still a target
rather than a fact, it is marked *target*.

---

## 1. The mission, stated measurably

"The strongest library" is not a mood. Syntax 1.0 will be able to
demonstrate all of the following, each with a committed, reproducible
harness:

| # | Dimension | The bar |
| --- | --- | --- |
| 1 | Catalogue completeness | Every one of the reference's 139 registered lexer modules, same names, same `SCLEX_*` IDs, same registration order, same word-list and metadata surfaces — plus first-party lexers beyond the reference catalogue (Phase 5) |
| 2 | Behavioural parity | Byte-exact styles and fold levels against the compiled reference at the pinned revision, over the differential fixtures **and** the reference's own regression corpus **and** its metadata snapshot **and** its C ABI, all run in CI — a frozen contract, kept forever |
| 3 | Quirk-freedom | Every known reference bug or quirk is in exactly one of four states: *structurally impossible* (memory safety), *inherited fixed* (we pinned a post-fix revision), *pinned and tested against* (stability/CRLF), or *fixed in refined mode* (documented divergence with dual tests). None is silently propagated |
| 4 | Memory safety | Engine `#![forbid(unsafe_code)]` forever; all `unsafe` confined to the audited C-ABI crate; fuzzed; defined behaviour on every input — no panics, no hangs, no out-of-bounds anything |
| 5 | Incremental stability | Styling is a pure function of (document, configuration, position): whole-document lex == line-by-line restart == sliding-window re-lex, and CRLF == LF, pinned by a property suite over corpus, fixtures and generated inputs (Phase 4) |
| 6 | Performance | Measured ≥ the compiled reference on every workload class in the shared head-to-head harness (Phase 2/6); residual losses individually documented with cause; benchmarks run in CI with a published variance discipline |
| 7 | Threading | Race-free catalogue initialization, `Send` lexer instances, documented per-document instance model — the reference's documented-by-absence lazy-init race does not exist here |
| 8 | Native reach | Full reference-compatible C ABI (`Lexilla.dll` / `libLexilla.so`, the 8 protocol symbols, the 28-slot `ILexer5` vtable) verified by an independent C++ host on Linux, Windows and macOS in CI; a pure-Rust API on top; a drop-in adapter for Edit |
| 9 | Portability | Self-contained build with **no** peer-project headers; `no_std` + `alloc` engine and a WASM build (Phase 7); pure Rust, zero third-party runtime dependencies |
| 10 | Honesty and maintainability | Provenance recorded for every data table and vendored artifact; per-lexer documentation generated from the code that ships; measured claims only; this roadmap's scoreboard kept current |

Scope boundary: for the 1.0 track Syntax is a byte-oriented,
single-pass, incremental lexer library — the classic lexer-library
role. It is not a GUI editing engine (that is Edit's role, reached
through the `LexerInstance` contract), not a tree-sitter-class
incremental parser, and not a syntax validator. The 2.0 track (§7.7)
supersedes the *byte-oriented* and *single-pass* descriptors — span
styling, typed state, convergence — while remaining a lexer library,
not a GUI engine, not a full parser, and not a validator. "Strongest"
means: the best implementation of lexical styling and folding for
editing hosts — correct, stable, safe, fast, embeddable everywhere, and
honest about what it claims.

---

## 2. The competitive field

The library this roadmap benchmarks against is the one the project was
following to maturity: **Lexilla**, the C++ lexical analysis component
extracted from Scintilla. The exact revision inspected is the vendored
tree in the operator's setup archive:

| Library | Role | Revision inspected | Language | Licence | Maintenance observed |
| --- | --- | --- | --- | --- | --- |
| Lexilla | General-purpose lexer library; our behavioural reference | 5.6.0 (`version.txt` = 560; released 2026-12-04 per its history page); requires a peer Scintilla checkout for headers (vendored peer = Scintilla 5.7.0) | C++20 (GCC 14 / MSVC 2022) | Historical Scintilla permission notice ("Copyright 1998-2021 by Neil Hodgson", permissive) | Active; one maintainer; roughly one release per quarter; a large third-party fuzzing sweep landed in 5.5.5–5.6.0 |

Lexilla's own documentation names two other implementations of its
protocol — Scintillua (Lua/LPeg lexers for Scintilla) and NppTreeSitter
(tree-sitter for Notepad++) — which position themselves as *replacements
at the same host interface*, with different engines. They are lane notes
for us: protocol compatibility (§1.8) is what makes substitution
possible, and our differentiators (safety, stability guarantees,
measured performance, refined mode) apply against every engine a host
could slot in.

Provenance note, for the record: the lexers in this repository are a
behavioural port — the observable behaviour of the reference interface
was used as specification, the Rust implementation is written for this
repository, no reference source was copied, and the vendored regression
corpus keeps the reference's licence, isolated to test data that never
ships in a built library (`PROVENANCE.md`). This roadmap names the
reference freely because it is a private engineering document; the
public README keeps the first-party identity the ecosystem contract
requires.

### 2.1 The wider reference: Scintilla 5.7.0, the editor behind the library

Scintilla is the whole editor component Lexilla was carved out of:
74 core files (40,020 lines) in three layers. The facts that matter
to this library's design, all verified against source:

- **Data structures** — `CellBuffer` is a gap buffer plus a parallel
  `SplitVector<char> style` holding **one style byte per character
  byte**; undo saves "only the characters - not the formatting"
  (CellBuffer.cxx:531); `PerLine` keeps fold levels as plain
  `SplitVector<int>` and lexer line states as single `int` per line.
- **Document** — styling is a pull protocol over an `endStyled`
  watermark that edits clamp backward; re-lex restarts at
  `LineStartPosition(GetEndStyled())` and is seeded by exactly **one
  byte**: `styleStart = StyleAt(start-1)` (Document.cxx:76–102). A
  `performingStyle` flag guards reentrancy because folding itself can
  trigger styling of child lines.
- **View stack** — `Editor` (9,155 lines, ~470 SCI messages),
  `ScintillaBase` (the lexer bridge via `LexState`),
  `EditView`/`MarginView`/`PositionCache` (rendering), `ViewStyle`
  (`basicStyleSize = 256` — the style byte is the hard ceiling;
  "extended styles" above 255 exist only as offset channels for
  margin/annotation text), `ContractionState` (fold *visibility*, view
  state — correctly separated from levels).
- **The decisive fact** — the only lexer-coupled object in the entire
  view stack is `LexState`. Everything downstream consumes four flat
  products: a style byte per position, an `int` level per line, an
  `int` state per line, and marker/indicator/annotation overlays. A
  host producing better versions of those products — plus deltas —
  replaces Scintilla's whole styling pipeline without touching
  rendering. That is exactly the 2.0 track's premise, and the Edit
  contracts of §11 are the other half.

The full 74-file disposition map (every Scintilla source file → ours /
ENGINE-2 / Edit / application) is Appendix A.

### 2.2 The references' verification story, quantified

Direct inspection of both trees; this is the baseline the whole
programme is measured against:

- **Scintilla has no CI at all** — no workflow files of any kind; its
  tests run only on developer machines. ~53 headless Catch2 unit
  cases (~2,000 assertions) over internal data structures (no
  styling, no editor, no lexers); 256 functional `unittest` methods
  that drive the real Windows DLL through a **live GUI window**
  (Windows-only, never automated); 9 performance tests that print
  timings with zero thresholds; 12 Win32 marshalling tests (the only
  DBCS text assertions in either project, at the API layer).
- **Lexilla** runs CI on three OSes with the strongest verification in
  the ecosystem: 11 lexlib unit cases plus `TestLexers` — 231 example
  documents with `.styled`/`.folded` goldens covering **62 of 139
  lexer names (45%)**, whole-file vs per-line and LF-vs-CRLF
  self-consistency, ILexer5 contract checks, and a metadata golden.
- **65 of 125 reference lexer files have zero example tests**,
  including LexHaskell, LexLisp, all three LexBasic variants,
  LexHex, LexEiffel, LexTeX; untested sibling modules exist even in
  covered files (`xml`, `phpscript`, `cppnocase`).
- **Tested nowhere in either project**: incremental re-lex after
  edits or undo/redo, DBCS lexing (their `TestDocument` hardcodes
  UTF-8 and carries a literal `// TODO: invalid UTF-8`), invalid
  UTF-8 lexing, folding after edits, fold-contraction behaviour,
  bidirectional text, IME composition, rendering/layout, performance
  thresholds, fuzzing, threading.

We already run the reference corpus × 3 modes, 554 compiled-reference
fixture documents (1,109 committed style/level files), metadata
conformance, an ABI battery plus an **independent** C++ host on Linux
and Windows, and benchmarks with artifacts — strictly stronger than
either project today, with the open items (fuzzing, generated-input
properties) scheduled in Phases 4 and 14.

### 2.3 Scintilla's documented hard limits — the numbers this library removes

| Limit | Value (source) | Ours (1.0 → 2.0) |
| --- | --- | --- |
| Styles | 256 (byte 0–255), predefined 32–39, extended styles via offsets above 255, substyles contiguous & freed only all-at-once | 0–255 classic (frozen) → unbounded `u32` over spans (ENGINE-2) |
| Indicators / markers / margins / keyword lists | 44 / 32 / 5 / 9 | host-side (Edit) — 2.0 span payload removes the byte coupling |
| Fold levels | 12-bit number (max 4095) + 2 flag bits per line `int` | classic ints frozen → typed fold tree, unbounded depth |
| Positions | bytes; 2 GB default document ceiling; `SCI_POSITIONRELATIVE` past end returns magic `0` | byte API frozen for hosts; ENGINE-2 maps char↔byte, `usize` internally |
| Invalid UTF-8 | `0xDC80+byte` sentinels, "not valid Unicode code points" | ENGINE-2: typed `Invalid(byte)` tokens; DBCS converted at the boundary |
| Configuration | string bags; keys where "extra spaces … are significant"; keyword semantics "entirely up to the lexer"; property discovery = "searching the source code" | 1.0: schema conformance grows per phase; 2.0: typed, validated, introspectable, errors-not-drops |
| Undo & derived state | "Styling information is not stored in undo actions" (Design.html); undo collects "until memory runs out" | 1.0: out of scope (Edit); 2.0: engine emits transactional deltas for the host to fold in |
| Threading | instances on different threads "should be avoided" (official guidance) | 1.0: `OnceLock` init, `Send` instances; 2.0: pure `&self`, `Send + Sync`, zero locks |
| Line height | uniform, from the tallest style ("for performance") | view-side; noted for Edit/app coordination (§11) |

### 2.4 Their own acknowledged gaps (ScintillaToDo, unfixed at 5.7.0)

Quoted: "good folding for languages that inherited poor folding from
another language's folding code"; "simple pattern based styling";
height lines "based upon tallest text"; "composition of lexing for
mixed languages … by combining lexers"; "stream folding which could be
used to fold up the contents of HTML elements". The first, second,
fourth and fifth are lexer-engine items — delivered by Phases 12–13
(fold model, composition, PatternLexer). The third is a view-layer
restriction (§11 coordination). Nothing on their "unlikely to do" list
is worth wanting.

---

## 3. Reference inspection — Lexilla 5.6.0, class by class, file by file

Inspection verdict up front: **the port is behaviourally complete at the
class level.** Every support class, every protocol entry point, every
catalogue module except one, and every comparison mode of the reference
test system has a counterpart here, pinned by committed oracles. What
remains is catalogue gap #1 (`bib`), a handful of hygiene items this
inspection surfaced, and everything in §6.2 that goes *beyond* the
reference — which is where "strongest" is actually won.

### 3.1 The support library (`lexlib/`, 29 files → 17 classes → our counterparts)

| Reference class/file | Role | Our counterpart | Status |
| --- | --- | --- | --- |
| `LexAccessor.{h,cxx}` — buffered document access; 4000-byte window with 500-byte slop; style batching (`ColourTo`); `StyleIndexAt` (unsigned, added 5.1.7); `RangeView` hands out `string_view`s into the window, truncated at 3500, invalidated by the next read | lexer-side document access | `lex_accessor.rs` (plus `Accessor::IndentAmount`, reproduced with the reference's tab-8 rule and whitespace-consistency flags) | Ported; buffer sizes and semantics identical; `range_view` borrows instead of dangling; the `RangeView` truncation quirk is preserved in classic mode and documented |
| `StyleContext.{h,cxx}` — the state machine nearly all lexers use: `ch/chNext/chPrev`, `width/widthNext`, `atLineStart/atLineEnd`, `state = initStyle & chMask` (0xFF), `endPos = min(startPos+length, lengthDocument+1)` (the extra-NUL-at-EOF convention), `GetRelative` (byte) vs `GetRelativeCharacter` (character, cached), multi-byte awareness when the document is Unicode/DBCS | scanner state machine | `style_context.rs` | Ported in full, including the `chMask` vestige (`new_masked`), the +1 end convention, the caching fields, and the end-of-run `SetState` position correction; semantics identical |
| `WordList.{h,cxx}` — sorted keyword set with `starts[256]` first-byte buckets; `Set` change detection; `lowerCase` folding for case-insensitive lexers (the 5.4.0 fix); `InList`, `InListAbbreviated` (`~` prefix marker), `InListAbridged` (prefix `~suffix`); `WordAt` unchecked | keyword lists | `word_list.rs` | Ported; same bucket algorithm and marker semantics, including the sentinel/empty-word bounds subtleties; bounds-checked where the reference is not |
| `CharacterSet.{h,cxx}` — ASCII bitset + the `IsA*` classification family; `IsPunctuation`/`IsControl` added in 5.6.0 to replace `ctype.h` (whose use on `char` was undefined behaviour — fixed only in 2026) | character classification | `character_set.rs` | Ported; `const fn` construction replaces C++ globals; the `ctype` parity test mirrors the reference unit test |
| `CharacterCategory.{h,cxx}` + the generated table — Unicode general-category binary search over packed `(char << 5) \| category` ranges; `CharacterCategoryMap::Optimize` dense prefix; UAX #31 identifier classes | Unicode categories (Unicode 17.0.0) | `character_category.rs` + `character_category_table.rs` (`CAT_RANGES`, generated by `tools/generate_character_category.py`) | Ported; same Unicode 17 table, same packed encoding, same binary search and dense-map optimization |
| `InList.{h,cxx}` — small `initializer_list` membership helpers (2024) | word membership sugar | `in_list.rs` | Ported |
| `PropSetSimple.{h,cxx}` — pimpl `std::map` of string→string; `Set` returns changed-ness; `Get` returns `""` never null; `GetInt` via `atoi` | property storage | `prop_set.rs` | Ported; `BTreeMap` replaces the pimpl; one documented deviation: integer parse saturates instead of the C UB `atoi` (matters only beyond i32 range) |
| `OptionSet.{h,cxx}` — declarative property metadata bound to an options struct through a **union of member pointers, with an enum variant `memcpy`'d into an `int` member pointer** | typed lexer options | `option_set.rs` | Ported; boxed closures replace the member-pointer punning; names/types/descriptions/return conventions identical. ⚠ one divergence found by this inspection: the reference iterates `std::map` so `PropertyNames()` is **sorted**; ours returns definition order today — Phase 0 aligns it |
| `SubStyles.h` — sub-style allocation: contiguous pool from 0x80, 0x40 available, +64 "inactive" secondary distance; per-base `WordClassifier` maps words to sub-styles | sub-styles | `sub_styles.rs` | Ported; same constants, same allocation and free semantics, `BTreeMap` classifier; ports of the reference unit tests pin the behaviour |
| `SparseState.h` — position-keyed state list that stores only changes, truncates from a position, and merges for background lexing | incremental state | `sparse_state.rs` | Ported, with the reference's merge tests |
| `LexerModule.{h,cxx}` — the registration unit: SCLEX id, name, word-list descriptions, `LexicalClass` array, function trio (`fnLexer`/`fnFolder`/factory); `Fold()` moves the fold start back one line ("in case deletion wrecked current line fold state") | catalogue descriptors | `lexer_module.rs::LexerModule` | Ported; the function-pointer trio is replaced by a single `factory: fn() -> Box<dyn Lexer5>`; all metadata surfaces identical; the one-line fold rewind is reproduced in `shared.rs::fold_rewind_span` |
| `LexerBase.{h,cxx}` / `DefaultLexer.{h,cxx}` / `LexerSimple.{h,cxx}` — the class hierarchy implementing `ILexer5` defaults; `WordListSet` slots 0–8; sub-style defaults; style-metadata bounds checked only on the upper side (negative style indexes read out of bounds) | object plumbing | No hierarchy by design: every lexer implements `Lexer5` directly; the `fold`-property gate and `LexerBase` property semantics are reproduced per-lexer and pinned by suites | Equivalent surface, flatter structure; bounds checked on both sides |
| `Accessor.{h,cxx}` — legacy wrapper for function lexers; `IndentAmount` with a frozen non-const callback ABI the maintainers cannot fix ("changing this could cause problems for downstream projects") | legacy plumbing | `lex_accessor.rs::indent_amount` (the only part still used) | The `Accessor`-as-class pattern is not ported — no function lexers exist here; the retained behaviour (`IndentAmount`) is ported exactly |
| `CatalogueModules.h` — ordered module registry; `Factory`/`Create` unchecked indexes; documented object-vs-function asymmetry | catalogue | `lexer_module.rs::Catalogue` + `lib.rs::catalogue()` | Ported; `OnceLock` initialization replaces the reference's unsynchronized lazy init (its documented-by-absence race); bounds-checked; the factory asymmetry is deliberately fixed (§3.2) |
| `StringCopy.h` — bounded NUL-terminated copy, "may truncate" | C string hygiene | not needed (slices, owned buffers) | Not ported by design — no equivalent need; memory safety by construction |

**Class-level conclusion:** 14 of the 15 substantive reference support
classes are ported with identical observable semantics (the remaining
row is trivia); 2 patterns are intentionally un-ported (`StringCopy`,
`Accessor`-as-class) because Rust ownership removes the need; zero
reference behaviours are without a home.

### 3.2 The protocol layer (`include/` + `src/Lexilla.cxx`)

| Reference surface | Ours | Status |
| --- | --- | --- |
| `Lexilla.h` — 8 exported functions: `CreateLexer`, `GetLexerCount`, `GetLexerName`, `GetLexerFactory`, `LexerNameFromID` (deprecated-on-arrival), `GetLibraryPropertyNames`, `SetLibraryProperty` (null impl), `GetNameSpace` → `"lexilla"` | `syntax-cabi` exports the same 8 symbols with identical signatures and semantics (including `GetLexerName`'s write-`""`-first, silently-truncating copy), plus one additive extra: `ReleaseLexer` | Ported + extended; symbol set asserted by `nm` in CI and by `LoadLibrary`/`dlopen` in the C++ host |
| `ILexer5` — 28 virtual methods (25 ILexer4 + `GetName`, `GetIdentifier`, `PropertyGet`); `lvRelease5 = 3` (verified against the vendored Scintilla 5.7.0 `ILexer.h`) | `Lexer5` trait — all 28 methods in the same order; `release` maps to `Drop`; `Send` bound added | Complete; `CLexerObject` + 28-slot `#[repr(C)]` vtable let real C++ hosts dispatch through the object exactly as with the reference |
| `IDocument` — 24 methods (incl. `BufferPointer`); `dvRelease4 = 2` | `Document` trait — 23 methods (all but `BufferPointer`, which no lexer uses); the ABI adapter's 24-slot `IDocumentVTable` restores the exact C++ order for hosts | Complete |
| `src/Lexilla.cxx` — autogenerated catalogue (139 modules), `AddEachLexer()` lazy init **with no synchronization**, case-sensitive exact-name linear lookup, `GetLexerFactory` returns null for the 88 function-lexer modules | handwritten catalogue in registration order; `OnceLock` init; exact-name lookup; **documented additive divergence: every entry gets a working factory** (reference: 51/139), regression-tested after a real gap was found here | Ported; the race is structurally gone; the factory trap is fixed |
| `access/LexillaAccess` — client-side multi-library loader (fixed 200-byte name buffers, global statics) | not ported — the ecosystem consumes one first-party library; hosts embed it directly | Deliberate non-goal (§10) |
| `examples/CheckLexilla`, `examples/SimpleLexer` — C/C++ protocol demos | `syntax-cabi/host/host_roundtrip.cxx` — an independent host with interface declarations transcribed from the real headers, run in CI on Linux and Windows against the built library | Exceeded: the reference's own CI never runs an *independent* host |
| `Lexilla.def` export list; `LEXILLA_NO_EXPORT` static builds | `#[no_mangle]` + cdylib/staticlib targets | Equivalent |

### 3.3 The lexer catalogue

Reference: **139 registered modules in 125 files** (51 object-lexer
modules in 43 files, 88 function-lexer modules wrapped in
`LexerSimple`); 17 modules ship no folding; 9 files wire `SubStyles`;
3 use `SparseState` internally (cpp, sql, progress); 19 override
`PrivateCall` (almost all returning null — the reference's own test
harness refuses to call it because it "performs arbitrary actions").

Ours: **138 modules in 123 files** — every reference module except
`bib`, with identical per-module metadata (name, id, word-list
descriptions, `LexicalClass` style arrays). The file-level deltas:

| Delta | Explanation |
| --- | --- |
| `bib` absent | **Closed 2026-12-23 (Phase 1)**: the first-party `lexers/bibtex.rs` implements the reference's documented behaviour with the upstream defects fixed — including a stronger one than recorded here: the reference value-scan segfaults on every `name = value` line (an `IsAlphaNumeric` helper that recurses into itself), so even the clamped harness cannot produce value-path oracle output. Value-free documents are oracle-verified; the rest is hand-verified corpus + unit tests |
| `LexMPT.cxx` + `LexMetapost.cxx` merged | Both reference files' modules (`lot`, `metapost`) live in one `metapost.rs`; module-level parity is exact |
| `LexCrontab.cxx` → `nncrontab.rs` | Only the reference's *file* was renamed; the registered module name `"nncrontab"` never changed, and ours matches it |

Multi-registration files match the reference exactly (11 files, 25
modules: `html.rs` → hypertext/xml/phpscript; `cpp.rs` →
cpp/cppnocase; `basic.rs` → blitzbasic/purebasic/freebasic;
`asm.rs` → asm/as; `clw.rs` → clarion/clarionnocase; `eiffel.rs` →
eiffel/eiffelkw; `fortran.rs` → fortran/f77; `haskell.rs` →
haskell/literatehaskell; `matlab.rs` → matlab/octave; `vb.rs` →
vb/vbscript; `hex.rs` → srec/ihex/tehex).

Two module-level notes for Phase 0 fidelity: (a) the reference's
`verilog` wires `SubStyles` against an *undisclosed* base (its
`GetSubStyleBases` still reports none) — ours declines all allocation;
either reproduce the exact observable surface or record the divergence
in the Phase 3 ledger; (b) `PropertyNames()` ordering (sorted in the
reference through `std::map`) diverges today — Phase 0 aligns it.

`constants.rs` carries every `SCLEX_*` and `SCE_*` constant of the
ported catalogue (~2,205 constants; the `SCLEX_BIBTEX`/`SCE_BIBTEX_*`
family lands with Phase 1).

### 3.4 The reference test system — and ours

The reference's test system is genuinely good; we ported all of it and
then added the layer it does not have:

| Reference mechanism | Ours |
| --- | --- |
| `TestLexers.cxx`: per-file run of the vendored corpus with (1) a contract-robustness pass over every `ILexer5` method, (2) whole-file `.styled`/`.folded` comparison, (3) line-by-line re-lex identity (restartability), (4) CRLF/LF consistency; `.new` diff promotion for failures | `tests/upstream_examples.rs` ports the harness, the SciTE `PropertyMap` (glob `match`/`if` conditionals, `$(var)` expansion, substyle properties), the `MarkedDocument`/`FoldedDocument` byte formats, and runs all 231 vendored documents × 3 verification modes, byte-exact |
| `TestDocument.{h,cxx}` — minimal `IDocument` host; throws on out-of-range line access (which is exactly how the reference `bib` bug manifests as a crash) | `test_support.rs::TestDocument` — port, with out-of-range `GetLevel`/`SetLevel` clamped to base level (documented: needed to tolerate the reference `bib` over-read and the COBOL folder's line-0 write during fixture generation) |
| `test/Metadata` — `Metadata -check` snapshots every lexer's property/word-list/substyle/style-metadata surface into `lexerMetadata.txt` (2,832 lines) | `tests/metadata.rs` — same snapshot (vendored), asserted for all our 138 entries; the one skipped entry is `bib` |
| `test/unit/` — Catch2 unit tests for WordList/SubStyles/PropSetSimple/SparseState/OptionSet/CharacterSet/InList/LexerSimple (~971 lines) | ported inline in the corresponding modules, mirroring the reference cases |
| ASan with clang in the local test makefile; **no fuzzing in CI**; no benchmarks anywhere | differential fixtures (below) + planned fuzzing (Phase 4); benchmark suite in CI |
| — (no equivalent) | **`tools/generate_fixtures.py` + `tests/differential.rs`: 554 fixture documents fed through the *compiled reference itself* (`g++ -std=c++20` over its own sources), with expected styles/levels committed byte-exact** — an oracle layer the reference does not have for itself, covering 137/138 of our modules (all but `cppnocase`, whose shared code path is covered via `cpp`) |
| — (no equivalent) | ABI test suite + the independent C++ host round-trip on two OSes in CI |

**Test-system verdict:** our verification is strictly stronger than the
reference's own today (we run its entire suite *plus* a
compiled-reference oracle *plus* independent-host ABI checks), with
fuzzing the one open item — a gap the reference shares.

### 3.5 Build, CI, and packaging

| Aspect | Reference | Ours |
| --- | --- | --- |
| Peer dependency | Requires a Scintilla checkout for `ILexer.h`/`Scintilla.h` | Self-contained; protocol constants and interface definitions in-crate |
| CI | Linux (g++/clang++, incl. `make test`), Windows (MSVC amd64/arm64), macOS | Linux + Windows + macOS aarch64/x86_64 (fmt, clippy `-D warnings`, full tests incl. `--features edit`, ABI symbol check, C++ host round-trip, quick benchmark artifact); Linux additionally: `no_std` build, wasm32-unknown-unknown build + node parity harness |
| Static analysis | `cppcheck.suppress` bulk-suppresses warnings across ~90 lexer files ("the lexers are maintained by others"); MSVC Core Guidelines bounds/owner family disabled project-wide in `Lexilla.ruleset` | clippy `-D warnings` clean; the only `allow`s are per-file structure-parity annotations kept deliberately so the port mirrors upstream control flow (and stays diffable against it) |
| Codegen | `LexillaGen.py` regenerates catalogue/build files | `tools/`: fixture generator, character-category table generator, factory-thunk generator, catalogue regenerator (Phase 0 fixes its stale module list) |
| Safety floor | C++: the 2024–26 history is dominated by out-of-bounds writes, hangs and crashes (§4) | engine `#![forbid(unsafe_code)]`; all unsafe confined to `syntax-cabi`, audited |

### 3.6 The fragility ledger — what the reference's own sources admit

Every item below was read out of the reference tree at 5.6.0; the
right column is where we stand. This ledger is the source of §4's bug
classes and of the Phase 3 divergence ledger.

| # | Reference fragility (as observed in source/history) | Ours |
| --- | --- | --- |
| 1 | Fixed-size stack buffers across legacy lexers (e.g. 16,384-byte TCMD line buffer with clamp; 100-byte word buffers in AU3/PLM/Progress/Erlang and others; 260-byte TCMD keyword buffers) — the class that produced the 2026 out-of-bounds write wave | Capacity is `Vec`-backed or bounds-checked; the *observable clamping behaviour* of classic mode is preserved where the reference clamps (pinned by fixtures), and removed in refined mode |
| 2 | Unchecked indexing: `CatalogueModules::Factory`/`Create(index)`, `WordList::WordAt(n)`, `NameOfStyle`-family with negative style indexes | Bounds-checked everywhere; classic outputs identical |
| 3 | Unsynchronized lazy catalogue initialization (`AddEachLexer`, no mutex) | `OnceLock` — impossible by construction |
| 4 | `RangeView`/`CurrentView` hand out `string_view`s into the internal 4 KB buffer, truncated at 3500 bytes, invalidated by the next read | Borrowed slices (`range_view`, `current_view`) — misuse is a compile error; truncation preserved in classic mode |
| 5 | Per-object string-return buffers; `LexerNameFromID` returns a library-wide buffer valid until the next call | Rust API returns owned values; the C ABI reproduces the reference's buffer lifetimes exactly (documented in `syntax-cabi`) because they are observable |
| 6 | `GetLexerFactory` returns null for 88 of 139 modules (function lexers) — a documented trap | Fixed and documented as an additive divergence; regression-tested for all entries |
| 7 | `LexerNameFromID` deprecated-on-arrival, still exported | Kept as an observable ABI fact; the Rust API returns `Option<&'static str>` |
| 8 | `ctype.h` on `char` — undefined behaviour for ≥0x80 bytes — replaced only in 5.6.0 (Issues #396/#388) after decades | Never had it; `character_set.rs` classification is byte-order-safe, pinned by a `ctype`-parity test |
| 9 | MSVC bounds/owner checks disabled project-wide; cppcheck warnings bulk-suppressed for "lexers maintained by others" | Not applicable — clippy `-D warnings` clean, no bulk suppressions |
| 10 | Dead/vestigial code: `StyleContext`'s `chMask` (always 0xFF), `LexAccessor::documentVersion` (stored, never read), verilog's undisclosed sub-style base, `LexerCPP::NameOfStyle`'s literal `// TODO: inactive and substyles` | Vestiges either documented (`new_masked`) or not reproduced; the shared cpp TODO is at parity with upstream and is fixed in refined mode (Phase 3) |
| 11 | `LexBibTeX.cxx`, measured by driving the compiled 5.6.0 reference against both its own harness host and a clamped host: (a) its local `IsAlphaNumeric` helper calls itself (`LexBibTeX.cxx:42`), so **every** input that reaches a parameter value stack-overflows — SIGSEGV even on a clamped host; (b) the fold tail reads levels at **last+1 and last+2** on every input (the `StyleContext` endPos = length+1 convention admits a virtual-end iteration where `atLineEnd` is true), which its own harness surfaces as `std::out_of_range` on every input including the empty document and a real host tolerates by clamping; (c) the COBOL folder writes a level at `lineCurrent − 1` on line 0 | `bib` shipped first-party (Phase 1): the recursion is absent, the over-read paths are guarded to the observable behaviour of a tolerant host, and the surviving reference observables (empty document → level `0x1400`; plain documents → base levels + white-flagged implicit line) are byte-identical to ours, pinned by two first-party corpora; COBOL folder behaviour pinned via the clamped fixture host, documented in the fixture generator |
| 12 | `GetLexerName` silently truncates; `LexillaAccess` fixed 200-byte name buffer | ABI truncation semantics reproduced exactly (observable); no `LexillaAccess` here |
| 13 | `noexcept` theater: `CategoriseCharacter` wraps a never-throwing `lower_bound` in try/catch "to pretend" | Not applicable (no exceptions in Rust) |
| 14 | Cosmetic: `Lexilla.pro` still declares `VERSION = 5.1.3` at 5.6.0 | Our version lives in one workspace table; CI checks the built artifacts |

---

## 4. What the reference's own record says it got wrong — and what we do about each

Read from the reference's full release history (1999–2026, including the
Scintilla era, where the lexer history lives before the split). Six bug
classes dominate; the right column is our disposition. The disposition
rule is the mission restated: *correct behaviour — match byte-for-byte;
incorrect behaviour — never reproduce silently.*

| Class | Representative documented cases | Our disposition |
| --- | --- | --- |
| **Memory safety** (out-of-bounds writes/reads, crashes, hangs, read-into-empty-allocation) | 2026: DMIS, Julia, Perl ×2, Raku, TCMD, TeX, Ruby, Visual Prolog, X12, cpp, Baan (the "Issue #388" sweep); 2025: Baan stack OOB; older: Metapost crash (Bug #2129), MMIXAL over-read (Bug #2019), Markdown/Modula-3 endless loops | **Structurally impossible** — the engine is `#![forbid(unsafe_code)]`; the fixture oracle had to *clamp the reference's host* to tolerate its own over-reads while generating our fixtures (§3.4). We pinned the post-fix 5.6.0 revision, so the fixed behaviour of every 2024–26 case is what our fixtures pin |
| **Incremental instability** (styling depends on how the document is segmented, not just on its content) | MS SQL "prefer data types more consistently to not depend on how lexing is broken up into segments" (5.1.8); Julia folding "inconsistent depending on range folded" (5.1.1); PHP "unstable lexing with substyled keyword and unterminated string" (5.4.2); ASP.NET "incremental styling of multi-line directive" (5.2.6); JS "non-stable lexing of regex literals" (5.5.5) | **Tested against, then pinned by property** — the corpus suite already runs every document whole-file, per-line-restart and CRLF; Phase 4 turns this into a generated property suite across all lexers, so the class cannot regress |
| **CRLF/LF inconsistency** (the `\r` and `\n` of one line end styled differently, or fold levels differing) | Perl (5.5.5, #390), Rust (5.1.3, #34), PowerShell (5.2.0), Errorlist (5.4.7), Erlang (5.1.0), Matlab/Octave (5.2.2), Markdown (5.0.3), Inno Setup (5.1.2), COBOL (5.3.2); upstream repeatedly stated the policy "treat \r\n line ends the same as \n … this makes testing easier" | **Already a standing invariant** — every corpus document and every fixture is verified in both line-ending shapes; Phase 4 extends it to generated inputs |
| **Capacity limits** (behaviour changes because a buffer ran out) | 1024-byte line limits in Makefile/YAML/props (removed 5.2.3/4.2.2); Batch "line length limitation" (removed 5.4.8); the still-present TCMD 16,384 clamp and 100/260-byte word buffers; the historical 8000-char line limit era | **Classic mode preserves the clamped observable behaviour** (fixtures pin it — a divergence here would *break* compatibility); **refined mode removes every capacity artifact** (Phase 3) |
| **Case/truncation quirks** | Case-insensitive keyword lists silently requiring lower-case input for ~20 years (SQL 1.54 incompatibility; cpp Issue #149; forced lower-casing only in 5.4.0); PowerShell 8-bit truncation styling `ġ` as an operator (5.2.0); styles >127 mishandled as signed (5.1.7) | **Inherited fixed** — we pinned 5.6.0, so our keyword lists lower-case case-insensitive sets by construction and style bytes are unsigned; the 5.1.7 unsigned handling is what our `style_index_at`/`buffer_style_at` reproduce |
| **API warts** | `LexerNameFromID` deprecated-on-arrival (5.0.1); `AddStaticLexerModule` C/C++ mismatch (5.3.0, Bug #2421); `GetLexerFactory` asymmetry; per-object buffer lifetimes; the frozen non-const `IndentAmount` callback | **Kept where observable** (compatibility is a promise to hosts), **fixed where additive** (factory for every entry, `ReleaseLexer`), **documented always** |

Deliberate-reproduction list (classic mode, each documented in-source or
in the C ABI crate, each covered by suites): the extra-NUL-at-EOF
convention (`endPos = length + 1`); the universal `fold` property gate;
the +64 inactive secondary distance; sub-style pools at 0x80 (0xC0 in
the HTML family); the one-line fold-rewind heuristic; `GetLexerName`
truncation; per-object string-buffer lifetime; `PropSet`-only lexers
accepting and storing unknown properties; the Go digit-separator
default (`'`, wrong for Go — upstream Issue #401) — this last one is
the flagship entry of the refined-mode divergence ledger, not a policy.

Never-reproduce list (things the reference does that we do not, and
will not): the unsynchronized catalogue race; unchecked indexes;
dangling window views; throwing harnesses as the only line of defence;
bulk-suppressed static analysis; the factory trap; and the `bib`
over-read — which is why Phase 1 ships a first-party implementation
instead of waiting for upstream.

### 4.1 The editor-layer classes — Scintilla's 27-year history, and what we do about each

The table above covers the *lexer-layer* record. Scintilla's own
release history (1999–2026) adds fifteen recurring *editor-layer*
classes. They are listed here because they define what the strongest
lexical engine must give its host: several are fixed inside our
architecture, the rest are Edit/application fixes our contracts must
make possible (§11). Representative evidence is from
`doc/ScintillaHistory.html`; every root cause was verified against the
5.7.0 source where cited.

| # | Class (representative cases) | Root cause | Disposition |
| --- | --- | --- | --- |
| 1 | Fold-state corruption near folds (1.39→3.7.3, recurring 15 years; "text irretrievably hidden") | levels (document) and contraction (view) reconciled by hand after edits | 2.0 fold tree derived purely from spans; visibility is host state over an immutable tree (Phase 12) |
| 2 | Per-lexer folding bugs (Fortran features removed over bugs, VHDL hang, JSON resume, Matlab rewrites) | hand-written folders, no fold tests | declarative fold configs + shared derivation (Phase 12); classic folders remain as shims |
| 3 | UTF-8/DBCS byte-vs-character bugs (27 years of them) | raw byte array; each consumer decodes defensively | ENGINE-2: one validated UTF-8 decoding layer, typed invalid bytes, DBCS converted at boundary (Phases 10–11) |
| 4 | IME composition bugs (104 mentions; indicator slots 32–35 reserved for IME) | composition foreign to insert/undo model | Edit-side (§11): tentative transactions over our snapshot API |
| 5 | Undo coalescing + non-transactional derived state ("Fix lexing after undo at end of document" 5.5.9; 5.4.2→5.4.3 one-release regression) | "only the characters - not the formatting" | 2.0: engine returns per-edit deltas; host folds them into undo (Phases 10–11 + §11 contract) |
| 6 | Style staleness / incremental edge cases (3.5.0, 3.6.7, the 1024-char styling bug 4.2.2) | watermark + line-restart + hidden lexer-object state | typed full checkpoint state, restart anywhere, convergence detection (Phase 10; property suite both modes) |
| 7 | 8-bit style ceiling + substyle/offset history | style byte per character is the storage atom | ENGINE-2 spans, `u32` IDs (Phase 10); classic bytes frozen |
| 8 | Rectangular selection / virtual space (six-at-once 2.02; still fixing in 5.7.0) | selection modeled as (anchor, caret) pairs | Edit-side (§11): geometric selection; we provide char positions |
| 9 | Line ends (CRLF two bytes, styles mismatch across it 4.3.3; ConverEOLS regression 5.6.1) | raw CR/LF bytes; per-lexer line-end opt-ins | 2.0: line breaks are line-index facts; spans never straddle a CR/LF split (Phase 11 line-end matrix) |
| 10 | Large docs / long lines (64K and 8000-char line crashes; 2 GB ceiling; "GETSTYLEDTEXT not safe for huge documents") | monolithic buffer + per-byte styling + sync styling | 2.0: `usize` positions, spans, budgeted resumable lexing (Phase 10 gates) |
| 11 | Threading races (their own new feature raced in 5.6.4→5.6.6; "should be avoided") | shared mutable state | 1.0: race-free init, `Send`; 2.0: pure `&self`, `Send + Sync`, zero locks; race-detector suite in CI (Phase 14) |
| 12 | Platform drift (D2D DBCS broken for years 3.3.1–3.3.2; a11y crashes) | every port re-implements the text stack | library has no platform code at all; ABI is pure C; independent host on 3 OSes (Phases 7, 14) |
| 13 | Configuration strings (renamed properties; silent drops; source-code search as discovery) | untyped string bags, no schema | 1.0: schema conformance grows; 2.0: typed validated introspectable config, errors-not-drops (Phase 10) |
| 14 | Annotation/marker/indicator bookkeeping (annotations deleted on wrong line 3.4.0; indicator hang 3.2.3) | line-attached metadata vs shifting line arrays | engine never owns line-attached metadata; decorations are span-derived; markers/annotations are host data (§11) |
| 15 | Bidirectional text (still "experimental and incomplete" after 5 years) | geometry assumes x = Σ preceding widths | app/Edit-side; our spans expose run boundaries (and directional payload where the language defines it) for a bidi-aware layout (§11) |
| — | **Meta: memory safety** (168+ crash-fix entries) | C++ with manual lifetime management | already impossible by construction here — `#![forbid(unsafe_code)]` engine, unsafe confined to the audited ABI crate; fuzzed in Phases 4/14 |

---

## 5. Capability matrix — Syntax today vs the reference 5.6.0

Legend: ● yes / ◐ partial / ○ no / — not applicable.

| Capability | Syntax (today) | Lexilla 5.6.0 |
| --- | --- | --- |
| Implementation language | Rust (edition 2024), `#![forbid(unsafe_code)]` engine | C++20 (GCC 14 / MSVC 2022) |
| Memory-safety record | OOB/crash class impossible in the engine; unsafe confined to the audited ABI crate | 2024–26 dominated by OOB writes/hangs/crashes; ctype UB fixed only in 5.6.0 |
| Standalone build | ● self-contained | ○ requires peer Scintilla headers |
| Runtime dependencies | 0 (one optional first-party crate behind the `edit` feature) | 0 third-party (C++ stdlib) |
| Catalogue | 139/139 reference modules (frozen) + 4 first-party under the opt-in `extended` feature (dockerfile, hcl, swift, kotlin) | 139 modules |
| Style metadata (`NamedStyles` family) | ● every entry's metadata surface suite-verified; 35 entries ship populated style-name arrays — exactly the modules that have them upstream (generated per-lexer catalogue: docs/styles.md) | ◐ ~40 lexers ship arrays |
| Byte-exact oracle vs the reference | ● 577 compiled-reference fixtures (589 with the first-party) + vendored corpus × 3 modes + metadata snapshot + ABI | — (cannot oracle itself) |
| Corpus verification modes | ● whole-file, per-line restart, CRLF/LF (all vendored docs) + fixtures | ● whole-file, per-line restart, CRLF/LF |
| Unit tests for support classes | ● ports of the reference cases + Rust-native additions | ● Catch2 suite |
| C ABI | ● 8 protocol symbols + additive `ReleaseLexer`; 28-slot vtable reconstruction | ● 8 symbols |
| Factory entry points | ● works for every entry (documented divergence) | ◐ null for 88/139 |
| ABI verification in CI | ● independent C++ host + minimal C host example, Linux + Windows + macOS (aarch64 and x86_64) | ◐ self-hosted TestLexers/Metadata on 3 OS |
| Threading | ● race-free `OnceLock` init; `Send` instances; documented model | ○ documented-by-absence unsynchronized init |
| Benchmarks | ● 17-case suite in CI, variance band documented | ○ none |
| Fuzzing | ● the deterministic property campaign (generated soup × every lexer: restart, window, CRLF, no-panic/no-hang) runs un-ignored and green in CI, plus the extended-soak mode; every exemption measured against the compiled reference | ○ none in CI |
| Incremental re-lex protocol | ● position+length API; restart from edited line with preceding style byte; proven against Edit | ● same API shape; per-line pass in its harness |
| Stability guarantees | ● the campaign wall in CI + the exemption ledger, every entry probe-verified against the compiled reference and re-audited content-fed (docs/exemption-audit.md) | ◐ enforced by its harness on its corpus |
| `PropertyNames()` ordering | ● definition order — the reference is definition-order too; pinned order-exact by a golden-based parity test | ● definition order (verified, not `std::map`) |
| Unicode tables | ● Unicode 17.0.0, generated table, provenance-noted | ● Unicode 17.0.0 |
| Portability targets | ● Linux/Windows/macOS CI; `no_std`+`alloc` engine; wasm32-unknown-unknown with byte-parity verification | ● Linux/Windows/macOS builds |
| Extensibility for new lexers | ● the opt-in `extended` feature ships (4 first-party lexers at the full evidence bar); ID-200+ policy documented; C surface frozen pending the designed additive ABI v2 | ◐ `AddStaticLexerModule` (requires ABI-identical builds — the reference's own header warns) |
| Provenance discipline | ● `PROVENANCE.md`, dual licence, vendored corpus isolated to test data | — (upstream origin) |
| Documentation | ● integration.md, abi.md, generated styles.md, generated README table, both host examples compiled and run in CI on all three OSes | ◐ protocol docs live in Scintilla's doc set |
| Development cadence | 129 commits, 2026-12-20 → 12-25 | ~quarterly releases, one maintainer, 27-year history |
| Measured head-to-head performance | ● per-lexer, over every committed document, CI-gated; aggregate 0.995–1.016× after the Phase 6 programme (0.75× before) | — (publishes nothing) |

---

## 6. Where we stand — honest scoreboard

### 6.1 Already won (keep and defend)

1. **Behavioural completeness at the class level** — every support
   class, protocol entry point, catalogue module but one, and test
   mechanism of the reference has a port pinned by a committed oracle.
   There is no remaining reference behaviour to port except `bib`.
2. **Safety** — the only library in this lane whose engine is
   `#![forbid(unsafe_code)]`, whose entire 2024–26 reference bug class
   is impossible by construction, and which had to *tolerate the
   reference's own out-of-bounds behaviour* to build its oracle.
3. **Verification depth** — reference corpus (228 docs × 3 modes) +
   577 compiled-reference fixtures (589 with the first-party) +
   metadata snapshot + unit ports + ABI suite + independent C++ and C
   hosts + the deterministic property campaign, all in CI. The reference runs
   none of an independent host or a self-oracle.
4. **Threading** — race-free init, `Send` instances, documented model.
5. **The factory fix** — a working factory for every entry; the
   reference's trap is documented and regression-tested.
6. **Benchmarks** — a 17-case suite runs in CI with a published
   variance band (the reference has none at all).
7. **The 2024–26 fix wave is inherited** — pinning 5.6.0 means the
   ctype UB fix, the OOB sweep, and the keyword lower-casing fix are
   the behaviour our fixtures pin, not the decade of bugs before them.
8. **Provenance and licensing discipline** — decision-recorded, corpus
   isolated, dual-licensed engine.

### 6.2 Behind (the phases exist to close these)

| # | Gap | Phase |
| --- | --- | --- |
| 1 | ~~`bib` module missing~~ **Closed 2026-12-23 (Phase 1)**: catalogue 139/139, `cppnocase` has its dedicated fixture | 1 |
| 2 | ~~Hygiene debt~~ **Closed 2026-12-23 (Phase 0)**: paths, generators, prose and doc pointers all repaired and guarded by tests | 0 |
| 3 | ~~`PropertyNames()` ordering diverges~~ **Closed 2026-12-23 (Phase 0)**: the divergence was unverified — the reference is definition-order and the ports already match; now pinned order-exact by a golden-based parity test (the planned "sort" would have created the divergence) | 0 |
| 4 | Property *values* cannot reach a wrapped lexer through the Edit adapter (`property_set` not surfaced; untested path) | 0 (coordinated with Edit) — **still open** |
| 5 | ~~No measured head-to-head performance vs the compiled reference~~ **Closed 2026-12-23 (Phase 2)**: measured over every committed document, CI-gated — aggregate 0.82×, gap narrowing (Phase 6 step 1 in) (see `docs/benchmarks.md`) | 2 |
| 6 | ~~Refined mode does not exist~~ **Closed 2026-12-23 (Phase 3, 0.4.0 + 0.5.0)**: `create_lexer_refined`, the 71-site capacity audit, named inactive/sub-styles, strict property validation, the divergence ledger | 3 |
| 7 | ~~No fuzzing~~ **Closed 2026-12-24 (Phase 4)**: the deterministic property campaign over generated soup runs UN-IGNORED and green in CI — restart, window, CRLF and no-panic/no-hang invariants over every catalogue lexer — plus the `PROPERTY_CAMPAIGN=extended` soak mode (the 1.0 final campaign re-ran it and adjudicated two more measured reference instabilities, `as`/`asm`, into the ledger) | 4 |
| 8 | ~~Nothing ships beyond the reference catalogue~~ **Closed 2026-12-24/25 (Phase 5, instalments 1–4)**: the opt-in `extended` feature ships `dockerfile`, `hcl` (Terraform), `swift` and `kotlin` at the full evidence bar; the C ABI catalogue stays frozen at the reference 139 (ABI v2 is the designed extension point) | 5 |
| 9 | ~~Per-lexer performance unmeasured~~ **Closed 2026-12-23 (Phase 2 + 6)**: per-lexer head-to-head over every committed document, CI-gated; the eight-step optimisation programme took the aggregate from 0.75× to 0.995–1.016× | 6 |
| 10 | ~~std-only; no no_std/WASM/macOS~~ **Closed 2026-12-24 (Phase 7, 0.8.0)**: `no_std`+`alloc` engine, wasm32-unknown-unknown with byte-parity harness, macOS aarch64+x86_64 in CI | 7 |
| 11 | ~~No docs programme/examples/tags~~ **Closed 2026-12-25 (Phase 8, 0.11.0)**: integration.md, abi.md, generated styles.md, both host examples compiled AND run in CI on all three OSes, the generated README table, the maintained CHANGELOG | 8 |
| 12 | ~~cpp inactive/substyle style-name gap~~ **Closed 2026-12-23 (Phase 3)**: refined mode ships the named styles upstream left as a TODO; classic mode keeps byte-parity by contract | 3 |

---

## 7. The final architectures — the two-mode classic engine (1.0) and the ENGINE-2 track (2.0)

Design goals, in order: (1) never break the frozen compatibility
surface (byte-exact classic mode, the 8 symbols, the 28-slot vtable,
`Lexilla.dll`/`libLexilla.so`, namespace `lexilla`, catalogue identity);
(2) make the refined path measurably the best lexer engine available;
(3) keep the engine zero-dependency, safe, deterministic, stable;
(4) make the library first-class in the wider host ecosystem (Rust, C,
Edit, embedded, WASM); (5) with ENGINE-2 (§7.7), supersede the classic
*model* itself while the classic engine stays the frozen floor and the
differential oracle.

### 7.1 The engine, layer by layer

```
HOST SURFACES
  Rust API                      C ABI (Lexilla.dll / libLexilla.so)   Edit adapter (feature "edit")
  create_lexer()                8 protocol symbols + ReleaseLexer       EditLexer / EditDocument
  create_lexer_refined()  P3    28-slot ILexer5 vtable reconstruction notepadrust-edit LexerInstance
  Box<dyn Lexer5>               24-slot IDocument host vtable          one-way dep, no cycles
  owned Strings/Vecs            reference-identical buffer lifetimes
        │                              │                                   │
        └──────────────────────────────┴───────────────────────────────────┘
                                       │
        CATALOGUE  (lexer_module.rs; OnceLock; race-free)
        LexerModule statics: name ↔ SCLEX_* id, word-list descriptions,
        LexicalClass style metadata, factory per entry
        139 reference modules (Phase 1) ── extended set behind an opt-in
        feature (Phase 5; default build keeps the exact reference catalogue)
                                       │
        LEXER5 CONTRACT  (trait; ILexer5-equivalent, 28 methods + Drop)
        ┌────────────── classic mode (default, forever byte-exact) ──────────┐
        │  every reference quirk preserved where observable; pinned by       │
        │  fixtures · corpus × 3 modes · metadata snapshot · ABI suites       │
        ├────────────── refined mode (opt-in, Phase 3) ───────────────────────┤
        │  no capacity clamps · language-correct defaults · named inactive/   │
        │  sub-style styles · strict property validation · divergence ledger  │
        └──────────────────────────────────────────────────────────────────────┘
                                       │
        LEXERS  (123 → 124 files): per-file ports mirroring upstream
        control flow (kept diffable); multi-registration via LM_* statics
                                       │
        LEXER INFRASTRUCTURE
        LexAccessor (4000/500 window)   StyleContext (the state machine)
        WordList · InList · CharacterSet · CharacterCategory (Unicode 17)
        PropSet · OptionSet · SparseState · SubStyles · shared fold helpers
                                       │
        DOCUMENT CONTRACT  (trait; IDocument minus BufferPointer)
        host-implemented: text, styles, line states, fold levels, encoding
                                       │
        PROTOCOL CONSTANTS  (constants.rs): SCLEX_* · SCE_* · fold-level
        masks · interface versions — frozen compatibility facts
```

### 7.2 The two-mode engine

- **Classic mode is the contract**: identical observable behaviour to
  the pinned reference revision — every quirk that is observable stays,
  guarded by the differential fixtures, the corpus, the metadata
  snapshot and the ABI suites, forever. This is what hosts of the
  classic ecosystem plug into with zero surprises.
- **Refined mode is the product**: the same lexers with the reference's
  bugs and quirks *engineered out* — no capacity artifacts, correct
  defaults for the languages served, named inactive/sub-styles, strict
  property diagnostics. Opt-in, never the default, never exposed
  through the frozen C ABI (an additive v2 surface is sketched in
  Phase 7 and frozen the same way v1 is).
- The modes share one implementation; every refined divergence is a
  branch point with a paired test that asserts both behaviours
  explicitly. No divergence exists without a ledger entry in
  `docs/compatibility.md`.

### 7.3 Crate and delivery layout (target)

```
crates/syntax             engine — zero deps, #![forbid(unsafe_code)],
                          features: edit (Edit adapter), extended
                          (first-party extra lexers, Phase 5), std
                          (no_std split, Phase 7)
crates/syntax-cabi        Lexilla.dll / libLexilla.so — the audited
                          unsafe boundary; 8 symbols + ReleaseLexer
tools/                    generators: fixtures, character table,
                          factory thunks, catalogue, head-to-head bench
docs/                     roadmap-strongest.md (this file),
                          benchmarks.md (P2), compatibility.md (P3),
                          integration.md, abi.md, styles.md (P8)
examples/                 minimal Rust host and C host (P8)
crates/syntax/tests/      fixtures + vendored corpus + metadata
                          (byte-exact, SHA-canaried, Phase 0)
```

### 7.4 ABI policy

Frozen facts (never change): the 8 protocol symbols and signatures; the
28-slot `ILexer5` vtable order; the 24-slot `IDocument` host order; the
`Lexilla.dll` / `libLexilla.so` output names; the `lexilla` namespace;
the catalogue's names, ids and order in default builds; reference
buffer-lifetime semantics. Additive-only evolution, in the footsteps of
`ReleaseLexer` and the everywhere-working factory: any v2 surface gets
new names, its own ABI suite, and a documented policy decision —
existing hosts must never observe a change.

### 7.5 The Edit boundary

Edit consumes Syntax one-way through two narrow contracts: Syntax's
`Document` trait (host-side integration surface) and Edit's
`LexerInstance` (engine-side contract). Syntax never depends on Edit
except through the opt-in `edit` feature adapter; Edit never absorbs
lexer implementations; no cycles, per the ecosystem contract. Phase 0
closes the adapter's `property_set` gap (a coordinated `LexerInstance`
extension in Edit plus an integration test here proving property values
flow and take effect through Edit).

### 7.6 Engine invariants

`#![forbid(unsafe_code)]`, zero third-party runtime dependencies, no
panics on any input in library paths, deterministic outputs, styling a
pure function of (document, configuration, position), allocation
bounded by O(document + keyword lists). The vendored corpus keeps the
reference licence, stays byte-exact and test-only. Every generated
artifact's generator is committed with its provenance.

### 7.7 The 2.0 engine track — ENGINE-2

The one-sentence model:

> The engine becomes a **pure function** — `(text snapshot,
> configuration, checkpoint states, range, budget) → (style spans, fold
> tree, updated checkpoints, deltas)` — with typed state, unbounded
> styles, and convergence detection; the classic engine remains the
> compatibility floor and the differential oracle.

Twelve structural pillars, each naming the reference weakness it
removes (taxonomy §4/§4.1, limits §2.3):

1. **Span styling, unbounded style IDs.** `u32` style IDs over
   run-length spans; point query O(log n), range read O(k + log n),
   bulk append mirroring the classic path's complexity. The 256-style
   ceiling, substyle contiguity, and extended-style offsets all die;
   style-byte materialization exists only at compatibility boundaries
   and is measured.
2. **Typed checkpoint state.** Every lexer declares its state type
   (`Clone + PartialEq + Serialize + Send + 'static`), stored sparsely
   at checkpoints — `SparseState` generalized. Deep states (cpp
   inactive-code tracking, LaTeX nesting, HTML context stacks) become
   fully captured and host-persistable as versioned blobs.
3. **Restart at any checkpoint.** No watermark protocol exposed to
   hosts; no line-start-only restarts. Line-anchored states remain
   available as a compatibility mode.
4. **Convergence detection.** Because states are comparable,
   incremental re-lex stops at the first downstream checkpoint whose
   state matches the stored one and declares the remainder unchanged.
   No classic engine can express this; it is the largest
   incremental-work win available.
5. **Pure engine, host-scheduled.** `&self`, `Send + Sync`, no locks;
   lexing takes a **budget** (deadline/cancellation token checked at
   safe boundaries) and returns resumable progress. Hosts schedule —
   UI slices, viewport-first, background threads — and the "should be
   avoided" thread guidance becomes meaningless.
6. **Transactional deltas.** Every call returns exact deltas (span
   diffs, fold diffs, checkpoint updates) so the host can mirror and
   fold them into undo — the fix for the reference's own admission
   that styling is not stored in undo actions.
7. **Typed fold trees + declarative folding.** A tree of regions
   (start, end, kind, label), unbounded depth, whitespace/header as
   data not bits; declarative fold configurations replace per-lexer
   folklore; stream folds (their ToDo: HTML element contents) fall
   out of region ranges; a shim reproduces classic SC_FOLDLEVEL ints
   exactly.
8. **Schema-validated configuration.** Typed descriptors (name, type,
   default, range, description) published by every lexer; unknown or
   invalid settings produce errors, never silent drops; keyword sets
   get declared names and semantics.
9. **UTF-8 core, typed invalidity.** Validated UTF-8 over a
   character-stream API; invalid bytes are `Invalid(byte)` tokens, not
   sentinel codepoints; DBCS documents convert at the boundary
   (EncodeDetect); char↔byte position mapping for hosts.
10. **Lexer composition.** Embedded languages become first-class
    range delegations with composite state — the fix for the
    HTML mega-lexer where five languages live in one file and
    keyword sets are positional folklore.
11. **Declarative PatternLexer.** A rules engine for config formats
    and simple languages, authorable **without Rust** as data —
    their ToDo's "simple pattern based styling", plus the
    user-defined-language capability Notepad++ bolted on at app
    level. New languages ship as data (Phase 13's declarative route).
12. **Verification supremacy.** Born with the harness: differential
    vs classic + compiled reference, incremental property suites
    (any edit sequence → re-lex == from-scratch), invalid-input
    corpora, fold invariants, perf gates, fuzz (Phase 14).

The interface sketch (design targets, not final signatures):

```rust
pub trait SourceText {                 // host's immutable view
    fn len_bytes(&self) -> usize;
    fn slice_bytes(&self, range: Range<usize>) -> &[u8];  // validated UTF-8
    fn line_span(&self, line: usize) -> Range<usize>;
    fn line_count(&self) -> usize;
    fn position_map(&self) -> &dyn PositionMap;          // char<->byte
}

pub trait StyleSink {                  // spans, never per-byte
    fn style(&mut self, range: Range<usize>, style: StyleId);       // StyleId = u32
    fn fold(&mut self, region: FoldRegion);
    fn decoration(&mut self, kind: DecorationKind, range: Range<usize>, value: u32);
}

pub trait Lexer2: Send + Sync {
    fn id(&self) -> &'static str;
    fn config_schema(&self) -> &'static ConfigSchema;
    fn lex(&self, text: &dyn SourceText, range: Range<usize>,
           seed: &LexStateBlob, sink: &mut dyn StyleSink,
           budget: &mut Budget) -> Step<LexProgress>;
    fn decode_state(&self, blob: &LexStateBlob) -> Box<dyn AnyState>;
}
```

Design rules: object-safe by default (catalogue over `dyn Lexer2`);
states are erased-but-typed versioned blobs; every public type
`Send + Sync`; budget checks at every buffer refill and line boundary.

**Compatibility strategy — the floor never drops.** The classic engine
stays authoritative for parity forever; a lexer moves to ENGINE-2 only
when its implementation passes the full differential suite (v2 ==
classic == compiled reference on its fixtures and corpus documents)
plus the incremental property suite; `style_byte_at`/`fold_level_ints`
shims materialize v2 spans into classic formats for Lexilla-ABI hosts
and Edit's current API, with the cost measured; upstream Lexilla
releases absorb into classic first via the regen tools, then v2 picks
them up differentially.

**Crate layout addition:** `crates/syntax-engine` (zero-dependency,
`#![forbid(unsafe_code)]`) carries the v2 core; the catalogue facade
routes v2-first with classic fallback per name. Nothing ever leaves
the catalogue.

---

## 8. The work programme

Phases are sequential by dependency, but each ships a usable, tested
increment. Every phase ends with: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --all-targets` (plus `--features edit` where
relevant), the cabi build, and — where the phase touches behaviour —
the differential/corpus/metadata suites green and byte-unchanged unless
the phase says otherwise. "Closes" tags reference §6.2.

**Status (2026-12-23, unified edition):** this roadmap adopted
(including the ENGINE-2 track). **Phases 0, 1, and 2 have landed** (see
`CHANGELOG.md` 0.2.0/0.3.0 and the phase log in Appendix C): catalogue
complete at 139/139 (`bib` first-party), the hygiene batch, the
SHA-256 byte-integrity canary, the PropertyNames parity layer, the
`cppnocase` fixture, the prose truth-pass, and the measured
head-to-head against the compiled reference (`docs/benchmarks.md`,
CI-gated: aggregate **~1.0×, 589 cases** (0.75× before Phase 6; Phase 6 closed)
first target). **Phase 3 is complete** (0.4.0–0.5.0: `create_lexer_refined` + the
`go` alias, the capacity-clamp audit over all 71 fixed-buffer sites —
the observable clamps (tcmd's 16,384 line, the tex/metapost interface
lines, clarion's numeric buffer) grow in refined mode while the
word-class clamps are pinned non-observable by boundary fixtures —
cpp's inactive and sub-style names, strict property diagnostics, and
the audit's port-bug fix (metapost `interface=none` panic, L10); see
`docs/compatibility.md`). Phase 0's Edit-side property gap (the one item that
lives outside this repository) **is closed as of 2026-12-23**: Edit 0.2.0 (`3ac52fd`) added
`LexerInstance::property_set`/`property_get` with the upstream semantics,
this workspace pins that revision, and `tests/edit_integration.rs` proves
the values flow and take effect (`fold=1`/`fold=0` switch folding, the
first-modification position moves `SCI_GETENDSTYLED` back).

### Phase 0 — hygiene and baselines (immediate; closes #2, #3, #4)

**Landed 2026-12-23** (the Edit-side item closed in the same release by the reconciliation pass). Outcomes, with
the deviations from the original plan that the work itself revealed:

| Task | Outcome |
| --- | --- |
| Fix the stale `crates/lexilla` identity paths | **Landed**: patterns re-pointed to `crates/syntax/tests/…` (plus the new `SHA256SUMS`/`property_names.txt` guards); `tests/integrity.rs` asserts every `crates/` pattern matches real files, so path rot fails the suite |
| Fixture byte-exactness canary | **Landed**: `tools/gen_integrity_manifest.py` + `tests/SHA256SUMS` (1,900 files after the reconciliation additions) + `tests/integrity.rs` (hash canary, gitattributes guard, manifest coherence); CI additionally verifies the guards *resolve* in effect via `git check-attr` on a fresh checkout |
| Repair the generator plumbing | **Landed**: `generate_fixtures.py` writes to the live path, `reference_dump.cpp` self-identifies as the notepadrust-syntax harness, `regen_catalogue.py` is self-contained (139-row embedded upstream table, extracted from the reference sources; doubles as a porting checklist and purges stale assertion runs) |
| Align `PropertyNames()` ordering | **Resolved by evidence, not by change**: the reference returns names in definition order (AppendName), the ports already match, and the planned "sort to `std::map` order" would have *created* a divergence. The suspected divergence was unverified. Surface now pinned order-exact for all 139 lexers by `tools/property_names_dump.cpp` + the `tests/property_names.txt` golden + `tests/property_names.rs` |
| Truth-pass the prose | **Landed**: README counts (fixture count, corpus documents, 139 names, first-party `bib` row replacing the deferral note), `lib.rs` catalogue doc, `constants.rs` link fix, `word_list.rs` pointer fix, cabi `lvRelease5=3`/`dvRelease4=2` note |
| Verilog sub-style surface decision | **Resolved by probe, then corrected**: the reference's surface is vestigial — `GetSubStyleBases()` reads empty, `AllocateSubStyles(0, 2)` returns -1, `SubStylesStart(0)` = -1 (verified against the compiled 5.6.0 reference; `styleSubable[] = {0}` is dead data) — and the port matches on all three. The probe initially concluded "the default surface is exactly that", but `PrimaryStyleFromStyle` is a real divergence the first reconciliation pass caught: the reference masks the `activeFlag` (0x40) off *any* style (`MaskActive`) while the port returned styles unchanged. Fixed and pinned with the full measured surface (distance 0x40, unallocated `StyleFromSubStyle` echoing) in `lexers/verilog.rs` |
| Close the Edit property gap | **Landed**: Edit 0.2.0 (`3ac52fd`) added `LexerInstance::property_set`/`property_get` with the upstream semantics (`LexState` forwarders, `SCI_SETPROPERTY` marks the document modified from the reported first-modification position, `SCI_GETPROPERTY*` consult the instance first, container bag kept for the container path); this workspace pins that revision, `edit_adapter.rs` surfaces the pair, and `tests/edit_integration.rs` proves the values take effect (`fold=1`/`fold=0` switch folding; `SCI_GETENDSTYLED` moves back) |
| CHANGELOG + versioning discipline | **Landed**: `CHANGELOG.md` opened; 0.2.0 shipped with Phases 0+1 |

### Phase 1 — catalogue completion (closes #1)

**Landed 2026-12-23.** The catalogue is complete: `GetLexerCount() == 139`,
registration order identical to the reference, `bib` registered between
`batch` and `blitzbasic`.

| Task | Outcome |
| --- | --- |
| First-party `bib` lexer | **Landed**: `lexers/bibtex.rs` implements the reference's documented behaviour with **two upstream defects fixed** (not reproduced): (1) the value-scan `IsAlphaNumeric(char)` helper shadows lexlib's `IsAlphaNumeric(int)` and recurses into itself for every ASCII byte — the compiled reference **segfaults on every `name = value` line**, which is why no reference oracle can exist for the value paths (a stronger finding than the recorded one-line-past-end crash, which is also guarded); (2) the tail fold-level over-read is guarded so the line-range access never leaves the document. A third first-party divergence is documented: `%`-comments also close at `\r`, so CRLF pairs style consistently (upstream leaves `\r` comment-styled next to a default-styled `\n`) |
| First-party evidence for `bib` | **Landed, then expanded by the reconciliation pass**: corpus in the upstream `TestLexers` format (`tests/upstream-examples/bib/`, three documents: realistic values, value-free, corner cases) with hand-verified `.styled`/`.folded` outputs; the value-free document is byte-verified against the compiled reference through the clamped harness (107/107 style bytes, 6/6 fold levels); all corpus modes (whole, per-line, CRLF) green; unit tests including the no-recursion battery over every value shape. Plus a second corpus in `tests/firstparty-examples/bib/` — 13 documents covering every entry form, value shape, comment and line-ending case, with the per-document hand-derivation in `VERIFICATION.md` and two reference-verified corners (empty document → level `0x1400` byte-identical to the clamped reference; plain documents → base levels + white-flagged implicit line) — asserted by `tests/firstparty.rs` byte-exactly and for per-line restart convergence and CRLF/LF equivalence. The shipped `bibtex.rs` passes both corpora unchanged |
| `cppnocase` differential fixture | **Landed, then expanded**: the 555th fixture, generated through the reference; the reconciliation pass added three more direct pairs (basic, mixed-case keyword lists, folding); both regenerations proved byte-determinism (only the new files changed) |
| Snapshot bookkeeping | **Landed**: constants added, metadata omission list now empty, factory thunks regenerated (139), README updated, deferral note superseded |

Acceptance: `GetLexerCount() == 139` with catalogue order identical to
the reference; all suites green; new evidence green; the ABI count
assertion updated.

### Phase 2 — the measured head-to-head (closes #5)

**Landed 2026-12-23.** Outcome: the question "faster or slower than the
reference, per lexer, same machine" now has a measured, CI-gated answer.

| Task | Outcome |
| --- | --- |
| Same-driver benchmark harness | **Landed**: `tools/reference_bench.cpp` (compiled `-O2` against the operator-provided pinned tree) mirrors `benches/lexing.rs`'s timing discipline exactly — warm-state pass, adaptive warm-up, batched median, 5-line re-lex window with the same null rule; the Rust bench gained `--fixtures` (all 555 manifest cases), `--dump-cases`, and `--no-tiled` modes over one shared measurement core; `tools/head_to_head.py` drives both engines over every committed document (576 fixtures + 13 corpus cases) and merges per case |
| Publish the comparison | **Landed**: `docs/benchmarks.md` — methodology (machine, compilers, flags, `lto = "thin"` disclosure), variance discipline, and the first full per-lexer table. The honest headline: **aggregate 0.84×** (reference 92.5 MB/s vs ours 77.7 over 182,744 bytes), 6 wins / 21 ties / 111 losses of 137 lexers, ratios clustered (median 0.79) — the gap is **systematic, not algorithmic**, the first Phase 6 target; re-lex windows are equivalent (33.8% vs 31.2% median share), so the incremental path is not the problem |
| CI integration | **Landed**: a dedicated `head-to-head` job fetches the pinned reference (release asset `reference-lexilla-5-6-0`, sha256-verified), runs the subset shape (one fixture per lexer + corpus, full timing profile), gates against the committed `bench/head-to-head-baseline.json` (aggregate 0.75× headroom while the baseline is from the development container; per-lexer 0.55× for ≥2 KB lexers — calibrated on measured run-to-run drift where small-fixture lexers swing 2×), and uploads the results as artifacts. Dev-time tooling only; the reference never becomes a shipped dependency |
| Dev tooling isolation | **Landed**: the reference tree comes from the pinned release asset (the exact zip the fixtures were generated from); the minimal Scintilla headers the reference build needs are vendored under `tools/reference-headers/` with the upstream license |

Acceptance: `docs/benchmarks.md` answers "faster or slower than the
reference, per lexer, measured on the same machine"; CI gates it. ✓

### Phase 3 — refined mode (closes #6, #12)

**Complete 2026-12-23 (0.4.0–0.5.0).** The mode surface, the alias
mechanism, the diagnostics surface, and the full capacity-clamp audit
are in. `docs/compatibility.md` is the ledger of record (L1–L10),
each landed row with its dual test pair; `tests/refined.rs` (10
tests) is the suite.

| Task | Status |
| --- | --- |
| Mode surface | **Landed**: `create_lexer_refined(name)` (Rust-only, the C ABI stays classic-only), the `Mode` enum, `Lexer5::set_mode` default no-op (lexers without divergences ignore it), and refined-only language aliases (`go` → cpp with the Go digit separator, upstream Issue #401) |
| Capacity artifacts removed | **Complete (audit over all 71 sites)**: the word/identifier classes (100–1,000) are *proven non-observable* (truncated prefixes never match short keyword tables; representatives pinned in every size class) and need no branch; the observable clamps — tcmd's 16,384 line (0.4.0), the tex/metapost interface-detection lines and clarion's numeric-constant buffer (0.5.0) — **grow in refined mode**; the audit also found and fixed a port panic (metapost `interface=none`, L10) |
| Language-correct defaults | **Landed**: `create_lexer_refined("go")` applies `lexer.cpp.digit.separator = "_"` through the ordinary property path — the exact default a Go host needs, without touching the pinned catalogue |
| Named inactive and sub-styles | **Landed**: refined `name_of_style`/`description_of_style` name inactive base styles and sub-styles after their base style (the `inactive ` convention the port's `tags_of_style` already uses); classic keeps the reference's TODO |
| Strict property diagnostics | **Landed for cpp** (`Lexer5::unknown_properties`, library-wide default empty; recording in refined mode only) — lexers adopt as their refined branches land |
| Divergence ledger | **Landed**: `docs/compatibility.md`, rows L1–L9 (three fixed-outright reference bugs, the clamp classification with fixtures, the Go default, the cpp names, the diagnostics rollout, the COBOL fold-boundary record); `tests/refined.rs` is the dual suite (classic == pinned bytes, refined == documented improvement) |

Acceptance: ledger complete and dual-tested; classic suites byte-identical
(differential, corpus, metadata, ABI untouched); the verilog sub-style
disposition (Phase 0 decision) recorded.

### Phase 4 — the property-based correctness engine (closes #7)

| Task | Detail |
| --- | --- |
| Fuzz targets | Random documents × random lexers × random keyword lists/properties: no panics, no hangs (timeout harness), byte-determinism; committed seed corpus seeded from the fixtures; short runs in CI per push, extended runs weekly |
| Stability property suite | For every lexer over corpus + fixtures + generated inputs: whole-document == per-line restart == sliding-window re-lex; CRLF == LF. This is the reference's documented instability class (§4) turned into a permanent regression wall |
| EOF-edge generator | For every lexer with unterminable constructs: documents ending mid-string/heredoc/comment/char-literal/interpolation — the documented hang/crash class (Julia, Perl, Markdown, LaTeX, Ruby cases) guarded forever |
| Memory property | Allocator instrumentation asserting lexing is O(document + keyword lists) with no per-byte growth in steady state |

Acceptance: all targets green in CI; zero panics/hangs over the campaign;
stability property holds for classic **and** refined.

### Phase 5 — beyond the reference catalogue (closes #8)

| Task | Detail |
| --- | --- |
| Policy first | Default builds keep the exact reference catalogue (139) — the observable contract. New first-party lexers ship behind an opt-in `extended` feature (Rust API); exclusion from the frozen C ABI catalogue is a documented decision revisited only with an additive v2 |
| ID and style allocation | First-party `SCLEX_*` ids from a documented high range (reference's highest is 142; we allocate from 200 upward and record the policy); each new lexer owns its own style byte space, metadata, and docs |
| Candidate set (gated on demand + corpus) | Swift, Kotlin, Dockerfile, HCL/Terraform, Groovy — headline languages the reference cannot highlight at all; each must clear the same evidence bar as a ported lexer: corpus, hand-verified fixtures, folding, metadata, benchmark case, per-lexer docs. Languages may also arrive as **data** through the Phase-13 PatternLexer once that engine exists — same evidence bar either way |
| Re-baselining policy | The pin is 5.6.0. If the reference ships a 6.x, re-baselining is a deliberate, fixture-regenerating event with its own changelog entry — never silent drift |

Acceptance: `extended` builds with new lexers at the ported-lexer
evidence bar; default build unchanged (suites prove it).

### Phase 6 — the performance programme (closes #9)

| Task | Detail |
| --- | --- |
| Fix the losers | Drive from Phase 2 data: optimize per-lexer hot paths (candidates: HTML family, Ruby, Perl, cpp preprocessor rebuild), WordList bucket scans, LexAccessor fill patterns, ASCII skip fast paths — behaviour-preserving, classic-verified per change. **Step 1 landed (0.5.1)**: shared-path allocation removal (flush copy, per-word `String`s, lossy `value_for` conversions) and double-read line fills — aggregate 0.753x -> **0.817x**, tcmd 0.471x -> 0.704x, python -> 0.902x, batch/sinex now wins (`docs/benchmarks.md`) |
| Record everything | Before/after tables in `docs/benchmarks.md`; each optimization states its complexity characteristics (per the repo contract). **Step 1's table is in** (`docs/benchmarks.md`, "Phase 6, step 1") |
| Target | No lexer slower than the reference on any shared workload class; aggregate ≥ reference. State actuals when measured |

Acceptance: head-to-head re-run; final table published; classic
byte-exactness re-verified.

### Phase 7 — portability and reach (closes #10)

| Task | Detail |
| --- | --- |
| `no_std` + `alloc` engine | Split std conveniences behind a `std` feature; replace `OnceLock` init with a std-free equivalent; gate the adapter's `Mutex`; CI builds and runs core tests on a no-std target harness |
| WASM | `wasm32-unknown-unknown` build + a minimal highlighting example; no dependencies; documented |
| macOS CI | Mirror the Linux job (fmt/clippy/tests/cabi/host round-trip); aarch64 + x86_64 |
| Additive ABI v2 decision | If refined mode or the extended catalogue is to reach C hosts, design the additive v2 symbols (typed mode flags, catalogue extension points), their ABI suite, and freeze them the way v1 is frozen. Otherwise record the decision not to |

Acceptance: no_std build green; wasm example builds; macOS CI green; v2
decided and documented either way.

### Phase 8 — host ergonomics and documentation (closes #11)

| Task | Detail |
| --- | --- |
| docs programme | `integration.md` (Document trait, the incremental re-lex protocol incl. the init-style rule, folding levels, sub-styles, properties), `abi.md` (symbols, vtable, buffer lifetimes, linking, drop-in usage), `styles.md` (the per-lexer style catalogue **generated from the shipped `LexicalClass` arrays** — the same idea as the reference's `LexicalStyles.iface`, but generated, tagged and per-lexer), `compatibility.md` (maintained), `benchmarks.md` (maintained) |
| Examples | A minimal Rust host (Document implementation + highlight dump) and a minimal C host (load, create, lex, release) — both compiled in CI |
| README refresh | Measured claims only; the per-lexer table regenerated from suite outputs, never hand-maintained |
| Coverage measurement | Engine coverage measured; untested paths become tests or get deleted (EncodeDetect precedent) |

Acceptance: docs generated in CI; examples compile in CI; README
claims traceable to committed artifacts.

### Phase 9 — release discipline: Syntax 1.0

| Task | Detail |
| --- | --- |
| API audit | Public Rust surface stability review, MSRV decision, feature flags frozen (`edit`, `extended`, `std`) |
| Final campaign | Extended fuzz + soak; full head-to-head; stability suite over the complete corpus; coverage report |
| Scoreboard refresh | §5/§6 of this document updated with final numbers — where we lead, where we tie, and the honest story for anything left |
| Release | CHANGELOG, tagged 1.0.0, suites re-verified one final time against the pinned reference |

### Part B — the 2.0 programme (Phases 10–14, ENGINE-2)

Each phase ends with the full 1.0 gate discipline plus its own gate
below. The classic floor is never modified by 2.0 work — divergence is
added, not substituted.

### Phase 10 — ENGINE-2 core *(closes 2.0 pillars 1–6, 8, 9, 12)*

| Task | Detail |
| --- | --- |
| `crates/syntax-engine` | `SourceText`/`PositionMap`, `StyleSink`, span store (point/range/bulk), typed state blobs + checkpoint index, budget/cancellation, fold-tree data model + derivation skeleton, config schema types — zero dependencies, `#![forbid(unsafe_code)]` |
| Incremental engine | seed → lex range → progress + delta, with convergence detection and delta determinism |
| Pilot bindings | `null`, `errorlist` (stateless), `bash` (simple states), `cpp` (deep states + substyles) via a classic-bridge reusing existing lexer bodies for validation |
| Property harness | randomized edit sequences (seeded, ≥10k per pilot): incremental re-lex == from-scratch, including convergence cutoffs |

Acceptance: pilot property suite green; span-store complexity asserted
in benches (O(log n) point, O(k + log n) range); budget interruption at
any boundary resumes exactly; 10,000-style round-trip test; no
dependency added; all classic suites byte-unchanged.

### Phase 11 — priority languages on ENGINE-2

Migrate with typed states, in the order users edit: `cpp`
(+`cppnocase`), `python`, `rust`, `json`, `yaml`, `toml`, `markdown`,
`sql`, `bash` (full), `html`/`xml` structure (composition completes in
Phase 13), `css`, JavaScript-in-HTML, `diff`, `props`, `makefile`. Each
ships: config schema, declarative fold config, DBCS round-trip
(boundary conversion), invalid-UTF-8 corpus, line-end matrix
(LF/CRLF/CR/NEL/LS/PS). Edit adapter v2 prototype fed by spans.

Acceptance: ≥15 priority names on ENGINE-2, each passing differential
parity (v2 == classic == compiled reference on its fixtures + corpus
docs), the incremental property suite, DBCS and invalid-input corpora,
fold invariants; v2-vs-classic benchmarks side by side, no whole-document
regression beyond the documented noise band.

### Phase 12 — breadth migration + fold model v2

Mechanical state-extraction tooling in `tools/` (parse classic
line-state usage → emit typed state enums + checkpoint glue), batches
of ~20 lexers through Phase-11-scale checks; holdouts stay on classic
and are listed. Full declarative fold configuration; fold-tree
derivation with kinds and labels; **stream folds** with the
HTML-element demo; classic-level shim byte-exact against classic
folders; repair of the known-bad folders (Fortran do-labels — features
upstream removed over bugs; VHDL; Matlab; SQL variants) with proper
models, differentially validated where the reference was correct and
documented where we deliberately diverge from a bug. Closes their ToDo
items on folding.

Acceptance: ≥80% of the 139 names ENGINE-2-served with all checks,
100% still served via routing, zero fixture regressions across the
full suite; fold invariants (nesting validity, edit-consistency) on
all v2 lexers; shim conformance on all fixtures; holdout list
published in the phase log.

### Phase 13 — composition, PatternLexer, and languages beyond the reference

`CompositeLexer` (range delegation, composite state); hypertext
rebuilt as html + js + css + php composition, differentially validated
against the classic mega-lexer; `PatternLexer` engine + declarative
format + validation; new languages shipped as **data** through it.
Unified with the Phase-5 `extended` catalogue: both routes (code-based
first-party lexers and declarative PatternLexer configs) clear the
same evidence bar — corpus, hand-verified fixtures, folding, metadata,
benchmark case, per-lexer docs. Verified-absent-from-the-reference
candidates for the declarative route: `graphql`, `hcl`/`terraform`,
`just`, `protobuf`, `thrift`; code-route candidates per Phase 5
(Swift, Kotlin, Dockerfile, Groovy, HCL via either route). User-defined
language authoring documented. Closes their ToDo items on pattern
styling and composition.

Acceptance: composite hypertext parity suite byte-exact vs classic on
its corpus + fixtures; ≥3 new languages shipped with full evidence;
PatternLexer configs validated against their schema at load.

### Phase 14 — interop hardening, peak verification, 2.0

v2 C ABI (versioned, additive — frozen the way v1 is); macOS CI
mirroring the Linux job; machine-readable style/config metadata for
100% of the catalogue; state-blob stability tests; seeded differential
fuzz campaign (v2 vs classic vs compiled reference on generated
corpora; time-budgeted in CI, on-demand long runs documented);
multi-threaded whole-catalogue test under race detection;
variance-aware perf gates (in-run medians; flag only beyond the
documented runner band, with a re-run protocol); API stability
charter; **2.0** tagged. Closes every open item in §2.2's
"tested nowhere" list.

Acceptance: three-platform CI green including ABI conformance; fuzz
campaign clean over the documented budget; race-detector suite green;
metadata conformance 100%; the §12.2 ledger audited row by row from
CI artifacts.

---

## 9. Measurement plan — how "strongest" is proven, not asserted

1. **Parity** (permanent): differential fixtures + vendored corpus × 3
   modes + metadata snapshot + ABI symbol set + C++ host round-trips,
   green at the pinned revision; the SHA canary (Phase 0) proves the
   bytes; re-baselining is deliberate and logged.
2. **Performance** (Phases 2/6): one harness, both engines, same
   machine, same documents, release builds; results published with
   methodology; regression gates against recorded baselines; the CI
   variance band documented before Phase 2 publishes its first table.
3. **Stability** (Phase 4): property suite + fuzz campaign; styling is
   a pure function of (document, configuration, position); CRLF == LF.
4. **Safety**: forbid(unsafe) stays; every cabi change re-audited;
   fuzz proves no panics on any input.
5. **Coverage**: measured before 1.0; untested paths become tests or
   get removed.
6. **Claims discipline**: README and docs cite tables and files, never
   vibes; anything unmeasured is marked *target* until a harness says
   otherwise.

---

## 10. Invariants, risks, and non-goals

**Invariants (from the repository contract, restated as engineering
constraints):**

- Engine `#![forbid(unsafe_code)]`, zero third-party runtime
  dependencies; all `unsafe` stays in the audited ABI crate.
- The frozen ABI facts (§7.4) never change; evolution is additive-only.
- Classic mode stays byte-exact against the pinned reference, guarded
  by the suites, forever; accuracy-affecting improvements ship as
  refined mode or opt-in features.
- The vendored corpus keeps the reference licence, stays byte-exact,
  and never ships in a built library; every generated table's generator
  is committed with provenance (`PROVENANCE.md`).
- No third-party lexer framework is substituted for this engine
  (ecosystem dependency policy); the one first-party integration is the
  optional `edit` feature, one-way, cycle-free.
- `SCLEX_*`, `SCE_*` and fold-level constants are protocol facts;
  renumbering is forbidden (already test-pinned).

**Risks and mitigations:**

| Risk | Mitigation |
| --- | --- |
| Two-mode engine doubles the state matrix | One implementation, small branch points, paired dual-mode tests; classic is exactly today's behaviour and the existing suites pin it |
| Refined-mode divergences disputed as "wrong" | Every divergence needs a ledger row with rationale and a reference-history citation; no divergence without upstream evidence it is a wart |
| New lexers have no upstream oracle | The same evidence bar without the oracle: hand-verified fixtures, corpus, property suites; gated on demand |
| Benchmark noise on CI runners | The variance band is already documented from real data; longer weekly runs; same-machine comparisons only |
| `no_std` conversion hits std idioms in 123 lexer files | Audit first (Phase 7 starts with the audit, EncodeDetect-style); only the engine goes no_std; std conveniences stay behind the default `std` feature |
| The reference moves (6.x) | The pin is explicit; re-baselining is a deliberate fixture-regenerating event with its own changelog entry |

**Non-goals:**

- Building a GUI editing engine or a document model — that is Edit's
  role; Syntax stays a lexer library.
- Tree-sitter-class incremental parsing; if a host wants that, the
  protocol is the seam, not this engine's internals.
- A multi-library loader (the reference's client utility role) — hosts
  embed one first-party library.
- Breaking the frozen compatibility surface for any convenience.
- Beating the reference by dropping its languages or its observable
  behaviour — breadth and compatibility are the floor; the wins come
  on top, never instead.

---

## 11. Ecosystem coordination — Edit and the application

We are the lexical engine; the fixes for the reference's editor-layer
bug classes (§4.1) live in `notepadrust/Edit` and the application.
This section is the contract we owe them; items are *their* work,
tracked here so the architecture stays coherent. Nothing here blocks
our phases.

**To Edit (document/undo/selection/search):**

1. **Transactional derived state** — accept our per-edit
   span/fold/state deltas into undo actions, closing their own
   "only the characters - not the formatting" admission (Phases 10–11
   deliver deltas; Edit owns folding them in).
2. **Span-native styling storage** — replace per-byte style arrays
   with span mirrors; layout caches key on our span revisions instead
   of a style clock.
3. **Character-based position APIs** over the byte-position map we
   provide; line breaks as atomic tokens (a CRLF can never carry two
   styles — their bug 4.3.3); uniform Unicode line ends with no
   lexer involvement.
4. **IME composition as a first-class tentative transaction** over our
   snapshot API (their 104-mention bug class).
5. **Geometry-aware selection** — rectangle and virtual space as
   coordinates, not emulation over (anchor, caret) pairs.
6. **Snapshot-based background reads** for host-scheduled lexing
   threads.

**To the application:** adopt Edit + Syntax per the ecosystem
dependency policy (the pending main-repo swap this library exists to
unblock); rendering consumes spans and fold trees directly rather than
byte-materializing; bidirectional layout (their own bug class 15)
builds on the run boundaries our spans expose.

**From us to them, guaranteed by this plan:** pure `&self` engine,
`Send + Sync`, no internal threads; budgeted and resumable lexing;
typed deltas; versioned state blobs; a documented error model; stable
semver after each track's release.

---

## 12. Definition of done — the "strongest" bar

### 12.1 The 1.0 bar

Syntax 1.0 is finished when all of the following are true and **each is
demonstrated by a committed, reproducible artifact**:

1. **Catalogue**: all 139 reference modules, order-identical,
   ABI-verified (`GetLexerCount() == 139`), plus at least three
   first-party languages beyond the reference shipped under the
   `extended` feature.
2. **Parity**: differential fixtures, vendored corpus × 3 modes,
   metadata snapshot and ABI suites green at the pinned revision — the
   contract held, SHA-canaried, unchanged since the phase that froze
   them except through deliberate logged re-baselining.
3. **Quirk-freedom**: every entry of §4's disposition table either
   impossible by construction, inherited fixed, property-pinned, or
   fixed in refined mode with a dual test — nothing silently
   propagated, nothing undocumented.
4. **Stability**: the property suite (whole == per-line == windowed;
   CRLF == LF) green over corpus, fixtures and seeds for both modes;
   the EOF-edge generator guards the historical hang/crash class.
5. **Safety**: engine still `#![forbid(unsafe_code)]` and
   dependency-free; fuzz campaign complete with zero panics/hangs; the
   ABI crate re-audited.
6. **Performance**: `docs/benchmarks.md` shows, measured on one machine
   with the shared harness, no per-workload loss against the compiled
   reference — or every residual loss individually documented with
   cause and a plan.
7. **Threading**: race-free init and `Send` instances remain, with the
   per-document instance model documented for hosts.
8. **Native reach**: the 8 symbols + `ReleaseLexer` verified by
   C++ hosts on Linux, Windows and macOS in CI; refined mode exposed
   in the Rust API; any ABI v2 additive and frozen by its own suite.
9. **Portability**: `no_std` + `alloc` engine builds and passes core
   tests on a no-std target in CI; the WASM example builds; zero
   third-party runtime dependencies retained.
10. **Documentation**: integration, ABI, styles (generated), and
    compatibility docs published; examples compile in CI; README claims
    re-based on measured results only.
11. **Provenance**: `PROVENANCE.md` current; every generator committed;
    the vendored corpus licence preserved and isolated; the licensing
    audit honest.
12. **Release**: 1.0.0 tagged through the release pipeline; this
    roadmap's scoreboard (§5–6) updated with the final numbers — where
    we lead, where we tie, and the honest story for anything we still
    trail on.

When those twelve boxes are ticked, Syntax is the strongest lexical
analysis and syntax-highlighting library in its weight class: the
reference's entire breadth and byte-level compatibility underneath,
its bugs engineered out, its missing languages present, its stability
proven as a property rather than promised, its performance measured
against the compiled reference on the same machine — and a safety,
threading, and portability posture the reference cannot reach from
C++.

### 12.2 The 2.0 bar — the surpass ledger

Syntax 2.0 is finished when the twelve boxes above still hold **and**
every row of this ledger is auditable from CI artifacts, with the
reference columns established by the inspections of §2–§4:

| Axis | Reference (verified) | Ours at 2.0 |
| --- | --- | --- |
| Language breadth | 139 catalogue names | all 139 served (ENGINE-2 or classic routing) **plus** first-party languages the reference cannot highlight, by code and by data |
| Style model | one style byte per character; 256-style ceiling; substyle/offset workarounds | unbounded `u32` IDs over spans; byte materialization only at frozen compatibility boundaries |
| Lex restart state | one style byte at `start-1` + one `int` per line + hidden object state; line-start restarts only | typed, serializable, host-persistable checkpoint state; restart at any checkpoint; convergence detection |
| Folding | 12-bit level + flag bits in a per-line `int`; hand-written folders; folklore quality | typed fold tree, unbounded depth, kinds and labels, stream folds, declarative configs; classic-level shim byte-exact |
| Configuration | untyped strings; discovery by source search; silent drops | typed, validated, introspectable schemas for 100% of lexers; errors, never drops |
| Unicode | byte positions; UTF-8 correctness accidental in lexers; `0xDC80` sentinels; DBCS ad hoc | UTF-8-only engine core over a character-stream API; typed invalid bytes; DBCS by lossless boundary conversion |
| Concurrency | thread guidance "should be avoided"; UI-thread styling; no cancellation | pure `&self`, `Send + Sync`, zero locks, host-scheduled with budgets and cancellation |
| Derived-state transactionality | "not stored in undo actions" | engine emits deltas per edit; host folds them into undo |
| Incremental verification | nothing edit-based anywhere; 45% of lexers with example tests at all | incremental == from-scratch property suites on generated inputs for 100% of the catalogue, plus the corpora and fixtures |
| Extensibility | none in-library; embedding is hard-coded per lexer | first-class lexer composition; declarative PatternLexer; user-defined languages as data |
| Memory safety | 168+ crash-fix entries | `#![forbid(unsafe_code)]` engine; `unsafe` confined to the audited ABI crate; fuzz campaign clean |
| Performance | no gates; eyeball timings | measured head-to-head per lexer vs the compiled reference on one machine; variance-aware CI gates; single-digit-µs incremental windows |

---

## Appendix A — Scintilla 5.7.0 file map and dispositions

Every `src/` file of the editor reference (74 files, 40,020 lines),
with its disposition: **PORTED** = in `notepadrust-syntax` byte-exact;
**ENGINE-2** = superseded by the §7.7 core; **EDIT** =
`notepadrust/Edit` domain (contract in §11); **APP** = application
domain.

| Scintilla file (lines) | Role | Disposition |
| --- | --- | --- |
| `Document.cxx/.h` (3,640+750) | text, line index, watchers, styling dispatch (`endStyled`, `EnsureStyledTo`) | ENGINE-2 contract; host side EDIT; our `edit_adapter` + `test_support` implement the lexer-facing half |
| `CellBuffer.cxx/.h` (1,382+226) | gap buffer, per-byte styles, undo hookup | EDIT; per-byte styling → ENGINE-2 spans; style-in-undo → §11.1 |
| `RunStyles.cxx` (326), `SplitVector.h` (334), `Partitioning.h` (238), `SparseVector.h` (224) | run/sparse/partition structures | EDIT (their storage); ENGINE-2 designs its own span index informed by them |
| `PerLine.cxx/.h` (553+130) | markers, fold levels, line states, annotations, tab stops | levels + states → ENGINE-2 (checkpoints + fold tree); markers/annotations/tab stops → EDIT |
| `ContractionState.cxx` (421) | fold visibility | EDIT — separation preserved |
| `ChangeHistory.cxx` (503), `UndoHistory.cxx` (645) | undo actions, editions | EDIT; our deltas make styling transactional-capable |
| `CharacterCategoryMap.cxx` (4,385) + `CharacterType.h` | Unicode categories (17.0.0), UAX #31 | PORTED (`character_category*.rs`) |
| `UniConversion.cxx/.h` (458) | UTF-8 helpers | PORTED |
| `CharClassify.cxx/.h` | word/space/punctuation sets | PORTED semantics; ENGINE-2 supersedes with categories |
| `DBCS.cxx/.h` (134) | cp932/936/949/950/1361 tables | boundary conversion (EncodeDetect) + ENGINE-2 UTF-8 core |
| `CaseConvert.cxx` (798) + `CaseFolder.cxx` | embedded case tables | ASCII folding PORTED; full Unicode case → ENGINE-2 (nocase lexers over non-ASCII) |
| `ScintillaBase.cxx/.h` (1,169+109) | lexer bridge (`LexState`), autocomplete, calltips | lexer bridge → PORTED counterpart (`edit_adapter`, `syntax-cabi` host); autocomplete/calltips → APP |
| `Editor.cxx/.h` (9,155+761) | editing engine, ~470 SCI messages, styling orchestration | EDIT/APP; orchestration replaced by ENGINE-2 host scheduling |
| `EditView.cxx` (2,889), `MarginView.cxx` (526), `PositionCache.cxx` (1,245), `ViewStyle.cxx/.h` (811+261), `Style.cxx/.h` | rendering, margins, layout cache, style definitions (`basicStyleSize = 256`) | APP; consume our spans / fold tree / metadata |
| `LineMarker.cxx` (601), `Indicator.cxx` (328), `XPM.cxx` (328) | markers/indicators/images | APP |
| `Selection.cxx` (629) | multi-selection, rectangle emulation | EDIT |
| `RESearch.cxx` (935) | POSIX-lite regex | EDIT (search; already being made incremental there) |
| `AutoComplete.cxx` (313), `CallTip.cxx` (352), `KeyMap.cxx` (176) | UX widgets, key bindings | APP |
| `Geometry.*`, `Position.h`, `Platform.h` | types, platform abstraction | APP |
| `EditModel.cxx/.h` (192+119) | shared editor state | EDIT/APP |
| `UniqueString.cxx`, `ElapsedPeriod.h`, `Debugging.h` | utilities | N/A |
| `EditThreads.h`/`RunThreads.h` | layout worker pool | APP — our engine is host-scheduled |

Plus: `lexlib/` (33 files) — every class PORTED (the §3.1 table); the
125 reference lexer files — PORTED (the §3.3 accounting); `include/`
— `ILexer.h`/`Sci_Position.h` PORTED as the C ABI, the
`Scintilla*` headers EDIT/APP-facing (§2.1 contract); platforms
(`win32/` 14 files, `gtk/` 8, `cocoa/` 10, `qt/` 4) — APP; `test/` —
superseded by our suites (§2.2).

**The map's conclusion:** of the ~70k core+lexer reference lines, the
lexical half is already ours and better-verified; the document half is
Edit's; the rendering half is the application's. The one high-leverage
target is the class everything else merely consumes — the styling and
folding model itself — which is exactly what Phases 10–12 replace
while the classic model stays the frozen floor.

## Appendix B — Current verification ledger (CI-enforced)

576 fixture documents (1,152 committed style/level files) byte-exact
against the compiled C++ reference · vendored upstream corpus: 231
upstream documents + the 3-document first-party `bib` corpus, × 3 modes
(whole-file, per-line restart, CRLF/LF) · metadata conformance against
the reference `lexerMetadata.txt` for all 139 names · PropertyNames
parity: order-exact golden for all 139 names (Phase 0) · byte-integrity
canary: 1,900 hashed test inputs with the gitattributes path guard and the
checkout-resolution CI step
(Phase 0) · ABI battery + factory thunks for all 139 entries ·
independent C++ host round-trip on Linux + Windows · Edit-integration
differential (styles and folds equal the reference document across
the crate boundary) · workspace tests (61 lib + 8 integration files)
· `clippy -D warnings` both configurations · release build ·
17-case benchmark suite with per-merge artifacts and the documented
runner-variance band (−7%…+49%, median +33%) · **measured head-to-head
vs the compiled reference (Phase 2)**: all committed documents through both
engines, one machine, one methodology; CI job gates the subset shape
against the committed baseline and attaches artifacts
(`docs/benchmarks.md`: aggregate 0.995-1.016×, per-lexer table) ·
**refined-mode dual suite (Phase 3)**: `tests/refined.rs` — classic
halves equal the pinned oracle bytes, refined halves assert the
documented improvements (the tcmd line growth, the Go alias default,
cpp style names, strict property diagnostics) · boundary fixtures for
every capacity-clamp class (erlang/au3/tads3/visualprolog/tcmd),
proving which clamps are observable · the third reference-bug record
(COBOL fold `SetLevel(-1)` — L9, tolerated by the pinned clamp).

## Appendix C — Phase log (update at every phase review)

| Phase | Status | Notes |
| --- | --- | --- |
| 0 — Hygiene and baselines | **Complete** (2026-12-23, 0.2.0) | All items landed except the Edit-side property gap (coordinated separately). The `PropertyNames` item resolved by evidence — see §8 Phase 0 |
| 1 — Catalogue completion (`bib`) | **Complete** (2026-12-23, 0.2.0) | 139/139; value-free paths oracle-verified, value paths hand-verified (two corpora: 3 TestLexers-format docs + 13 firstparty docs with `VERIFICATION.md` and reference-verified corners); `cppnocase` fixtures added (559 total, including the erlang word-buffer boundary fixture) |
| 2 — Measured head-to-head | **Complete** (2026-12-23, 0.3.0) | all committed documents, both engines, one machine; aggregate 0.995-1.016× after Phase 6's eight steps (0.75× before); `docs/benchmarks.md` + CI gate + pinned reference asset |
| 3 — Refined mode | **Complete** (2026-12-23, 0.4.0 + 0.5.0) | surface + aliases + diagnostics; the 71-site capacity audit: observable clamps grow (tcmd line, tex/metapost interface lines, clarion numeric), word classes pinned non-observable; cpp names + Go default live; the audit fixed the metapost `interface=none` port panic (L10); the erlang `cur[100]` truncation re-classified as observable and ported (L4) |
| 4 — Property/fuzz engine | **Converged and SHIPPED as a permanent wall** (2026-12-24, 0.7.2) | the deterministic campaign runs UN-IGNORED and GREEN in the workspace suite — 5003 cases over all 139 lexers, every invariant check executed, zero violations (~4 s debug, `PROPERTY_COLLECT=1` re-verifies); 5 port bugs FIXED and probe-verified against the compiled reference (edifact truncated-UNA panic, x12 negative-length abort, nncrontab continue-desync, lot fold rewind, the fortran `is_prev_line` fold flag — campaign docs 29/31/32, whole 0x400 vs per-line 0x401 on `else if` lines, reference stable); the remaining pin carries a repro (raku:8 restart, order-dependent, shared-state lead); two campaign harness bugs fixed (the one-property config hang, the collect-mode enumeration); the full exemption ledger re-measured with the campaign's own word-list configuration. 0.7.3 resolved raku:8 — the last pin — (a genuine `CharacterSet` `value_after` mistranslation fixed; its window divergence probe-measured reference-faithful, raku window-exempt): **KNOWN_BUGS is empty, zero pinned port bugs**; 0.9.0 recorded an evidence-integrity annotation — the 0.7.1 campaign-convergence batch fed keyword file PATHS to the probes (only the pin re-adjudications were content-fed), so the content-fed re-audit of the rest of the ledger is the standing next convergence task. 0.9.1 COMPLETED that re-audit (docs/exemption-audit.md): all three exemption ledgers, 93 lexer names swept with every exemption bypassed, 1436 collected violation recipes replayed against the compiled reference with content-fed word lists, the fresh per-line protocol and byte-exact CRLF twins — 1358 replays diverge exactly like our port, 78 more abort inside the reference itself (`std::out_of_range`/`std::length_error`), ZERO cases of a stable reference hiding a port bug, and 9 exemptions removed as unnecessary (fsharp/inno/modula/perl/rust/scriptol from restart, fsharp/modula from CRLF, cppnocase from window — the campaign checks them in full again); the audit also flushed out and closed two MORE measurement-defect generations — stale prebuilt probe binaries measuring the seeded protocol (59 false port-bug verdicts; `tools/build-probes.sh` now pins every probe to its committed source) and CRLF replays run on the original document instead of the twin |
| 5 — Beyond the reference catalogue | **COMPLETE: all five declared instalments landed; freeze enforced; campaign tail coverage fixed and paying off** (2026-12-24/25, 0.9.0-0.13.0) | the opt-in `extended` feature and the ID-200+ policy are in place (default build keeps the exact 139); 0.10.1 pinned the enumerable C ABI surface to the frozen reference catalogue in code (`reference_count` — under the feature `GetLexerCount`/`GetLexerName`/`GetLexerFactory`/index-creation serve exactly 139, by-name `CreateLexer` and `LexerNameFromID` keep additive reach) and put the whole extended configuration under CI (workspace test + clippy gate + the freeze-contract test; the feature previously had no CI coverage); instalment 1: `dockerfile` (SCLEX_DOCKERFILE) at the ported-lexer evidence bar (three hand-verified differential fixtures, metadata conformance, restart-safe heredocs and stage folding, a ~95 MB/s throughput floor, README row, full campaign coverage under the feature); instalment 2: `hcl` (SCLEX_HCL, id 201 — HashiCorp Configuration Language/Terraform) at the same bar — statement-position block types (overridable word list 0), value keywords (word list 1), `#`/`//`/`/* */` comments with back-scan restart reconstruction, single-line strings with the line-end unterminated discipline, `${...}` interpolation inside strings and heredocs, styled-back-scan heredocs with CRLF-content terminator comparison, and style-gated brace folding derived per line from the previous line's stored level (restart- and window-safe by construction); 12 unit tests incl. per-line restart convergence and full CRLF-twin equality, three hand-verified fixtures, firstparty metadata two lexers at that point; instalment 3: `swift` (SCLEX_SWIFT, id 202 — the Swift language) at the same bar — nested `/* */` comments with exact-depth back-scan restart reconstruction and the `/*/` overlap resolved atomically in favour of the opener, member-access keyword gating, backtick identifiers, single-line strings with atomic escape skips and paren-depth `\(...)` interpolation, raw `#+"..."#+` strings, multi-line `"""..."""` strings reconstructed by styled back-scan (the opener token styles OPERATOR, the hcl heredoc discipline), `@attribute`/`#directive` tokens, shebang, cpp-convention numbers, style-gated stored-level brace folding; 17 unit tests incl. restart convergence and CRLF-twin equality, three hand-verified fixtures, firstparty metadata now three lexers; 0.11.0 also fixed the campaign's evidence-integrity hole — the loop iterated only the frozen reference `modules()`, so dockerfile/hcl had NEVER run a campaign case (their 0.9.0/0.10.0 coverage claims were hollow); the loop now chains `extended_modules()` with reference seed streams byte-identical (default still 5004 cases) — 5112 cases under the feature, all green; instalment 4: `kotlin` (SCLEX_KOTLIN, id 203 — the Kotlin language) at the same bar — hard + soft keyword word lists with member-access gating, nested comments, single-line escaped strings with `\$` template suppression and `$name`/`${...}` templates, raw strings closing on `"""` anywhere with a NEAREST-TRIPLE back-scan restart reconstruction (handling mid-line re-openers, which line-based walks cannot see), char literals, annotations/labels, shebang, cpp-convention numbers, style-gated stored-level brace folding; 17 unit tests, three hand-verified fixtures, firstparty metadata now four lexers; kotlin's first campaign run caught three genuine defects, all fixed in 0.12.0: a multi-byte scan defect class shared by ALL first-party lexers (byte-counted scans with character-counted advances overshot token ends in UTF-8 documents — fixed across kotlin/swift/hcl/dockerfile), a stale raw_active flag, and the line-walk reconstruction's re-opener blind spot; 5148 cases green; instalment 5: `groovy` (SCLEX_GROOVY, id 204 — the Groovy language) at the same bar — the last of the declared candidate set: hard + modifier/primitive/soft keyword word lists with member-access gating, nested comments with exact-depth back-scan, FIVE quoted string forms (single-quoted no-interpolation, GStrings with DOTTED-CHAIN $name templates and line-local brace-depth ${ … }, triple-quoted '''/""" with escapes processed and mid-line closers/re-openers, and slashy regex strings /…/ — line-local by contract, expression-position gated by a previous-significant-byte tracker recomputed within each line, \/ the only escape, templates active; dollar-slashy lexes as $ operator plus a slashy), restart reconstruction by a KIND-SEPARATED BALANCED BACK-SCAN over the '''/""" windows (per-kind pending counters, odd-backslash escaped-window skip, INTERPOLATION-transparent template bodies) which resolves the nesting a nearest-triple rule cannot see; 23 unit tests incl. restart convergence and CRLF-twin equality, three hand-verified fixtures, firstparty metadata now five lexers; the instalment also fixed kotlin's nearest-triple rule (a latent defect for nested raw-in-template raw strings — replaced by the same balanced walk, regression-tested); 5184 campaign cases green under the feature (default keeps the frozen 5004); the declared Phase 5 candidate set is COMPLETE |
| 6 — Performance programme | **Steps 1-4 landed** (2026-12-23, 0.5.1/0.6.1/0.6.2/0.6.3) | step 1: allocation, re-read and per-call-zeroing removal (0.753x -> 0.817x); step 2: right-sized accessor buffers + reused line buffers (0.817x -> 0.841x); step 3: read-path inlining, `memcmp` word lookups, real substring search (0.839x -> **0.887x**); steps 4-6: the word paths stop allocating, and the per-byte read stops calling — 38 lexers' per-word `String`/`Vec` dropped for byte lookups (steps 4-5: 0.883x -> 0.899x, then **0.894x -> 0.936x**); steps 6-8, **closing Phase 6 at parity**: step 6 (the per-byte read stops calling — an ASCII fast path in `get_next_char`; A/B **0.901x -> 0.987x**, ours +10.5%), step 7 (per-word kilobyte memsets dropped via length-returning `get_current_len`; the CI gate gained an absolute 0.75x floor after tcmd's 2x cross-machine swing false-failed it), step 8 (a 128-entry ASCII category table replaces the per-byte `std::lower_bound` the reference still pays — A/B **0.982x -> 1.016x/0.995x**, visualprolog 0.85 -> **2.0x**, `word_buffer_boundary` 49 -> 167 MB/s). Full-tree aggregate now reads **0.995-1.016x on same-code runs, from 0.75x when Phase 6 began**; the sub-0.9 tail (small-doc fixed-cost class, bouncy errorlist, haskell/julia/raku 0.86-0.89x) is documented, not chased; byte-exactness re-verified per change |
| 7 — Portability (no_std/WASM/macOS) | **Complete** (2026-12-24, 0.8.0) | the engine is `no_std` + `alloc` behind a default-on `std` feature (the port files unchanged: `extern crate alloc as std` alias + an `alloc_compat` glob; the catalogue is a const slice — thread-safe by construction, the `OnceLock` gone); `wasm32-unknown-unknown` build + the `syntax-wasm` example crate with a generated 139-doc corpus, a committed checksum table and a node harness — **wasm/host byte-parity 139/139** in CI; macOS CI job mirrors Linux (fmt/clippy/tests/edit/cabi `.dylib` export check/clang++ host round-trip) on aarch64 + x86_64; the ABI v2 decision recorded (`docs/abi-v2-decision.md`: deferred with binding triggers and constraints) |
| 8 — Docs and host ergonomics | **Complete** (2026-12-25, 0.11.0) | the docs programme shipped: `docs/integration.md` (Document trait, the incremental re-lex protocol with the init-style rule, fold-level words, sub-styles, the instance model), `docs/abi.md` (the 8 symbols, the 28-slot ILexer5 and 24-slot IDocument vtables, buffer lifetimes, linking, drop-in usage), and `docs/styles.md` — the per-lexer style catalogue GENERATED from the shipped LexicalClass arrays (141 lexers, 1014 named styles, first-party marked; `tools/gen_styles_md.py`, CI-checked); both examples compile AND run in CI on all three platforms: `examples/rust-host/` (a real Document implementation + highlight dump + an edit re-lex demo) and `examples/c-host/` (load, create, lex, release — vtables declared inline, no headers needed); the README per-lexer table is now generated (`tools/gen_readme_table.py`: 131 rows in catalogue order, SCLEX ids from constants, fixture/upstream/style counts computed from the committed suite artifacts; curated notes live in `tools/readme_lexer_notes.py`) and the Status claims are auto-refreshed from the same artifacts — CI regenerates and diffs both; engine coverage measured with `-C instrument-coverage` (`tools/coverage.py`, report at `bench/coverage-report.txt`): **89.2% line / 79.2% function coverage** of `crates/syntax/src`, 128 of 139 files ≥80%, the misses classified as Lexer5 default-surface impls (exercised through the C ABI tests instead), faithful ports of the reference's own dead branches (kept by the porting policy), and defensive host-fallback paths — no deletable dead code found |
| 9 — Syntax 1.0 | **In progress** (2026-12-25) | landed so far: the API audit (public surface clean — 18 documented modules, 4 entry-point functions; feature flags `std`/`edit`/`extended` documented and frozen); **MSRV decided: 1.85** (pinned `rust-version`, full suite + workspace + wasm32 verified on 1.85.0, CI step added); the final campaign's extended soak ran and **earned its keep**: one port bug fixed (`makefile` unsigned underflow — reference-faithful wrap semantics now passed through), one genuine reference hang made terminating (`modula` zero-length-word `Forward(0)` — the compiled reference hangs identically, probe-verified; our port advances one character, all fixtures still byte-exact), and two new measured restart exemptions (`as`, `asm` — probe-verified identical divergence + exact whole-file parity; 62 measured ledger members); scoreboard §5/§6 refreshed (11 matrix rows current, 7 closed gaps struck, the one honest-open Edit-side item kept); `gen_readme_table.py` first-party set now derived from the metadata dump (the hardcoded list had gone stale); CHANGELOG 1.0.0 drafted. Remaining: the full extended collect re-run (modula's fix unblocks the sweep), the 1.0 head-to-head measurement, wasm parity + coverage refresh on the final tree, the version bump and the 1.0.0 tag |
| 10 — ENGINE-2 core | Not started | Pilots: `null`, `errorlist`, `bash`, `cpp` |
| 11 — Priority languages on ENGINE-2 | Not started | Order fixed in the phase table |
| 12 — Breadth + fold model v2 | Not started | Tooling first; holdouts listed |
| 13 — Composition + PatternLexer | Not started | Hypertext parity is the keystone test |
| 14 — Interop, peak verification, 2.0 | Not started | Closes every §2.2 open item |
