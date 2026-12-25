# AGENTS.md — Syntax

Library-specific engineering rules for the Syntax repository. The
ecosystem contract (`notepadrust/notepadrust` root `AGENTS.md`)
applies first; this file adds Syntax-specific invariants.

## Identity

- Repository: `notepadrust/Syntax`
- Crates: `notepadrust-syntax` (directory `crates/syntax`) and
  `notepadrust-syntax-cabi` (directory `crates/syntax-cabi`)
- Role: **Syntax is a standalone Rust lexical analysis and
  syntax-highlighting engine designed to work with Edit.** This is a
  product and integration relationship, not an upstream relationship.

## Invariants

- Syntax must not become another editing engine; Edit must not absorb
  the lexer implementation. The `Document` access trait
  (`crates/syntax/src/document.rs`) is the host-side integration
  surface; the engine-side contract lives in Edit
  (`LexerInstance`).
- No circular dependencies between Edit and Syntax.
- Prefer incremental lexing; avoid whole-document reprocessing when
  practical.
- The `Lexilla.h`-compatible C ABI (export set, calling convention,
  `ILexer5` method order, `Lexilla.dll` output name) and the
  `GetNameSpace` value (`lexilla`) are observable ABI facts; they do
  not change with repository identity.
- Differential fixtures (`crates/syntax/tests/fixtures/`) and the
  upstream corpus (`crates/syntax/tests/upstream-examples/`) are
  byte-exact, binary-guarded by `.gitattributes`; never
  line-ending-convert them.
- The vendored upstream corpus carries `LICENSE-upstream.txt`; its
  obligations are preserved (see `PROVENANCE.md`).

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build -p notepadrust-syntax-cabi   # liblexilla.so / Lexilla.dll
cargo bench -p notepadrust-syntax --bench lexing  # throughput benchmarks (informational)
# C++ host round-trip against the built library (Linux; see the host
# file header for the MSVC command):
g++ -std=c++17 -Wall -Wextra crates/syntax-cabi/host/host_roundtrip.cxx -ldl -o host_roundtrip
./host_roundtrip target/debug/libLexilla.so
```

## Licensing

Original code is MIT OR Apache-2.0; the vendored corpus keeps its
upstream licence. See `PROVENANCE.md`.
