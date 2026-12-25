# AGENTS.md — EncodeDetect

Library-specific engineering rules for the EncodeDetect repository.
The ecosystem contract (`notepadrust/notepadrust` root `AGENTS.md`)
applies first; this file adds EncodeDetect-specific invariants.

## Identity

- Repository: `notepadrust/EncodeDetect`
- Crate: `encode-detect` (directory `crates/encode-detect`), with
  `encode-detect-ffi`, `encode-detect-capi`, and `uchardet-compat`
  companion crates
- Role: independent Rust character-encoding detection library
  (whole-buffer, incremental, streaming) with a published C ABI.

## Invariants

- The engine (`crates/encode-detect`) is `#![forbid(unsafe_code)]`
  with zero runtime dependencies; keep it that way.
- All `unsafe` code stays confined to the audited FFI boundary
  (`encode-detect-ffi`, `encode-detect-capi`, `uchardet-compat`).
- The published C ABI does not change identity: `textdetect_*`
  symbols, `libtextdetect.so.0` / `textdetect.dll` file names, the
  twelve `uchardet_*` compatibility symbols, and the `uchardet-compat`
  crate name stay even though the Rust crate is `encode-detect`.
- Detection accuracy and performance must not regress: the
  differential corpus, parity, property, incremental, and ABI tests
  stay green; benchmarks (`timings`) stay intact.
- The MPL-1.1 material (generated data tables, test corpus,
  `include/uchardet.h`) keeps its notices; provenance is recorded in
  `THIRD-PARTY-NOTICES.md`.

## Verification

```sh
cargo fmt --all -- --check
cargo fmt --manifest-path tools/fuzz/Cargo.toml -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --manifest-path tools/fuzz/Cargo.toml --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo test --manifest-path tools/fuzz/Cargo.toml
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- --cycles 200000
bash ci/abi-linux.sh   # native ABI + differential, where toolchain allows
bash ci/soak-abi.sh    # 200k-cycle ABI soak, where toolchain allows
```

## Licensing

Original code is MIT OR Apache-2.0; third-party material is MPL-1.1
as documented in `THIRD-PARTY-NOTICES.md`.
