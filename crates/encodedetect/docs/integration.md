# Integrating the encoding engine

The application consumes the engine from **Rust** (the safe
`encode-detect` crate, via `npp-core`); the native interfaces (the
primary `textdetect_*` API and the uchardet-compatible one) are the
compatibility surfaces the Native-ABI workflow verifies — C and C++
consumers exist in CI to prove them. This guide covers those paths; for
the precise ABI semantics (ownership, string lifetimes, null handling)
see [`docs/compatibility.md`](compatibility.md).

Both native libraries are built from one engine: `libtextdetect`
(primary, exports `textdetect_*` + `textdetect2_*` + `uchardet_*`)
and `libuchardet` (drop-in uchardet replacement, exports exactly
upstream's twelve symbols). Use whichever matches your application;
existing uchardet consumers need no changes at all.

## Quick start

| Consumer | What you need | One-liner |
| --- | --- | --- |
| Rust | `encode-detect` crate (Git dependency) | `use encode_detect::{detect, Detector};` |
| Rust, `no_std` | same, `default-features = false` | `encode_detect::detect(&bytes)` — core + alloc only |
| WebAssembly | same, `no_std` + `wasm32-unknown-unknown` | see [`examples/wasm`](../examples/wasm) |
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

## From C or C++ (ABI v2, `textdetect2_*`)

The v2 surface is **additive** — the twenty-four v1 symbols above
never change — and exists for what v1 cannot express without
breaking: stable integer encoding ids, a one-shot batch entry point,
and Modern-mode flags. Consumers feature-detect it:

```c
#include <textdetect.h>

if (textdetect2_abi_version() >= 2) {
    /* The one-shot: one buffer in, the ranked rows out. */
    textdetect2_result_t rows[16];
    int n = textdetect2_detect(buf, len, /*flags*/ 0, rows, 16);

    for (int i = 0; i < n && i < 16; i++) {
        const char *name = textdetect2_id_name(rows[i].encoding); /* "KOI8-R" */
        const char *lang = rows[i].language;                     /* "ru" or NULL */
        float conf       = rows[i].confidence;
        unsigned method  = rows[i].method;   /* TEXTDETECT2_METHOD_* */
    }

    /* Id/name/label lookups, both directions: */
    unsigned id = textdetect2_name_id("KOI8-R");        /* exact spelling */
    unsigned id2 = textdetect2_label_id(" x-SJIS ");    /* WHATWG folding */
    const char *label = textdetect2_id_label(id2);       /* "Shift_JIS" */
}
```

`flags == 0` runs the compat pipeline, bit-exact with the v1 handle
API over the same bytes; `TEXTDETECT2_FLAG_MODE_MODERN` (with the
optional UTF-8/ISO-2022-JP policy and BOM-less UTF-16/32 flags) runs
Modern mode. Returned ids are stable and append-only — an id compiled
against one release names the same encoding on every later one — and
the result rows' language pointers are static for the process
lifetime (no handle to keep alive, nothing to free). Call with
`out_cap == 0` to size the result buffer, then call again. The full
contract — id space, flags, error codes, SONAME policy — is
[`docs/compatibility.md`](compatibility.md); consumer tests:
[`c-tests/test_abi_v2.c`](../c-tests/test_abi_v2.c) and
[`c-tests/test_abi_v2.cpp`](../c-tests/test_abi_v2.cpp), built by
both native CI pipelines.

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
# Inside the NotepadRust workspace (how the application consumes it):
encode-detect = { path = "../encodedetect" }
```

Standalone example project: [`examples/rust`](../examples/rust) —
shows how an external crate depends on `encode-detect`.

## From Rust, decoding through the `encoding_rs` bridge

Detection is EncodeDetect's; conversion can be somebody else's. The
optional `encode-detect-encoding-rs` crate (a workspace member but
**not** a default member — it links a reviewed, pinned
`encoding_rs` 0.8.44 dependency and never touches the engine's
zero-dependency core) maps the typed answers onto the WHATWG
encodings and delegates the actual byte-to-text conversion to
`encoding_rs`'s decoders:

```toml
# default workspace builds link no third-party code; the bridge is
# pulled in only when you name it:
encode-detect-encoding-rs = { path = "../encodedetect-encoding-rs" }
```

```rust
use encode_detect::detect_encoding;
use encode_detect_encoding_rs::{decode, EncodingRsExt};

let detected = detect_encoding(bytes).expect("the engine always answers");

// The typed answer converts to the WHATWG world — `Some` for the
// shared subset, explicit `None` for the extras the WHATWG Encoding
// Standard does not define (EUC-TW, Johab, VISCII, the IBM DOS code
// pages, Georgian, endianness-unspecified UTF-16/32, ...):
let whatwg = detected.to_encoding_rs();
assert_eq!(whatwg.map(|e| e.name()), Some("windows-1251"));

// Or go straight to decoded text — the WHATWG `decode` semantics
// (a BOM overrides the detection, malformed input becomes U+FFFD
// and sets the returned flag):
let (text, actual, had_errors) = decode(detected, bytes).unwrap();
```

The reverse direction — an `encoding_rs` encoding (from a header,
another detector, a label lookup) back to the engine's registry —
is `from_encoding_rs`, feeding the engine's own APIs (hint allow and
deny lists, for example). The full workflow — file bytes → `detect()`
→ typed `Encoding` → bridge → decode → display — runs as a committed
example: `examples/decode-file.rs` in the crate
(`cargo run -p encode-detect-encoding-rs --example decode-file -- <file>`).

The bridge itself builds `no_std` (over `core` + `alloc`, like the
engine; `encoding_rs` is `no_std` with its default `alloc` feature)
and cross-compiles to `wasm32-unknown-unknown`; CI runs its tests in
both configurations on both operating systems.

## Rust without std (`no_std`, embedded)

The engine builds with `default-features = false` as a `#![no_std]`
crate over `core` + `alloc` alone — the same detection core (compat
and Modern mode, every model), without the std-only conveniences
(the `io::Read` streaming adapters and the CLI binary, which are the
`std` feature's):

```toml
[dependencies]
encode-detect = { path = "../encodedetect", default-features = false }
```

The `alloc` use is confined to the lazily boxed fixed-capacity
buffers and the `Hints` API's `Vec`/`String` — after the first
detection primes them, steady-state feed/finish/reset cycles allocate
nothing — so any allocator (a bump allocator is enough; see the WASM
example below) serves an embedded target. CI runs the full engine
test suite in this configuration
(`cargo test -p encode-detect --no-default-features`) and
cross-compiles it to `wasm32-unknown-unknown` on every push.

## WebAssembly

The documented WASM story is wasm-pack-free and dependency-free:

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown -p your-crate
```

with the engine pulled in `no_std` (as above). A complete, committed
example — a two-function C-ABI wrapper (`detect_encoding` → stable
id, `encoding_name`), its own 64-KiB bump allocator, host-side tests,
and the JavaScript that instantiates and drives the module — lives in
[`examples/wasm`](../examples/wasm) (see its README; the module,
engine included, is ~350 KiB built `--release`). The exported ids
are the same stable, append-only space the native `textdetect2_*`
surface exposes.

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
libraries, v1 and v2 C consumers, CMake, pkg-config, static linking,
upstream differential). The engine's `no_std` configuration is
CI-verified alongside them (full test suite, plus a
`wasm32-unknown-unknown` cross-compile on Linux). Other targets
(Linux/Windows aarch64, macOS) build with the same standard toolchain
but are not CI-verified.
