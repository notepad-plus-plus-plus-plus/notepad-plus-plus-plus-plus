# The C API and the uchardet compatibility interface

EncodeDetect ships **two native libraries from one engine**:

* **`libtextdetect`** — the primary native library (SONAME
  `libtextdetect.so.0`, `textdetect.dll` on Windows, link with
  `-ltextdetect`). It exports the `textdetect_*` C API
  ([`include/textdetect.h`](../include/textdetect.h)) *and* the twelve
  `uchardet_*` compatibility symbols, so one shared object serves new
  applications and source-level uchardet consumers alike.
* **`libuchardet`** — a drop-in replacement file for upstream
  `libuchardet` (SONAME `libuchardet.so.0`, `uchardet.dll`, link with
  `-luchardet`, header [`include/uchardet.h`](../include/uchardet.h),
  kept byte-identical to upstream's so existing consumers compile and
  link unchanged). It exports exactly the twelve public
  `uchardet_*` symbols — nothing else.

There are not two detectors: both libraries are thin wrappers over the
same shared FFI implementation
([`crates/encode-detect-ffi`](../crates/encode-detect-ffi)) and the same safe
Rust engine ([`crates/encode-detect`](../crates/encode-detect)).

* Reference revision used for compatibility verification:
  uchardet `06029ec3340cdf6bf9a6a537dafb3f39eda0560e`.
* The three native crates are the only code in the workspace with
  `unsafe`; the engine remains `#![forbid(unsafe_code)]`.

## What "drop-in" means for `libuchardet`

1. **Source compatible**: a C/C++ program that compiles against
   upstream `uchardet.h` compiles unchanged against this header
   (same names, signatures, `extern "C"`, deprecation attributes).
2. **Link compatible**: link with `-luchardet` / `uchardet.lib`; the
   soname `libuchardet.so.0` matches upstream's, so existing binaries
   resolve to this library at runtime.
3. **Behaviour compatible**: for every input where upstream behaviour
   is defined, both libraries produce identical results — verified
   byte-for-byte at the ABI level (see *Differential verification*).
4. **Not a re-export of upstream**: no upstream code is linked or
   executed; the engine is EncodeDetect's own Rust implementation.

## Public symbols

### Primary API (`libtextdetect`, `textdetect.h`)

| Symbol | Semantics |
| --- | --- |
| `textdetect_t textdetect_new(void)` | allocates the detector; OOM terminates |
| `void textdetect_free(textdetect_t)` | frees it; `NULL` is a no-op |
| `int textdetect_feed(textdetect_t, const void *data, size_t len)` | feeds bytes; `len == 0` is a no-op returning 0; `NULL` handle or `NULL` data with `len > 0` returns 1 |
| `void textdetect_finish(textdetect_t)` | finalizes results |
| `void textdetect_reset(textdetect_t)` | reuse; language weights survive |
| `size_t textdetect_num_candidates(const textdetect_t)` | current-detection count |
| `const char *textdetect_encoding(const textdetect_t, size_t)` | `""` out of range |
| `const char *textdetect_language(const textdetect_t, size_t)` | `NULL` when the candidate has no language or out of range |
| `float textdetect_confidence(const textdetect_t, size_t)` | `0.0` out of range |
| `void textdetect_weigh_language(textdetect_t, const char *, float)` | activates weighted ranking even for unknown names |
| `void textdetect_set_default_weight(textdetect_t, float)` | alone never switches the getters to the weighed list |
| `const char *textdetect_version(void)` | static library version string (e.g. `"0.1.0"`) |

### Compatibility symbols (`libuchardet`, and also `libtextdetect`)

Every public symbol of upstream uchardet's header is implemented; the
compat library exports **exactly** these twelve — enforced by linker
version scripts mirroring upstream's `src/symbols.cmake`, and asserted
in CI with `nm` / `dumpbin` (`libtextdetect`: 31 symbols =
12 `textdetect_*` + 7 `textdetect2_*` + 12 `uchardet_*`;
`libuchardet`: 12).

| Symbol | Notes |
| --- | --- |
| `uchardet_t uchardet_new(void)` | allocates the detector; OOM aborts (upstream's `new` throws → terminates) |
| `void uchardet_delete(uchardet_t)` | `NULL` is a no-op, like upstream `delete nullptr` |
| `int uchardet_handle_data(uchardet_t, const char *data, size_t len)` | `len == 0` is a no-op returning 0 (upstream issue #10) |
| `void uchardet_data_end(uchardet_t)` | finalizes results |
| `void uchardet_reset(uchardet_t)` | weights survive reset, like upstream |
| `const char *uchardet_get_charset(uchardet_t)` | deprecated in upstream; alias of `uchardet_get_encoding(ud, 0)`; `""` when nothing detected |
| `size_t uchardet_get_n_candidates(uchardet_t)` | unweighed list length (identical to weighed length while weights are active) |
| `float uchardet_get_confidence(uchardet_t, size_t)` | `0.0` out of range |
| `const char *uchardet_get_encoding(uchardet_t, size_t)` | `""` out of range |
| `const char *uchardet_get_language(uchardet_t, size_t)` | `NULL` when the candidate has no language (e.g. UTF-8) or out of range |
| `void uchardet_weigh_language(uchardet_t, const char *, float)` | activates weighed mode even for unknown names, like upstream |
| `void uchardet_set_default_weight(uchardet_t, float)` | alone it never switches the getters to the weighed list — upstream quirk preserved |

Calling conventions are the platform defaults (`extern "C"`, cdecl on
32-bit Windows, the x64 convention on x64); no Rust types, panics,
references or layouts cross the boundary. Both APIs share identical
semantics; `textdetect_*` additionally uses `const`-correct handles
for the getters.

### ABI v2 (`textdetect2_*`; 0.9.0 — additive, frozen)

The v2 surface (roadmap Phase 7) adds what v1 cannot express without
breaking it, under a distinct `textdetect2_` prefix: stable integer
encoding ids, a one-shot batch entry point with mode/hint flags, and
name/label lookups. It is **designed once and frozen like v1**: the
twenty-four v1 symbols never change, `TEXTDETECT2_ABI_VERSION`
(2 today) is the feature-detection knob, and a future v3 would be
another purely additive prefix, never a change to these seven.

| Symbol | Semantics |
| --- | --- |
| `unsigned textdetect2_abi_version(void)` | the v2 revision (2); `>= 2` is the feature test |
| `unsigned textdetect2_id_count(void)` | registered ids (54 today; append-only) |
| `const char *textdetect2_id_name(unsigned id)` | iconv-compatible name ("UTF-8", "KOI8-R"); `NULL` out of range; static for the process |
| `const char *textdetect2_id_label(unsigned id)` | canonical WHATWG-preferred label ("windows-1252", "x-mac-cyrillic"); `NULL` out of range; static |
| `unsigned textdetect2_name_id(const char *)` | exact, case-sensitive engine spelling; `TEXTDETECT2_ID_NONE` (`0xFFFFFFFF`) for `NULL`, invalid UTF-8 or unknown |
| `unsigned textdetect2_label_id(const char *)` | WHATWG folding (case- and whitespace-insensitive, "x-sjis" → Shift_JIS); `ID_NONE` for `NULL`/unknown |
| `int textdetect2_detect(const void *, size_t, unsigned flags, textdetect2_result_t *, size_t)` | the one-shot: full candidate count, rows written up to capacity, `-1` on invalid arguments |

The **id space** is the engine's `Encoding` declaration order —
append-only, never renumbered — so an id embedded in data or compiled
into a consumer keeps naming the same encoding on every later
release. The one-shot's `flags`: `0` is compat mode, bit-exact with
the v1 handle API over the same bytes; `TEXTDETECT2_FLAG_MODE_MODERN`
selects Modern mode (with the UTF-8/ISO-2022-JP policy flags and the
BOM-less UTF-16/32 heuristic, Modern-only — compat is the frozen
reference pipeline and ignores them). The result row carries
`encoding` (id), `language` (static ISO code or `NULL`),
`confidence` (`0.0..=1.0`) and `method` (`0` BOM, `1` validated
UTF-8, `2` statistical, `3` heuristic). The return is a fixed-width
`int` — never `long`, whose width differs between Windows and the
rest — and counts fit by construction (the engine's fixed capacity
bounds them). Every row pointer is static for the process lifetime:
no handle to keep alive, nothing to free, no interning.

Consumer tests: `c-tests/test_abi_v2.c` / `.cpp`, built by both
native CI pipelines (Linux gcc/g++, Windows cl), alongside the Rust
pin suites (`encode-detect-ffi` / `encode-detect-capi`) that lock
the tables against the engine's registry.

## Ownership, lifetime and errors

* **Handle**: `*_new` allocates; exactly one `*_free`/`*_delete` must
  eventually follow. Using a handle after deletion, or deleting twice,
  is undefined behaviour — the same contract as upstream.
* **Returned strings** are owned by the detector and remain valid
  **until the next mutating call** (a feed with `len > 0`, `finish`,
  `reset`, either weighting call) or destruction. Copy them if you
  need them longer.
* **Errors**: the feed functions return non-zero on failure. The only
  upstream failure is out-of-memory (which aborts here); EncodeDetect
  additionally returns `1` for the rejected null-argument cases below.
  All other functions return values, not errors.
* **Memory**: no allocation happens per submitted byte; string
  results are interned per handle and rebuilt only when the candidate
  list changes. A 200,000-cycle create/use/destroy soak (including
  weighting, reset and full candidate enumeration) shows **0 kB RSS
  growth** (`c-tests` soak; see CI logs).

## Null handling and defined-behaviour divergences

Upstream dereferences handles and, for `uchardet_weigh_language`,
constructs a `std::string` from the pointer — passing `NULL` is
undefined behaviour there. EncodeDetect *defines* these cases safely
without changing any well-formed program's behaviour:

| Call | Upstream | EncodeDetect |
| --- | --- | --- |
| `*_delete(NULL)` / `*_free(NULL)` | no-op | no-op (identical) |
| `*_handle_data(ud, data, 0)` / `*_feed(td, data, 0)` | returns 0, touches nothing | identical |
| `*_handle_data(NULL, data, len>0)` / `*_feed(td, NULL, len>0)` | crash (UB) | returns 1 |
| other functions with `NULL` handle | crash (UB) | no-op / empty result (`0`, `""`, `NULL`, `0.0`) |
| `*_weigh_language(ud, NULL, w)` | UB (`std::string` from NULL) | no-op |

Further intentional divergences (never observable for well-formed
usage):

* **Inputs longer than `u32::MAX` bytes** are processed in full;
  upstream truncates the length to 32 bits (`(PRUint32)len` cast).
* **Non-UTF-8 language names** in the weighing functions are interned
  as a placeholder that cannot match any detected language; upstream
  stores the raw bytes (which equally never match). Both activate
  weighed mode; observable behaviour is identical.
* **Reading candidates after a reset with weights active**: upstream
  returns pointers into freed memory (a use-after-free); EncodeDetect
  safely returns the pre-reset weighed values. There is no defined
  upstream behaviour to match here.
* **Panics never cross the ABI**: every entry point is wrapped in
  `catch_unwind`; a caught panic yields the function's failure value.
  The engine is panic-free on all inputs (fuzz-verified), so this is
  defense in depth only.

## Reference defects handled safely

Two memory-safety defects exist in the reference implementation's
regimes that have no defined behaviour; EncodeDetect defines safe
behaviour for them instead:

* A heap-buffer overflow in the reference's MBCS group tail handling
  (`nsUTF8Prober.cpp`, ~1024 code points boundary). EncodeDetect is
  memory-safe here by construction; inputs around the
  1023/1024/1025 boundary are exercised in the ABI differential
  battery and produce reference-identical results.
* The stale weighed-candidate list after reset (use-after-free,
  described above).

## Differential verification (how "behaviour compatible" is proven)

The same C driver, [`c-tests/differential_abi.c`](../c-tests/differential_abi.c),
is compiled twice — once against the reference oracle built at the
pinned revision, once against EncodeDetect's compatibility library —
and run with identical arguments. Outputs are compared byte-for-byte.

Each input runs through a battery of **~120 scenarios**: whole input;
fixed chunk sizes 1/2/3/7/13/64/1024; interleaved empty feeds; a
seeded pseudo-random schedule; two-chunk splits at every position of
the first 64 bytes (plus middle); language weighting before feeding
(4 schedules) and post-hoc re-weighing (4 more); reset/reuse;
double `data_end`; feed-after-end; weighted reset.

Latest verified run (Linux x86-64, reference `06029ec`, local +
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

* [`c-tests/test_td.c`](../c-tests/test_td.c) — 29,650 checks of the
  primary `textdetect_*` API using only `textdetect.h`: lifecycle,
  null safety, version, every detection family, candidate ordering,
  weighting, reset, multi-handle independence, repeated
  create/destroy, 10 MB input, 2,000-detection soak, and a 4-thread
  independent-handles test.
* [`c-tests/test_td.cpp`](../c-tests/test_td.cpp) — C++ compilation
  of the primary header, RAII ownership, `std::string` interop,
  exception coexistence.
* [`c-tests/test_abi.c`](../c-tests/test_abi.c) — 29,681 checks of
  the `uchardet_*` compatibility API using only `uchardet.h` (same
  coverage shape).
* [`c-tests/test_abi.cpp`](../c-tests/test_abi.cpp) — C++ compilation
  of the compatibility header (`extern "C"`, deprecation attributes).

## Threading

Distinct handles are fully independent and may be used from different
threads simultaneously (covered by the 4-thread consumer tests of both
APIs). A single handle must not be used concurrently from multiple
threads — the same implicit contract as upstream, which has no
synchronization.

## Symbol visibility and versioning

* Linux: GNU ld version scripts (anonymous, identical form to
  upstream's). `libtextdetect`: 31 symbols (12 `textdetect_*` +
  7 `textdetect2_*` + 12 `uchardet_*`), soname
  `libtextdetect.so.0`, real file `libtextdetect.so.0.0.1` with
  `.so.0`/`.so` symlinks in the install tree. `libuchardet`: exactly
  the 12 upstream symbols, soname `libuchardet.so.0`, real file
  `libuchardet.so.0.0.1`.
* **SONAME policy (decided with v2, roadmap §8.5)**: the SONAME
  stays `libtextdetect.so.0` while the exported surface stays
  purely additive — the v2 symbols are exactly that. Renumbering or
  changing an existing symbol's semantics would be the major bump
  to `.so.1`, gated by re-running the full differential suites.
  Consumers that must not observe additions pin their own view with
  a version script.
* macOS: `-exported_symbols_list` (upstream's mechanism);
  `install_name libtextdetect.0.dylib` / `libuchardet.0.dylib`.
* Windows: both DLLs export their symbols directly;
  import libraries install as `textdetect.lib` and `uchardet.lib`,
  static libraries as `textdetect_static.lib` and
  `uchardet_static.lib`.

Do not link upstream `libuchardet` and EncodeDetect's compatibility
library into the same binary — the symbols would collide.
`libtextdetect` and `libuchardet` from one EncodeDetect install may be
linked into the same process, though one of the two suffices (they
are the same engine).

Performance measurements live in
[`docs/benchmarks.md`](benchmarks.md).

## The `full-breadth` feature (0.5.0): a documented compat deviation

By default the compatibility pipeline stays bit-exact with the pinned
uchardet reference — this is the frozen contract the differential ABI
suite certifies. The Phase-4 first-party models (KOI8-U, mac-roman,
windows-874 and ISO-8859-14 single-byte models, plus eight new
Unicode language models) therefore ship **Modern-mode-only**:
`Detector::modern()` always runs them, while `Detector::new()` and
the `uchardet_*`/`textdetect_*` compat surfaces do not.

`encode-detect`'s optional `full-breadth` cargo feature opts a build
into running those models in the **compat pipeline as well**. A
`full-breadth` build knowingly departs from the pinned reference's
answer set: it can report `KOI8-U`, `MAC-ROMAN`, `WINDOWS-874` and
`ISO-8859-14` (and the new languages on UTF-8 input) where the
reference cannot. The upstream 122 single-byte probers keep their
exact order in front of the six new entries and the reference's 38
language models keep theirs in front of the eight new ones, so the
change is strictly additive on inputs the reference answers. The
differential ABI suite is run on default builds only.

The engine's zero-dependency invariant is unaffected: the feature
adds no dependency, and the model data compiles in every build
(activation in compat is the only thing gated).

## The Rust API at 1.0 — the stability audit (Phase 9)

The Phase 9 audit pinned the public Rust surface before the 1.0 tag.
Three commitments, each verifiable from the repository:

**MSRV: 1.88, held deliberately.** The engine uses let-chains
(1.88+); 1.85 does not compile them. The MSRV is `rust-version`- declared and
CI-covered by the toolchain that builds every push. Bumping it is a
documented, minor-version-only change.

**Feature flags are final for 1.x: two, no experimental gate.**
`std` (default) and `full-breadth` (opt-in compat deviation, see
above). Modern mode, hints, ABI v2 — everything ships in the default
build; nothing hides behind an `unstable` flag, and no flag exists
whose removal would be silently breaking.

**Every public item is documented and non-stringly-typed.** The
audit ran `-W missing_docs -W unreachable_pub` over the engine and
the bridge: zero missing docs. The public surface is:

| Item | Kind | Since |
| --- | --- | --- |
| `detect`, `detect_encoding` | free functions | 0.1 |
| `Detector` (+ `Default`, `Debug`, `Send`/`Sync`) | type | 0.1 |
| `Candidate { encoding, language, confidence, method }` | type | 0.2 (typed since 0.4) |
| `Encoding` (+ `name`, `canonical_name`, `id`/`from_id`, `family`, `labels`, `from_name`, `for_label`, `is_ascii_compatible`) | enum, 54 variants | 0.4 |
| `Family`, `Method`, `Mode` | enums | 0.4 |
| `Hints`, `Region`, `Utf8Policy`, `Iso2022JpPolicy` | config types | 0.6 |
| `DetectingReader`, `detect_reader` (`std` only) | io adapters | 0.2 |
| `VERSION`, `LANGUAGE_CODES` | constants | 0.1 / 0.4 |
| `calibrated_confidence` | method | 0.5 |

Additions stay additive (the same append-only rule as ABI v2: enum
variants extend, ids append, no renaming or renumbering). The 1.0
release also hardened the pure lookups with `#[must_use]` — a
lint-level, non-breaking change.

The behavioral contracts behind the API — determinism, chunk-schedule
behaviour, the finish/reuse lifecycle, the confidence envelope — are
fuzz-pinned by the Phase 9 campaign (`tools/fuzz/README.md`): every
claim above survived 200k+ cycles, and the six findings it raised
(all documentation over-claims, each verified bit-exact against the
pinned oracle before resolution) are recorded there.
