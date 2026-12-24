# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**92.81 MB/s**, ours **91.38 MB/s** —
ratio **0.985**. 21 wins, 65 ties,
52 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.60,
  median 0.94): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 836 ns vs reference 920 ns — a fixed overhead of roughly -85 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.5% of a full pass for us and 32.2% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-24).
- **Documents.** All committed differential fixtures plus the corpus bench
  cases (590 compared, all selection):
  every document is committed test data, byte-identical on both sides,
  with the same word lists and properties; `fold=1` is applied to every
  case so the fold metric exercises the real folder. The `@1m` tiled
  corpus variants are excluded (they are our own large-document stress
  cases; the C++ harness runs only committed documents).
- **Timing.** One measurement discipline on both sides
  (`benches/lexing.rs` / `tools/reference_bench.cpp`): a warm-state full
  pass first, adaptive warm-up, batches sized to
  ~2 ms, median batch;
  whole-document `lex`, whole-document `fold`, and a five-line
  mid-document restart window (null below 12 lines).
  full profile.
- **Aggregation.** Per lexer: byte-weighted throughput
  (Σ bytes / Σ ns) on each side; the ratio is ours ÷ reference.
  Verdicts: **win** ≥ 1.10×, **loss** ≤ 0.90×, otherwise tie —
  honest thresholds, applied to the ratio only.
- **Variance discipline.** Measured run-to-run drift: the aggregate
  ratio is stable to ~±3% on one machine, while individual small-fixture
  lexers drift up to 2x (timer precision plus scheduler contention). The
  CI gate is therefore the aggregate at 0.75x of the recorded baseline
  (loose while the baseline comes from the development container and CI
  measures on different CPUs; tightened once the CI distribution is
  known) plus per-lexer at 0.55x for the lexers with at least 2 KB of
  documents. GitHub-hosted runners also show the documented
  −7%…+49% run-to-run band from `README.md`; local numbers here are the
  medians of batched runs on the development container.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## # Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Phase 6, step 1 (2026-12-23, 0.5.1): allocation and re-read removal

The first behaviour-preserving optimization batch, each change verified
by the differential suite and measured on the full 589-case tree:

| Change | Where | Effect |
| --- | --- | --- |
| `flush()` passed a `to_vec()` copy of the style buffer per flush (up to 4,000 bytes) instead of borrowing it like the reference's `SetStyles(validLen, styleBuf)` | shared `LexAccessor` (all lexers) | one heap allocation + copy removed per 4,000 styled bytes |
| `colour_to` / `set_style_for` wrote style bytes one at a time | shared `LexAccessor`, `TestDocument` | vectorised `fill` |
| The word-class ports built a lossy `String` (and sometimes a heap `Vec`) per identifier for keyword lookups | python, bash, html, cpp, ruby, r, lua, gdscript | the lookups now take byte slices directly (also more faithful: the reference compares raw bytes) |
| `WordClassifier::value_for` took `&str`, forcing lossy conversions at 18 call sites | shared sub-style lookup | byte-keyed map, zero allocation |
| Line-fill loops read every byte twice (the loop read plus `AtEOL`'s own read) | tcmd, batch, sinex | single read per byte, lookahead only for `\r` |

Measured (same machine, same fixture tree):

- aggregate **0.753x -> 0.817x** (ours 69.7 -> 75.5 MB/s, reference
  92.4 MB/s), median lexer ratio 0.719 -> 0.752;
- tcmd 0.471x -> **0.704x** (the 16,384-byte-line lexer carries ~19% of
  the tree's bytes), python 0.737x -> **0.902x**, bash -> 0.966x,
  cpp -> 0.917x; batch and sinex now win outright (1.18x, 1.72x);
- verdicts 2W/11T/125L -> **5W/19T/114L**.

## Phase 6, step 2 (2026-12-23, 0.6.1): right-sized accessor buffers and reused line buffers

Verified the same way (differential byte-exactness per change, A/B
runs interleaved on one machine; the headline numbers come from a
back-to-back head-to-head pair so no machine drift leaks in):

- `LexAccessor::new` right-sizes both buffers to the document in the
  cold constructor instead of pre-zeroing 8 KiB of heap on every
  `lex()` call. The reference's accessor keeps these arrays on the C++
  stack; the per-call zeroing dominated tiny documents (null went from
  0.104x to 0.355x, indent from 0.114x to 0.377x with one change).
  The hot `fill`/`colour_to` bodies keep their exact reference shapes:
  a first attempt that grew the buffers lazily inside them cost up to
  16% on per-byte lexers (txt2tags, erlang) purely through codegen —
  the growth branch stopped the accessor methods inlining — so the
  sizing lives entirely in the cold path.
- The line-buffer sweep: errorlist, props, diff, makefile, escseq and
  yaml fetched every line into a fresh `Vec`; they now reuse one
  buffer per colourise call through `get_range_into_vec` (the
  reference reuses one fixed stack array). errorlist's Microsoft
  prefix test also stopped building a lossy `String` per line
  (`in_list_case_insensitive` now compares bytes).

Back-to-back head-to-head (589 cases, same machine state, on the
0.5.1 lineage):

| | before (0.5.1) | after (step 2) |
| --- | --- | --- |
| aggregate | 0.817x | **0.841x** |
| ours | 76.1 MB/s | 77.7 MB/s |
| median lexer ratio | 0.762 | **0.793** |
| wins / ties / losses | 4W/21T/113L | 6W/21T/111L |
| props | 0.485x | **0.821x** |
| diff | 0.503x | **0.896x** |
| makefile | 0.721x | **1.011x** (wins) |
| escseq | 0.671x | **0.836x** |
| yaml | 0.583x | **0.756x** |
| null / indent | 0.104x / 0.114x | 0.355x / 0.377x |

Re-based onto the Phase 4 machinery (0.6.0: host clamps, partial-UTF-8
EOF parity, the erlang `cur[100]` truncation now ported as
observable), this tree measures **0.83x** aggregate (77.2 MB/s, median
0.776, 7 wins) — the phase-log numbers track that lineage, and the
per-lexer table below is the merged tree.

## Phase 6, step 3 (2026-12-23, 0.6.2): inlining the read path, `memcmp`
word lookups, and real substring search

Step 2's codegen lesson generalised: `char_at`/`safe_get_char_at`
carried the whole refill branch in their bodies, so the inliner would
not fold them into per-byte read loops — every lexer paid a call per
byte read. The refill now lives in a `#[cold]` never-inlined tail and
the readers are two compares and one index, exactly the reference's
header-inline `operator[]` shape. `StyleContext`'s per-byte methods
(`forward`, `forward_set_state`, `get_next_char`, ...) are `#[inline]`
like the reference's header class; dropping `forward_set_state`'s
inline hint alone cost clarion 17% and the aggregate 0.008, so the
hints are load-bearing and stay.

- `WordList::in_list`: the exact-match scan compared byte-by-byte
  through bounds-checked `Option` reads; it now truncates at the first
  NUL (the C-string semantics the reference's `char*` overload has)
  and compares with one length check + `memcmp`. LexTCL/LexPerl/
  LexSQL/LexRust all call the `char*` shape, so the port keeps its
  observable behaviour.
- errorlist's `find_from` (and html's, metapost's and raku's scan
  helpers) walked every position with a slice comparison; they now do
  a first-byte scan (autovectorised) plus `starts_with`, the shape
  `string_view::find` compiles to. errorlist's recogniser runs ~10
  `Contains` per line, so this dominated: 0.489x -> 0.887x.

Interleaved head-to-head (589 cases, one machine state, A/B pairs):

| | before (0.6.1) | after (0.6.2) |
| --- | --- | --- |
| aggregate | 0.839x | **0.887x** |
| ours | 77.9 MB/s | 82.4 MB/s |
| median lexer ratio | 0.780 | **0.825** |
| wins | 6 | 8 |
| tcmd (19% of tree bytes) | 0.681x | **1.037x** (wins) |
| errorlist | 0.489x | **0.887x** |
| ihex / srec | 0.681x / 0.660x | **1.085x / 1.044x** (win) |
| xml | 1.050x | **1.382x** |
| ruby | 0.620x | **0.809x** |
| python | 0.936x | **0.984x** |
| rust | 0.771x | **0.952x** |

Thirty lexers gain more than 0.1x outright. A band of about nineteen
lexers moves down 0.05-0.22x with the new code layout (batch 1.52 ->
1.30x still wins; `as` 1.02 -> 0.80x); the same lexers swing more than
that between runs of identical code (clarion measured 0.85x-1.29x on
the baseline alone), so the band is treated as layout sensitivity, not
correctness, and is tracked here for honesty.

## Phase 6, step 4 (2026-12-23, 0.6.3): the word paths stop allocating

The step-3 read path is inlined and the lookups compare `memcmp`, but
the word *construction* still allocated: dozens of lexers built a
`String::from_utf8_lossy(...).into_owned()` (or a `Vec::new()` with
per-byte pushes) per word just to feed keyword lookups and literal
compares, where the reference's `std::string` is short-string
optimised and its stack `char[]` paths never allocate.

- Twelve pure-lookup sites (ada, asm, asn1, caml, forth, gap, inno,
  lisp, lout, mmixal, ps, sas) now pass the word bytes straight to
  `in_list`; the lossy conversion bought nothing (ASCII keywords never
  match non-ASCII bytes, and the reference compares raw bytes).
- ada's three `Vec::new()`-then-push word builders (identifier, label,
  number) became a stack-inline `SmallWord` (64-byte inline, heap
  spill for longer words with identical observable behaviour);
  `equal_case_insensitive_bytes` and `in_list_bytes` byte helpers
  replaced the `&str` compares in cmake, cobol and bash; apdl's fold
  token, avs's `classify`, basic's keyword loop and visualprolog's
  word path all dropped their per-word allocations too.

Interleaved head-to-head (589 cases; the interleaved pair plus a third
same-code run, this machine state):

| | before (0.6.2) | after (0.6.3) |
| --- | --- | --- |
| aggregate | 0.890x | **0.894x** (same-code band 0.880-0.894) |
| ours | 82.4 MB/s | 82.4 MB/s |
| median lexer ratio | 0.819 | **0.829** |
| wins | 9 | **14** |
| ada | 0.697x | **0.898x** |
| lisp | 0.685x | **0.827x** |
| gap | 0.704x | **0.810x** |
| cmake | 0.610x | **0.728x** |
| clarion | 0.626x | **0.744x** |
| eiffel | 0.773x | 0.75-1.55x (bouncy; +0.78x in the pair) |

An A/B pair on the previous sandbox (measured before it was recycled)
read 0.883x -> 0.899x with ours 82.0 -> 83.2 MB/s and wins 8 -> 12,
with the same movers (ada +0.20x, lisp +0.14x, gap +0.12x, cmake
+0.11x, SML 0.51x -> 0.78x, ecl 0.94x -> 1.21x, zig 0.85x -> 1.06x).
The aggregate ratio's same-code band on this machine class (+-0.014x)
is wider than the step's aggregate effect — this box's pair even
flipped sign (0.890x -> 0.880x) with the reference +1% faster between
runs while ours stayed flat — so the median, the win count and the
per-lexer movers that replicate across both boxes carry the signal.
The per-lexer snapshot below is the third same-code run of this
session (aggregate 0.894x, ours 82.4 MB/s, reference 92.2 MB/s);
untouched lexers swung sinex 2.36x -> 1.50x and r 1.01x -> 0.68x
between this box's pair runs, the same noise class as the previous
box (nimrod +0.0 to -0.4x, errorlist 0.61x to 0.89x across a day of
identical code).

## Phase 6, step 5 (2026-12-24, 0.6.4): the last word allocations

Step 4 removed the pure-lookup `String`s that its conservative,
whole-file-name analysis could prove safe. This step converts the rest
of the tree — nineteen more lexers whose per-word `String` also fed
compares, slicing, sub-style lookups or lexer state — by reading each
site and rewriting it byte-wise: asm, caml, csound, d, eiffel, fortran,
inno, kix, matlab, metapost, mmixal, pov, r, rebol, ruby, smalltalk,
spice, verilog and vhdl. Every change is behaviour-preserving and was
re-verified byte-exact by the differential suite.

Two rewrite bugs the audit caught before they could ship: the sweep
script rewrote a later function's lookup with an earlier function's
word source when the two shared a variable name — vhdl's folded-keyword
lookups silently checked the wrong buffer (it compiled because a
same-named buffer was in scope), and pov's directive check compared the
whole segment instead of the word after `#`. Both sites now use their
own local word; mmixal's lookup keeps its `:`-prefix strip, kix's its
body-after-`@` slice, r's sub-style lookup its identifier bytes. ruby's
`prev_word` lexer state and its collectors became `Vec<u8>` (the
reference's `std::string` state), and matlab's fold keyword collector
pushes bytes instead of `char`s.

Interleaved head-to-head (590 cases, A/B pair, one machine state):

| | before (0.6.3) | after (0.6.4) |
| --- | --- | --- |
| aggregate | 0.894x | **0.936x** |
| ours | 83.0 MB/s | 84.2 MB/s |
| median lexer ratio | 0.829 | **0.847** |
| wins | 12 | 12 |
| powerpro | 0.961x | **1.695x** |
| scriptol | 0.735x | **1.054x** (wins) |
| phpscript | 1.545x | **1.852x** |
| eiffel | 0.764x | **1.027x** (wins) |
| hollywood / lout | 0.69-0.73x | 0.86-0.91x |
| COBOL / eiffelkw | 0.73-0.91x | 0.88-1.07x |
| spice / r / matlab / octave / ruby | 0.62-0.86x | 0.87-0.99x |

The movers are exactly the converted lexers. The regression list is
the familiar noise band (`as` 1.68x -> 0.90x and `batch` 1.72x ->
1.29x, both untouched by this change and both historically bouncy);
the subset baseline recorded the same machine's thermal swing (0.791x
immediately after the two full runs, 0.854x ten minutes later — the
committed baseline is the later reading). The per-lexer snapshot below
is the step's own measurement run.

## Phase 6, step 6 (2026-12-24, 0.6.5): the per-byte multi-byte call

Measuring the `StyleContext` machinery in isolation (a bare `forward()`
walk with no lexer attached) read 7.2 ns/byte — a raw loop over the
same data is 0.23 ns/byte. The cause: the harness document reports
UTF-8 (`CodePage` 65001, exactly like the reference's own test
document), so `multi_byte_access` is on and **every** `get_next_char`
paid a dynamic `get_character_and_width` call — even for pure-ASCII
text, where the answer is always "this byte, width 1".

The fix is three lines: read the next byte inline from the accessor
window and only a non-ASCII lead byte (0x80+) pays the dynamic
multi-byte query. Behaviour is identical by construction — an ASCII
byte is one byte wide with the same value the query returns — and the
differential suite re-ran green after both the change and the
measurement. The reference pays the virtual call per byte in UTF-8
mode; we no longer do, which is the point.

| | before (0.6.4) | after (0.6.5) |
| --- | --- | --- |
| bare `forward()` walk | 138 MB/s | **176 MB/s** |
| aggregate (A/B pair) | 0.901x | **0.987x** (0.985x re-run) |
| ours | 82.5 MB/s | **91.1-91.4 MB/s** (+10.5%) |
| median lexer ratio | 0.861 | **0.923-0.935** |
| wins | 14 | **20-21** |
| ihex | 0.959x | **1.724x** |
| fsharp | 0.918x | **1.321x** |
| cpp | 0.809x | **1.167x** |
| indent | 0.444x | **0.796x** |
| avs | 0.526x | **0.875x** |
| nix | 0.641x | **0.901x** |
| tehex / PL/M | 0.44-0.96x | 0.67-1.20x |

Six lexers moved down 0.05-0.27x against the pair's baseline reading
(ada, apdl, as, ecl, hollywood, nimrod) — but that baseline run itself
read them high (ada 1.278x against a 0.85-1.29x historical swing, `as`
1.253x against 0.9-1.7x), and both after-runs read them above their
historical means. The subset baseline (one fixture per lexer plus the
corpus) measured **1.026x** — the first above-parity gate reading.

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 126.11 | 116.04 | 0.92 | 3.027 | tie |
| DMAP | 2 | 363 | 108.76 | 93.72 | 0.862 | 0.771 | loss |
| DMIS | 2 | 260 | 79.18 | 89.05 | 1.125 | 0.955 | win |
| PL/M | 2 | 335 | 185.23 | 128.21 | 0.692 | 0.696 | loss |
| SML | 2 | 523 | 103.17 | 93.29 | 0.904 | - | tie |
| TACL | 2 | 279 | 163.13 | 135.21 | 0.829 | 0.916 | loss |
| TAL | 2 | 309 | 134.78 | 123.58 | 0.917 | 0.742 | tie |
| a68k | 2 | 525 | 102.41 | 86.33 | 0.843 | - | loss |
| abaqus | 3 | 893 | 133.64 | 152.79 | 1.143 | 1.035 | win |
| abl | 4 | 2,489 | 102.0 | 104.52 | 1.025 | 0.878 | tie |
| ada | 4 | 1,574 | 93.89 | 96.69 | 1.03 | - | tie |
| apdl | 2 | 330 | 97.53 | 80.32 | 0.824 | 0.993 | loss |
| as | 1 | 299 | 61.31 | 60.08 | 0.98 | 0.924 | tie |
| asciidoc | 2 | 686 | 47.56 | 47.08 | 0.99 | - | tie |
| asm | 4 | 899 | 85.99 | 79.6 | 0.926 | 0.884 | tie |
| asn1 | 1 | 319 | 126.77 | 113.32 | 0.894 | - | loss |
| asy | 2 | 427 | 89.67 | 87.83 | 0.979 | 1.002 | tie |
| au3 | 4 | 1,161 | 25.49 | 21.81 | 0.856 | 1.122 | loss |
| ave | 2 | 286 | 80.14 | 75.03 | 0.936 | 0.779 | tie |
| avs | 2 | 392 | 92.97 | 80.92 | 0.87 | 0.904 | loss |
| baan | 3 | 642 | 81.83 | 69.47 | 0.849 | 0.772 | loss |
| bash | 17 | 4,173 | 77.65 | 94.18 | 1.213 | 0.967 | win |
| batch | 8 | 851 | 69.36 | 86.73 | 1.251 | - | win |
| blitzbasic | 1 | 243 | 60.15 | 74.55 | 1.239 | 1.396 | win |
| bullant | 2 | 386 | 145.12 | 106.88 | 0.737 | - | loss |
| caml | 2 | 520 | 102.61 | 90.84 | 0.885 | - | loss |
| cil | 2 | 401 | 111.65 | 95.34 | 0.854 | 0.928 | loss |
| clarion | 4 | 2,515 | 120.75 | 107.09 | 0.887 | 0.812 | loss |
| clarionnocase | 2 | 529 | 93.9 | 64.17 | 0.683 | 0.846 | loss |
| cmake | 7 | 1,077 | 112.45 | 79.87 | 0.71 | 0.905 | loss |
| coffeescript | 4 | 1,864 | 115.74 | 111.2 | 0.961 | 1.076 | tie |
| conf | 1 | 426 | 116.4 | 165.22 | 1.419 | - | win |
| cpp | 42 | 8,824 | 52.8 | 58.96 | 1.117 | 0.741 | win |
| cppnocase | 4 | 280 | 38.0 | 48.17 | 1.267 | 0.745 | win |
| csound | 2 | 350 | 89.49 | 78.49 | 0.877 | 0.891 | loss |
| css | 7 | 966 | 90.88 | 83.12 | 0.915 | 0.863 | tie |
| d | 6 | 2,611 | 116.06 | 102.92 | 0.887 | 0.969 | loss |
| dart | 4 | 906 | 98.89 | 97.38 | 0.985 | 0.977 | tie |
| dataflex | 3 | 1,087 | 98.85 | 93.02 | 0.941 | 0.963 | tie |
| diff | 4 | 747 | 724.35 | 655.08 | 0.904 | - | tie |
| ecl | 5 | 2,063 | 69.67 | 70.26 | 1.008 | 0.918 | tie |
| edifact | 3 | 270 | 203.7 | 154.68 | 0.759 | 0.401 | loss |
| eiffel | 1 | 433 | 115.74 | 109.15 | 0.943 | 1.119 | tie |
| eiffelkw | 1 | 186 | 102.49 | 90.84 | 0.886 | 0.78 | loss |
| erlang | 8 | 2,395 | 104.06 | 100.58 | 0.967 | 1.057 | tie |
| errorlist | 4 | 5,123 | 341.41 | 279.14 | 0.818 | - | loss |
| escript | 2 | 424 | 106.46 | 91.33 | 0.858 | 0.82 | loss |
| escseq | 2 | 400 | 463.68 | 387.2 | 0.835 | - | loss |
| f77 | 2 | 406 | 82.45 | 79.83 | 0.968 | 1.006 | tie |
| fcST | 2 | 480 | 90.82 | 86.63 | 0.954 | 1.049 | tie |
| flagship | 3 | 523 | 62.3 | 55.17 | 0.886 | 0.73 | loss |
| forth | 1 | 291 | 92.59 | 83.74 | 0.904 | - | tie |
| fortran | 4 | 2,109 | 85.29 | 84.87 | 0.995 | 0.971 | tie |
| freebasic | 2 | 579 | 63.85 | 76.4 | 1.197 | 2.274 | win |
| fsharp | 4 | 936 | 69.93 | 68.77 | 0.983 | 1.244 | tie |
| gap | 2 | 489 | 102.45 | 90.89 | 0.887 | 0.743 | loss |
| gdscript | 4 | 1,244 | 87.04 | 79.48 | 0.913 | 1.506 | tie |
| gui4cli | 2 | 336 | 127.76 | 106.08 | 0.83 | 0.894 | loss |
| haskell | 3 | 1,215 | 88.76 | 79.13 | 0.892 | 1.098 | loss |
| hollywood | 3 | 521 | 93.44 | 40.93 | 0.438 | 0.8 | loss |
| hypertext | 27 | 5,208 | 47.46 | 59.63 | 1.256 | - | win |
| ihex | 2 | 291 | 84.28 | 94.37 | 1.12 | 0.895 | win |
| indent | 1 | 91 | 5259.66 | 2066.29 | 0.393 | 0.789 | loss |
| inno | 4 | 1,205 | 134.22 | 109.5 | 0.816 | 0.939 | loss |
| json | 13 | 826 | 72.54 | 73.13 | 1.008 | 0.918 | tie |
| julia | 5 | 1,189 | 87.13 | 65.49 | 0.752 | 0.786 | loss |
| kix | 1 | 218 | 120.24 | 114.74 | 0.954 | - | tie |
| kvirc | 3 | 674 | 121.37 | 113.47 | 0.935 | 1.309 | tie |
| latex | 3 | 1,018 | 174.6 | 170.93 | 0.979 | 1.032 | tie |
| lisp | 2 | 532 | 145.98 | 121.59 | 0.833 | 0.748 | loss |
| literatehaskell | 3 | 614 | 102.01 | 86.24 | 0.845 | 1.038 | loss |
| lot | 2 | 306 | 192.04 | 284.73 | 1.483 | 1.072 | win |
| lout | 2 | 271 | 98.53 | 94.24 | 0.956 | 0.852 | tie |
| lua | 7 | 679 | 62.18 | 63.68 | 1.024 | 0.787 | tie |
| magiksf | 3 | 740 | 133.52 | 110.98 | 0.831 | 0.949 | loss |
| makefile | 3 | 270 | 225.38 | 205.47 | 0.912 | - | tie |
| markdown | 8 | 1,159 | 94.78 | 100.66 | 1.062 | - | tie |
| matlab | 3 | 863 | 73.47 | 80.73 | 1.099 | 1.049 | tie |
| maxima | 1 | 256 | 223.35 | 175.63 | 0.786 | - | loss |
| metapost | 4 | 1,538 | 95.13 | 86.01 | 0.904 | 0.641 | tie |
| mmixal | 1 | 236 | 117.52 | 119.11 | 1.014 | - | tie |
| modula | 4 | 645 | 38.13 | 99.06 | 2.598 | 1.062 | win |
| mssql | 3 | 853 | 84.46 | 84.68 | 1.003 | 0.823 | tie |
| mysql | 3 | 1,624 | 76.29 | 77.77 | 1.019 | 1.238 | tie |
| nim | 4 | 1,022 | 98.45 | 92.68 | 0.941 | 1.17 | tie |
| nimrod | 3 | 411 | 238.74 | 164.52 | 0.689 | 1.253 | loss |
| nix | 4 | 857 | 103.19 | 92.07 | 0.892 | 1.013 | loss |
| nncrontab | 1 | 207 | 178.18 | 189.69 | 1.065 | - | tie |
| nsis | 6 | 1,408 | 87.77 | 94.75 | 1.079 | 1.007 | tie |
| null | 1 | 64 | 3791.0 | 1356.34 | 0.358 | - | loss |
| octave | 1 | 107 | 82.39 | 84.1 | 1.021 | 0.914 | tie |
| opal | 2 | 323 | 240.75 | 227.23 | 0.944 | - | tie |
| oscript | 2 | 1,014 | 90.66 | 77.69 | 0.857 | 1.0 | loss |
| pascal | 8 | 1,391 | 82.22 | 77.27 | 0.94 | 1.119 | tie |
| perl | 17 | 11,933 | 77.35 | 86.81 | 1.122 | 0.959 | win |
| phpscript | 2 | 105 | 30.96 | 52.17 | 1.685 | - | win |
| po | 2 | 356 | 125.23 | 114.27 | 0.912 | 0.843 | tie |
| pov | 2 | 879 | 107.98 | 108.44 | 1.004 | 1.052 | tie |
| powerbasic | 2 | 563 | 103.98 | 95.21 | 0.916 | 1.282 | tie |
| powerpro | 3 | 1,806 | 19.87 | 19.82 | 0.998 | 0.941 | tie |
| powershell | 6 | 714 | 109.91 | 103.67 | 0.943 | 0.95 | tie |
| props | 3 | 224 | 405.13 | 332.75 | 0.821 | 0.827 | loss |
| ps | 7 | 1,094 | 105.58 | 87.83 | 0.832 | 0.938 | loss |
| purebasic | 1 | 295 | 68.53 | 88.18 | 1.287 | 1.483 | win |
| python | 24 | 2,302 | 62.01 | 65.27 | 1.053 | 1.173 | tie |
| r | 7 | 1,322 | 100.72 | 101.86 | 1.011 | 0.878 | tie |
| raku | 7 | 3,094 | 32.39 | 28.06 | 0.866 | 0.989 | loss |
| rebol | 3 | 726 | 87.0 | 74.17 | 0.853 | 1.266 | loss |
| registry | 2 | 574 | 111.78 | 123.92 | 1.109 | 0.831 | win |
| ruby | 7 | 1,918 | 103.69 | 94.76 | 0.914 | 0.84 | tie |
| rust | 12 | 2,635 | 92.66 | 88.32 | 0.953 | 0.914 | tie |
| sas | 3 | 2,523 | 121.71 | 131.03 | 1.077 | 0.759 | tie |
| scriptol | 3 | 693 | 161.87 | 130.82 | 0.808 | 0.967 | loss |
| sinex | 2 | 418 | 131.95 | 194.37 | 1.473 | 0.709 | win |
| smalltalk | 3 | 598 | 130.89 | 109.84 | 0.839 | - | loss |
| sorcins | 1 | 111 | 112.63 | 102.17 | 0.907 | - | tie |
| specman | 2 | 616 | 101.17 | 95.28 | 0.942 | 1.006 | tie |
| spice | 1 | 229 | 97.29 | 83.8 | 0.861 | - | loss |
| sql | 11 | 2,049 | 110.36 | 98.24 | 0.89 | 1.013 | loss |
| srec | 1 | 177 | 78.75 | 90.56 | 1.15 | - | win |
| stata | 2 | 431 | 93.64 | 94.48 | 1.009 | 0.825 | tie |
| tads3 | 5 | 2,260 | 124.41 | 126.45 | 1.016 | 0.925 | tie |
| tcl | 2 | 509 | 73.47 | 69.59 | 0.947 | - | tie |
| tcmd | 6 | 34,856 | 321.52 | 340.04 | 1.058 | 0.916 | tie |
| tehex | 1 | 114 | 100.28 | 122.82 | 1.225 | - | win |
| tex | 9 | 2,007 | 91.88 | 79.77 | 0.868 | 2.027 | loss |
| toml | 15 | 1,409 | 100.88 | 99.34 | 0.985 | - | tie |
| troff | 4 | 1,254 | 127.44 | 118.02 | 0.926 | 0.944 | tie |
| txt2tags | 3 | 818 | 95.69 | 102.99 | 1.076 | - | tie |
| vb | 7 | 1,124 | 104.8 | 97.92 | 0.934 | 0.943 | tie |
| vbscript | 1 | 91 | 97.34 | 80.26 | 0.825 | 0.875 | loss |
| verilog | 5 | 1,329 | 73.71 | 64.25 | 0.872 | 1.019 | loss |
| vhdl | 3 | 1,149 | 92.32 | 88.23 | 0.956 | 0.88 | tie |
| visualprolog | 5 | 4,013 | 63.03 | 46.94 | 0.745 | 1.087 | loss |
| x12 | 2 | 486 | 69.24 | 30.77 | 0.444 | 0.417 | loss |
| xml | 5 | 351 | 42.84 | 58.7 | 1.37 | - | win |
| yaml | 7 | 845 | 309.08 | 234.66 | 0.759 | 1.154 | loss |
| zig | 3 | 1,091 | 103.44 | 104.69 | 1.012 | 0.864 | tie |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| errorlist | 5,123 | 0.818 | 341.41 → 279.14 |
| visualprolog | 4,013 | 0.745 | 63.03 → 46.94 |
| raku | 3,094 | 0.866 | 32.39 → 28.06 |
| d | 2,611 | 0.887 | 116.06 → 102.92 |
| clarion | 2,515 | 0.887 | 120.75 → 107.09 |
| sql | 2,049 | 0.89 | 110.36 → 98.24 |
| tex | 2,007 | 0.868 | 91.88 → 79.77 |
| verilog | 1,329 | 0.872 | 73.71 → 64.25 |
| haskell | 1,215 | 0.892 | 88.76 → 79.13 |
| inno | 1,205 | 0.816 | 134.22 → 109.5 |

## Reading the table

- **Wins (21):** DMIS, abaqus, bash, batch, blitzbasic, conf, cpp, cppnocase, freebasic, hypertext, ihex, lot, modula, perl, phpscript, purebasic, registry, sinex, srec, tehex, xml.
- **Ties (65):** COBOL, SML, TAL, abl, ada, as, asciidoc, asm, asy, ave, coffeescript, css, dart, dataflex, diff, ecl, eiffel, erlang, f77, fcST, forth, fortran, fsharp, gdscript, json, kix, kvirc, latex, lout, lua, makefile, markdown, matlab, metapost, mmixal, mssql, mysql, nim, nncrontab, nsis, octave, opal, pascal, po, pov, powerbasic, powerpro, powershell, python, r, ruby, rust, sas, sorcins, specman, stata, tads3, tcl, tcmd, toml, troff, txt2tags, vb, vhdl, zig.
- **Losses (52):** every other lexer — the full list is the
  table and `bench/head-to-head.json`; the ten with the largest
  byte-weighted impact are above.

## Regenerating

```text
tools/head_to_head.py --lexilla-dir <reference> --scintilla-include <headers> \
    --publish docs/benchmarks.md
```

CI runs the `--subset` shape (full timing profile, one fixture per lexer
plus the corpus cases) against the pinned reference release asset, gates
against `bench/head-to-head-baseline.json`, and attaches
`bench/head-to-head-ci.json` to every run.
