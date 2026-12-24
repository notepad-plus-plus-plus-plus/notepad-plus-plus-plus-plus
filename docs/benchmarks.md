# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**89.93 MB/s**, ours **84.17 MB/s** —
ratio **0.936**. 12 wins, 35 ties,
91 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.35–2.28,
  median 0.85): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 899 ns vs reference 904 ns — a fixed overhead of roughly -5 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.2% of a full pass for us and 31.3% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 103.18 | 110.76 | 1.073 | 4.391 | tie |
| DMAP | 2 | 363 | 108.96 | 81.75 | 0.75 | 0.914 | loss |
| DMIS | 2 | 260 | 78.16 | 84.4 | 1.08 | 0.946 | tie |
| PL/M | 2 | 335 | 188.71 | 130.04 | 0.689 | 0.681 | loss |
| SML | 2 | 523 | 101.14 | 78.89 | 0.78 | - | loss |
| TACL | 2 | 279 | 162.79 | 136.13 | 0.836 | 0.915 | loss |
| TAL | 2 | 309 | 135.45 | 124.72 | 0.921 | 0.734 | tie |
| a68k | 2 | 525 | 104.32 | 77.75 | 0.745 | - | loss |
| abaqus | 3 | 893 | 133.71 | 125.29 | 0.937 | 1.042 | tie |
| abl | 4 | 2,489 | 102.68 | 83.0 | 0.808 | 0.886 | loss |
| ada | 4 | 1,574 | 93.34 | 83.44 | 0.894 | - | loss |
| apdl | 2 | 330 | 96.04 | 66.54 | 0.693 | 0.606 | loss |
| as | 1 | 299 | 61.19 | 54.94 | 0.898 | 0.909 | loss |
| asciidoc | 2 | 686 | 47.38 | 43.88 | 0.926 | - | tie |
| asm | 4 | 899 | 85.06 | 70.69 | 0.831 | 0.88 | loss |
| asn1 | 1 | 319 | 123.05 | 101.57 | 0.825 | - | loss |
| asy | 2 | 427 | 89.15 | 78.68 | 0.883 | 0.981 | loss |
| au3 | 4 | 1,161 | 25.49 | 21.3 | 0.836 | 1.107 | loss |
| ave | 2 | 286 | 80.35 | 68.89 | 0.857 | 0.737 | loss |
| avs | 2 | 392 | 93.05 | 77.32 | 0.831 | 0.961 | loss |
| baan | 3 | 642 | 80.87 | 61.47 | 0.76 | 0.895 | loss |
| bash | 17 | 4,173 | 77.52 | 78.27 | 1.01 | 0.901 | tie |
| batch | 8 | 851 | 69.39 | 89.19 | 1.285 | - | win |
| blitzbasic | 1 | 243 | 58.96 | 69.01 | 1.171 | 1.563 | win |
| bullant | 2 | 386 | 146.05 | 109.71 | 0.751 | - | loss |
| caml | 2 | 520 | 103.62 | 79.68 | 0.769 | - | loss |
| cil | 2 | 401 | 111.51 | 84.26 | 0.756 | 0.935 | loss |
| clarion | 4 | 2,515 | 119.44 | 93.65 | 0.784 | 0.856 | loss |
| clarionnocase | 2 | 529 | 94.83 | 66.11 | 0.697 | 0.859 | loss |
| cmake | 7 | 1,077 | 111.29 | 81.46 | 0.732 | 0.876 | loss |
| coffeescript | 4 | 1,864 | 114.6 | 91.31 | 0.797 | 1.138 | loss |
| conf | 1 | 426 | 187.43 | 166.39 | 0.888 | - | loss |
| cpp | 42 | 8,824 | 54.27 | 50.42 | 0.929 | 0.697 | tie |
| cppnocase | 4 | 280 | 38.05 | 43.43 | 1.141 | 0.771 | win |
| csound | 2 | 350 | 88.59 | 72.96 | 0.824 | 0.96 | loss |
| css | 7 | 966 | 89.4 | 70.4 | 0.787 | 0.723 | loss |
| d | 6 | 2,611 | 116.97 | 85.26 | 0.729 | 0.961 | loss |
| dart | 4 | 906 | 100.8 | 81.1 | 0.805 | 1.052 | loss |
| dataflex | 3 | 1,087 | 100.26 | 84.91 | 0.847 | 0.977 | loss |
| diff | 4 | 747 | 722.44 | 657.19 | 0.91 | - | tie |
| ecl | 5 | 2,063 | 70.41 | 58.83 | 0.836 | 0.909 | loss |
| edifact | 3 | 270 | 204.72 | 161.72 | 0.79 | 0.407 | loss |
| eiffel | 1 | 433 | 100.61 | 103.33 | 1.027 | 1.109 | tie |
| eiffelkw | 1 | 186 | 103.98 | 91.73 | 0.882 | 0.764 | loss |
| erlang | 8 | 2,395 | 111.23 | 88.9 | 0.799 | 0.998 | loss |
| errorlist | 4 | 5,123 | 340.95 | 282.67 | 0.829 | - | loss |
| escript | 2 | 424 | 108.59 | 82.06 | 0.756 | 0.803 | loss |
| escseq | 2 | 400 | 459.44 | 376.13 | 0.819 | - | loss |
| f77 | 2 | 406 | 82.89 | 70.88 | 0.855 | 0.971 | loss |
| fcST | 2 | 480 | 91.72 | 78.86 | 0.86 | 1.027 | loss |
| flagship | 3 | 523 | 63.52 | 52.11 | 0.82 | 0.735 | loss |
| forth | 1 | 291 | 96.05 | 79.3 | 0.826 | - | loss |
| fortran | 4 | 2,109 | 85.39 | 73.69 | 0.863 | 1.041 | loss |
| freebasic | 2 | 579 | 65.29 | 71.89 | 1.101 | 2.314 | win |
| fsharp | 4 | 936 | 70.28 | 63.61 | 0.905 | 1.229 | tie |
| gap | 2 | 489 | 103.79 | 84.76 | 0.817 | 0.733 | loss |
| gdscript | 4 | 1,244 | 92.22 | 70.94 | 0.769 | 1.18 | loss |
| gui4cli | 2 | 336 | 128.47 | 94.24 | 0.734 | 0.852 | loss |
| haskell | 3 | 1,215 | 89.64 | 70.06 | 0.782 | 1.133 | loss |
| hollywood | 3 | 521 | 96.79 | 87.76 | 0.907 | 1.046 | tie |
| hypertext | 27 | 5,208 | 47.72 | 61.85 | 1.296 | - | win |
| ihex | 2 | 291 | 85.38 | 82.83 | 0.97 | 1.069 | tie |
| indent | 1 | 91 | 5390.33 | 2022.95 | 0.375 | 0.755 | loss |
| inno | 4 | 1,205 | 133.62 | 108.4 | 0.811 | 0.941 | loss |
| json | 13 | 826 | 79.82 | 64.3 | 0.806 | 0.841 | loss |
| julia | 5 | 1,189 | 85.16 | 66.48 | 0.781 | 0.932 | loss |
| kix | 1 | 218 | 117.89 | 102.81 | 0.872 | - | loss |
| kvirc | 3 | 674 | 112.23 | 100.14 | 0.892 | 1.422 | loss |
| latex | 3 | 1,018 | 177.51 | 169.7 | 0.956 | 1.033 | tie |
| lisp | 2 | 532 | 146.83 | 122.3 | 0.833 | 0.718 | loss |
| literatehaskell | 3 | 614 | 104.05 | 76.68 | 0.737 | 1.064 | loss |
| lot | 2 | 306 | 192.24 | 284.68 | 1.481 | 1.065 | win |
| lout | 2 | 271 | 98.5 | 84.88 | 0.862 | 0.862 | loss |
| lua | 7 | 679 | 62.12 | 57.28 | 0.922 | 0.81 | tie |
| magiksf | 3 | 740 | 134.84 | 106.94 | 0.793 | 0.983 | loss |
| makefile | 3 | 270 | 227.61 | 211.67 | 0.93 | - | tie |
| markdown | 8 | 1,159 | 95.08 | 86.17 | 0.906 | - | tie |
| matlab | 3 | 863 | 71.59 | 70.49 | 0.985 | 1.073 | tie |
| maxima | 1 | 256 | 222.57 | 178.2 | 0.801 | - | loss |
| metapost | 4 | 1,538 | 94.52 | 80.28 | 0.849 | 0.801 | loss |
| mmixal | 1 | 236 | 116.97 | 102.74 | 0.878 | - | loss |
| modula | 4 | 645 | 37.29 | 85.16 | 2.284 | 1.011 | win |
| mssql | 3 | 853 | 85.04 | 85.15 | 1.001 | 0.83 | tie |
| mysql | 3 | 1,624 | 77.12 | 70.63 | 0.916 | 1.233 | tie |
| nim | 4 | 1,022 | 99.89 | 82.34 | 0.824 | 1.233 | loss |
| nimrod | 3 | 411 | 229.03 | 157.83 | 0.689 | 1.237 | loss |
| nix | 4 | 857 | 103.55 | 83.7 | 0.808 | 1.082 | loss |
| nncrontab | 1 | 207 | 178.09 | 194.15 | 1.09 | - | tie |
| nsis | 6 | 1,408 | 88.35 | 93.85 | 1.062 | 1.036 | tie |
| null | 1 | 64 | 3814.7 | 1353.33 | 0.355 | - | loss |
| octave | 1 | 107 | 82.88 | 72.23 | 0.872 | 0.918 | loss |
| opal | 2 | 323 | 235.94 | 222.33 | 0.942 | - | tie |
| oscript | 2 | 1,014 | 85.51 | 70.76 | 0.828 | 1.076 | loss |
| pascal | 8 | 1,391 | 79.72 | 74.0 | 0.928 | 1.234 | tie |
| perl | 17 | 11,933 | 76.21 | 77.04 | 1.011 | 1.172 | tie |
| phpscript | 2 | 105 | 28.73 | 53.21 | 1.852 | - | win |
| po | 2 | 356 | 124.58 | 101.6 | 0.816 | 0.873 | loss |
| pov | 2 | 879 | 104.95 | 95.36 | 0.909 | 1.078 | tie |
| powerbasic | 2 | 563 | 93.56 | 84.04 | 0.898 | 1.316 | loss |
| powerpro | 3 | 1,806 | 11.37 | 19.26 | 1.695 | 1.52 | win |
| powershell | 6 | 714 | 105.85 | 91.89 | 0.868 | 1.098 | loss |
| props | 3 | 224 | 397.14 | 330.43 | 0.832 | 1.057 | loss |
| ps | 7 | 1,094 | 98.38 | 80.63 | 0.82 | 1.005 | loss |
| purebasic | 1 | 295 | 70.15 | 84.07 | 1.198 | 1.432 | win |
| python | 24 | 2,302 | 60.66 | 60.01 | 0.989 | 1.232 | tie |
| r | 7 | 1,322 | 98.25 | 89.01 | 0.906 | 0.94 | tie |
| raku | 7 | 3,094 | 32.66 | 27.56 | 0.844 | 0.968 | loss |
| rebol | 3 | 726 | 87.16 | 71.0 | 0.815 | 1.361 | loss |
| registry | 2 | 574 | 110.98 | 104.69 | 0.943 | 0.893 | tie |
| ruby | 7 | 1,918 | 104.04 | 99.24 | 0.954 | 0.858 | tie |
| rust | 12 | 2,635 | 92.92 | 87.25 | 0.939 | 0.883 | tie |
| sas | 3 | 2,523 | 122.34 | 103.31 | 0.844 | 0.755 | loss |
| scriptol | 3 | 693 | 126.87 | 133.74 | 1.054 | 1.228 | tie |
| sinex | 2 | 418 | 132.81 | 204.25 | 1.538 | 0.738 | win |
| smalltalk | 3 | 598 | 132.36 | 99.94 | 0.755 | - | loss |
| sorcins | 1 | 111 | 111.22 | 92.62 | 0.833 | - | loss |
| specman | 2 | 616 | 101.13 | 83.37 | 0.824 | 1.081 | loss |
| spice | 1 | 229 | 97.14 | 74.53 | 0.767 | - | loss |
| sql | 11 | 2,049 | 108.37 | 88.33 | 0.815 | 1.041 | loss |
| srec | 1 | 177 | 79.06 | 82.15 | 1.039 | - | tie |
| stata | 2 | 431 | 97.76 | 82.81 | 0.847 | 0.857 | loss |
| tads3 | 5 | 2,260 | 124.21 | 108.32 | 0.872 | 0.795 | loss |
| tcl | 2 | 509 | 73.51 | 63.55 | 0.865 | - | loss |
| tcmd | 6 | 34,856 | 324.91 | 340.87 | 1.049 | 0.925 | tie |
| tehex | 1 | 114 | 101.37 | 100.45 | 0.991 | - | tie |
| tex | 9 | 2,007 | 93.89 | 71.22 | 0.759 | 2.05 | loss |
| toml | 15 | 1,409 | 106.09 | 84.3 | 0.795 | - | loss |
| troff | 4 | 1,254 | 126.74 | 116.48 | 0.919 | 0.875 | tie |
| txt2tags | 3 | 818 | 96.78 | 86.14 | 0.89 | - | loss |
| vb | 7 | 1,124 | 108.4 | 88.16 | 0.813 | 0.942 | loss |
| vbscript | 1 | 91 | 94.55 | 73.62 | 0.779 | 0.868 | loss |
| verilog | 5 | 1,329 | 76.68 | 56.74 | 0.74 | 1.031 | loss |
| vhdl | 3 | 1,149 | 92.75 | 79.33 | 0.855 | 0.872 | loss |
| visualprolog | 5 | 4,013 | 63.19 | 43.69 | 0.691 | 0.891 | loss |
| x12 | 2 | 486 | 68.98 | 29.34 | 0.425 | 0.423 | loss |
| xml | 5 | 351 | 42.7 | 60.29 | 1.412 | - | win |
| yaml | 7 | 845 | 306.9 | 231.31 | 0.754 | 1.104 | loss |
| zig | 3 | 1,091 | 103.82 | 85.57 | 0.824 | 1.01 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| errorlist | 5,123 | 0.829 | 340.95 → 282.67 |
| visualprolog | 4,013 | 0.691 | 63.19 → 43.69 |
| raku | 3,094 | 0.844 | 32.66 → 27.56 |
| d | 2,611 | 0.729 | 116.97 → 85.26 |
| sas | 2,523 | 0.844 | 122.34 → 103.31 |
| clarion | 2,515 | 0.784 | 119.44 → 93.65 |
| abl | 2,489 | 0.808 | 102.68 → 83.0 |
| erlang | 2,395 | 0.799 | 111.23 → 88.9 |
| tads3 | 2,260 | 0.872 | 124.21 → 108.32 |
| fortran | 2,109 | 0.863 | 85.39 → 73.69 |

## Reading the table

- **Wins (12):** batch, blitzbasic, cppnocase, freebasic, hypertext, lot, modula, phpscript, powerpro, purebasic, sinex, xml.
- **Ties (35):** COBOL, DMIS, TAL, abaqus, asciidoc, bash, cpp, diff, eiffel, fsharp, hollywood, ihex, latex, lua, makefile, markdown, matlab, mssql, mysql, nncrontab, nsis, opal, pascal, perl, pov, python, r, registry, ruby, rust, scriptol, srec, tcmd, tehex, troff.
- **Losses (91):** every other lexer — the full list is the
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
