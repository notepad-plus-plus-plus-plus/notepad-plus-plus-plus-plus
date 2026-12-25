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
  ├─► npp-git (leaf subsystem, libgit2)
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
| `npp-search` | Search/replace engines over engine documents and the filesystem; the fuzzy ranker | UI |
| `npp-git` | Repository discovery, status, diffs, staging (whole file and single hunk), commit, clone with phase progress | GPUI, threads (the application schedules it) |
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
   editor widget. Documents at most 1 MiB re-analyse synchronously on
   every edit; larger documents switch to a background pass whose
   result carries the generation it was spawned for — a stale result
   (the buffer moved on while the engine worked) is dropped, and a
   fresh pass replaces it, so the highlight converges when typing
   pauses without a keystroke ever waiting on a megabyte-scale lex.
10. **Save** — `npp-core` streams the engine document through the
    detected-or-selected encoding to a temporary file, fsyncs, and
    atomically renames over the destination; the original survives any
    failure.
11. **Persist** — settings, sessions, recents, bookmarks, and each
    file's reading position (caret and viewport) flow through
    `npp-settings`; the file watcher (`crates/app/src/watch.rs`)
    coalesces its events to the latest state per path and prompts
    before reloading externally changed files.

## One write-back path, one revision guard

Every whole-document replacement the shell performs — the split view's
merge, the plugin bridge's drain, whole-scope transforms — goes through
one helper (`swap_document_text`): a single undoable transaction whose
scroll and selection come back afterwards, clamped into the new text.
The shape of a swap (one undo step, the reader's position preserved)
cannot drift between callers.

Operations scoped to a range take a different, cheaper path: the range
is selected and replaced (`apply_scoped`'s line-scope transforms, the
macro recorder's relative deletions) — one undo step over just the
changed region, O(region) work, and the reader's scroll never moves.

Background work obeys one rule: **a result computed from a snapshot
never lands on a buffer that has moved on.** Each tab counts a revision
on every content change; the deferred census/stats recompute for large
buffers captures the revision with its snapshot and applies only when
the revision still holds, rescheduling when it does not. The syntax
highlighter's background pass uses the same guard through generation
counts.

## Interaction patterns

- **Language editing configurations.** The served languages register
  their auto-closing pairs and brackets at startup
  (`crates/app/src/language_config.rs`), refining the editor stack's
  defaults: Rust never auto-closes the lifetime apostrophe, Python
  pairs the docstring delimiter, the script family pairs template
  literals. Registration happens through the editor stack's
  application-registration point, so the stack's own language service
  stays untouched.
- **The Document Switcher.** The Windows… dialog narrows and ranks its
  rows through `npp-search`'s fuzzy ranker (`fuzzy.rs`): subsequence
  matching whose alignment maximises the documented scoring model —
  word-boundary, run, acronym, case, and gap terms — via a dynamic
  program verified against brute-force enumeration;
  open tabs weigh more than path-only matches; recency breaks ties.
  Walking the rows previews open tabs without moving the keyboard focus
  out of the dialog's query field, and cancelling restores the tab the
  dialog opened over — a preview never commits the reader.
- **The Git panel.** Repository work runs on `npp-git` behind the
  shell's background discipline: one status generation counter guards
  refreshes and diff views, the per-tab revision guards the gutter
  indicators, and staging flips the panel optimistically before the
  operation runs, rolling the snapshot back on failure. Refreshes,
  gutter flushes, and watcher bursts collapse through debounces, and
  background Git work spawns at low priority so it never competes with
  the frame loop. Clone progress reports only the phases and counts
  libgit2 actually supplies — never a fabricated percentage — and
  cancellation flows through a shared flag the engine's callbacks
  check, with the partial directory cleaned up on failure.
- **Watcher coalescing.** Both watcher bridges drain a batch, reduce it
  to the latest event per path, and let the shell handle one decision
  per file: a file modified and then removed inside one window surfaces
  as removed, and a burst of changes prompts once.
- **Error channels.** Three report paths, by intent: `window.prompt`
  modals for errors the reader must act on (open/save/search failures,
  external-modification decisions); transient notifications for results
  that need no decision (search misses, update states); `eprintln!` for
  environmental diagnostics on paths that can also run before a window
  exists (startup load problems, session and preferences save
  failures). A failure belongs on the channel its decision belongs to.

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
