# AGENTS.md

This file is the shared engineering contract for Notepad++++. Read it before every task. It applies to the main coordinator and all three worker instances.

## Project identity

- Product: Notepad++++
- Repository: https://github.com/notepad-plus-plus-plus-plus/notepad-plus-plus-plus-plus
- Reference application: Notepad++
- Implementation: Rust
- First target: Windows 10 and Windows 11, x64
- Future targets: Linux and macOS, without replacing the application core
- Current status: initial scaffold; no stable release or feature parity is claimed

Notepad++ is a behavioural reference only. Build an independent implementation. Do not copy Notepad++ source code, binaries, icons, bundled language definitions, artwork, or other assets. Do not imply affiliation, endorsement, or official status.

## Product direction

Build a native text and source-code editor that covers practical Notepad++ workflows while improving responsiveness, document handling, and maintainability.

The intended product direction includes tabs and sessions; plain-text and source editing; multiple carets and rectangular selection; syntax highlighting and folding; search and replace; Find in Files; encoding and line-ending controls; bookmarks; macros; configurable shortcuts; themes; and reliable settings persistence.

This is a roadmap, not an implementation checklist. A feature is complete only when it works and has relevant tests. Prioritize correct text behaviour before adding breadth or polishing superficial UI.

## Branch and release policy

- `main` is the stable branch. The repository owner merges reviewed `develop` changes into `main` manually. Agents must not commit, push, merge into, rebase, reset, or force-push `main`.
- `develop` is the active integration branch. All routine development is based on the latest `develop`.
- Short-lived task branches are allowed. Use neutral, task-based names such as `feature/document-core`, `feature/find-in-files`, `feature/settings`, `fix/save-atomicity`, or `docs/user-guide`.
- Never use branch names containing `agent`, `worker`, `bot`, `ai`, `glm`, an instance number, or a person's name. Branch names must describe the engineering change, not who or what performed it.
- Worker changes are delivered as pull requests targeting `develop`. The main coordinator reviews and integrates them into `develop`.
- Never force-push a shared branch. Never discard unknown local modifications. Delete only a task branch created for the current work after its changes have been integrated.

The initial repository may still have `main` as its GitHub default branch. Create `develop` from the initial `main` commit if it does not exist. Continue development on `develop`. Do not change the default branch through an API or setting unless the owner explicitly delegates that action. The owner should set `develop` as the GitHub default branch in Settings → General.

### Release channels

- A code-relevant push to `develop` produces the next numbered prerelease, `vX.Y.Z-dev.N`.
- A code-relevant push to `main` produces a formal release, `vX.Y.Z`, marked Latest.
- The owner decides when `develop` is merged into `main`.
- Documentation-only changes do not run a build or publish a release.
- Workflow-only changes may run CI validation, but do not publish an application release.
- A push containing both code and documentation is a code change and follows the normal pipeline.
- The release version comes from `[workspace.package].version` in the root `Cargo.toml`. If the stable tag for that version already exists, fail and require a version bump. Never invent a release version or silently rewrite the manifest version.

## Start every task with repository inspection

1. Confirm the repository root and read this file plus any applicable nested instructions.
2. Run `git status --short --branch`, `git branch --show-current`, and `git remote -v`.
3. Inspect tracked modifications and untracked files. Preserve existing work.
4. Confirm the current branch is `develop` or a task branch based on the latest `develop`.
5. Inspect the relevant code, tests, manifests, and workflow files before choosing commands or changing APIs.
6. Read the full issue and discussion when an issue is supplied. Check whether it is already fixed, duplicated, superseded, or blocked.
7. Keep the change within the requested scope.

Do not infer project structure or dependency APIs from filenames. Read the actual manifests and the version-resolved source. Do not run destructive cleanup, reset, clean, or history-rewriting commands as a shortcut.

## Technology and architecture

### Rust-only application

The application and first-party project crates are Rust. Do not introduce Electron, a webview application shell, or a second UI framework. A platform library may internally use native system APIs, but application logic remains Rust.

### UI and editor foundation

Use `gpui-kit` as the initial native UI and text-editor foundation. Use its Editor component and APIs that exist in the exact version resolved by Cargo. GPUI Kit is actively developed; keep the dependency version and committed `Cargo.lock` stable. Do not update GPUI or GPUI Kit casually.

The current GPUI Kit EditorState already owns a Ropey-backed text buffer and provides editor mechanics such as multi-cursor editing, rectangular selection, line numbers, folding, search, and syntax highlighting. Prefer this existing editor state as the authoritative editable buffer. Do not keep a second full copy of each open document in a separate String or Rope. Avoid materializing the complete document merely to render it, search it, update the status bar, or calculate cursor positions.

If an essential requirement cannot be implemented through the selected editor component, produce a small reproducible example and measure the limitation before proposing a replacement. Do not replace GPUI Kit based on taste or speculation.

### Syntax support

Use Tree-sitter for languages where incremental syntax trees provide useful highlighting, folding, or syntax-aware operations. Enable individual grammar features as they are needed. Do not enable every grammar by default without measuring compile time, binary size, and actual language coverage.

Syntect is a candidate for broad TextMate-style highlighting. Verify how the resolved GPUI Kit version combines Tree-sitter and Syntect before treating either as a fallback for the other. Do not claim a language is supported merely because a parser crate appears in Cargo.toml.

### Workspace boundaries

Keep the initial workspace small:

- `crates/app`: GPUI application, window and workspace state, menus, command routing, tabs, and integration.
- `crates/core`: document I/O, encoding/BOM handling, line endings, and platform-independent document operations.
- `crates/search`: platform-independent search and Find in Files.
- `crates/settings`: typed preferences, configuration paths, serialization, migrations, and persistence.

The core, search, and settings crates must not depend on GPUI. Keep OS-specific file dialogs, shell integration, file watching, and shortcut differences behind narrow platform adapters. Do not introduce additional crates or layers without a concrete requirement.

The document core must integrate with the editor's Ropey-backed state without holding a duplicate full document. Investigate the public GPUI Kit APIs before committing to a buffer ownership design. If direct Rope transfer is not supported, keep the adapter bounded and document the measured copy cost and alternatives.

### Cross-platform architecture

Windows 10/11 is the initial delivery target. Linux and macOS are future targets, not currently supported releases.

- Use `Path` and `PathBuf`, not hard-coded Windows path strings.
- Do not assume drive letters, backslashes, case-insensitive paths, or one fixed configuration directory.
- Keep encoding, document, search, settings, and command logic platform-independent.
- Isolate platform-specific behaviour behind adapters or target-specific modules.
- Use GPUI's platform backends instead of maintaining separate UI implementations.
- Do not add Windows registry or Win32 assumptions to the core crates.

Do not claim Linux/macOS support until the targets build and relevant tests execute successfully.

## Document correctness and performance

Text correctness is more important than superficial UI completeness.

- Preserve Unicode. Never split UTF-8 sequences or silently replace undecodable input.
- Handle UTF-8 and UTF-16 LE/BE, including BOMs. Support additional legacy encodings through explicit selection and clear detection rules.
- Do not silently classify every non-UTF-8 file as Windows-1252. Distinguish detected encodings from user-selected encodings and make ambiguous results visible.
- Preserve LF, CRLF, and CR line endings. Detect mixed line endings; do not normalize a file during an ordinary save without an explicit user action.
- Save safely. Write to a temporary file in the destination directory, flush it, and replace the destination only after the write succeeds. A failed save must not destroy the original.
- Never perform file I/O, directory traversal, full-file encoding, or Find in Files on the UI thread.
- Use bounded or chunked processing where appropriate. Avoid unnecessary full-document materialization and multiple simultaneous copies.
- Long-running operations must be cancellable. Report progress where the user can act on it.
- Treat read-only previews and editable documents as separate modes. Memory mapping alone does not make arbitrary editing safe.
- Use generated large-file tests and benchmarks; do not commit huge fixtures.

A 500 MB log is an important future test case, not a claim of current support. Measure load time, peak memory, edit latency, scrolling, save time, and cancellation before making performance claims. Do not claim 120 FPS or a specific speed without reproducible measurements.

## Find in Files

Use the ripgrep ecosystem as the first implementation candidate: `ignore`, `grep-searcher`, and `grep-regex`.

Preserve explicit search semantics: literal/regex modes, case sensitivity, whole-word matching, include/exclude filters, ignore files, useful context, line numbers, and binary-file handling. Search runs off the UI thread. Use bounded result delivery or streaming; do not accumulate an unbounded number of matches in memory. Cancellation must stop traversal and search promptly.

## Settings

Use typed settings with explicit defaults. Separate persistent preferences from transient UI state. Handle missing, malformed, and older configuration files without crashing or silently overwriting the only copy. Use atomic writes. Never store credentials or access tokens in application settings.

## Code and test standards

- Make focused changes. Preserve working behaviour.
- Prefer existing APIs over competing abstractions.
- Avoid speculative features and unnecessary dependencies.
- Handle errors explicitly and retain useful diagnostic context.
- Avoid `unwrap()` in normal application paths.
- Keep unsafe Rust out of first-party code. If it becomes unavoidable, isolate it, document its invariant, and demonstrate why a safe alternative is unsuitable.
- Test encoding, line endings, document transformations, search semantics, cancellation, persistence, and regressions.
- Keep comments useful. Do not narrate obvious code.
- Do not reformat, rename, or delete unrelated files.

Expected checks:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --release -p notepad-plus-plus-plus-plus
```

Run narrow tests while iterating, then the full relevant workspace checks before integration. Report only checks actually executed. Use the statuses Passed, Failed, Not run, or Blocked.

GPUI's Windows backend requires the MSVC C++ build tools and a Windows SDK. Release builds may also need the Windows SDK shader compiler `fxc.exe`. Follow `BUILD.md`. A missing host toolchain is an environment blocker, not automatically a source defect.

## CI and Windows 10/11 verification

Hosted Windows 2022 and Windows 2025 runners provide repeatable Windows build coverage, but they are Windows Server images, not retail Windows 10 and Windows 11 desktop installations.

The workflow therefore has optional real-client-OS jobs:
- Windows 10 x64 runner label: `[self-hosted, windows, x64, npp-windows-10]`
- Windows 11 x64 runner label: `[self-hosted, windows, x64, npp-windows-11]`

These jobs remain disabled unless repository variables `NPP_WINDOWS_10_RUNNER` and `NPP_WINDOWS_11_RUNNER` are set to `true`. Do not enable either variable until the matching self-hosted runner exists and is configured. Never create a job that waits indefinitely for a nonexistent machine.

Workflow path filters are deliberate:
- Rust source, Cargo manifests/lockfile, toolchain/build configuration, and application assets trigger CI and release eligibility.
- Workflow files trigger CI validation, but a workflow-only edit does not publish an application release.
- Markdown/documentation-only edits and unrelated files do not trigger the build.
- A commit containing code and documentation triggers the normal pipeline.

When editing workflow filters, verify the diff logic for push, pull-request, first-commit, and manual-dispatch events.

## Four-instance development protocol

There are four GLM instances: one main coordinator and three workers. Their roles are assigned explicitly by the human operator in the first instruction of each task. Never infer a role from instance identity, chat history, which instance started first, or the fact that this file describes a coordinator.

### Explicit role selection is mandatory

The first instruction from the operator determines the role:

- **Main role:** the operator says, exactly or unambiguously, `You are main, continue development`.
- **Worker role:** the operator says, exactly or unambiguously, `You are worker, continue development` and supplies the worker task prompt prepared by the main instance.

Read and classify this instruction before doing repository work. Do not silently promote yourself to main. Do not decide that you are main because no other instance is visible. Do not decide that you are a worker merely because three worker lanes are described below.

If the role instruction is missing or contradictory, ask the operator which role to take. Do not create prompts, branches, or code changes until the role is clear.

### Main role: coordinator and application lane

Only an instance explicitly assigned the **main** role may coordinate the other three instances or prepare worker prompts.

When assigned `You are main, continue development`:

1. Read this entire file and inspect the current `develop` branch, working tree, open pull requests, and existing crate interfaces.
2. Identify the current milestone and check which of the three worker lanes are already assigned, in progress, completed, or blocked. Use repository evidence, not assumptions.
3. Prepare exactly three distinct, ready-to-paste prompts for the three worker instances before starting implementation in any worker-owned crate. Do not ask the operator to invent the tasks.
4. Each prompt must state: `You are worker, continue development`; its unique task; its exact branch name; permitted paths; forbidden paths; required public interfaces; tests; acceptance criteria; and PR target (`develop`). Prompts must be based on actual current files and must not duplicate open work.
5. Present all three prompts together, clearly labelled Worker 1, Worker 2, and Worker 3. Then continue immediately on the main-owned application/integration lane. Do not wait for the operator to send the prompts or for workers to finish before doing independent work.

The main instance owns:
- `crates/app/**`
- root `Cargo.toml`, `Cargo.lock`, and Rust toolchain configuration
- `.github/workflows/**` and repository-level build/CI configuration
- workspace integration, review, and merges into `develop`
- `README.md`, `BUILD.md`, and the GitHub Wiki
- project-wide architecture decisions and cross-crate public interfaces

The main instance must not implement the document, search, or settings worker task inside those worker-owned crate paths while those tasks are delegated. It may define interfaces in root/app-owned files and integrate worker PRs.

### Worker role: execute only the assigned task

An instance explicitly assigned the **worker** role must never prepare prompts for other instances, coordinate the four-instance workflow, or assume ownership of the main lane.

The worker task prompt supplied by the main instance is the assignment and source of scope. Follow it. Read this file, inspect the latest `develop` head and working tree, and then:

1. Confirm the exact task, permitted paths, and acceptance criteria from the supplied assignment.
2. Check open PRs and current branches to ensure the task is not already being done. If it conflicts with existing work, stop and report the conflict to the operator rather than creating a competing implementation.
3. Create a neutral task branch from the latest `develop` head, using the exact branch name supplied in the task prompt. Branch names must not identify the work as AI-generated.
4. Modify only the permitted paths. Do not edit root manifests, `Cargo.lock`, README, `AGENTS.md`, workflows, Wiki pages, or another worker's crate unless the main prompt explicitly grants a narrowly defined exception.
5. Run formatting and relevant tests. Do not claim checks that were not run.
6. Commit with a short factual subject and open a pull request targeting `develop`.
7. Report changed files, checks and results, PR link, and unresolved integration questions. Do not merge your own PR unless the main instance explicitly delegates that action.

If the operator says only `You are worker, continue development` but no concrete worker assignment is present in the same task context, do not invent a task and do not prepare prompts. Ask the operator to provide the main instance's worker assignment.

### Initial worker lanes

These are the default lanes for the first development milestone. The main instance must inspect the repository before assigning them and may split, defer, or replace a lane when existing code or open work makes that necessary.

1. **Document core — `crates/core/**`.** Implement document loading and safe saving, BOM/encoding handling, line-ending preservation, and large-file-conscious APIs. Test UTF-8 with/without BOM, UTF-16 LE/BE, explicitly selected legacy encodings, LF/CRLF/CR/mixed endings, invalid input, round-tripping, failed saves, and generated large files. Investigate how the GPUI Kit editor can consume the document without a second full-document copy. Do not modify app UI, root manifests, lockfile, workflows, README, Wiki, or other crates.
2. **Find in Files — `crates/search/**`.** Implement the platform-independent search engine with the ripgrep ecosystem. Cover literal and regex search, case and whole-word modes, include/exclude filters, ignore rules, context, line numbers, binary handling, large directory trees, and cancellation. Do not add UI code or modify app, core, settings, root manifests, lockfile, workflows, README, Wiki, or other crates.
3. **Settings — `crates/settings/**`.** Implement typed preferences, platform-aware config paths, TOML persistence, defaults, atomic writes, malformed-file recovery, and schema/version migration. Test round-trips, defaults, invalid files, migration, and failed writes. Do not add UI code or modify app, core, search, root manifests, lockfile, workflows, README, Wiki, or other crates.

### GitHub Wiki and product documentation

The main instance owns initial Wiki setup and all project-wide documentation structure. Do this as part of the first main-role setup, not as a vague future suggestion.

1. Check whether GitHub Wiki is enabled for this repository and whether the authenticated environment can access its Wiki Git repository. Do not claim the Wiki is published until a push is confirmed.
2. If enabled and writable, initialize the repository Wiki with a concise, navigable set of pages. If unavailable, prepare the exact page files locally and report the precise permission or setting required; do not silently substitute a folder in the source repository and call it a GitHub Wiki.
3. Create a clear `Home` page and `_Sidebar.md`. Organize content for a new user, not for the developers who already know the code.
4. The initial page structure should cover: overview and project status; installation and first launch; opening, creating, saving, and managing files; editing and navigation; search and replace; Find in Files; syntax highlighting and language support; encodings and line endings; preferences and shortcuts; troubleshooting; FAQ; and contribution/development setup.
5. Explain complete workflows end to end, including prerequisites, each user action, expected result, and relevant limitations. Use screenshots only when they show the real current application. Never fabricate UI, menu names, shortcuts, or feature availability.
6. Mark planned, experimental, and implemented features distinctly. Keep pages synchronized with the actual application. A feature must not be described as usable until it is implemented and verified.
7. Make the Wiki easy to scan: short pages, descriptive headings, ordered steps for procedures, cross-links, and a useful sidebar. Avoid dumping the entire manual onto one page.
8. Keep humour restrained and relevant. Roughly one light jab at the original editor across the whole Wiki is enough; do not repeat jokes on every page, make generic insults, or let mockery replace technical explanation. The product remains professional and respectful.
9. Update Wiki pages in the same change that adds or materially changes user-facing functionality, when practical. Workers must not edit Wiki pages unless the main instance explicitly assigns a documentation task.

### README presentation and content

The main instance must make the root README look like a finished, professionally maintained open-source project landing page while staying honest about the current early-development status.

- Center the product title and a short, specific tagline at the top.
- Place relevant badges directly below: release status, CI, supported platform/build status, and license only after a license is actually selected. Do not add meaningless, broken, or invented badges.
- Keep the opening description concise and explain what the project is, its Rust/native direction, current target, and independent relationship to Notepad++.
- Include clear links to the Wiki, build instructions, contributing guidance, and releases once those destinations exist.
- Keep sections familiar and easy to scan: overview, supported systems, features/status, build, documentation, and contributing.
- Do not claim feature parity, performance superiority, supported operating systems, or a stable release without evidence.
- A small, occasional line teasing slow editor workflows is acceptable. Keep it subtle and factual; do not turn the README into a roast or copy the original project's wording.

### Parallel work without polling

Do not spend turns repeatedly waiting for CI, builds, downloads, or other agents.

- Start each long-running independent task once and record its process/run ID or URL.
- Continue immediately with useful work that does not depend on that task.
- Do not run tight polling loops, repeated `gh run watch`, repeated short sleeps, or repeated status queries.
- For a later check, use the last comparable run's measured duration plus roughly 20% as the next checkpoint. If there is no history, choose one reasonable interval and work independently meanwhile.
- Check once at a meaningful checkpoint. If still running, leave it running and return to independent work instead of checking again immediately.
- Never block the main lane just to observe a worker's progress. Review a worker when a PR or other new evidence is actually available.

## Git identity, commits, and public content

When configuring local Git identity, use:
- Name: `Abasing`
- Email: `zaminpro2.0@gmail.com`

Do not print, store, or commit access tokens, passwords, private keys, cookies, or authentication data. Never copy credentials from another project or from local environment files.

Use short factual commit subjects, for example:
- `Add editor workspace shell`
- `Implement document encoding`
- `Add Find in Files engine`
- `Persist editor preferences`

Avoid essay-length commit bodies, inflated claims, AI attribution, and unnecessary co-author trailers. Release notes should list actual changes in concise language.

Do not commit unrelated files, temporary output, build caches, downloaded reference binaries, local machine settings, agent prompts, private handoff transcripts, AI-generated status diaries, or secrets. `AGENTS.md` is the one requested native agent-instruction file; do not create another prompt/instruction directory.

Keep README structure close to the original Notepad++ repository: project description, supported systems, build guide, and contribution information. Write original prose. A restrained joke about editor waiting time is acceptable; personal attacks, copied wording, and unverified performance claims are not. Do not select a software license or copy a third-party license without an explicit project decision.

## Completion report

Report briefly:
- What changed and why.
- Files affected.
- Build and test commands actually run, with results.
- Branch, commit, and PR/push status.
- Remaining limitations or blockers.

Do not claim Notepad++ feature parity, Windows 10/11 runtime support, Linux/macOS support, or large-file performance until tested.

## Engineering principle

Understand the current code. Keep the design coherent. Make a small, testable change. Verify it. Then continue.
