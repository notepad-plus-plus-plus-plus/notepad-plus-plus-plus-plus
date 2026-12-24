# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**92.16 MB/s**, ours **82.4 MB/s** —
ratio **0.894**. 14 wins, 29 ties,
95 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.19,
  median 0.83): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 896 ns vs reference 911 ns — a fixed overhead of roughly -15 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.6% of a full pass for us and 31.1% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 123.42 | 116.32 | 0.942 | 3.026 | tie |
| DMAP | 2 | 363 | 108.32 | 83.09 | 0.767 | 0.912 | loss |
| DMIS | 2 | 260 | 74.61 | 83.27 | 1.116 | 0.994 | win |
| PL/M | 2 | 335 | 173.96 | 129.6 | 0.745 | 0.728 | loss |
| SML | 2 | 523 | 92.27 | 82.43 | 0.893 | - | loss |
| TACL | 2 | 279 | 162.37 | 136.3 | 0.839 | 0.921 | loss |
| TAL | 2 | 309 | 130.14 | 119.72 | 0.92 | 0.763 | tie |
| a68k | 2 | 525 | 95.52 | 78.95 | 0.827 | - | loss |
| abaqus | 3 | 893 | 132.68 | 125.46 | 0.946 | 1.052 | tie |
| abl | 4 | 2,489 | 82.01 | 83.95 | 1.024 | 1.064 | tie |
| ada | 4 | 1,574 | 93.72 | 86.22 | 0.92 | - | tie |
| apdl | 2 | 330 | 95.95 | 71.13 | 0.741 | 1.08 | loss |
| as | 1 | 299 | 60.88 | 50.97 | 0.837 | 0.916 | loss |
| asciidoc | 2 | 686 | 46.55 | 42.76 | 0.919 | - | tie |
| asm | 4 | 899 | 85.21 | 63.43 | 0.744 | 0.92 | loss |
| asn1 | 1 | 319 | 126.63 | 105.27 | 0.831 | - | loss |
| asy | 2 | 427 | 87.93 | 79.39 | 0.903 | 1.005 | tie |
| au3 | 4 | 1,161 | 25.43 | 21.48 | 0.845 | 1.137 | loss |
| ave | 2 | 286 | 79.14 | 69.41 | 0.877 | 0.782 | loss |
| avs | 2 | 392 | 92.1 | 77.37 | 0.84 | 0.938 | loss |
| baan | 3 | 642 | 80.43 | 60.35 | 0.75 | 0.812 | loss |
| bash | 17 | 4,173 | 72.0 | 78.5 | 1.09 | 1.031 | tie |
| batch | 8 | 851 | 67.95 | 95.6 | 1.407 | - | win |
| blitzbasic | 1 | 243 | 60.3 | 67.71 | 1.123 | 1.494 | win |
| bullant | 2 | 386 | 143.03 | 112.55 | 0.787 | - | loss |
| caml | 2 | 520 | 102.9 | 80.82 | 0.785 | - | loss |
| cil | 2 | 401 | 113.16 | 83.35 | 0.737 | 0.937 | loss |
| clarion | 4 | 2,515 | 119.73 | 89.13 | 0.744 | 0.85 | loss |
| clarionnocase | 2 | 529 | 93.37 | 64.26 | 0.688 | 0.884 | loss |
| cmake | 7 | 1,077 | 112.05 | 81.54 | 0.728 | 0.921 | loss |
| coffeescript | 4 | 1,864 | 113.52 | 92.67 | 0.816 | 0.981 | loss |
| conf | 1 | 426 | 101.67 | 168.99 | 1.662 | - | win |
| cpp | 42 | 8,824 | 53.29 | 51.17 | 0.96 | 0.705 | tie |
| cppnocase | 4 | 280 | 36.86 | 43.44 | 1.178 | 0.784 | win |
| csound | 2 | 350 | 89.0 | 64.93 | 0.73 | 0.821 | loss |
| css | 7 | 966 | 88.4 | 73.08 | 0.827 | 0.852 | loss |
| d | 6 | 2,611 | 116.62 | 83.3 | 0.714 | 0.995 | loss |
| dart | 4 | 906 | 100.54 | 79.56 | 0.791 | 1.046 | loss |
| dataflex | 3 | 1,087 | 99.88 | 84.94 | 0.85 | 0.99 | loss |
| diff | 4 | 747 | 728.94 | 526.57 | 0.722 | - | loss |
| ecl | 5 | 2,063 | 70.03 | 60.82 | 0.868 | 0.951 | loss |
| edifact | 3 | 270 | 203.84 | 158.86 | 0.779 | 0.404 | loss |
| eiffel | 1 | 433 | 115.12 | 86.4 | 0.751 | 1.133 | loss |
| eiffelkw | 1 | 186 | 97.02 | 75.05 | 0.774 | 0.974 | loss |
| erlang | 8 | 2,395 | 108.24 | 87.61 | 0.809 | 0.922 | loss |
| errorlist | 4 | 5,123 | 335.59 | 274.1 | 0.817 | - | loss |
| escript | 2 | 424 | 104.2 | 80.3 | 0.771 | 0.817 | loss |
| escseq | 2 | 400 | 463.62 | 416.45 | 0.898 | - | loss |
| f77 | 2 | 406 | 82.65 | 66.52 | 0.805 | 0.974 | loss |
| fcST | 2 | 480 | 90.91 | 78.41 | 0.863 | 1.019 | loss |
| flagship | 3 | 523 | 63.18 | 52.57 | 0.832 | 0.722 | loss |
| forth | 1 | 291 | 96.45 | 79.91 | 0.829 | - | loss |
| fortran | 4 | 2,109 | 85.72 | 64.84 | 0.756 | 1.085 | loss |
| freebasic | 2 | 579 | 60.19 | 71.32 | 1.185 | 2.21 | win |
| fsharp | 4 | 936 | 70.22 | 51.27 | 0.73 | 1.033 | loss |
| gap | 2 | 489 | 98.93 | 80.12 | 0.81 | 0.716 | loss |
| gdscript | 4 | 1,244 | 91.86 | 71.49 | 0.778 | 1.156 | loss |
| gui4cli | 2 | 336 | 125.52 | 99.85 | 0.796 | 0.884 | loss |
| haskell | 3 | 1,215 | 85.06 | 69.64 | 0.819 | 1.09 | loss |
| hollywood | 3 | 521 | 94.96 | 86.3 | 0.909 | 1.109 | tie |
| hypertext | 27 | 5,208 | 47.69 | 59.25 | 1.242 | - | win |
| ihex | 2 | 291 | 84.56 | 82.06 | 0.97 | 0.957 | tie |
| indent | 1 | 91 | 5424.02 | 2037.19 | 0.376 | 0.785 | loss |
| inno | 4 | 1,205 | 102.95 | 91.68 | 0.89 | 1.025 | loss |
| json | 13 | 826 | 80.68 | 56.99 | 0.706 | 0.86 | loss |
| julia | 5 | 1,189 | 87.22 | 71.84 | 0.824 | 0.901 | loss |
| kix | 1 | 218 | 120.48 | 92.78 | 0.77 | - | loss |
| kvirc | 3 | 674 | 121.03 | 102.6 | 0.848 | 1.371 | loss |
| latex | 3 | 1,018 | 177.33 | 170.06 | 0.959 | 0.988 | tie |
| lisp | 2 | 532 | 145.67 | 120.44 | 0.827 | 0.739 | loss |
| literatehaskell | 3 | 614 | 102.43 | 75.67 | 0.739 | 1.021 | loss |
| lot | 2 | 306 | 188.6 | 281.77 | 1.494 | 1.084 | win |
| lout | 2 | 271 | 95.33 | 67.3 | 0.706 | 0.839 | loss |
| lua | 7 | 679 | 62.27 | 57.56 | 0.924 | 0.792 | tie |
| magiksf | 3 | 740 | 133.4 | 106.45 | 0.798 | 1.01 | loss |
| makefile | 3 | 270 | 224.9 | 215.75 | 0.959 | - | tie |
| markdown | 8 | 1,159 | 94.99 | 84.61 | 0.891 | - | loss |
| matlab | 3 | 863 | 72.96 | 60.9 | 0.835 | 1.019 | loss |
| maxima | 1 | 256 | 222.84 | 177.34 | 0.796 | - | loss |
| metapost | 4 | 1,538 | 94.06 | 53.6 | 0.57 | 0.737 | loss |
| mmixal | 1 | 236 | 87.54 | 98.99 | 1.131 | - | win |
| modula | 4 | 645 | 38.22 | 83.86 | 2.194 | 0.94 | win |
| mssql | 3 | 853 | 85.0 | 79.78 | 0.939 | 0.83 | tie |
| mysql | 3 | 1,624 | 78.18 | 70.84 | 0.906 | 1.249 | tie |
| nim | 4 | 1,022 | 99.85 | 80.07 | 0.802 | 1.138 | loss |
| nimrod | 3 | 411 | 238.64 | 162.84 | 0.682 | 1.109 | loss |
| nix | 4 | 857 | 102.93 | 83.3 | 0.809 | 1.105 | loss |
| nncrontab | 1 | 207 | 178.18 | 182.75 | 1.026 | - | tie |
| nsis | 6 | 1,408 | 88.11 | 91.34 | 1.037 | 0.983 | tie |
| null | 1 | 64 | 3767.6 | 1353.33 | 0.359 | - | loss |
| octave | 1 | 107 | 81.82 | 61.64 | 0.753 | 0.878 | loss |
| opal | 2 | 323 | 238.77 | 225.72 | 0.945 | - | tie |
| oscript | 2 | 1,014 | 89.87 | 71.6 | 0.797 | 1.021 | loss |
| pascal | 8 | 1,391 | 83.48 | 74.1 | 0.888 | 1.224 | loss |
| perl | 17 | 11,933 | 77.69 | 75.67 | 0.974 | 1.137 | tie |
| phpscript | 2 | 105 | 31.25 | 51.54 | 1.649 | - | win |
| po | 2 | 356 | 125.74 | 102.0 | 0.811 | 0.904 | loss |
| pov | 2 | 879 | 108.17 | 89.32 | 0.826 | 1.065 | loss |
| powerbasic | 2 | 563 | 104.14 | 84.43 | 0.811 | 1.218 | loss |
| powerpro | 3 | 1,806 | 19.89 | 18.42 | 0.926 | 0.95 | tie |
| powershell | 6 | 714 | 110.28 | 90.5 | 0.821 | 0.988 | loss |
| props | 3 | 224 | 412.48 | 331.87 | 0.805 | 0.906 | loss |
| ps | 7 | 1,094 | 105.87 | 78.74 | 0.744 | 0.99 | loss |
| purebasic | 1 | 295 | 70.39 | 84.05 | 1.194 | 1.491 | win |
| python | 24 | 2,302 | 62.62 | 60.06 | 0.959 | 1.113 | tie |
| r | 7 | 1,322 | 101.43 | 76.34 | 0.753 | 0.896 | loss |
| raku | 7 | 3,094 | 32.54 | 27.56 | 0.847 | 0.956 | loss |
| rebol | 3 | 726 | 86.99 | 66.87 | 0.769 | 1.225 | loss |
| registry | 2 | 574 | 111.49 | 102.85 | 0.923 | 1.032 | tie |
| ruby | 7 | 1,918 | 103.92 | 86.84 | 0.836 | 1.036 | loss |
| rust | 12 | 2,635 | 92.87 | 88.53 | 0.953 | 0.854 | tie |
| sas | 3 | 2,523 | 122.87 | 105.03 | 0.855 | 0.775 | loss |
| scriptol | 3 | 693 | 164.32 | 129.57 | 0.788 | 1.007 | loss |
| sinex | 2 | 418 | 111.79 | 200.91 | 1.797 | 0.773 | win |
| smalltalk | 3 | 598 | 123.4 | 91.6 | 0.742 | - | loss |
| sorcins | 1 | 111 | 111.36 | 92.17 | 0.828 | - | loss |
| specman | 2 | 616 | 99.37 | 81.95 | 0.825 | 1.042 | loss |
| spice | 1 | 229 | 94.96 | 61.09 | 0.643 | - | loss |
| sql | 11 | 2,049 | 108.19 | 89.83 | 0.83 | 1.083 | loss |
| srec | 1 | 177 | 78.64 | 82.27 | 1.046 | - | tie |
| stata | 2 | 431 | 97.19 | 82.54 | 0.849 | 0.86 | loss |
| tads3 | 5 | 2,260 | 123.31 | 108.35 | 0.879 | 0.959 | loss |
| tcl | 2 | 509 | 72.59 | 63.43 | 0.874 | - | loss |
| tcmd | 6 | 34,856 | 325.11 | 339.19 | 1.043 | 0.799 | tie |
| tehex | 1 | 114 | 96.57 | 99.87 | 1.034 | - | tie |
| tex | 9 | 2,007 | 90.61 | 68.07 | 0.751 | 2.259 | loss |
| toml | 15 | 1,409 | 105.32 | 84.35 | 0.801 | - | loss |
| troff | 4 | 1,254 | 125.54 | 117.73 | 0.938 | 0.976 | tie |
| txt2tags | 3 | 818 | 95.86 | 86.59 | 0.903 | - | tie |
| vb | 7 | 1,124 | 110.36 | 86.9 | 0.787 | 0.915 | loss |
| vbscript | 1 | 91 | 95.9 | 73.13 | 0.763 | 0.907 | loss |
| verilog | 5 | 1,329 | 62.33 | 55.75 | 0.894 | 1.219 | loss |
| vhdl | 3 | 1,149 | 91.73 | 70.46 | 0.768 | 0.788 | loss |
| visualprolog | 5 | 4,013 | 63.17 | 43.64 | 0.691 | 0.94 | loss |
| x12 | 2 | 486 | 68.81 | 30.12 | 0.438 | 0.42 | loss |
| xml | 5 | 351 | 42.7 | 59.06 | 1.383 | - | win |
| yaml | 7 | 845 | 308.28 | 236.91 | 0.768 | 1.101 | loss |
| zig | 3 | 1,091 | 103.62 | 87.48 | 0.844 | 0.893 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| errorlist | 5,123 | 0.817 | 335.59 → 274.1 |
| visualprolog | 4,013 | 0.691 | 63.17 → 43.64 |
| raku | 3,094 | 0.847 | 32.54 → 27.56 |
| d | 2,611 | 0.714 | 116.62 → 83.3 |
| sas | 2,523 | 0.855 | 122.87 → 105.03 |
| clarion | 2,515 | 0.744 | 119.73 → 89.13 |
| erlang | 2,395 | 0.809 | 108.24 → 87.61 |
| tads3 | 2,260 | 0.879 | 123.31 → 108.35 |
| fortran | 2,109 | 0.756 | 85.72 → 64.84 |
| ecl | 2,063 | 0.868 | 70.03 → 60.82 |

## Reading the table

- **Wins (14):** DMIS, batch, blitzbasic, conf, cppnocase, freebasic, hypertext, lot, mmixal, modula, phpscript, purebasic, sinex, xml.
- **Ties (29):** COBOL, TAL, abaqus, abl, ada, asciidoc, asy, bash, cpp, hollywood, ihex, latex, lua, makefile, mssql, mysql, nncrontab, nsis, opal, perl, powerpro, python, registry, rust, srec, tcmd, tehex, troff, txt2tags.
- **Losses (95):** every other lexer — the full list is the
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
