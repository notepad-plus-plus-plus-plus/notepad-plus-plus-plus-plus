# AGENTS.md

This file is the authoritative engineering contract for the Notepad /
notepadrust ecosystem. Read it before every task; it applies to every
repository in the organization.

---

# 1. Project identity

These identities are authoritative. Do not invent alternatives or
silently change them.

| Item | Canonical identity |
| --- | --- |
| GitHub organization | `notepadrust` |
| Organization URL | `https://github.com/notepadrust` |
| Main application repository | `notepadrust` |
| Windows application display name | `Notepad` |
| Internal ecosystem/project identity | `notepadrust` |
| Editing engine repository | `Edit` |
| Editing engine Cargo package | `notepadrust-edit` |
| Lexical analysis engine repository | `Syntax` |
| Lexical analysis engine Cargo package | `notepadrust-syntax` |
| Encoding detection repository | `EncodeDetect` |
| Encoding detection Cargo package | `encode-detect` |

Repository URL casing may be normalized by GitHub. Verify canonical
URLs rather than assuming.

## Product identity

The application users see is named **Notepad**. Never display
`Notepad++++`, `NotepadRust`, or an invented variation as the product
name. Use `notepadrust` for internal identifiers, package metadata,
namespaces, config directories, and technical documentation where
appropriate.

The product is an independent, Rust-native, memory-conscious text
editor. It is informed by mature text-editor behaviour but has its
own implementation, identity, architecture, and roadmap. Do not imply
it is official, affiliated with, endorsed by, or a fork of another
editor.

## Mission

The initial objective is broad behavioural and feature parity with
established desktop text-editor workflows. After a dependable
foundation exists, the project pursues aggressive performance,
memory-efficiency, usability, and capability improvements. Performance
is a first-class goal, not an excuse to change expected editing
behaviour.

## Platforms

- Initial delivery target: Windows 10 and Windows 11, x64.
- Keep shared code portable where practical; Linux and macOS are
  future targets. Do not claim support until target builds and tests
  pass.

---

# 2. Repository organization

```text
github.com/notepadrust/
├── notepadrust      Main Notepad application (app, core, function-list, search, settings crates)
├── Edit             Independent Rust editing engine (crate notepadrust-edit)
├── Syntax           Independent Rust lexical analysis engine (crates notepadrust-syntax, notepadrust-syntax-cabi)
└── EncodeDetect     Independent Rust encoding detection library (crate encode-detect)
```

All four repositories are independently maintained. They are never
merged, and library source is never copied into the application
repository. Historical Git history remains truthful; it is never
rewritten to conceal provenance.

---

# 3. Responsibilities

- **Application (`notepadrust/notepadrust`)**: UI, windows, user
  interaction, application lifecycle.
- **Core (`crates/core`, `npp-core`)**: application-level coordination
  and shared application logic: document I/O, encoding selection,
  line-ending handling, text transformations, tools.
- **Edit (`notepadrust/Edit`, `notepadrust-edit`)**: reusable editing
  engine — documents, buffers, selections (single and multiple),
  caret, undo/redo, line management, markers, indicators,
  annotations, folding, styling integration, incremental updates,
  large-document and memory-efficient operation.
- **Syntax (`notepadrust/Syntax`, `notepadrust-syntax`)**: reusable
  lexical analysis and syntax-highlighting engine — language lexers,
  tokenization, styling information, lexer catalogues, incremental
  lexing, lexer state management. It is designed to work with Edit.
- **EncodeDetect (`notepadrust/EncodeDetect`, `encode-detect`)**:
  character encoding detection — whole-buffer, incremental, and
  streaming, plus the published `textdetect_*` C ABI and
  `uchardet_*` compatibility ABI.
- **Search (`crates/search`, `npp-search`)**: application search
  functionality.
- **Settings (`crates/settings`, `npp-settings`)**: configuration
  and preferences.

Do not introduce competing document models, maintain two editing
engines, duplicate functionality provided by Edit, or introduce
circular dependencies. The application's Ropey-based editor state is
the current UI-side document representation; migration toward Edit's
engine is incremental and must not break working behaviour.

---

# 4. Dependency policy

These dependencies are deliberately selected. Do not substitute them.

| Functionality | Required library |
| --- | --- |
| JSON | `serde_json` |
| Regular expressions | `fancy-regex` |
| XML | `quick-xml` |
| Editing | `notepadrust-edit` |
| Lexical analysis | `notepadrust-syntax` |
| Character encoding detection | `encode-detect` |

Official third-party repositories:
- https://github.com/serde-rs/json
- https://github.com/fancy-regex/fancy-regex
- https://github.com/tafia/quick-xml

Our own repositories:
- https://github.com/notepadrust/Edit
- https://github.com/notepadrust/Syntax
- https://github.com/notepadrust/EncodeDetect

Prohibited substitutions include replacing `serde_json` with another
JSON implementation, `fancy-regex` with another regex engine,
`quick-xml` with another XML parser, or any first-party engine with a
third-party component. Transitive dependencies of approved libraries
are acceptable. Every new dependency must have a genuine technical
justification (maintenance, performance, security, licensing, size,
architectural fit); do not add dependencies merely because they are
familiar. If an exception is genuinely necessary, document the reason
and the architectural implications before introducing it.

Pre-existing dependencies of the application stack (the GPUI kit and
its grammar features, `ropey`, `encoding_rs`, the ripgrep `grep-*`
family, `toml`, the hashing crates) are retained: they predate this
contract and serve functions outside the six regulated
responsibilities. Replacing them is a separate, owner-approved
decision.

---

# 5. Cargo build architecture

The application consumes the independent libraries through **pinned
Git dependencies**; their source is never vendored, copied, or
scripted into the application repository.

```toml
[dependencies]
notepadrust-edit = { git = "https://github.com/notepadrust/Edit", rev = "REVIEWED_COMMIT" }
encode-detect = { git = "https://github.com/notepadrust/EncodeDetect", rev = "REVIEWED_COMMIT" }
```

A normal build must resolve, download, compile the libraries, and
produce the executable with no manual cloning or custom download
scripts — Cargo's own Git dependency resolution handles it. Keep
`Cargo.lock` committed and synchronized. Pin reviewed revisions; do
not track unreviewed moving branches.

## Local development

Check out sibling repositories and use `[patch]` overrides for local
work:

```toml
[patch."https://github.com/notepadrust/Edit"]
notepadrust-edit = { path = "../Edit" }
```

Local overrides must never become part of production configuration.
CI must verify the application builds with its actual remote
dependencies.

---

# 6. API design principles

- Prefer incremental interfaces; avoid repeatedly processing whole
  documents when incremental processing is practical.
- Avoid unnecessary copies of document contents.
- The dependency direction between Edit and Syntax is determined by
  actual API requirements. Today: Syntax hosts the `Document` access
  trait (the host side); Edit hosts `LexerInstance` (the engine side,
  attached through `Editor::set_lexer`). Both remain independently
  reusable; neither absorbs the other, and circular dependencies are
  forbidden.
- Keep public APIs stable; avoid unnecessary breakage. The
  `textdetect_*` C symbols, `libtextdetect` library file names, and
  `Lexilla.h`-compatible ABI are published surfaces: they do not
  change identity even when the crate names do.
- Every public item is documented.

---

# 7. Licensing and provenance policy

- Original code in each repository is **MIT OR Apache-2.0**; the
  license files sit at each repository root.
- EncodeDetect additionally carries MPL-1.1 material (generated data
  tables, test corpus, one compatibility header) originating from
  uchardet — recorded in `THIRD-PARTY-NOTICES.md`; those obligations
  are preserved exactly.
- Syntax vendors the reference project's black-box test corpus under
  its upstream licence (`LICENSE-upstream.txt` alongside the corpus);
  the Rust lexer code is an independent behavioural port. Details in
  `PROVENANCE.md`.
- Never delete legally required notices. Never add unnecessary
  attribution. Never present the projects as ports, forks, or
  derivatives of another project.
- New third-party material must be recorded in the repository's
  provenance/notice file at the time it is introduced.

---

# 8. Reference implementation policy

Established text-editor implementations may be used as behavioural
references only: expected functionality, editing semantics, lexer
behaviour, edge cases, compatibility expectations, performance
characteristics. **Behavioural parity is not source-code
inheritance.** Do not copy source code, comments, documentation,
generated files, or other protected material. Use Rust-native
architecture and idiomatic Rust. Keep a provenance record of newly
introduced implementation material, and review suspicious similarities
before merging. Do not claim clean-room provenance if the process
does not support the claim.

---

# 9. Performance requirements

Low memory consumption is one of the reasons this project exists.
Preserve and improve: idle memory, startup time, document loading,
large-file support, incremental editing and lexing, search and
replace, undo/redo, multiple selections, allocation behaviour, buffer
management, UI responsiveness. Do not claim performance improvements
without measurements. Do not silently accept regressions. Preserve
existing benchmarks (EncodeDetect `timings`, differential suites);
add benchmarks for important new functionality.

---

# 10. Testing and benchmarking

Every change is verified before it is claimed done:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
```

Do not remove tests, weaken assertions, or report unexecuted tests as
passing. Record actual commands and results. Differential,
incremental, streaming, ABI, fuzz, and property tests that exist must
stay green. The application's Windows verification runs in CI
(Windows runners); a Linux sandbox cannot run the GPUI app crate —
that is an environment limit, not a test pass.

---

# 11. Git workflow

- `main` is the stable branch. The repository owner merges reviewed
  `develop` changes into `main` manually. Agents must not commit,
  push, merge into, rebase, reset, or force-push `main`.
- `develop` is the active integration branch. All routine development
  is based on the latest `develop`.
- Short-lived task branches are allowed. Use neutral, task-based
  names (`feature/...`, `fix/...`, `docs/...`). Never use branch names
  containing `agent`, `worker`, `bot`, `ai`, `glm`, an instance
  number, or a person's name.
- Worker changes are delivered as pull requests targeting `develop`;
  the coordinator reviews and integrates them.
- Never force-push a shared branch. Never discard unknown local
  modifications. Delete only a task branch created for the current
  work after its changes have been integrated.
- Never commit secrets, access tokens, generated build output, or
  local machine configuration.

### Release channels

- A code-relevant push to `develop` produces the next numbered
  prerelease, `vX.Y.Z-dev.N`, titled `Notepad vX.Y.Z-dev.N`.
- A code-relevant push to `main` produces a formal release,
  `vX.Y.Z`, marked Latest.
- The owner decides when `develop` is merged into `main`.

---

# 12. Repository hygiene

- No build output, core dumps, `__pycache__`, or local state is
  committed; `.gitignore` must cover them.
- No leftover placeholders in shipped documentation.
- No obsolete identities in active files: `Notepad++++`,
  `notepad-plus-plus-plus-plus`, `Scintilla-RS`, `Lexilla-RS`,
  `TextDetect`, `scintilla-core` / `scintilla_core`,
  `lexilla` (as crate names), `textdetect` (as the crate name).
  Factual protocol references (the `SCI_*` message interface,
  `textdetect_*` C symbols, `Lexilla.h` compatibility) are correct and
  stay.
- Start every task with repository inspection: branch, `git status`,
  recent commits, remotes, uncommitted changes, remote divergence.

---

# 13. Documentation requirements

Each repository's README states: identity, features, architecture,
build requirements, usage, and license. The Syntax README must state
the relationship exactly: *"Syntax is a standalone Rust lexical
analysis and syntax-highlighting engine designed to work with Edit."*
Claims of parity or performance are backed by the feature checklist
and tests. Do not add ending markers or unrequested concluding
remarks to documents.

---

# 14. Architectural decision-making

When uncertain, inspect the existing implementation and this file.
Prefer minimal, evidence-based changes. A major architectural
decision documents alternatives, trade-offs, and a recommendation in
the relevant repository before it is made. All future feature
development follows this contract.

---

# 15. Windows application branding

The user-facing product name is `Notepad`. Audit on every change:
window title, executable and package metadata, display name, version
information, installer, Start Menu entries, shortcuts, icons,
resources, error messages, About dialog, release metadata, CI artifact
names. Use `notepadrust` for internal identifiers.

---

# 16. Library-specific instructions

Each library repository may carry its own `AGENTS.md` with
library-specific rules; the ecosystem rules here always apply first.
Key invariants:

- **Edit**: no filesystem/threads/GUI dependencies; message numbers
  are compatibility-locked and never renumbered.
- **Syntax**: `GetNameSpace` value `lexilla` and the `Lexilla.h`
  export set are ABI facts; the differential fixtures are byte-exact
  and binary-guarded by `.gitattributes`.
- **EncodeDetect**: the engine is `#![forbid(unsafe_code)]`; unsafe
  code exists only in the audited FFI boundary; the corpus is
  MPL-1.1 and never ships in the built libraries.
