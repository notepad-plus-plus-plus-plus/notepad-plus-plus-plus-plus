# EncodeDetect in WebAssembly — the minimal, toolchain-free build

This directory is the roadmap's WASM story: the engine built `no_std`
and cross-compiled to `wasm32-unknown-unknown` with **no wasm-pack, no
wasm-bindgen, and no dependencies of any kind** — the only tools are a
Rust toolchain and the WebAssembly runtime a browser (or Node) already
has.

## The exported surface

| Export | Signature | Meaning |
| --- | --- | --- |
| `detect_encoding` | `(data: *u8, len: usize) -> u32` | Modern-mode one-shot detection of the bytes at `data`; the encoding's stable id, or `0xFFFFFFFF` (`ID_NONE`) when nothing was detected |
| `detect_encoding_confidence` | `(data: *u8, len: usize) -> f32` | The winning candidate's confidence, or `-1.0` |
| `detect_encoding_method` | `(data: *u8, len: usize) -> i32` | Provenance code: 0 BOM, 1 validated UTF-8, 2 statistical, 3 heuristic; `-1` when undetected |
| `encoding_name` | `(id: u32, out: *u8, cap: usize) -> i32` | Copies the iconv-compatible name (NUL-terminated) for `id` into `out`; the byte length, `-1` for a bad id, `-2` if `cap` is too small (32 bytes always suffice) |
| `id_count` | `() -> u32` | The number of registered ids (54 today; append-only) |

The ids are the engine's `Encoding::id()` space — the same stable,
append-only table the native `textdetect2_*` ABI exposes — so a name
compiled against one release stays valid on every later one.

## Build

```sh
rustup target add wasm32-unknown-unknown   # once
cargo build --release --target wasm32-unknown-unknown
# -> target/wasm32-unknown-unknown/release/encode_detect_wasm_example.wasm
```

Host-side tests of the same logic (the detection core is
target-independent): `cargo test`.

## Using it from JavaScript

```js
const { instance } = await WebAssembly.instantiateStreaming(
  fetch("encode_detect_wasm_example.wasm"));
const api = instance.exports;
const ID_NONE = 0xFFFFFFFF;

function detectEncoding(bytes) {
  const buf = new Uint8Array(api.memory.buffer, 0, bytes.length);
  buf.set(bytes);                       // one linear-memory copy
  const id = api.detect_encoding(0, bytes.length);
  return id === ID_NONE ? null : id;
}

function encodingName(id) {
  const out = new Uint8Array(api.memory.buffer, 40, 32);
  const n = api.encoding_name(id, 40, 32);
  if (n < 0) return null;
  return new TextDecoder().decode(out.subarray(0, n));
}

const id = detectEncoding(new TextEncoder().encode("Утро в порту"));
console.log(encodingName(id));           // "UTF-8"
```

Two implementation notes. First, wasm32 pointers are 32-bit and the
exports take `usize`/return `i32`-shaped values, so plain numbers are
the natural JS calling convention — no glue types needed. Second, the
module carries its own allocator (a bump allocator over a 64 KiB static
block, `src/lib.rs`): the engine's `alloc` use — lazily boxing its
fixed-capacity buffers — needs exactly one allocator definition, and
the detection steady state allocates nothing, so 64 KiB is effectively
unbounded headroom for one module instance.

## Where the engine stands

`Cargo.toml` depends on the engine with
`default-features = false`: that is the `#![no_std]` build (`core` +
`alloc` only — the `io::Read` streaming adapters and the CLI are the
`std` feature's conveniences, absent here). The detection core —
compat and Modern mode, all 122 models — is byte-for-byte the same
code in both builds. See `docs/integration.md` ("Rust without std" and
"WebAssembly") for the full consumer documentation.
