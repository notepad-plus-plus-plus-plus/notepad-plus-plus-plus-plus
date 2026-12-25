# Benchmarks

Method first, numbers second. Everything below is reproducible from
the committed harnesses:

- **Rust API**: `BENCH=1 cargo bench -p encode-detect --bench timings` —
  workloads are deterministic (real corpus text repeated to size,
  fixed-seed synthetic patterns), each measurement is the median of
  repeated runs on a warm detector.
- **Allocations**: `cargo run --release --manifest-path
  examples/alloc-bench/Cargo.toml` — a counting global allocator
  reports allocations per lifecycle stage.
- **C ABI vs upstream**: `c-tests/bench_abi.c` — the same driver is
  linked against upstream uchardet and EncodeDetect's compatibility
  library and run with identical inputs; `ci/abi-linux.sh` builds the
  upstream oracle at the pinned revision.

Numbers below were measured on the CI-runner-class Linux x86-64
machine that produced them; treat the ratios as the result and the
absolute values as machine-specific. The suite exists to catch
regressions and to attribute costs, not to win marketing tables.

## Cost structure (what actually takes time)

Attribution, from targeted probes (`create+feed+finish` at several
sizes):

- **ASCII-only input** never starts a prober: one word-wise scan of
  the buffer, ~0.7 µs for 8 KiB.
- **UTF-8 input** spends its time in the 39 language detectors of the
  UTF-8 path (~0.5–5 ns per detector × code point). Once a candidate
  passes the certainty threshold the detector stops: large UTF-8
  inputs cost a roughly fixed ~100–200 µs regardless of size after
  the first kilobyte.
- **Single-byte legacy input** runs 122 sequence-model probers per
  filtered byte — cache misses on 122 precedence matrices dominate.
  This is inherent to the algorithm; throughput is ~1–5 MB/s and
  matches the reference implementation (see below).
- **Detector setup** (lazy group init, 122 probers) is ~1.2 µs, once,
  on the first high byte.

This explains the corpus-versus-large-buffer gap: the corpus files
average ~460 bytes, so per-detection fixed costs dominate (1.0–1.3
MB/s wall clock), while large buffers amortize setup and hit the
early-exit shortcuts (multi-GB/s effective on UTF-8).

## Rust API throughput (1 MiB whole-buffer, MB/s)

| Workload | before optimization | after | change |
| --- | --- | --- | --- |
| ascii-prose | 848 | 13,594 | 16× |
| utf8-russian | 915 | 8,038 | 8.8× |
| utf8-cjk | 798 | 4,573 | 5.7× |
| euc-jp | 638 | 2,595 | 4.1× |
| iso-2022-jp | 1,132 | 27,126 | 24× |
| invalid-utf8 | 4.0 | 4.1 | — |
| koi8-r | 3.5 | 3.5 | — |
| windows-1252 | 1.0 | 1.2 | — |
| big5 / gb18030 / shift-jis / euc-kr | 2.6–3.5 | 2.9–3.4 | — |
| random-bytes / adversarial | 1.3 / 5.1 | 1.3 / 5.1 | — |

"before" is commit `57a78fe` (the same engine before the 2026-12
optimization pass); "after" is the current engine. The large gains
come from three changes, each verified bit-exact against the
reference oracle by the full differential suite:

1. Input classification skips dead work: once the input is in
   high-byte mode the per-byte classification loop is a no-op and is
   skipped entirely; in ASCII modes, runs of inert bytes are scanned
   eight bytes at a time (64-bit words). This is what lifts UTF-8,
   ASCII and ISO-2022 workloads (the escape encodings are 7-bit, so
   their whole buffer used to be walked byte-by-byte for nothing).
2. The language detectors skip the code-point binary search when the
   code point is outside the model's range (two comparisons instead
   of a ~8-step search; through any given language's detector, almost
   every code point of foreign-script text is out of range).
3. The single-byte group reuses its filter scratch buffer instead of
   allocating per fed chunk.

The unchanged rows are the single-byte- and multi-byte-dominated
workloads: their cost is the 122-prober scan and the state machines
themselves, which are already at parity with the reference
implementation (below) and are inherent to the algorithm.

## The Phase-6 survivor-scan pass (v0.7.0)

The roadmap's Phase-6 fast path, measured on the same harness
(1 MiB whole-buffer, medians on the same machine):

| Workload | v0.6.0 | v0.7.0 | change |
| --- | --- | --- | --- |
| windows-1252 (Latin single-byte) | 1.2 | 3.3–3.4 | **2.8×** |
| euc-kr (UHC corpus) | 2.8 | 4.8–5.4 | **1.85×** |
| shift-jis | 3.5 | 5.2–5.5 | **1.5×** |
| adversarial high-bits | 5.1 | 7.9 | **1.55×** |
| big5 | 2.9 | 3.8–3.9 | **1.3×** |
| koi8-r (Cyrillic single-byte) | 3.5 | 4.3–4.4 | **1.24×** |
| random-bytes | 1.4 | 1.8 | **1.29×** |
| gb18030 | 2.8 | 3.2–3.4 | **1.17×** |
| short corpus files (whole) | 2.8–3.3 | 3.2–4.3 | 1.14–1.3× |
| invalid-utf8 | 3.4 | 3.0–4.2 | 0.88–1.02× |
| short-utf8-russian | 17.7 | 17.1 | 0.96× |
| utf8 / ascii / iso-2022 fast paths | GB/s class | unchanged | — |

Two changes, each verified bit-exact against the reference oracle by
the full differential ABI suite (375,931 lines identical) and the
bake-off baseline check (compat answers identical, no accuracy
movement):

1. **Direct ASCII order tables** (the measured hot spot): the UTF-8
   prober feeds every code point — including each ASCII byte — through
   up to 46 language models, each doing a binary search; Latin
   text is overwhelmingly ASCII and every model's range covers the
   ASCII letters, so that search dominated the whole single-byte
   pipeline. Every model now carries a compile-time ASCII order table
   (`lang_detect::ascii_orders`, const-evaluated per model — an exact
   replication of the search, including its landing on duplicate
   codepoint keys such as the Turkish dotted-I pair; a pinned test
   walks all 46 models × 128 code points against the search). No
   construction-time cost, no layout change.
2. **The single-byte survivor scan**: the 122-model scan's loop
   invariants are hoisted and the byte orders look up four at a time so
   the table loads issue together ahead of the per-byte update chain;
   buffers below ~32 bytes (word-sized filtered segments,
   byte-at-a-time feeds) keep the plain per-byte loop.

Honest residuals: the two corrupted-UTF-8-adjacent workloads measure
0.88–0.96× — the wider scan loop dilutes branch-prediction on
irregular byte patterns, while the same loop wins 1.17–2.8× on every
single-byte family workload. Detector construction cost is unchanged
(47 ns create-only; the tables are compile-time data). The bake-off
latency table (`docs/accuracy.md` §2.4) re-measured at v0.7.0:
compat 172 µs vs uchardet 411 µs per 512 B file (2.4×) and 5.1 ms vs
13.9 ms per 64 KiB file (2.7×).

Phase-6 roadmap targets: the single-byte fast-path target (≥2× on the
archetypal Latin workload) is met at **2.8×** (Cyrillic 1.24× —
honestly short of 2×; the Cyrillic bytes exercise the full 122-model
survivor set, whose scan is already tight).

## The Phase-6 allocation-free finish (v0.8.0)

The remaining two Phase-6 rows — the allocation-free finish and the
`no_std`-ready internals — landed as the second instalment. The
changes (each verified bit-exact against the reference oracle by the
full differential ABI suite, 375,931 lines identical, and the
bake-off baseline check green):

1. **Fixed-capacity candidate storage** (`src/candbuf.rs`): the
   candidate lists — the engine's output buffer, the detector's
   reported store and its weighed view — moved from `Vec`s to
   lazily boxed 64-slot buffers. The capacity is the static
   model-table arithmetic (47 UTF-8 language detectors + 7 MBCS
   probers + the single-byte group's 8 modern entries + winner +
   shortcut), unit-tested against the sum and pinned against the
   observed corpus maxima (compat 37 / 43 with `full-breadth`,
   modern 51 — `tests/capacity.rs`).
2. **The fixed language-weight store** (`src/weights.rs`): the
   `HashMap<String, f32>` became a flat 49-slot store over the
   engine's static language-name table (46 model languages + the CJK
   names) — no `std::collections` dependency, the last `no_std`
   blocker in the core. Semantics preserved and pinned: unknown
   languages activate the weighed view but never match, exactly like
   the reference's unreachable hash entries.
3. **Allocation-free finish paths**: the Modern tie-break tables
   collect into fixed stack arrays instead of `Vec<&str>`s; the
   single-byte modern ranking selects its top 7 by insertion instead
   of a full `sort_by` (the driftsort scratch was the last per-cycle
   heap allocation); `enter_high_byte` resets and retains the escape
   prober instead of dropping it, so workload switches on a warm
   detector never reconstruct it.

Throughput is unchanged within noise (A/B on the same harness at the
same commit pair: utf8-russian 6 899 → 6 921 MB/s, ascii 13 597 →
13 543, euc-jp 4 322 → 4 233, the single-byte family 3.3–5.5 →
3.2–5.5): the finish path runs once per buffer, so removing its
allocations does not move whole-buffer throughput — the win is the
zero-allocation steady state itself and the bounded memory profile,
which streaming and server reuse patterns pay for directly.

### Large buffers

| Workload | Size | Throughput |
| --- | --- | --- |
| utf8-russian | 2 MiB | ~16 GB/s effective (early exit after ~1 KiB) |
| utf8-cjk | 8 MiB | ~11 MB/s |

The 8 MiB CJK number is the preserved reference quirk in the UTF-8
sub-segment feeding (the first 1024 bytes of each high-byte segment
are re-processed `ceil(len/1024)` times, and the language detectors
see every flushed code-point batch). Bit-exact compatibility pins
this behaviour; it is documented in
[`docs/compatibility.md`](compatibility.md) and is the same in the
reference implementation.

## Incremental feeding (1 MiB, MB/s)

| Mode | utf8-russian before | after | ascii before | after |
| --- | --- | --- | --- | --- |
| 64 KiB chunks | 3,709 | 7,483 | 849 | 13,432 |
| 4 KiB chunks | 5,133 | 7,785 | 833 | 12,916 |
| 64-byte chunks | 2,444 | 2,749 | 726 | 6,601 |
| 1-byte chunks | 330 | 329 | 335 | 245–262 |

One-byte-at-a-time feeding is the pathological pattern: per-call
overhead (a few ns of call, null and state handling) bounds it, and
its measurement is noisy on shared machines — a focused A/B probe on
the same machine measured the new engine at 262 MB/s versus 227 MB/s
for the previous one, while the harness medians vary by ±30% between
runs. Treat 1-byte-chunk numbers as "hundreds of MB/s", not as a
precise value.

## Allocations and memory

From the counting allocator (`examples/alloc-bench`, re-measured at
v0.8.0):

| Stage | Allocations |
| --- | --- |
| `Detector::new()` | 1 (196 B — the fixed language-weight store) |
| feed, steady state (any size) | 0 |
| feed 1 MiB UTF-8, first call (lazy prober init) | 10 |
| `finish()`, first detection | 4 (4.1 KB — the two candidate buffers, lazily boxed) |
| `finish()`, every later detection | **0** |
| `candidates()` / `n_candidates()` / `reset()` | 0 |
| switch workload on a warm detector (first time) | ≤7 (buffer growth to the new workload's size) |
| one-shot `detect()` over 1 MiB UTF-8, total | 16 |
| 1 MiB fed byte-at-a-time, total | 11 |
| 1 MiB fed in 64-byte chunks, total | 18 |

`size_of::<Detector>()` is 1,472 bytes; detector state is bounded and
input-independent. The v0.8.0 instalment (the fixed-capacity candidate
buffers over the static model-table bound, the fixed weight store, the
top-K selection replacing the sorting `Vec`s, and the retained
escape prober) makes the steady state **allocation-free end-to-end**:
after the first detection cycle primes the lazily boxed buffers, any
number of feed/finish/reset cycles on a warm detector allocate zero
times — pinned by the single-test counting-allocator suite
(`crates/encode-detect-ffi/tests/engine_alloc_free.rs`, one test per
binary so the global counter sees exactly the engine's allocations)
across eleven workloads in all four modes (compat, modern, hinted,
weighed). The one-shot `detect()` API pays for a fresh detector's
construction plus its result `Vec` by design.

## C ABI versus the reference implementation

Same driver, same inputs, same machine (corpus = 158 files,
~460 bytes average, so fixed costs dominate):

| Benchmark | upstream uchardet | EncodeDetect |
| --- | --- | --- |
| Corpus one-shot | 1.0 MB/s | 1.3 MB/s |
| Corpus byte-by-byte | 0.9 MB/s | 1.3 MB/s |
| Candidate enumeration | 18.8 ns/call | 14.9 ns/call |
| Create/feed/destroy cycle | 64 ns | 237 ns |

Interpretation: EncodeDetect is faster on corpus throughput and getter
calls, slower on detector creation (Rust object graph, 122-prober
group init). Both are sub-microsecond per cycle — negligible next to
any real detection. Whole-buffer large-input throughput comparison is
moot: the reference walks every byte (≈870 MB/s on 2 MB UTF-8) while
EncodeDetect's classification shortcut and early exits make the same
detection cost a fixed ~120 µs (see above).

## Binary size

Baseline recorded 2026-12 (rustc 1.100.1, `x86_64-unknown-linux-gnu`,
workspace release profile = thin LTO) so that the Phase 6/7 size work
(no_std, fixed-capacity state) has a fixed reference. Reproduce with
`cargo build --release --workspace`, then `strip` a copy of the `.so`.

| Artifact | Size (0.1.0) | Size (0.2.0, typed registry) | Notes |
| --- | --- | --- | --- |
| engine `encode-detect` rlib as built | 1,207,938 B | 1,398,428 B | link input; includes metadata, not shipped |
| engine in a minimal consumer binary | 277,360 B | 295,256 B | fat-LTO A/B probe (below); the footprint a Rust user pays |
| `libtextdetect.so` | 749,592 / 594,272 B | 801,864 / 612,216 B | unstripped / stripped; `.text` 279,990, `.rodata` 222,569 |
| `libuchardet.so` | 748,296 / 593,600 B | 800,552 / 611,528 B | same engine, 12 compat symbols instead |
| `libtextdetect.a` / `libuchardet.a` | 9,111,390 / 9,109,694 B | 9,227,664 / 9,225,966 B | static archives as produced; consumers link only what they reference |

The 0.2 column adds the typed encoding registry (~18 KiB linked: the
label table and per-value data). The engine-in-binary number comes
from an A/B pair of minimal `panic = "abort"`, fat-LTO,
`codegen-units = 1`, stripped binaries — one empty, one exercising
`detect()` plus the `Detector` `feed`/`finish`/`best` surface:
584,896 − 289,640 = 295,256 B (~288 KiB).

Attribution: `.rodata` (~222.5 KiB) is ~36% of the stripped `.so` and
is dominated by the model tables — largest read-only symbols
(`nm -S --size-sort`): `JOHAB_TO_EUCKR_ORDER` 22,344 B,
`EUCTW_CHAR_TO_FREQ_ORDER` 10,752 B, `JIS_CHAR_TO_FREQ_ORDER` 8,736 B,
`VIETNAMESE_LANG_MODEL` 8,836 B, `GB2312_CHAR_TO_FREQ_ORDER` 7,520 B,
`HINDI_LANG_MODEL` 6,889 B, `JP2_CHAR_CONTEXT` 6,889 B, plus the 120
single-byte sequence models. This is the deliberate breadth trade
recorded in the strategic roadmap; the unstripped `.so` also carries the
std backtrace machinery that a `panic = "abort"` consumer never pays
for.

### The Phase-7 `no_std` / WASM footprint (v0.9.0)

The `no_std` engine (`--no-default-features`, `core` + `alloc` only)
cross-compiled to `wasm32-unknown-unknown` (release, same rustc):

| Artifact | Size | Notes |
| --- | --- | --- |
| engine rlib, wasm32 `no_std` | 1,711,066 B | link input; metadata included, not shipped |
| `examples/wasm` module, `no_std` | 358,403 B | release, `opt-level = "s"`, `panic = "abort"` — the shipped WASM footprint, engine + wrapper + bump allocator included |

The WASM module is the honest embedded number: the whole detection
engine (compat + Modern, 122 models) at ~350 KiB, with no tooling
between the `.wasm` and the host runtime. On the host target the
`no_std` rlib measures 1,757,258 B against the `std` build's
1,778,068 B — the 20,810 B difference is the `io::Read` streaming
adapters' contribution at the rlib level; the detection core itself
is one implementation in both builds (identical object code for the
shared modules).

## Reading the numbers honestly

- Throughput figures for encodings that stop early (UTF-8, ISO-2022,
  EUC-JP) reflect the early exit: the detector is *done* and the rest
  of the buffer is skipped, by design (the reference does the same;
  EncodeDetect just skips sooner because its classification phase is
  cheaper).
- The single-byte corpus throughput (1–5 MB/s) is bounded by the
  122-model scan. Beating it meaningfully requires algorithmic
  changes (e.g. pre-filtering charsets by byte-set legality), which
  would change candidate confidences and are therefore out of scope
  while bit-exact compatibility is pinned. See the roadmap.
- All optimization changes were verified bit-exact against the
  pinned reference by the full differential suite (383,182 output
  lines, zero differences) before being recorded here.
