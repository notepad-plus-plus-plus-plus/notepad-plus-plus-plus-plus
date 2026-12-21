# TextDetect

**TextDetect** is a character encoding detection library. It identifies
the encoding of arbitrary byte streams — Unicode formats, ISO-2022
escape charsets, multi-byte CJK encodings and 35 single-byte legacy
charsets across 40+ languages — and reports ranked candidates with
per-candidate confidence and language identification.

It is written in safe Rust (`#![forbid(unsafe_code)]` in the engine),
has zero runtime dependencies, and ships native libraries with a
maintained C ABI — including a drop-in, link-compatible replacement
for [uchardet](https://gitlab.freedesktop.org/uchardet/uchardet).

## What TextDetect does

Given bytes — a file, a stream, a buffer — TextDetect tells you what
character encoding they are in:

- **Unicode**: UTF-8, UTF-16 (BOM), UTF-32 (BOM LE/BE), with language
  identification on the UTF-8 path (38 language models).
- **Multi-byte CJK**: Shift-JIS, EUC-JP, GB18030, UHC (EUC-KR
  content), Big5, EUC-TW, Johab — driven by state machines, character
  frequency analysis and Japanese context analysis.
- **Single-byte legacy**: 120 sequence models over 35 charsets
  (windows-1250…1258, ISO-8859-1…16, KOI8-R, IBM852/855/862/865/866,
  MAC-CENTRALEUROPE, MAC-CYRILLIC, CP737, GEORGIAN-ACADEMY,
  GEORGIAN-PS, TIS-620, VISCII), including the Hebrew logical/visual
  decision.
- **Escape charsets**: HZ-GB-2312, ISO-2022-CN, ISO-2022-JP,
  ISO-2022-KR.
- **Ranking hints**: per-language confidence weighting to bias
  detection towards a known language.

Results are a candidate list sorted by descending confidence. Inputs
can be fed incrementally (any chunking) or in one shot; detectors are
reusable and independent.

## Installation and usage

### Rust

```toml
[dependencies]
textdetect = "0.1"
```

```rust
use textdetect::{detect, detect_encoding, Detector};

// One-shot.
let candidates = detect(bytes);
assert_eq!(candidates[0].encoding, "UTF-8");

// Just the answer.
if let Some(enc) = detect_encoding(bytes) { /* ... */ }

// Incremental over streamed chunks.
let mut d = Detector::new();
d.feed(&chunk);
d.finish();
for c in d.candidates() {
    println!("{} / {:?} ({})", c.encoding, c.language, c.confidence);
}
```

### C and C++

TextDetect installs two native libraries from one engine:

- `libtextdetect` — the primary library. Clean `textdetect_*` API
  (`#include <textdetect.h>`) plus the uchardet compatibility symbols.
- `libuchardet` — a drop-in replacement for upstream `libuchardet`
  (exactly upstream's twelve `uchardet_*` symbols, upstream's SONAME
  `libuchardet.so.0`, upstream's own header kept verbatim).

Existing uchardet consumers link and run unchanged; new applications
can use either face:

```c
#include <textdetect.h>

textdetect_t td = textdetect_new();
textdetect_feed(td, buf, len);
textdetect_finish(td);
const char *enc  = textdetect_encoding(td, 0);  /* "" if unknown */
const char *lang = textdetect_language(td, 0);  /* NULL if none    */
float conf       = textdetect_confidence(td, 0);
textdetect_free(td);
```

Build and install once (needs a Rust toolchain at build time only;
consumers need none):

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
cmake --install build --prefix /your/prefix
```

Then consume via CMake (`find_package(TextDetect)` →
`TextDetect::TextDetect`, `TextDetect::uchardet` and static variants),
pkg-config (`textdetect`, `uchardet`) or direct linking. Full guide:
[docs/integration.md](docs/integration.md).

## Build from source

Requires Rust 1.88+ (verified MSRV; edition 2024) and, for the native
libraries/tests, CMake plus a C/C++ toolchain (GCC/Clang or MSVC).

```sh
cargo build --release                 # library + CLI (textdetect)
cargo test --workspace --all-targets  # engine + FFI + native suites
cargo build --release -p textdetect-capi -p uchardet-compat   # native libs
bash ci/abi-linux.sh                  # consumers + upstream differential + install checks
bash scripts/package-release.sh       # release archives
```

The same pipeline runs on Windows (`pwsh ci/abi-windows.ps1`).

## Platform support

| Platform | Status |
| --- | --- |
| Linux x86_64 | CI-verified: tests, both native libraries, CMake install, pkg-config, static linking, upstream differential |
| Windows x86_64 (MSVC) | CI-verified: the same |
| Linux/Windows aarch64, macOS | builds with the standard toolchain; not CI-verified |

The engine itself is pure, platform-independent Rust with no `unsafe`
code.

## Testing and verification

TextDetect was differentially certified against a pinned upstream
reference (uchardet `06029ec3340…`). Wherever the reference behaviour
is defined, TextDetect is bit-exact — candidate lists, ordering,
languages, confidences (exact `f32` bits), across chunking schedules,
weighting and lifecycle sequences:

- **ABI-level differential vs the upstream oracle**: 383,182 output
  lines byte-identical (18,950 scenarios; 364,232 candidate-level
  observations over the 158-file corpus, 33 encoding samples and 41
  adversarial inputs at ~120 chunking/weighting/lifecycle schedules
  each) — [docs/c-abi.md](docs/c-abi.md).
- **Committed golden parity tests**: the full corpus re-run at 16
  chunk schedules plus oracle-exact IEEE-754 confidence bits
  ([docs/parity-certification.md](docs/parity-certification.md)).
- **C/C++ consumers**: 29,650 checks through the primary API, 29,681
  through the compatibility API (plus C++ consumers for both).
- **Property, fuzz and regression suites** pin determinism, memory
  safety and historical behaviours.

## Compatibility

- uchardet consumers: source-, link- and SONAME-compatible through
  `libuchardet` (`-luchardet`, `uchardet.dll`, `libuchardet.so.0`);
  the public header is upstream's own file, kept verbatim.
- Encoding names are iconv-compatible, with the reference's known
  quirks preserved (UTF-16/UTF-32 names carry no endianness; EUC-KR
  content reports as `UHC`).
- Known reference misdetections are reproduced faithfully, not
  silently "improved" — the contract is behaviour, not aesthetics.
- Upstream's memory-safety defects (a heap-buffer-overflow input, the
  stale weighed-candidate pointer after reset) are handled safely;
  these documented divergences affect only inputs where upstream
  behaviour was undefined. Details:
  [docs/c-abi.md](docs/c-abi.md#upstream-defects-handled-safely).

## Performance

Measured against the upstream library on identical inputs, schedules
and build modes: whole-buffer detection at parity (≈866 vs 870 MB/s on
2 MB UTF-8; faster on the corpus), 1.2–1.5× faster on
Unicode-dominant input via the Rust API, ~8–10% slower on
122-prober single-byte-dominated input, ~1–2 ns ABI call overhead
visible only in pathological 1-byte-chunk feeding. Detector instances
are ~1 KiB; create/destroy costs 232 ns. Methodology and full tables:
[docs/parity-certification.md](docs/parity-certification.md) §15,
[docs/c-abi.md](docs/c-abi.md#performance). No claim here is
unsupported — each number is reproducible from the committed drivers.

## License and attribution

Original code: **MIT OR Apache-2.0** at your choice
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).

TextDetect used uchardet (itself derived from the Mozilla Universal
Charset Detector) as its behavioural reference and compatibility
target. The generated detection tables and the test corpus derive
from upstream and are distributed under the **MPL 1.1** branch of
upstream's tri-license, with the required Netscape/uchardet
attribution; the verbatim compatibility header keeps upstream's own
notice. The complete record, including binary-distribution
obligations, is in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

## Documentation

- [GitHub Wiki](https://github.com/notepad-plus-plus-plus-plus/TextDetect/wiki)
  — Getting Started, API references (Rust and C), detection
  architecture, supported encodings, integration, performance,
  testing, contributing.
- Rust API: `cargo doc --open`; the [Rust example](examples/rust).
- C ABI: [include/textdetect.h](include/textdetect.h),
  [docs/c-abi.md](docs/c-abi.md), [docs/integration.md](docs/integration.md).

## Contributing

Work happens on the `develop` branch. Keep commits focused; every
change must keep the parity suites green (a change to detection
behaviour requires differential evidence against the pinned
reference). Run the full check before submitting:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
bash ci/abi-linux.sh   # or the Windows equivalent
```

CI runs the same battery on Linux and Windows.
