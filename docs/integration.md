# Integrating TextDetect

TextDetect can be consumed from **Rust** (safe `textdetect` crate), from
**C**, and from **C++** (drop-in uchardet-compatible C ABI). This
guide covers the native-library paths; for the ABI's precise semantics
(ownership, string lifetimes, null handling) see
[`docs/c-abi.md`](c-abi.md).

## Quick start

| Consumer | What you need | One-liner |
| --- | --- | --- |
| Rust | `textdetect` crate | `use textdetect::{detect, Detector};` |
| C / C++ (CMake) | installed TextDetect package | `find_package(TextDetect REQUIRED)` + `TextDetect::TextDetect` |
| C / C++ (pkg-config) | installed package | `$(pkg-config --cflags --libs uchardet)` |
| C / C++ (manual) | header + library | `-I<prefix>/include -luchardet` |

## From C

```c
#include <uchardet.h>          /* or <uchardet/uchardet.h> */

uchardet_t ud = uchardet_new();
uchardet_handle_data(ud, buf, len);   /* call per chunk; len 0 is a no-op */
uchardet_handle_data(ud, buf2, len2);
uchardet_data_end(ud);                /* finalize */

size_t n = uchardet_get_n_candidates(ud);
for (size_t i = 0; i < n; i++) {
    const char *enc  = uchardet_get_encoding(ud, i);   /* "" if none */
    const char *lang = uchardet_get_language(ud, i);   /* NULL if none */
    float conf        = uchardet_get_confidence(ud, i);
    /* copy strings before the next mutating call / delete */
}

uchardet_reset(ud);      /* optional: reuse for another detection */
uchardet_delete(ud);
```

Complete examples: [`examples/c/minimal.c`](../examples/c/minimal.c),
[`examples/cpp/minimal.cpp`](../examples/cpp/minimal.cpp).

## From C++

The public header is C++-safe (`extern "C"` guards, deprecation
attributes). Wrap the handle in RAII:

```cpp
#include <uchardet.h>
#include <memory>

struct Del { void operator()(uchardet_t ud) const noexcept { uchardet_delete(ud); } };
std::unique_ptr<uchardet, Del> ud(uchardet_new());
```

## From Rust

```rust
use textdetect::{detect, Detector};

let candidates = detect(bytes);            // one-shot
let mut d = Detector::new();               // streaming
d.handle_data(&chunk);
d.data_end();
let encoding = d.encoding(0);
```

Standalone example project: [`examples/rust`](../examples/rust).

## CMake integration

Build and install TextDetect once (requires a Rust toolchain *at build
time only*):

```sh
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build
cmake --install build --prefix /your/prefix
```

This installs:

```
<prefix>/include/uchardet.h               #include <uchardet.h>
<prefix>/include/uchardet/uchardet.h      #include <uchardet/uchardet.h> (upstream layout)
<prefix>/lib/libuchardet.so.0.0.1 (+ .so.0, .so symlinks)      Linux
<prefix>/bin/uchardet.dll + <prefix>/lib/uchardet.lib          Windows
<prefix>/lib/libuchardet.a (Linux) / uchardet_static.lib (Windows)
<prefix>/lib/cmake/TextDetect/TextDetectConfig.cmake
<prefix>/lib/pkgconfig/uchardet.pc
```

Consuming projects need **no Rust toolchain and no knowledge of the
Rust workspace**:

```cmake
cmake_minimum_required(VERSION 3.16)
project(app LANGUAGES C)

find_package(TextDetect REQUIRED)          # point CMAKE_PREFIX_PATH at the prefix

add_executable(app main.c)
target_link_libraries(app PRIVATE TextDetect::TextDetect)     # shared library
# or: target_link_libraries(app PRIVATE TextDetect::TextDetectStatic)
```

A complete, self-verifying consumer project lives at
[`examples/cmake-consumer`](../examples/cmake-consumer) (it is the
same project CI builds against a clean prefix on Linux and Windows):

```sh
cmake -S examples/cmake-consumer -B build-consumer \
    -DCMAKE_PREFIX_PATH=/your/prefix
cmake --build build-consumer
ctest --test-dir build-consumer
```

## pkg-config

```sh
cc $(pkg-config --cflags uchardet) app.c $(pkg-config --libs uchardet)
```

The module name is `uchardet`, matching upstream.

## Manual linking

Linux (the loader needs the soname, so keep the `.so.0` symlink next
to `.so`):

```sh
cc -I<prefix>/include app.c -L<prefix>/lib -luchardet \
   -Wl,-rpath,<prefix>/lib
```

Windows (MSVC): compile against `<prefix>/include/uchardet.h`, link
`<prefix>/lib/uchardet.lib`, and place `uchardet.dll` next to your
executable (or on `PATH`):

```bat
cl /I<prefix>\include app.c /link /LIBPATH:<prefix>\lib uchardet.lib
```

## Replacing upstream uchardet in an existing project

1. Swap the dependency: link TextDetect's library where you linked
   `-luchardet` / `uchardet.lib` (the soname, import-library name and
   pkg-config module all match upstream).
2. Keep your `#include <uchardet.h>` / `<uchardet/uchardet.h>` — both
   layouts are installed and the header is upstream's own file.
3. No source changes are required for well-formed consumers. If your
   code passed `NULL` handles or a `NULL` language name to upstream,
   it relied on undefined behaviour; TextDetect defines those cases
   (no-ops / error returns) instead of crashing.
4. Do not link upstream uchardet and TextDetect into the same binary
   (identical symbol names).
5. If you consumed `uchardet_get_charset` results after `uchardet_reset`
   with language weights active, note that upstream returned freed
   memory there; TextDetect safely returns the pre-reset values.

## Building and testing the native library from source

```sh
# Rust side (engine + ABI crate tests: 17 ABI unit tests + engine suite)
cargo test --workspace
cargo build --release -p ced-cabi      # -> target/release/libuchardet.*

# Full native pipeline: C/C++ consumers, upstream-oracle differential,
# CMake install, external consumer, pkg-config, static link
bash ci/abi-linux.sh                   # Linux (gcc/g++)
pwsh ci/abi-windows.ps1                # Windows (MSVC)

# Release package (tar.gz / zip with headers, libs, CMake, pkg-config)
bash scripts/package-release.sh
```

`ci/abi-linux.sh` needs `git` (to clone upstream at the pinned
revision for the differential) and `cmake`; `ci/abi-windows.ps1`
additionally needs a Visual Studio with C++ tools.
