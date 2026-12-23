# Integrating EncodeDetect

EncodeDetect can be consumed from **Rust** (the safe `encode-detect`
crate), from **C** and from **C++** through either native interface
(the primary `textdetect_*` API or the uchardet-compatible one). This
guide covers the native paths; for the precise ABI semantics
(ownership, string lifetimes, null handling) see
[`docs/compatibility.md`](compatibility.md).

Both native libraries are built from one engine: `libtextdetect`
(primary, exports `textdetect_*` + `uchardet_*`) and `libuchardet`
(drop-in uchardet replacement, exports exactly upstream's twelve
symbols). Use whichever matches your application; existing uchardet
consumers need no changes at all.

## Quick start

| Consumer | What you need | One-liner |
| --- | --- | --- |
| Rust | `encode-detect` crate (Git dependency) | `use encode_detect::{detect, Detector};` |
| C / C++ (CMake) | installed EncodeDetect package | `find_package(EncodeDetect REQUIRED)` + `EncodeDetect::EncodeDetect` or `EncodeDetect::uchardet` |
| C / C++ (pkg-config) | installed package | `$(pkg-config --cflags --libs textdetect)` or `uchardet` |
| C / C++ (manual) | header + library | `-I<prefix>/include -ltextdetect` |

## From C (primary API)

```c
#include <textdetect.h>

textdetect_t td = textdetect_new();
textdetect_feed(td, buf, len);       /* call per chunk; len 0 is a no-op */
textdetect_feed(td, buf2, len2);
textdetect_finish(td);               /* finalize */

size_t n = textdetect_num_candidates(td);
for (size_t i = 0; i < n; i++) {
    const char *enc  = textdetect_encoding(td, i);   /* "" if none */
    const char *lang = textdetect_language(td, i);   /* NULL if none */
    float conf        = textdetect_confidence(td, i);
    /* copy strings before the next mutating call / free */
}

textdetect_reset(td);    /* optional: reuse for another detection */
textdetect_free(td);
```

Complete examples: [`examples/c/minimal.c`](../examples/c/minimal.c)
(C), [`examples/cpp/minimal.cpp`](../examples/cpp/minimal.cpp) (C++,
RAII), [`examples/c/uchardet_compat.c`](../examples/c/uchardet_compat.c)
(compatibility API).

## From C or C++ (uchardet compatibility API)

Existing uchardet applications keep working unchanged:

```c
#include <uchardet.h>          /* or <uchardet/uchardet.h> */

uchardet_t ud = uchardet_new();
uchardet_handle_data(ud, buf, len);
uchardet_data_end(ud);
const char *cs = uchardet_get_encoding(ud, 0);
uchardet_delete(ud);
```

Link with `-luchardet` (`EncodeDetect::uchardet` in CMake, `uchardet`
in pkg-config). The soname `libuchardet.so.0` matches upstream, so
already-compiled binaries resolve to EncodeDetect at runtime.

## From C++

The public headers are C++-safe (`extern "C"` guards, deprecation
attributes on the compatibility header). Wrap the handle in RAII:

```cpp
#include <textdetect.h>
#include <memory>

struct Free { void operator()(textdetect_t td) const noexcept { textdetect_free(td); } };
std::unique_ptr<textdetect, Free> td(textdetect_new());
```

## From Rust

```rust
use encode_detect::{detect, detect_encoding, Encoding, Detector};

// One-shot:
let candidates = detect(bytes);              // Vec<Candidate>, ranked
let top = detect_encoding(bytes);            // Option<Encoding>, typed
let name = top.map(Encoding::name);          // Option<&'static str> — iconv name

// Labels (WHATWG-style aliases) resolve to the typed values:
let enc = Encoding::for_label(b"koi8-r");    // Some(Encoding::Koi8R)

// Incremental:
let mut d = Detector::new();
d.feed(&chunk);
d.finish();
let best = d.best();                         // Option<&Candidate>

// Streaming from any std::io::Read:
let candidates = encode_detect::detect_reader(file)?;   // io::Result<Vec<Candidate>>
```

Modern mode with caller knowledge — region/TLD priors, encoding
filters, policies — through the `Hints` builder:

```rust
use encode_detect::{Detector, Encoding, Hints, Region, Utf8Policy};

// Legacy-content sniffing with a .ru TLD prior:
let mut hints = Hints::new();
hints.tld(b"ru")                    // -> Region::Cis prior
     .deny(&[Encoding::Utf8]);       // forbid the UTF-8 answer
// (equivalently: hints.utf8_policy(Utf8Policy::Deny);)
let mut d = Detector::modern_with_hints(&hints);
d.feed(&bytes);
d.finish();
let top = d.best().unwrap();                 // a legacy answer, ru-tilted

// Or restrict detection to an allow set (denied probers never run):
let mut only = Hints::new();
only.allow(&[Encoding::Windows1251, Encoding::Koi8R]);
```

Region priors are mild multipliers on the statistical ranking; the
provenance-certain answers (BOM, validated UTF-8) are not multiplied.
Denied encodings never run and never answer — not even via a BOM.
Compat mode (`Detector::new()`) takes no hints: its bit-exact
reference behaviour is the compatibility contract.

The crate is not published to crates.io; depend on the repository
with a pinned revision:

```toml
encode-detect = { git = "https://github.com/notepadrust/EncodeDetect", rev = "<reviewed commit>" }
```

Standalone example project: [`examples/rust`](../examples/rust) —
shows how an external crate depends on `encode-detect`.

## CMake integration

Build and install EncodeDetect once (requires a Rust toolchain *at build
time only*):

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
cmake --install build --prefix /your/prefix
```

This installs:

```
<prefix>/include/textdetect.h              #include <textdetect.h>
<prefix>/include/uchardet.h                #include <uchardet.h>
<prefix>/include/uchardet/uchardet.h       #include <uchardet/uchardet.h> (upstream layout)
<prefix>/lib/libtextdetect.so.0.0.1 (+ .so.0, .so symlinks)   Linux
<prefix>/lib/libuchardet.so.0.0.1  (+ .so.0, .so symlinks)    Linux
<prefix>/bin/textdetect.dll + <prefix>/lib/textdetect.lib     Windows
<prefix>/bin/uchardet.dll   + <prefix>/lib/uchardet.lib       Windows
<prefix>/lib/libtextdetect.a / textdetect_static.lib          static
<prefix>/lib/libuchardet.a   / uchardet_static.lib            static
<prefix>/lib/cmake/EncodeDetect/EncodeDetectConfig.cmake
<prefix>/lib/pkgconfig/textdetect.pc
<prefix>/lib/pkgconfig/uchardet.pc
<prefix>/share/licenses/textdetect/         license texts
```

Consumers then use the package — no Rust toolchain, no knowledge of
the workspace layout:

```cmake
find_package(EncodeDetect REQUIRED)

add_executable(app main.c)
target_link_libraries(app PRIVATE EncodeDetect::EncodeDetect)   # primary
# or: EncodeDetect::uchardet          for the compatibility library
# or: EncodeDetect::EncodeDetectStatic / EncodeDetect::uchardetStatic
```

A complete external consumer project lives at
[`examples/cmake-consumer`](../examples/cmake-consumer) (it exercises
both APIs and is built by CI against a clean install).

## pkg-config integration

```sh
cc $(pkg-config --cflags textdetect) app.c $(pkg-config --libs textdetect) -o app
# or with the compatibility API:
cc $(pkg-config --cflags uchardet) app.c $(pkg-config --libs uchardet) -o app
```

## Static linking

Use the static libraries (`libtextdetect.a` / `libuchardet.a` on
ELF platforms, `textdetect_static.lib` / `uchardet_static.lib` on
MSVC):

```sh
cc -I<prefix>/include app.c <prefix>/lib/libtextdetect.a -lpthread -lm -o app
```

Both CI pipelines (Linux and Windows) compile and run static-linked
consumers against a clean install.

## Command-line tool

`cargo build --release` also builds the `encode-detect` CLI, mirroring
the upstream `uchardet` tool's interface (`--verbose`, `--language`,
`--weight LANG:WEIGHT`, `--version`, multi-file `FILE: ` prefixes)
plus EncodeDetect extensions: `--modern` (arm the Modern stages),
`--bomless-utf16-32`, `--chunk-size N` (differential testing), and
the hint flags `--tld XX`, `--allow NAME,NAME...` and
`--deny NAME,NAME...` (each implies `--modern`; encoding names accept
the iconv spellings or any WHATWG label, e.g. `KOI8-R` or `utf-8`).

## Platform support

Windows x86_64 and Linux x86_64 are CI-verified (both native
libraries, CMake, pkg-config, static linking, upstream differential).
Other targets (Linux/Windows aarch64, macOS) build with the same
standard toolchain but are not CI-verified.
