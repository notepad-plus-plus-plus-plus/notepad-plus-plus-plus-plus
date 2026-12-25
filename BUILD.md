# Build Notepad

Notepad is currently built and tested on Windows x64. Linux and macOS are architectural targets, but build instructions and release support for those systems are not available yet.

## Windows prerequisites

Install:

1. Rust stable using [rustup](https://rustup.rs/).
2. Visual Studio 2022 Build Tools or Visual Studio with **Desktop development with C++**.
3. The MSVC x64 toolchain and a Windows 10 or Windows 11 SDK.
4. Git.

The GPUI Windows backend uses native Windows graphics and text APIs. Release builds may require the Windows SDK shader compiler, `fxc.exe`. If it is installed but not on `PATH`, set `GPUI_FXC_PATH` to its full path in the current PowerShell session.

Verify the toolchain:

```powershell
rustc --version
cargo --version
where.exe cl.exe
where.exe link.exe
```

## Build and test

Run from the repository root:

```powershell
cargo run -p notepad
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --release -p notepad
```

The workspace also contains the application's three engines — text
editing, lexical analysis, and encoding detection — as internal
subsystems. The workspace-wide commands above build and test them
together with the application; a bare `cargo build` keeps building just
the application. To work on one subsystem, address it by package name:

```powershell
cargo test -p notepadrust-edit
cargo test -p notepadrust-syntax
cargo test -p notepadrust-syntax --features extended
cargo test -p encode-detect
cargo test -p encode-detect-encoding-rs --no-default-features
```

Subsystem-specific native pipelines run from their workflow files
(`.github/workflows/syntax.yml`, `encodedetect-abi.yml`,
`encodedetect-accuracy.yml`); the encoding engine's scripts under
`crates/encodedetect/ci/` honor `CARGO_TARGET_DIR`.

The first build downloads Rust dependencies and may take longer than incremental builds. Keep `Cargo.lock` committed so local and CI builds resolve the same dependency graph.

## Windows 10 and Windows 11 CI

GitHub-hosted `windows-2022` and `windows-2025` runners provide repeatable Windows build coverage. They are Windows Server runner images, not retail Windows 10 and Windows 11 desktop installations.

For direct client-OS verification, register separate self-hosted x64 GitHub Actions runners and assign these exact labels:

- Windows 10: `self-hosted`, `windows`, `x64`, `npp-windows-10`
- Windows 11: `self-hosted`, `windows`, `x64`, `npp-windows-11`

Only after each runner is online and tested, enable the corresponding repository variable under **Settings → Secrets and variables → Actions → Variables**:

- `NPP_WINDOWS_10_RUNNER` = `true`
- `NPP_WINDOWS_11_RUNNER` = `true`

Leave the variable unset or set to `false` until its runner exists. The CI jobs are gated on these variables so they do not queue indefinitely.

## Platform status

Windows 10/11 is the first delivery target. Linux and macOS support remains planned and must not be advertised as working until those targets build and their relevant tests pass.
