<div align="center">

# Rust.CED

**First-party character encoding detection for Notepad++.**

Evidence-based detection of UTF-8/16/32, Latin and Cyrillic single-byte
encodings, and the CJK multi-byte encodings — with confidence levels and an
evidence trail instead of silent guesses. Built as the project's own
uchardet replacement.

[![CI](https://github.com/notepad-plus-plus-plus-plus/Rust.CED/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepad-plus-plus-plus-plus/Rust.CED/actions/workflows/ci.yml)

</div>

Rust.CED is one of the Notepad++++ project's independent Rust libraries. It
owns the "which encoding is this file?" decision the editor makes when
opening documents — a decision Notepad++ currently delegates to uchardet.

The crate is dependency-free, `forbid`s `unsafe` code, and works on any
platform supported by the Rust standard library.

## Status

Early development. The detection core is implemented and fixture-tested.

| Component | Status |
| --- | --- |
| BOM recognition (UTF-8/16/32, both endians) | Implemented, `Certain` confidence |
| BOM-less UTF-16 / UTF-32 structural detection (zero-byte alignment) | Implemented, tested |
| Strict UTF-8 validation with multi-byte statistics and truncation notes | Implemented, tested |
| Single-byte legacy: windows-1252, ISO-8859-1, windows-1251, KOI8-R | Implemented; letter-ratio, control/undefined penalties, language-model chi-square, common-word evidence |
| windows-1252 vs ISO-8859-1 indistinguishability | Reported honestly as `also_compatible` when no 0x80-0x9F bytes appear |
| Multi-byte: Shift-JIS, EUC-JP, GBK, Big5, EUC-KR | Structural validation + lead-byte band evidence; ambiguous cases list alternatives |
| Confidence model with short-sample caps (16/64 bytes) | Implemented, tested |
| Other ISO-8859 parts, windows-125x (Hebrew/Arabic/Greek/Turkish), ISO-2022 family, UTF-7, TIS-620, GB18030, EUC-TW | Not yet modelled — reported as `Unknown` rather than guessed |
| Full uchardet-style per-language models | Not yet ported; current models are hand-built from letter frequencies |

## How detection works

1. **BOM check** — decisive, `Certain`.
2. **UTF-32 / UTF-16 structural check** — zero-byte alignment patterns.
3. **Strict UTF-8 validation** — valid multi-byte sequences are `High`
   evidence; pure ASCII is reported as `Ascii` (`Certain`), with the note
   that every ASCII-compatible encoding remains possible.
4. **Single-byte candidates** are decoded with generated Unicode tables and
   scored (letters, controls, undefined positions, language-model fit,
   common words). Cyrillic candidates are scored against a Russian model,
   which is what separates KOI8-R from windows-1251.
5. **Multi-byte candidates** are validated structurally and scored by
   lead-byte concentration in the bands their common characters occupy
   (Shift-JIS kana/level-1 kanji, EUC-JP kana rows, GB2312 level-1 hanzi,
   Big5 common band, KS X 1001 Hangul).

Uncertainty is a first-class result: confidence is `Low`/`Medium` with the
runner-up listed whenever the evidence cannot separate candidates, and
inputs outside the modelled set come back `Unknown`.

## Example

```rust
use rust_ced::{detect, Confidence, Encoding};

let d = detect(b"\xEF\xBB\xBFhello").unwrap();
assert_eq!((d.encoding, d.confidence), (Encoding::Utf8, Confidence::Certain));

for e in &d.evidence {
    println!("evidence: {e}");
}
```

## Building and testing

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --release
cargo bench   # optional timings; prints measurements, asserts nothing
```

Test fixtures are original sample documents in each supported encoding
(see `crates/rust-ced/tests/fixtures/`).

## Repository layout

- `crates/rust-ced/src/lib.rs` — detection pipeline and public API
- `crates/rust-ced/src/unicode.rs` — BOM, UTF-8 validation, UTF-16/32 structure
- `crates/rust-ced/src/singlebyte.rs` — single-byte scoring and language models
- `crates/rust-ced/src/multibyte.rs` — CJK structural analysis
- `crates/rust-ced/src/tables.rs` — generated single-byte decode tables
- `crates/rust-ced/tests/detection.rs` — fixture-driven tests
- `crates/rust-ced/tests/fixtures/` — encoded sample documents

## Development status and licence

Development branch: `develop`. The project's licensing decision is pending at
the organization level; no licence is claimed or distributed yet.
