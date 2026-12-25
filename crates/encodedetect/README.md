<div align="center">

# The encoding engine

**NotepadRust's character-encoding detection for byte streams.**

[![CI](https://github.com/notepadrust/notepadrust/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepadrust/notepadrust/actions/workflows/ci.yml)
[![Native ABI](https://github.com/notepadrust/notepadrust/actions/workflows/encodedetect-abi.yml/badge.svg?branch=develop)](https://github.com/notepadrust/notepadrust/actions/workflows/encodedetect-abi.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT_OR_Apache--2.0-blue.svg)](#license)

</div>

The encoding engine reads bytes and tells you what character encoding they
are in. Give it a file, a buffer or a stream, and it returns a ranked list of
candidate encodings with a confidence and, where possible, a language. The
application's document layer feeds it every file that opens; see the
repository's [architecture overview](../../docs/architecture.md) for how the
subsystems fit together.

It handles Unicode (UTF-8, UTF-16, UTF-32), multi-byte CJK encodings
(Shift_JIS, EUC-JP, GB18030, Big5, EUC-TW, Johab, UHC), ISO-2022 escape
encodings, and 39 single-byte legacy charsets across 48+ languages —
including KOI8-U, mac-roman, windows-874 and ISO-8859-14 (and eight
more languages' models: Armenian, Kazakh, Azerbaijani, Mongolian,
Basque, Galician, Indonesian, Welsh) through Modern mode, with the
`full-breadth` feature extending the compat pipeline too.

The engine is safe Rust with no runtime dependencies. It never panics
on any input — fuzz-verified (510k campaign cycles, zero violations) —
and the same bytes fed the same way always produce the same answer.

## Features

- **One-shot, incremental, or streaming.** Detect a whole buffer at
  once, feed a stream in chunks of any size, or pass any
  `std::io::Read` (file, socket) straight to `detect_reader` — a
  source within one 64-KiB block is answered bit-identically to the
  one-shot call (single-byte confidences legitimately vary with
  chunk boundaries exactly like the reference).
- **Typed results.** Candidates carry a typed `Encoding` value (not a
  string): `name()` gives the iconv-compatible name,
  `canonical_name()` the WHATWG-preferred spelling, and
  `Encoding::for_label` resolves WHATWG-style labels/aliases
  (`"koi8-r"`, `"ms_kanji"`, `"utf-8"`, ...) to the typed value.
- **Ranked candidates.** Not just one guess: every detection returns
  candidates with confidences, so you can decide yourself when the
  answer is ambiguous.
- **Modern mode.** `Detector::modern()` layers the stages the
  reference never had on the same statistical core: whole-input strict
  UTF-8 validation, an opt-in BOM-less UTF-16/32 heuristic, byte-
  evidence tie-breaks for the pairs the language models provably
  cannot separate, richer single-byte alternatives, and calibrated
  confidence — every answer carries `Method` provenance (`Bom`,
  `ValidatedUtf8`, `Statistical`, `Heuristic`). The default stays
  bit-exact compat mode.
- **Hints and policy.** `Detector::modern_with_hints(&Hints)` brings
  caller knowledge into the Modern ranking: region / TLD priors
  (a first-party 20-region taxonomy), allow/deny encoding sets (the
  filter the reference keeps internal-only — denied encodings never
  run), a UTF-8 deny policy for legacy-content sniffing, and the
  ISO-2022-JP email-vs-Web posture. The CLI exposes them as
  `--tld`, `--allow` and `--deny`.
- **Language identification.** On UTF-8 input, EncodeDetect also reports
  the language (38 reference models, plus CJK classification — and
  eight first-party models in Modern mode: Armenian, Kazakh,
  Azerbaijani, Mongolian, Basque, Galician, Indonesian, Welsh).
- **Measured accuracy, published.** The bake-off harness
  (`tools/detect-bench/`) runs EncodeDetect against uchardet and
  chardetng on a versioned 474-file manifest; the results — and every
  residual loss with its cause — are documented in
  [docs/accuracy.md](docs/accuracy.md): compat is answer-for-answer
  identical to uchardet (85.2%), modern leads every family and size
  bucket (89.7% top-1 / 94.3% top-3 vs 85.2% for both references on
  the same files), and the recorded baseline is enforced in CI.
- **Language weighting.** Know the text is probably Russian? Weight the
  language and the ranking follows.
- **Reusable detectors.** Reset and feed again — no reallocation.
- **Small, deterministic, allocation-free.** A detector instance is
  about 1.4 KiB, allocates nothing per byte, and after the first
  detection cycles feed/finish/reset at zero heap cost (pinned by the
  counting-allocator suite).
- **`no_std` and WebAssembly.** The engine builds with
  `default-features = false` as `#![no_std]` over `core` + `alloc`
  alone (the streaming adapters and the CLI are the `std` feature's
  conveniences) — same detection core, both modes, every model — and
  cross-compiles to `wasm32-unknown-unknown` with no wasm-pack, no
  wasm-bindgen and zero dependencies; a committed minimal module
  ([`examples/wasm`](examples/wasm)) shows the whole path, its own
  bump allocator and the JavaScript side. CI runs the full test suite
  in the `no_std` configuration and cross-compiles the wasm target
  on every push.
- **C and C++ support.** The same engine ships as a native library with
  a clean C API, plus a compatibility interface for existing
  `uchardet_*` users (see below) — and an additive, frozen ABI v2
  (`textdetect2_*`: stable integer encoding ids, one-shot batch
  detection with Modern-mode flags, name/label lookups) for what v1
  cannot express without breaking it.
- **Optional `encoding_rs` bridge.** Detection stays ours; conversion
  can be theirs: the `encode-detect-encoding-rs` crate (a workspace
  member but not a default one — the engine's zero-dependency core is
  untouched, and default builds link no third-party code) converts
  the typed answers to the WHATWG encodings (`Some` for the shared
  subset, explicit `None` for the extras), decodes through a
  reviewed, pinned `encoding_rs` 0.8.44 (`decode` with the WHATWG
  BOM/error semantics), and maps their encodings back to the
  registry (`from_encoding_rs`) — `no_std` and wasm32-ready like the
  engine (see [docs/integration.md](docs/integration.md)).
- **Fuzz- and soak-verified at 1.0.** A committed deterministic
  harness ([`tools/fuzz`](tools/fuzz)) campaigns over every public
  surface — 510k cycles across three seeds before the tag, zero
  violations, every raised finding oracle-verified against the
  pinned reference before resolution — plus a 200k-cycle C-ABI soak
  (`ci/soak-abi.sh`) in the Native-ABI workflow, and a reproducible
  coverage measurement (`tools/coverage.sh`): 96.1% of the engine
  core's lines are test-covered. The public Rust API is audited
  and stability-committed (MSRV 1.88; see
  [docs/compatibility.md](docs/compatibility.md)).

## Rust

The application consumes the engine as a workspace path dependency
(`npp-core`'s `encode-detect = { path = "../encodedetect" }`), which is
the supported embedding:

```toml
[dependencies]
encode-detect = { path = "../encodedetect" }
```

```rust
use encode_detect::{Encoding, detect_encoding, Detector};

fn main() {
    let bytes = std::fs::read("example.txt").unwrap();

    // Just the answer (a typed Encoding; .name() gives the iconv name):
    println!("{}", detect_encoding(&bytes).map(Encoding::name).unwrap_or("unknown"));

    // Or work with the full candidate list:
    let mut d = Detector::new();
    d.feed(&bytes);
    d.finish();
    for c in d.candidates() {
        println!("{:10} {:?} {:.2}", c.encoding.name(), c.language, c.confidence);
    }

    // Or arm the Modern stages (strict UTF-8 validation, tie-breaks,
    // provenance, calibrated confidence):
    let mut m = Detector::modern();
    m.feed(&bytes);
    m.finish();
    let top = m.best().unwrap();
    println!("{} via {:?}, calibrated {:.2}",
             top.encoding.name(), top.method, top.calibrated_confidence());

    // Or bring caller knowledge: a .ru TLD prior plus a legacy-sniff
    // (UTF-8 denied) posture:
    use encode_detect::Hints;
    let mut hints = Hints::new();
    hints.tld(b"ru").deny(&[Encoding::Utf8]);
    let mut h = Detector::modern_with_hints(&hints);
    h.feed(&bytes);
    h.finish();
    if let Some(top) = h.best() {
        println!("{} via {:?}", top.encoding.name(), top.method);
    }

    // Or detect straight from any reader (file, socket, ...):
    let file = std::fs::File::open("example.txt").unwrap();
    let candidates = encode_detect::detect_reader(file).unwrap();
    println!("{}", candidates[0].encoding.name());
}
```

## C and C++ (compatibility surfaces)

The subsystem builds `libtextdetect`, with the `textdetect_*` API declared
in [`include/textdetect.h`](include/textdetect.h). These native surfaces
are the engine's compatibility commitment: the ABI workflow verifies their
exported symbols, runs the C and C++ consumers against the real libraries,
and holds the byte-exact differential against pinned upstream uchardet:

```c
#include <textdetect.h>

textdetect_t td = textdetect_new();
textdetect_feed(td, buf, len);
textdetect_finish(td);

printf("%s\n", textdetect_encoding(td, 0));   /* "" if unknown */
printf("%s\n", textdetect_language(td, 0));   /* NULL if none   */

textdetect_free(td);
```

Applications that already use uchardet can keep their code unchanged:
`libtextdetect` also exports the twelve `uchardet_*` symbols, and the
repository ships a drop-in `libuchardet` with the compatibility
header. See the
[repository documentation](https://github.com/notepadrust/notepadrust)
for details.

## Installation and building

The CMake install tree is exercised by the ABI workflow's clean-prefix
install check; building it locally:

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
cmake --install build --prefix /your/prefix
```

This installs the shared and static libraries, headers, the CMake
package (`find_package(EncodeDetect)`) and pkg-config files for both
`textdetect` and the compatibility interface. Details and linking
recipes: [docs/integration.md](docs/integration.md).

Building and testing from source requires the workspace toolchain
(stable, MSRV 1.88) and, for the native libraries and C tests, CMake with
GCC/Clang or MSVC:

```sh
cargo build --release
cargo test --workspace --all-targets
bash ci/abi-linux.sh        # C/C++ consumers, differential suite, install checks
bash ci/soak-abi.sh         # 200k-cycle ABI soak
```

## Documentation

- [NotepadRust repository](https://github.com/notepadrust/notepadrust) —
  getting started, API references, how detection works, integration.
- `cargo doc --open` for the Rust API.
- [docs/integration.md](docs/integration.md) — CMake, pkg-config,
  static and shared linking.
- [docs/compatibility.md](docs/compatibility.md) — the `uchardet_*`
  compatibility interface and how it is verified.
- [docs/accuracy.md](docs/accuracy.md) — the measured accuracy
  bake-off vs uchardet and chardetng (methodology, results, the
  documented residuals, the CI baseline).

## License

Original code is licensed under your choice of
[MIT](../../LICENSE-MIT) or [Apache-2.0](../../LICENSE-APACHE).

The detection data tables, the test corpus and the compatibility header
come from third-party sources and carry separate notices; see
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for the details.

## Contributing

Work happens on the `develop` branch. Run the checks below before
submitting — a change that touches detection behaviour must keep the
compatibility suite green.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo run --release --manifest-path tools/fuzz/Cargo.toml -- --cycles 50000
bash ci/abi-linux.sh
bash ci/soak-abi.sh
```

See the [contributing notes](https://github.com/notepadrust/notepadrust#contributing)
of the NotepadRust repository for details.
