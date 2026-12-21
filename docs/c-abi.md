# TextDetect C ABI — reference and verification

TextDetect ships a **drop-in native replacement for upstream
`libuchardet`**: a Rust-built shared/static library exporting exactly
upstream uchardet's twelve public C symbols, with upstream-compatible
behaviour verified differentially against the real upstream library.

* Public header: [`include/uchardet.h`](../include/uchardet.h) —
  byte-identical to upstream `src/uchardet.h` at the pinned revision
  (MPL 1.1 / GPL 2.0 / LGPL 2.1, license block preserved).
* Reference upstream revision (oracle):
  `06029ec3340cdf6bf9a6a537dafb3f39eda0560e`.
* Implementation: [`crates/ced-cabi`](../crates/ced-cabi) — the only
  crate in the workspace containing `unsafe` code; the detection engine
  (`textdetect`) remains `#![forbid(unsafe_code)]` and unmodified.
* Artifacts: `libuchardet.so.0` (soname, like upstream SOVERSION 0) /
  `uchardet.dll` / `libuchardet.dylib`, plus static libraries.

## What "drop-in" means here

1. **Source compatible**: a C/C++ program that compiles against
   upstream `uchardet.h` compiles unchanged against this header
   (same names, signatures, `extern "C"`, deprecation attributes).
2. **Link compatible**: link with `-luchardet` / `uchardet.lib`;
   the soname `libuchardet.so.0` matches upstream's.
3. **Behaviour compatible**: for every input where upstream behaviour
   is defined, both libraries produce identical results — verified
   byte-for-byte at the ABI level (see *Differential verification*).
4. **Not a re-export of upstream**: no upstream code is linked or
   executed; the engine is the certified Rust implementation.

## Public symbols

Every public symbol of upstream uchardet's header is implemented; no
others are exported (the shared library exports **exactly** these
twelve — enforced by a linker version script mirroring upstream's
`src/symbols.cmake`, and asserted in CI with `nm` / `dumpbin`).

| Upstream symbol | TextDetect | Notes |
| --- | --- | --- |
| `uchardet_t uchardet_new(void)` | ✔ | allocates the detector; OOM aborts (upstream's `new` throws → terminates) |
| `void uchardet_delete(uchardet_t)` | ✔ | `NULL` is a no-op, like upstream `delete nullptr` |
| `int uchardet_handle_data(uchardet_t, const char *data, size_t len)` | ✔ | `len == 0` is a no-op returning 0 (upstream issue #10); returns 0 on success |
| `void uchardet_data_end(uchardet_t)` | ✔ | finalizes results |
| `void uchardet_reset(uchardet_t)` | ✔ | weights survive reset, like upstream |
| `const char *uchardet_get_charset(uchardet_t)` | ✔ | deprecated in upstream; alias of `uchardet_get_encoding(ud, 0)`; `""` when nothing detected |
| `size_t uchardet_get_n_candidates(uchardet_t)` | ✔ | unweighed list length (identical to weighed length while weights are active) |
| `float uchardet_get_confidence(uchardet_t, size_t)` | ✔ | `0.0` out of range |
| `const char *uchardet_get_encoding(uchardet_t, size_t)` | ✔ | `""` out of range |
| `const char *uchardet_get_language(uchardet_t, size_t)` | ✔ | `NULL` when the candidate has no language (e.g. UTF-8) or out of range |
| `void uchardet_weigh_language(uchardet_t, const char *language, float weight)` | ✔ | activates weighed mode even for unknown names, like upstream |
| `void uchardet_set_default_weight(uchardet_t, float weight)` | ✔ | alone it never switches the getters to the weighed list — upstream quirk preserved |

Calling conventions are the platform defaults (`extern "C"`, cdecl on
32-bit Windows, the x64 convention on x64); no Rust types, panics,
references or layouts cross the boundary.

## Ownership, lifetime and errors

* **Handle**: `uchardet_new` allocates; exactly one
  `uchardet_delete` must eventually follow. Using a handle after
  deletion, or deleting twice, is undefined behaviour — the same
  contract as upstream.
* **Returned strings** are owned by the detector and remain valid
  **until the next mutating call** (`uchardet_handle_data` with
  `len > 0`, `uchardet_data_end`, `uchardet_reset`,
  `uchardet_weigh_language`, `uchardet_set_default_weight`) or
  `uchardet_delete`. Copy them if you need them longer. This is at
  least as strict as upstream, whose `strdup`ed buffers can also be
  replaced when a higher-confidence re-report arrives.
* **Errors**: `uchardet_handle_data` returns non-zero on failure.
  The only upstream failure is out-of-memory (which aborts here);
  TextDetect additionally returns `1` for the rejected null-argument
  cases below. All other functions return values, not errors.
* **Memory**: no allocation happens per submitted byte; string
  results are interned per handle and rebuilt only when the candidate
  list changes. A 200,000-cycle create/use/destroy soak (including
  weighting, reset and full candidate enumeration) shows **0 kB RSS
  growth** (`c-tests` soak; see CI logs).

## Defensive null handling (documented divergences)

Upstream dereferences handles and, for `uchardet_weigh_language`,
constructs a `std::string` from the pointer — passing `NULL` is
undefined behaviour there. TextDetect *defines* these cases safely
without changing any well-formed program's behaviour:

| Call | Upstream | TextDetect |
| --- | --- | --- |
| `uchardet_delete(NULL)` | no-op | no-op (identical) |
| `uchardet_handle_data(ud, data, 0)` | returns 0, touches nothing | identical |
| `uchardet_handle_data(NULL, data, len>0)` | crash (UB) | returns 1 |
| `uchardet_handle_data(ud, NULL, len>0)` | reads NULL (UB) | returns 1 |
| other functions with `NULL` handle | crash (UB) | no-op / empty result (`0`, `""`, `NULL`, `0.0`) |
| `uchardet_weigh_language(ud, NULL, w)` | UB (`std::string` from NULL) | no-op |

Further intentional divergences (never observable for well-formed
usage):

* **Inputs longer than `u32::MAX` bytes** are processed in full;
  upstream truncates the length to 32 bits (`(PRUint32)len` cast).
* **Non-UTF-8 language names** in `uchardet_weigh_language` are
  interned as a placeholder that cannot match any detected language;
  upstream stores the raw bytes (which equally never match). Both
  activate weighed mode; observable behaviour is identical.
* **Reading candidates after `uchardet_reset` with weights active**:
  upstream returns pointers into freed memory (a genuine
  use-after-free — see *Upstream defects handled safely*); TextDetect
  safely returns the pre-reset weighed values. There is no defined
  upstream behaviour to match here.
* **Panics never cross the ABI**: every entry point is wrapped in
  `catch_unwind`; a caught panic yields the function's failure value.
  The certified engine is panic-free by construction (fuzz-verified),
  so this is defense in depth only.

## Upstream defects handled safely

TextDetect inherits the certified engine's handling of upstream memory
defects (full analysis in
[`docs/parity-certification.md`](parity-certification.md)):

* The MBCS group-tail heap-buffer overflow (`nsUTF8Prober.cpp`, ~1024
  code points boundary) is handled safely by the Rust engine; inputs
  around the 1023/1024/1025 boundary are exercised in the ABI
  differential battery and produce upstream-identical results.
* The stale weighed-candidate list after reset (upstream use-after-
  free, described above).
* The `Report` erase path that leaks `strdup`ed memory upstream is a
  no-op leak-wise in Rust (owned data, freed with the handle).

## Differential verification (how "behaviour compatible" is proven)

The same C driver, [`c-tests/differential_abi.c`](../c-tests/differential_abi.c),
is compiled twice — once against the upstream oracle built at the
pinned revision, once against TextDetect's shared library — and run
with identical arguments. Outputs are compared byte-for-byte.

Each input runs through a battery of **~120 scenarios**: whole input;
fixed chunk sizes 1/2/3/7/13/64/1024; interleaved empty feeds; a
seeded pseudo-random schedule; two-chunk splits at every position of
the first 64 bytes (plus middle); language weighting before feeding
(4 schedules) and post-hoc re-weighing (4 more); reset/reuse;
double `data_end`; feed-after-end; weighted reset.

Latest verified run (Linux x86-64, upstream `06029ec`, local +
`ci/abi-linux.sh`):

| Battery | Output lines | Result |
| --- | --- | --- |
| 41 adversarial synthetic inputs (BOMs and fragments, invalid/overlong/surrogate UTF-8, escapes, NULs, 1023/1024/1025/4096/100k/1M-byte patterns) | 6,141 | byte-identical |
| 33 encoding samples (CJK, Cyrillic, Greek, Hebrew, Arabic, Baltic, Thai, Vietnamese, escape charsets) | 33,957 | byte-identical |
| 158-file corpus × all schedules | 343,084 | byte-identical |
| **Total** | **383,182** | **18,950 scenario result dumps, 364,232 candidate-level observations, zero differences** |

The Windows CI job repeats the same battery with MSVC-built binaries.
Confidences are printed with `%.9g` (exact float round-trip), so
"identical" means bit-identical `f32` values, not approximate.

## Consumer test suites

* [`c-tests/test_abi.c`](../c-tests/test_abi.c) — 29,681 checks using
  only the public header: lifecycle, null safety, every detection
  family (oracle-derived expectations), candidate ordering, weighting,
  reset, multi-handle independence, repeated create/destroy, 10 MB
  input, 2,000-detection soak, and a 4-thread independent-handles test
  (pthreads/`CreateThread`).
* [`c-tests/test_abi.cpp`](../c-tests/test_abi.cpp) — C++ compilation
  of the same header (`extern "C"`, deprecation attributes), RAII
  ownership patterns, `std::string` interop, exception coexistence.

## Performance

Identical inputs and schedules, same machine (2-core Linux CI runner
class; see CI logs for the authoritative numbers). Representative
local measurements:

| Benchmark | Upstream | TextDetect C ABI |
| --- | --- | --- |
| One-shot detection, 2 MB UTF-8 Russian | 870 MB/s | 866 MB/s |
| One-shot detection, corpus (158 files) | 1.0 MB/s wall | 1.2 MB/s wall (faster) |
| Byte-by-byte feeding, 2 MB UTF-8 | 259 MB/s | 190 MB/s |
| Candidate enumeration | 19 ns/call | 16–18 ns/call |
| Create/feed/destroy cycles | 15.6 M/s (64 ns) | 4.3 M/s (232 ns) |

Interpretation: whole-buffer throughput is at parity; per-call ABI
overhead (null checks + `catch_unwind` + slice construction, ~1–2 ns)
is visible only in pathological 1-byte-chunk feeding; detector
create/destroy is ~3.6× slower in relative terms but 232 ns in
absolute terms — negligible next to any real detection (hundreds of
µs). No allocation occurs per submitted byte or per getter call.

## Threading

Distinct handles are fully independent and may be used from different
threads simultaneously (covered by the 4-thread consumer test). A
single handle must not be used concurrently from multiple threads —
the same implicit contract as upstream, which has no synchronization.

## Symbol visibility and versioning

* Linux: GNU ld version script (anonymous, identical form to
  upstream's) restricting exports to the 12 symbols; soname
  `libuchardet.so.0` (upstream's SOVERSION), real file
  `libuchardet.so.0.0.1`, plus the usual `.so.0`/`.so` symlinks in the
  install tree.
* macOS: `-exported_symbols_list` (upstream's mechanism) and
  `install_name libuchardet.0.dylib`.
* Windows: the 12 `#[no_mangle] extern "C"` functions are exported
  from `uchardet.dll`; the import library is installed as
  `uchardet.lib` (upstream-compatible name), the static library as
  `uchardet_static.lib`.

Do not link upstream `libuchardet` and TextDetect's library into the
same binary — the symbols would collide.
