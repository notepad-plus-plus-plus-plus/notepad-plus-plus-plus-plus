# The mastery roadmap: making Syntax the strongest lexical-analysis library

Status: **adopted programme of record** (2026-12). This document is the
strategic roadmap for Syntax (`notepadrust-syntax`): what "the strongest
lexical analysis and syntax-highlighting library" means, measured; how the
reference library compares against ours, class by class and file by file;
the final architecture we are building toward; and the phased work
programme that gets us there.

The goal is **not** to become a 1:1 replica of the reference — its bugs
and quirks are its own. The goal is to beat it in every corner:
everything it does correctly, we match byte-for-byte and prove with a
pinned oracle; everything it does wrong, we either make structurally
impossible, inherited fixed, test against, or fix outright in an
opt-in refined mode. Nothing new we build may introduce a quirk of our
own.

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

Scope boundary: Syntax is a byte-oriented, single-pass, incremental
lexer library — the classic lexer-library role. It is not a GUI editing
engine (that is Edit's role, reached through the `LexerInstance`
contract), not a tree-sitter-class incremental parser, and not a syntax
validator. "Strongest" means: the best implementation of lexical
styling and folding for editing hosts — correct, stable, safe, fast,
embeddable everywhere, and honest about what it claims.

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
| `bib` absent | The reference `LexBibTeX.cxx` colouriser reads one line past the document end on **every** input, so its own harness (`TestDocument::lineLevels.at()`) throws and there is no reference output to verify a port against — documented in the README when the port was deferred. Phase 1 lands a first-party implementation that fixes the bug instead of waiting for upstream |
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
| CI | Linux (g++/clang++, incl. `make test`), Windows (MSVC amd64/arm64), macOS | Linux + Windows (fmt, clippy `-D warnings`, full tests incl. `--features edit`, ABI symbol check, C++ host round-trip, quick benchmark artifact); macOS pending — Phase 7 |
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
| 11 | `LexBibTeX.cxx` reads one line past the document end on every input (its own harness throws; multi-field entries fault before styling); the COBOL folder writes a level at `lineCurrent − 1` on line 0 | `bib` unported (Phase 1 fixes it first-party); COBOL folder behaviour pinned via the clamped fixture host, documented in the fixture generator |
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

---

## 5. Capability matrix — Syntax today vs the reference 5.6.0

Legend: ● yes / ◐ partial / ○ no / — not applicable.

| Capability | Syntax (today) | Lexilla 5.6.0 |
| --- | --- | --- |
| Implementation language | Rust (edition 2024), `#![forbid(unsafe_code)]` engine | C++20 (GCC 14 / MSVC 2022) |
| Memory-safety record | OOB/crash class impossible in the engine; unsafe confined to the audited ABI crate | 2024–26 dominated by OOB writes/hangs/crashes; ctype UB fixed only in 5.6.0 |
| Standalone build | ● self-contained | ○ requires peer Scintilla headers |
| Runtime dependencies | 0 (one optional first-party crate behind the `edit` feature) | 0 third-party (C++ stdlib) |
| Catalogue | 138/139 modules (Phase 1 → 139) | 139 modules |
| Style metadata (`NamedStyles` family) | ● every catalogue entry ships a `LexicalClass` array, metadata-suite-verified | ◐ ~40 lexers ship arrays |
| Byte-exact oracle vs the reference | ● 554 compiled-reference fixtures + vendored corpus × 3 modes + metadata snapshot + ABI | — (cannot oracle itself) |
| Corpus verification modes | ● whole-file, per-line restart, CRLF/LF (all vendored docs) + fixtures | ● whole-file, per-line restart, CRLF/LF |
| Unit tests for support classes | ● ports of the reference cases + Rust-native additions | ● Catch2 suite |
| C ABI | ● 8 protocol symbols + additive `ReleaseLexer`; 28-slot vtable reconstruction | ● 8 symbols |
| Factory entry points | ● works for every entry (documented divergence) | ◐ null for 88/139 |
| ABI verification in CI | ● independent C++ host, Linux + Windows (macOS pending) | ◐ self-hosted TestLexers/Metadata on 3 OS |
| Threading | ● race-free `OnceLock` init; `Send` instances; documented model | ○ documented-by-absence unsynchronized init |
| Benchmarks | ● 17-case suite in CI, variance band documented | ○ none |
| Fuzzing | ○ Phase 4 | ○ none in CI |
| Incremental re-lex protocol | ● position+length API; restart from edited line with preceding style byte; proven against Edit | ● same API shape; per-line pass in its harness |
| Stability guarantees | ◐ enforced on corpus+fixtures today; property engine Phase 4 | ◐ enforced by its harness on its corpus |
| `PropertyNames()` ordering | ◐ definition order (Phase 0 aligns to the reference's sorted order) | ● sorted (`std::map`) |
| Unicode tables | ● Unicode 17.0.0, generated table, provenance-noted | ● Unicode 17.0.0 |
| Portability targets | ◐ Linux + Windows CI; `no_std`/WASM planned (Phase 7) | ● Linux/Windows/macOS builds |
| Extensibility for new lexers | ◐ planned `extended` catalogue feature with a documented ID-allocation policy | ◐ `AddStaticLexerModule` (requires ABI-identical builds — the reference's own header warns) |
| Provenance discipline | ● `PROVENANCE.md`, dual licence, vendored corpus isolated to test data | — (upstream origin) |
| Documentation | ◐ README + per-lexer table; docs/ programme Phase 8 | ◐ protocol docs live in Scintilla's doc set |
| Development cadence | 87 commits, 2026-12-20 → 12-22, single active maintainer | ~quarterly releases, one maintainer, 27-year history |
| Measured head-to-head performance | ○ Phase 2 builds the harness | — (publishes nothing) |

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
3. **Verification depth** — reference corpus (231 docs × 3 modes) +
   554 compiled-reference fixtures + metadata snapshot + unit ports +
   ABI suite + independent C++ host, all in CI. The reference runs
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
| 1 | `bib` module missing (catalogue 138 vs 139; `SCLEX_BIBTEX`/`SCE_BIBTEX_*` constants absent); `cppnocase` lacks a dedicated fixture | 1 |
| 2 | Hygiene debt found by this inspection: stale `crates/lexilla` paths in `.gitattributes` (binary guards currently ineffective), fixture-generator output path, generator self-identification, `regen_catalogue.py` module list, README numeric drift, stale doc comments (`constants.rs` module path, `lib.rs` catalogue doc, `word_list.rs` test pointer) | 0 |
| 3 | `PropertyNames()` ordering diverges from the reference (definition order vs sorted) — a Rust- and ABI-observable difference | 0 |
| 4 | Property *values* cannot reach a wrapped lexer through the Edit adapter (`property_set` not surfaced; untested path) | 0 (coordinated with Edit) |
| 5 | No measured head-to-head performance vs the compiled reference — today's ~54 MB/s aggregate says nothing about the gap | 2 |
| 6 | Refined mode does not exist — reference quirks are preserved in classic mode by contract with no opt-out for hosts that want the *fixed* behaviour | 3 |
| 7 | No fuzzing, and stability is enforced only on the committed corpus/fixtures, not on generated inputs | 4 |
| 8 | Nothing ships beyond the reference catalogue — "strongest ever" needs languages the reference cannot highlight at all (Swift, Kotlin, Dockerfile, HCL/Terraform, Groovy are headline examples) | 5 |
| 9 | Per-lexer performance vs the reference unmeasured; likely losers unoptimized | 6 |
| 10 | `std`-only engine; no `no_std`/WASM story; no macOS CI | 7 |
| 11 | No docs/ programme, no host examples, no CHANGELOG/tags discipline | 8 |
| 12 | The shared cpp inactive/substyle style-name gap (upstream's own `// TODO: inactive and substyles`) — at parity with upstream, but parity with a TODO is still a TODO | 3 |

---

## 7. The final architecture — Syntax 1.0

Design goals, in order: (1) never break the frozen compatibility
surface (byte-exact classic mode, the 8 symbols, the 28-slot vtable,
`Lexilla.dll`/`libLexilla.so`, namespace `lexilla`, catalogue identity);
(2) make the refined path measurably the best lexer engine available;
(3) keep the engine zero-dependency, safe, deterministic, stable;
(4) make the library first-class in the wider host ecosystem (Rust, C,
Edit, embedded, WASM).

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

---

## 8. The work programme

Phases are sequential by dependency, but each ships a usable, tested
increment. Every phase ends with: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace --all-targets` (plus `--features edit` where
relevant), the cabi build, and — where the phase touches behaviour —
the differential/corpus/metadata suites green and byte-unchanged unless
the phase says otherwise. "Closes" tags reference §6.2.

**Status (2026-12-23):** this roadmap adopted; no phase landed yet.
Baseline verification recorded: fmt/clippy/workspace tests (73 tests
incl. the `edit` feature integration) and the cabi build all green on
the current tree.

### Phase 0 — hygiene and baselines (immediate; closes #2, #3, #4)

| Task | Detail |
| --- | --- |
| Fix the stale `crates/lexilla` identity paths | `.gitattributes` guards `crates/lexilla/tests/…` but the crate lives at `crates/syntax/tests/…` — the byte-exact binary guards are currently **ineffective** and a Windows checkout could line-ending-convert the fixtures. Re-point the patterns; add a CI-side assertion |
| Fixture byte-exactness canary | Commit a SHA-256 manifest of `tests/fixtures` + `tests/upstream-examples` and check it in a test — converts "git will protect us" into "the suite proves the bytes" |
| Repair the generator plumbing | `tools/generate_fixtures.py` writes to the dead `crates/lexilla/tests/fixtures` path (regeneration would silently land nowhere); `tools/reference_dump.cpp` self-identifies with a stale project name; `tools/regen_catalogue.py` expects an external `../upstream_order.txt` and lists module names that no longer exist — make all three current and self-contained |
| Align `PropertyNames()` ordering | Sort `option_set.rs::property_names` to the reference's `std::map` order; the metadata test's set-compare becomes order-exact. Fixes a Rust- and ABI-observable divergence found by this inspection |
| Truth-pass the prose | README: "1109 fixture pairs" → 554 pairs (1109 committed files incl. the manifest); "274 documents" → the manifest-driven count; `lib.rs` catalogue doc still lists 22 names; `constants.rs` header points at a nonexistent `crate::lexer` module; `word_list.rs` points at a nonexistent test file; record the `lvRelease5=3`/`dvRelease4=2` verification (done for this roadmap against the vendored Scintilla 5.7.0 `ILexer.h`) in the cabi doc comment |
| Verilog sub-style surface decision | Reproduce the reference's undisclosed-base observable behaviour exactly, or record it as the first entry of the Phase 3 divergence ledger — either way it stops being undocumented |
| Close the Edit property gap | Coordinate a `property_set`/`property_get` extension of Edit's `LexerInstance` (Edit-side change, separate branch), then surface it in `edit_adapter.rs` and prove with an integration test that a property set through Edit changes lexer behaviour (`fold=0` ⇒ no folding) |
| CHANGELOG + versioning discipline | Open `CHANGELOG.md`; version bumps per phase ship |

Acceptance: all suites green; the canary test green; the only
behavioural change is the `PropertyNames` ordering alignment (covered
by an updated metadata comparison and a changelog entry).

### Phase 1 — catalogue completion (closes #1)

| Task | Detail |
| --- | --- |
| First-party `bib` lexer | Implement BibTeX from the reference's documented observable intent **without** the one-line-past-end read that crashes its own harness on every input: same styles (`SCE_BIBTEX_*`, constants added), same catalogue identity (`bib`, `SCLEX_BIBTEX = 116`, registration position as the reference), same metadata. The observable behaviour targets what a real Scintilla host sees (clamped line access), not what the reference harness throws on |
| First-party evidence for `bib` | No reference oracle exists (that is the point): commit hand-verified expected outputs, corpus `.bib` documents, and property-suite coverage — the first BibTeX lexer in this ecosystem with a committed expected-output suite |
| `cppnocase` differential fixture | Add dedicated fixtures for the case-insensitive C++ variant (137 → 138 names with direct fixture coverage) |
| Snapshot bookkeeping | `SCLEX_BIBTEX` + `SCE_BIBTEX_*` in `constants.rs`; metadata test's reference-snapshot omission list shrinks from `[bib]` to `[]`; GetLexerCount 139; README per-lexer table updated; supersede the "wait for upstream" deferral note with a pointer here |

Acceptance: `GetLexerCount() == 139` with catalogue order identical to
the reference; all suites green; new evidence green; the ABI count
assertion updated.

### Phase 2 — the measured head-to-head (closes #5)

| Task | Detail |
| --- | --- |
| Same-driver benchmark harness | Extend `tools/reference_dump.cpp` with a timing mode and add a Rust driver that runs the **same documents** (corpus + fixtures) through the compiled reference and our engine on one machine, release builds on both sides, reporting per-lexer whole-lex and fold throughput plus re-lex cost |
| Publish the comparison | `docs/benchmarks.md`: methodology, machine disclosure, variance discipline (reuse the documented CI variance band rules), and the first per-lexer table — wins, ties, losses, no smoothing |
| CI integration | A comparison job runs the harness on a manifest subset, records results as artifacts, and gates on regression against the recorded baseline; dev-time tooling only — the C++ reference never becomes a dependency of anything shipped |
| Dev tooling isolation | The reference sources for the harness come from the operator-provided tree at the pinned revision, exactly as the fixture generator does today |

Acceptance: `docs/benchmarks.md` answers "faster or slower than the
reference, per lexer, measured on the same machine"; CI gates it.

### Phase 3 — refined mode (closes #6, #12)

| Task | Detail |
| --- | --- |
| Mode surface | `create_lexer_refined(name)` in the Rust API (the C ABI stays classic-only; a v2 exposure is decided with Phase 7). One implementation, branch points per divergence |
| Capacity artifacts removed | Every clamp the reference exhibits for buffer-size reasons goes: the TCMD 16,384-word line clamp and 260-byte keyword buffers, the AU3/PLM/Progress/Erlang 100-byte word buffers, and any other capacity clamp verified in the port — refined mode grows instead of truncating |
| Language-correct defaults | The digit-separator default that is wrong for Go (upstream Issue #401) becomes per-language correct in refined mode; same treatment for any other default the reference documents as wrong-for-a-served-language |
| Named inactive and sub-styles | cpp's inactive (+64) and sub-styles get real `NameOfStyle`/`DescriptionOfStyle` answers — fixing the TODO the reference itself carries in `LexerCPP::NameOfStyle` |
| Strict property diagnostics | Unknown property names are reported through a diagnostics surface instead of being silently stored (classic storage behaviour is preserved for lexers that read arbitrary properties) |
| Divergence ledger | `docs/compatibility.md`: one row per divergence — lexer, reference behaviour, refined behaviour, rationale, test pair. Every entry dual-tested: classic == pinned bytes, refined == documented improvement |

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
| Candidate set (gated on demand + corpus) | Swift, Kotlin, Dockerfile, HCL/Terraform, Groovy — headline languages the reference cannot highlight at all; each must clear the same evidence bar as a ported lexer: corpus, hand-verified fixtures, folding, metadata, benchmark case, per-lexer docs |
| Re-baselining policy | The pin is 5.6.0. If the reference ships a 6.x, re-baselining is a deliberate, fixture-regenerating event with its own changelog entry — never silent drift |

Acceptance: `extended` builds with new lexers at the ported-lexer
evidence bar; default build unchanged (suites prove it).

### Phase 6 — the performance programme (closes #9)

| Task | Detail |
| --- | --- |
| Fix the losers | Drive from Phase 2 data: optimize per-lexer hot paths (candidates: HTML family, Ruby, Perl, cpp preprocessor rebuild), WordList bucket scans, LexAccessor fill patterns, ASCII skip fast paths — behaviour-preserving, classic-verified per change |
| Record everything | Before/after tables in `docs/benchmarks.md`; each optimization states its complexity characteristics (per the repo contract) |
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

## 11. Definition of done — the "strongest" bar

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
