<div align="center">

<img src="assets/banner.png" alt="Notepad — a chameleon riding a rocket pencil over the product name" width="720" />

# Notepad

**The native Rust text and source-code editor.**

Built for Windows 10 and Windows 11, with a cross-platform foundation.

[![CI](https://github.com/notepadrust/notepadrust/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepadrust/notepadrust/actions/workflows/ci.yml)
[![Latest Release](https://img.shields.io/github/v/release/notepadrust/notepadrust?label=release)](https://github.com/notepadrust/notepadrust/releases/latest)
[![Pre-releases](https://img.shields.io/github/v/release/notepadrust/notepadrust?include_prereleases&label=development%20builds)](https://github.com/notepadrust/notepadrust/releases)

</div>

Notepad is an independent, native text and source-code editor written in Rust by the notepadrust project. It takes inspiration from the practical workflows of Notepad++ while building its own application and architecture.

The project is in early development. Windows 10 and Windows 11 are the initial targets; Linux and macOS are architectural goals, not supported releases yet. Features are documented as they are implemented and verified. We would rather make opening a file uneventful than make users watch another progress bar.

## Project status

There is no stable release yet. Development builds are published as prereleases from `develop`; stable releases are published from `main` after maintainer review.

## Supported systems

| Platform | Status |
| --- | --- |
| Windows 10 x64 | Initial target; runtime support is being developed and verified |
| Windows 11 x64 | Initial target; runtime support is being developed and verified |
| Linux | Planned; not yet supported or tested |
| macOS | Planned; not yet supported or tested |

## Feature checklist

This roadmap tracks everything mature desktop editors offer, as an honest inventory of where Notepad stands. A box is checked only when the feature is implemented and verified in this codebase; unchecked boxes are planned work, not claims of existing functionality.

### File handling

- [x] Create new (untitled) files
- [x] Open files (in-window path prompt; native dialogs pending)
- [x] Save and Save As with safe atomic writes
- [x] Recent files history (Open Recent submenu with the file list plus Restore Recent Closed File, Open All Recent Files, and Empty Recent Files List)
- [x] Last-session restore (reopens every document of the previous session at startup)
- [x] Remembered window placement (the window reopens where the last exit left it — windowed, maximized, or full screen, with its restore rectangle in whole logical pixels; named sessions carry their own geometry and `-nosession` starts centered, like the reference's `rememberLastPos`)
- [x] Named sessions (File → Save Session… writes the open files, recents, and bookmarks to a session file; File → Load Session… reopens them; `-nosession` skips the restore and `-openSession <file>` loads a session at startup)
- [x] Command-line file arguments (every path named on the command line opens in its own tab; unreadable paths are reported and skipped)
- [x] Command-line launch flags (`-ro` opens the command-line files read-only for the session; `-n<L>`/`-c<C>` place the caret at a 1-based line and column and `-p<P>` at a 0-based byte position — like the reference's getNumberFromParam flags, `-p` wins over the `-n`/`-c` pair, a lone `-c` places nothing, and the placement clamps to the document like SCI_GOTOPOS / SCI_FINDCOLUMN)
- [x] Save back in the format the file was loaded with (encoding and BOM kept)
- [x] Close, Save a Copy As, and Rename
- [x] Save All, Close All, Close All But This
- [x] Document tab bar (click to switch, modified indicators, one editor state per document)
- [ ] Full tab interface polish (tab colors, tab locking, vertical tabs)
- [x] Reload from disk (File → Reload from Disk, with an unsaved-changes prompt)
- [x] External change detection (files changed or removed outside the editor ask before the tab is reloaded or closed)
- [x] Session snapshot & periodic backup (buffers with unsaved work snapshot to the per-user backup directory; the next start offers them back after a crash)
- [x] Open Containing Folder (reveals the saved file in Explorer, Finder, or the desktop file manager)
- [x] Drag & drop files onto the window (each dropped file opens in its own tab; directories are skipped)
- [x] Folder as Workspace (File → Open Folder as Workspace…: tree panel with multiple roots, add/remove/remove-all, click to open, copy path/file name, reveal in file manager, Find in Files pre-seed; the panel refreshes roots changed outside the editor and restores roots, expansion, and selection across sessions)
- [x] Sidebar panels (View → Sidebar: a switchable left column — Explorer (the Folder as Workspace tree, with an empty-state note while no folder is open), Documents (one row per open tab, modified dot and language label, a click switches tabs), and Bookmarks (one row per bookmarked line of the active document, its number and text, a click puts the caret on the line); panel chips switch bodies, the × closes the column, opening a workspace or restoring one brings the Explorer body forward)
- [x] Read-only mode (Edit → Read-Only, per document, session-only)
- [ ] Print and print preview (color printing, line numbers, header/footer options)
- [ ] File association configuration
- [x] Document write-protection on save (a file the operating system marks read-only loads as a read-only buffer like the reference's `isSysReadOnly` handling, and saving it refuses with the reference's message; the disk attribute is checked again at save time so a file made read-only while open fails the same way)

### Editing

- [x] Undo / redo
- [x] Cut, copy, paste, delete, select all
- [x] Multi-caret and multi-selection editing (editor foundation)
- [x] Multi-selecting commands (Edit → Multi-select All / Multi-select Next with the reference's four match flags — ignore case and whole word, match case only, match whole word only, or both — plus Undo the Latest Added Multi-Select and Skip Current & Go to Next Multi-select, wrapping around the document's end like SCI_MULTIPLESELECTADDNEXT)
- [x] Column (rectangular) selection (editor foundation)
- [x] Word wrap toggle
- [x] Column Editor (insert text or numbers down a selection's lines)
- [x] Line operations: duplicate, delete, move up/down, join, split
- [x] Trim trailing whitespace
- [x] Blank operations: trim leading whitespace, trim all whitespace, remove empty lines, collapse consecutive blank lines
- [x] Case conversion: upper case, lower case
- [x] Case conversion: title case, sentence case, inverted
- [x] Sort lines ascending / descending; remove duplicate lines
- [x] Sort lines integer and decimal (plus reverse, shuffle, and by-length orders)
- [x] Insert date and time (short, long, and customized format), insert file path and file name
- [x] Clipboard history (Edit → Clipboard History…: the system clipboard is polled like the reference's clipboard viewer, text copies land newest-first with duplicates moved to the top, a row click pastes at the caret, and Clear History empties the ring; Paste Special is pending platform clipboard support beyond plain text)
- [x] Character Panel (Edit → Character Panel: the reference's 256-row grid with decimal, hexadecimal, glyph, HTML entity name, and HTML decimal/hex references; a row inserts its byte decoded through the active document's code page)
- [ ] URL detection with clickable links
- [x] Line indent increase / decrease (tab or space units, from the saved preferences)
- [x] Tab to Space and Space to Tab (Blank Operations, column-aware)
- [x] Smart indent (auto-indent on Enter, persisted in the preferences and applied to every open tab)
- [ ] Ghost typing (scripted typing playback)
- [ ] Virtual space editing in column mode

### Search and replace

- [x] Find in Files engine: literal and regex modes, case and whole-word matching, include/exclude filters, ignore-file rules, context lines, result caps
- [x] Bounded, streaming search results with cancellation and per-file grouping
- [x] Find dialog in the editor UI (current document, editor search panel: find, replace, whole word, match case; the panel is reachable through the Search and Replace actions)
- [x] Find in Files in the editor UI (Search → Find in Files, with directory, filters, and match flags)
- [x] Find Next / Find Previous (F3 / Shift+F3 with wrap-around; a selection seeds the search, and a miss reports transiently)
- [x] Find All in Current Document (Search → Find All in Current Document: every match of the active search term — seeded from the selection or the caret's word like Find Next — lands in the bottom Find Result panel with its line; a click selects the match, capped like the Find in Files results)
- [x] Incremental search (Ctrl+F opens the editor's search panel; matches update as the query is typed, with whole-word and match-case toggles)
- [x] Replace and Replace All in the current document
- [x] Count All in the current document (literal, case-insensitive term)
- [x] Mark All (literal, case-insensitive term, gutter marks) plus Clear All Marks
- [x] Search results panel (bottom dock, streaming results, click a match to jump; dockable layouts pending)
- [x] Replace in Files (atomic per-file rewrites, streaming results, cancellation; undecodable files are skipped, not corrupted; a confirmation prompt names the directory and terms before any file is rewritten)
- [ ] Find in Projects
- [ ] Smart highlighting of all occurrences of the selected token (command-driven; automatic on selection pending an editor event)
- [x] Highlight Occurrences: fill every occurrence of the token at the caret (toggle, capped like the other marks)
- [x] Style all occurrences (colored marking, plus removal)
- [x] Go to line (Ctrl+G prompt)
- [x] Go to matching brace (plus select both braces)
- [x] Bookmarks: toggle, next/previous (wrapping), clear all, gutter marks
- [x] Marked-line commands (Search → Bookmark: Cut Marked Lines and Copy Marked Lines put the bookmarked lines on the clipboard in document order, Remove Marked Lines deletes them, Remove Unmarked Lines keeps only them — survivors keep their marks, shifted up by the deletions in front — and Inverse Bookmark flips the mark on every line; the reference's Paste Overwrite-Marked-Lines pairing is pending clipboard line plumbing)
- [x] Per-file bookmark persistence (bookmarked lines return with the file across sessions)

### Views and interface

- [x] Line numbers toggle
- [x] Status bar with document metadata (encoding, line endings, position, lines, words, chars)
- [x] Menu-driven commands with keyboard shortcuts
- [x] Zoom in / out / reset (Ctrl+=, Ctrl+-, Ctrl+0, persisted)
- [x] Show whitespace glyphs (View toggle, persisted)
- [ ] Show end-of-line characters
- [x] Indent guides (View → Indent Guides, persisted)
- [x] Code folding (View menu: Fold All, Unfold All, Fold Level 1-8; gutter arrows on the editor)
- [x] Split view (View → Clone to Other View: a bordered second editor beside the primary over the same document, with its own scroll and caret — opening it places the clone's caret at the primary's caret, tab switches reload it from the new active tab, and the language, read-only, and preference changes follow both panes; edits in either pane reach the other — the mirror pass is a silent swap that keeps the clone's scroll and selection, the write-back is a single undoable whole-document replacement that keeps the tab's scroll and selection and marks the tab modified — and the command again merges the panes)
- [ ] Synchronized vertical/horizontal scrolling between views (the split view's panes scroll independently)
- [x] Document Map (View → Document Map and the Preferences dialog: the overview column beside the editor draws one bar per line — the caret's line accented — with the editor's viewport as a translucent rectangle; a click or drag scrolls so the clicked spot reaches the viewport's centre, the map stays live with folds and word wrap through the editor's display rows, huge documents sample every Nth line to stay bounded, and the toggle persists)
- [x] Function List panel (View → Function List: per-language symbol parsing ported from the reference's functionList engine — Rust, Python, JavaScript, TypeScript, C, C++, and TOML rule sets with comment zones, class grouping, and brace-balanced class bodies; rows jump to the symbol, a filter box narrows them, A-Z sorting toggles like the reference's "Sort functions (A to Z) by default", the panel refreshes on tab switch and language change with a manual Refresh for edits, and visibility/sorting persist in the session)
- [x] Find results panel in the UI (bottom dock of the Find in Files / Replace in Files panels)
- [x] Document Summary dialog (View → Summary: path and file timestamps when saved, characters without line endings, words, lines, document length, selection totals)
- [x] Full screen (View → Toggle Full Screen, F11)
- [x] Post-it mode (View → Post-it Mode, F12: the menu bar, tab strip, side panels, status bar, and results docks hide until the next toggle; the platform layer exposes neither an always-on-top window level nor runtime borderless decorations, so the reference's float-above-everything and borderless restyle do not port)
- [ ] Always on top (pending a window-level API in the platform layer)
- [x] Document switcher (Window dialog, Window → Windows…, Alt+W)
- [ ] Customizable toolbar

### Encoding and line endings

- [x] UTF-8 with and without BOM
- [x] UTF-16 LE and BE with BOM handling
- [x] Encoding auto-detection with an explicit confidence flag (ambiguous input is refused, not guessed)
- [x] Explicit encoding selection (UTF-8, UTF-16 LE/BE, ISO-8859-1)
- [x] Legacy code pages: Windows-1252 (ANSI), Windows-1250, Windows-1251, KOI8-R, Shift-JIS, EUC-KR, GBK, Big5 (selectable, strict encode/decode, never auto-detected)
- [x] LF, CRLF, and CR line-ending preservation, including mixed endings
- [x] Optional line-ending normalization as an explicit save choice
- [x] Re-open with a different encoding
- [x] Save in an explicitly chosen encoding (Encoding → Convert to; takes effect at the next save)
- [ ] Character encoding panel and hex value insertion

### Syntax highlighting and languages

- [ ] Syntax highlighting for the ~80 languages Notepad++ covers (the first-party notepadrust-syntax engine now drives the shipped languages: Rust, Python, JavaScript, TypeScript, C/C++, TOML, and YAML — each through the engine's lexer catalogue with independently authored keyword sets, styles resolved through the active theme's semantic names, folds from the engine's fold levels, and a whole-document re-lex per edit capped at 1 MiB; the catalogue's remaining ~90 lexers and incremental re-lexing are the next steps, which also let the app drop the toolkit's grammar features)
- [x] Language menu and per-document language selection (explicit picks stick to the tab)
- [x] Language auto-detection by file type (for the shipped languages)
- [x] First-party syntax highlighting (the notepadrust-syntax engine serves every language the Language menu offers, through the editor's highlighter seam: styled runs resolved through the theme, engine fold levels as the editor's fold candidates, keyword lists authored from each language's reference, and the classic C++ lexer serving the C-family script languages with a keyword set each, exactly the arrangement mature editors use)
- [ ] User Defined Languages (UDL): custom syntax definitions
- [x] Word completion (Ctrl+Space opens the reference's IDM_EDIT_AUTOCOMPLETE list over the caret: the document's words that extend the typed prefix, the word under the caret never offering itself, case-sensitively, capped like the reference's 256-byte buffer; Up/Down walk the highlighted row, Enter and Tab insert it per the preferences, Escape closes, a click accepts, and the list narrows with every edit and flips above the caret near the window bottom. Auto-completion on each input follows the reference's defaults (on, from the first character, ignoring numbers) and inserts a lone candidate straight away, all editable in the Preferences dialog's Auto-Completion pane; function completion and API files are pending language API definitions)
- [x] Comment/uncomment toggling per language (Ctrl+Q, mixed selection like the reference)
- [x] Stream comments (Ctrl+Shift+Q wraps the selection — or the caret's line — in the language's `/* … */` tokens with a space each side; Stream Uncomment removes the surrounding pair or the pairs the selection contains, with the reference's deletion order: the end token alone, the start token with one following space, and the selection keeping its content; languages without stream tokens fall back to the line comment like the reference's BlockToStreamComment path)
- [x] Brace matching and highlighting (both brackets of the pair at the caret fill while the caret is adjacent; Go to Matching Brace jumps or selects the pair)
- [ ] Function call tips
- [ ] Export source as RTF/HTML

### Settings and configuration

- [x] Typed preferences with explicit defaults
- [x] TOML persistence with atomic writes and platform-aware config paths
- [x] Malformed-settings recovery (errors are surfaced, never silently overwritten)
- [x] Schema versioning and forward migration of older settings files
- [x] Preferences applied at startup
- [x] Preferences dialog (editor presentation, session behaviour, snapshots, and the new-document line ending; OK validates, applies to every open tab, and persists)
- [ ] Full Preferences dialog parity (backup options, multi-instance, cloud, search options)
- [x] Shortcut Mapper, read-only (Settings → Shortcut Mapper…: every shell binding with its key, from the very table startup registers — so the list cannot drift from what the keys do — narrowed by a filter over commands and keys)
- [x] Shortcut Mapper editing (per-command reassignment: Modify opens the reference's ShortcutMapperSubDlg — Ctrl/Alt/Shift checkboxes and the named-key picker, the reference's isValid rule that letters, digits, spacebar, backspace, and enter need Ctrl or Alt, the live "CONFLICT FOUND!" warning, and Clear; a modified chord binds immediately through the later-binding-wins keymap rule, the old chord unbinds through the keymap's shadow marker, and the override persists — the reference's three Mapper tabs this build owns: Menu commands, Macro commands, and User commands, the last two editable by name; the Scintilla-keys and plugin tabs are not this application's to edit)
- [ ] Style Configurator (per-language colors and fonts)
- [x] Dark Mode / light theme switching (View → Dark Mode; System/Light/Dark preference applied at startup and persisted)
- [x] Theme Gallery (View → Theme Gallery…: the built-in System, Light, and Dark schemes plus three embedded colour schemes — OLED Black, Fluent, and Glass — each shown as a miniature card of its own surfaces; a click applies immediately and persists, and the editor's syntax colours follow each scheme through its highlight definitions)
- [ ] Localization (~90 interface languages)
- [x] Settings import/export (Settings → Export Settings… writes the current settings to a chosen file in the store's own format; Settings → Import Settings… loads a chosen file through the same validated store and applies the imported values to every open tab and persists them, like the Preferences dialog's OK)
- [ ] Cloud settings sync
- [ ] Multi-instance and sticky-window launch modes

### Tools

- [x] MD5 / SHA-1 / SHA-256 / SHA-512 hash generation (Generate dialog, and selection into clipboard)
- [x] URL encode/decode, Base64 encode/decode (results shown and copied to the clipboard)
- [x] HEX/ASCII conversion tools
- [ ] Hex editor view
- [x] IPv4/IPv6 and color conversion utilities (Tools → IPv4 / IPv6 / Color submenus, RFC 5952 compression, HSL round trips)

### Macros and automation

- [x] Record, stop, and playback macros (typing and the recordable Edit-menu commands replay caret-relative; caret movement and find-panel operations are not recorded yet)
- [x] Run a macro multiple times / until end of file (the reference's end-of-file heuristic loop)
- [x] Save, edit, and delete recorded macros (saved macros persist in the settings store; re-saving a name replaces the entry, Clear Recorded Macros removes all)
- [x] Assign shortcuts to macros (saved macros and saved Run-menu commands carry their shortcut in the settings, bound at startup and rebindable at run time through the Shortcut Mapper's Macro commands and User commands tabs, like the reference's macro and UserCommand accelerators in shortcuts.xml)
- [x] Run menu: launch external commands (F5 prompt with the reference's `$(...)` variables, a command history, and commands saved by name into the menu; per-command shortcuts pending)

### Plugins

- [ ] Plugin architecture for first-party and third-party extensions
- [ ] Plugin Admin: install, update, and remove plugins
- [ ] Plugin communication interface
- [x] Auto-update mechanism for the application itself (automatic checks about a minute after startup and daily after that, six-hour retries, stable and beta channels from GitHub Releases, Ed25519-signed manifests and release notes verified before anything is trusted, background downloads into a per-user cache that survive restarts, one-click Restart and Update through the separate `notepad-updater.exe` process with rollback, What's New after updating, and a dismissed-version choice that never disables checking; see [docs/updater.md](docs/updater.md))

### Documentation

- [x] Project Wiki with user-facing documentation
- [x] Help menu (Project Home Page opens the repository in the platform browser; About Notepad names the version and the stack)
- [ ] Complete user guide covering all implemented workflows
- [ ] Screenshot set from the real application

## Documentation

- **[User guide](https://github.com/notepadrust/notepadrust/wiki)** — installation, editing, search, settings, and troubleshooting.
- **[Build guide](BUILD.md)** — toolchain requirements and local build instructions.
- **[Architecture](docs/architecture.md)** — the subsystem map, dependency rules, and the document lifecycle.
- **[Development guide](AGENTS.md)** — engineering standards, branches, and parallel development.
- **[Releases](https://github.com/notepadrust/notepadrust/releases)** — development builds and stable releases.

## Building

See [BUILD.md](BUILD.md) for the required Windows toolchain and build commands. The application is written in Rust and uses GPUI Kit for its native interface and editor foundation.

## Architecture

Notepad is one application and one Cargo workspace: seventeen internal
crates whose boundaries follow responsibilities, not history. The
application family carries the product; three engines provide text
editing, lexical analysis, and encoding detection behind a single
integration point; a handful of compatibility targets keep the
engines' external ABI promises verifiable. The full map, with the
dependency rules and the document lifecycle, is
[docs/architecture.md](docs/architecture.md).

| Subsystem | Path | Crate | Responsibility |
| --- | --- | --- | --- |
| Application shell | [`crates/app`](crates/app) | `notepad` | GPUI interface, windows, tabs, menus, keybindings, dialogs, panels |
| Documents | [`crates/core`](crates/core) | `npp-core` | Document model, encoding pipeline, lexing bridge, line/text operations, statistics — the single integration point over the engines |
| Search & replace | [`crates/search`](crates/search) | `npp-search` | In-buffer search, Find in Files, Replace in Files, streaming results |
| Settings & sessions | [`crates/settings`](crates/settings) | `npp-settings` | Preferences, session persistence, recent files |
| Function list | [`crates/function-list`](crates/function-list) | `npp-function-list` | Per-language function-list panel rules |
| Plugin integration | [`crates/plugin-bridge`](crates/plugin-bridge) | `npp-plugin-bridge` | Notepad++ plugin loading, ABI marshalling, Scintilla gateway |
| Updating | [`crates/updater`](crates/updater) | `npp-updater` | Update service, signature verification, installer, release-sign tool |
| Text editing engine | [`crates/edit`](crates/edit) | `notepadrust-edit` | UTF-8 document model, undo, selections, markers, folding, search, the `SCI_*` message surface |
| Lexical engine | [`crates/syntax`](crates/syntax) | `notepadrust-syntax` | 139-lexer catalogue with byte-exact differential testing; its `edit` adapter drives the editing engine's lexer contract |
| Lexical C ABI | [`crates/syntax-cabi`](crates/syntax-cabi) | `notepadrust-syntax-cabi` | Lexilla-compatible shared library (ABI freeze verification) |
| Lexical wasm target | [`crates/syntax-wasm`](crates/syntax-wasm) | `notepadrust-syntax-wasm` | `no_std` wasm32 host-parity target |
| Encoding engine | [`crates/encodedetect`](crates/encodedetect) | `encode-detect` | Zero-dependency charset detection, `no_std` core, CLI smoke binary |
| Encoding C-ABI layer | [`crates/encodedetect-ffi`](crates/encodedetect-ffi) | `encode-detect-ffi` | Audited unsafe C-ABI implementation (handles, interning, panic containment) |
| Encoding native library | [`crates/encodedetect-capi`](crates/encodedetect-capi) | `encode-detect-capi` | `textdetect` shared library (the engine's native ABI) |
| uchardet compatibility | [`crates/uchardet-compat`](crates/uchardet-compat) | `uchardet-compat` | Drop-in `libuchardet` with upstream's twelve symbols |
| encoding_rs bridge | [`crates/encodedetect-encoding-rs`](crates/encodedetect-encoding-rs) | `encode-detect-encoding-rs` | Optional interop verification (detection stays ours, conversion stays theirs) |
| Engine example | [`crates/syntax/examples/rust-host`](crates/syntax/examples/rust-host) | `notepadrust-syntax-example-rust-host` | Runnable embedding protocol for the lexical engine |

The engines are subsystems of this application, not separate products:
one version line, one release process, one CI family. Their former
standalone repositories (`notepadrust/Edit`, `notepadrust/Syntax`,
`notepadrust/EncodeDetect`) are archived for historical reference;
every capability they carried now lives and develops here.

Work on a single subsystem from the repository root:

```powershell
cargo test -p notepadrust-edit
cargo test -p notepadrust-syntax --features extended
cargo test -p encode-detect
cargo clippy -p npp-core --all-targets -- -D warnings
```

## Contributing

Development takes place on `develop`. Pull requests should target `develop`; `main` is reserved for stable releases and is updated by the project maintainer. Read [AGENTS.md](AGENTS.md) before making changes.

## Project relationship

Notepad is an independent project. Notepad++ is a product reference only; this repository is not affiliated with or endorsed by the Notepad++ project.

## License

Original code is licensed under your choice of
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
