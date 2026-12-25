# NotepadRust architecture

One application, seventeen internal crates, one engineering philosophy.
This document explains how the parts fit together: the subsystem map,
the dependency rules, who owns which data, and how a document flows
through the system. Repository layout is covered in the
[root README](../README.md); engineering standards live in the root
`AGENTS.md`.

## The one-paragraph version

The application shell (`crates/app`, the GPUI interface) presents
documents. Every document's semantics — decoding, detection, lexing,
line operations, statistics, atomic saving — live in `npp-core`
(`crates/core`), which is the single integration point over three
engines: the editing engine (`notepadrust-edit`) owns text and
editing state, the lexical engine (`notepadrust-syntax`) owns
highlighting, and the encoding engine (`encode-detect`) owns charset
detection. Search, settings, function lists, plugin loading, and
updating are sibling subsystems that consume those same foundations.
Nothing below the `npp-*` family knows the shell exists.

## Dependency direction

Dependencies flow one way. The rules are enforced by the workspace's
path wiring, not by convention alone:

```
notepad (app)
  └─► npp-core ──► notepadrust-edit
  │        └─────► notepadrust-syntax (its `edit` adapter)
  │        └─────► encode-detect
  ├─► npp-search, npp-plugin-bridge ──► notepadrust-edit
  └─► npp-settings, npp-function-list, npp-updater (leaf subsystems)

Compatibility targets (never consumed by the application):
  syntax-cabi ──► syntax        encodedetect-capi ──┐
  syntax-wasm ──► syntax        uchardet-compat ───┼─► encodedetect-ffi ──► encodedetect
  rust-host ────► syntax        encoding-rs bridge ► encodedetect
```

- The application and every `npp-*` crate may depend on the engines.
- The engines never depend on an `npp-*` crate, on each other — with one
  deliberate exception: `notepadrust-syntax`'s optional `edit` feature,
  the adapter that drives the editing engine's `LexerInstance`
  contract. It is one-way: `edit` depends on nothing but its two
  approved libraries.
- The compatibility targets (`*-cabi`, `*-wasm`, `uchardet-compat`,
  the encoding_rs bridge, the rust-host example) exist to keep the
  engines' external ABI and `no_std` promises verifiable. They are
  test and verification surfaces, not products.

## Subsystem responsibilities

| Subsystem | Owns | Never touches |
| --- | --- | --- |
| `notepad` (app) | Windows, menus, keybindings, dialogs, panels, tab bar, UI state | Document semantics, encoding rules, lexer internals |
| `npp-core` | The `Document` model: decode/detect/convert pipeline, lexing analysis, line/blank/comment/indent operations, statistics, hashes and text tools, atomic save | Rendering, GPUI, threads |
| `notepadrust-edit` | UTF-8 document storage, styles, markers, folding, undo, selections, the `SCI_*` message surface | Filesystem, threads, GUI |
| `notepadrust-syntax` | Lexers, style classes, fold rules, the catalogue; drives Edit through its adapter | GUI, filesystem |
| `encode-detect` | Charset detection (one-shot, streaming, hints); zero dependencies | Conversion (that is `encoding_rs`, used by `npp-core`) |
| `npp-search` | Search/replace engines over engine documents and the filesystem | UI |
| `npp-settings` | Preferences and session persistence formats | UI |
| `npp-plugin-bridge` | Plugin discovery, ABI marshalling, the Scintilla gateway | Document semantics beyond the engine's message surface |
| `npp-updater` | Update manifests, signature verification, installer flow | UI |
| `npp-function-list` | Per-language function extraction rules | UI |

## Data ownership and the document lifecycle

There is one authoritative document per tab. `npp-core`'s `Document`
wraps the editing engine's document (`EngineDocument`) and owns
everything around it: the detected encoding, the user-selected
encoding, line-ending census, and the file path it came from. The GPUI
editor widget keeps its own live buffer for typing; on any
document-level operation the shell bridges it into the engine document
via `npp_core::text::from_chunks`, so no second representation is kept
alive alongside the widget's buffer.

A file's journey, and who owns each step:

1. **Open** — the shell resolves the path (`crates/app`).
2. **Read** — raw bytes are read (`npp-core`).
3. **Detect** — `encode-detect` ranks candidates; only a BOM or strict
   UTF-8 is *confident*, everything else is a guess the user may be
   asked to resolve (`DocumentError::AmbiguousEncoding`).
4. **Decode** — strict decode through `encoding_rs` inside `npp-core`;
   malformed input is an error, never a replacement-character rewrite.
5. **Buffer** — text lands in the engine document; the editor widget
   gets its live buffer (`from_chunks` at the boundary).
6. **Edit** — typing and commands go through the widget and the
   engine's message surface; undo/redo coalesce inside the engine.
7. **Track** — the shell's per-tab state records path, modification,
   and selection (its own `OpenedDocument`).
8. **Search/replace** — `npp-search` runs over the same engine
   document; in-buffer search drives the engine's own search
   primitives.
9. **Highlight** — `npp-core::lexing` runs the lexical engine over the
   engine document through the `edit` adapter (text, styles, fold
   levels stay in the engine; no copy). The app's
   `syntax_bridge::FirstPartyHighlighter` presents the analysis to the
   editor widget; documents above 1 MiB keep their last analysis rather
   than re-lexing on every edit.
10. **Save** — `npp-core` streams the engine document through the
    detected-or-selected encoding to a temporary file, fsyncs, and
    atomically renames over the destination; the original survives any
    failure.
11. **Persist** — settings, sessions, recents, and bookmarks flow
    through `npp-settings`; the file watcher (`crates/app/src/watch.rs`)
    prompts before reloading externally changed files.

## Engineering rules

- **Safe by default.** The workspace forbids `unsafe`; the audited
  exceptions are the encoding engine's C-ABI layer, its two cdylib
  wrappers, the wasm target's bump allocator, the plugin bridge's
  Win32 boundary (`deny`, with per-block safety cases), and the
  updater's process handling. Every exception is a leaf subsystem.
- **GUI-free logic.** Any logic a test would want to touch lives below
  the shell: `npp-core` and the engines compile and test without the
  GPUI stack.
- **One version, one release.** Every crate inherits the workspace
  version; releases are cut from the application's manifest flow
  (`release-notes/`, `npp-updater`'s release-sign tool). The engines'
  changelogs record their standalone history and stop there.
- **One CI family.** `ci.yml` builds and tests the whole workspace on
  Windows and Linux; `syntax.yml` and the three `encodedetect*.yml`
  workflows are path-scoped gates for the engines' special
  configurations (ABI, parity, differential, accuracy, `no_std`,
  wasm32, MSRV), not separate projects' pipelines.
- **Differential suites are load-bearing.** The lexical engine's
  C++-fixture differential, the head-to-head performance gate, the
  encoding engine's byte-exact uchardet differential, the accuracy
  bake-off, and the ABI soak all pin behaviour. A change that touches
  engine behaviour keeps them green or changes them deliberately.

## MSRV and toolchain

The workspace floor is Rust 1.88 (`rust-version.workspace`), set by the
encoding engine's use of let-chains. `rust-toolchain.toml` pins the
channel to stable. The `syntax.yml` gate checks the floor explicitly on
every run.
