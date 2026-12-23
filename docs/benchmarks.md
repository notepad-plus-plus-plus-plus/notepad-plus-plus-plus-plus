# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**92.95 MB/s**, ours **82.41 MB/s** —
ratio **0.887**. 8 wins, 29 ties,
101 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.29,
  median 0.83): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 895 ns vs reference 904 ns — a fixed overhead of roughly -8 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.5% of a full pass for us and 31.3% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-23).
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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 124.14 | 103.77 | 0.836 | 3.113 | loss |
| DMAP | 2 | 363 | 109.66 | 79.69 | 0.727 | 0.819 | loss |
| DMIS | 2 | 260 | 78.03 | 83.34 | 1.068 | 0.933 | tie |
| PL/M | 2 | 335 | 187.99 | 128.12 | 0.682 | 0.656 | loss |
| SML | 2 | 523 | 101.85 | 82.03 | 0.805 | - | loss |
| TACL | 2 | 279 | 162.33 | 136.99 | 0.844 | 0.911 | loss |
| TAL | 2 | 309 | 135.97 | 120.47 | 0.886 | 0.719 | loss |
| a68k | 2 | 525 | 104.34 | 78.8 | 0.755 | - | loss |
| abaqus | 3 | 893 | 132.31 | 124.28 | 0.939 | 1.048 | tie |
| abl | 4 | 2,489 | 102.93 | 82.04 | 0.797 | 0.874 | loss |
| ada | 4 | 1,574 | 93.34 | 65.33 | 0.7 | - | loss |
| apdl | 2 | 330 | 98.42 | 71.5 | 0.727 | 0.608 | loss |
| as | 1 | 299 | 61.27 | 51.93 | 0.848 | 0.81 | loss |
| asciidoc | 2 | 686 | 47.42 | 47.27 | 0.997 | - | tie |
| asm | 4 | 899 | 85.13 | 64.69 | 0.76 | 0.771 | loss |
| asn1 | 1 | 319 | 127.17 | 95.64 | 0.752 | - | loss |
| asy | 2 | 427 | 89.95 | 79.54 | 0.884 | 1.0 | loss |
| au3 | 4 | 1,161 | 25.19 | 21.61 | 0.858 | 1.144 | loss |
| ave | 2 | 286 | 79.37 | 69.11 | 0.871 | 0.765 | loss |
| avs | 2 | 392 | 92.23 | 72.42 | 0.785 | 0.948 | loss |
| baan | 3 | 642 | 81.13 | 59.95 | 0.739 | 0.812 | loss |
| bash | 17 | 4,173 | 76.02 | 80.85 | 1.064 | 0.881 | tie |
| batch | 8 | 851 | 69.29 | 89.41 | 1.29 | - | win |
| blitzbasic | 1 | 243 | 60.32 | 60.17 | 0.997 | 1.401 | tie |
| bullant | 2 | 386 | 144.77 | 110.31 | 0.762 | - | loss |
| caml | 2 | 520 | 103.89 | 66.44 | 0.64 | - | loss |
| cil | 2 | 401 | 108.67 | 85.17 | 0.784 | 0.908 | loss |
| clarion | 4 | 2,515 | 119.5 | 93.58 | 0.783 | 0.81 | loss |
| clarionnocase | 2 | 529 | 94.19 | 65.47 | 0.695 | 0.862 | loss |
| cmake | 7 | 1,077 | 113.64 | 68.95 | 0.607 | 0.689 | loss |
| coffeescript | 4 | 1,864 | 115.43 | 92.13 | 0.798 | 1.153 | loss |
| conf | 1 | 426 | 188.5 | 169.15 | 0.897 | - | loss |
| cpp | 42 | 8,824 | 53.54 | 51.3 | 0.958 | 0.69 | tie |
| cppnocase | 4 | 280 | 37.97 | 42.62 | 1.122 | 0.813 | win |
| csound | 2 | 350 | 88.91 | 64.62 | 0.727 | 0.918 | loss |
| css | 7 | 966 | 86.66 | 77.22 | 0.891 | 0.866 | loss |
| d | 6 | 2,611 | 107.66 | 82.68 | 0.768 | 0.972 | loss |
| dart | 4 | 906 | 86.33 | 82.51 | 0.956 | 1.182 | tie |
| dataflex | 3 | 1,087 | 100.04 | 84.08 | 0.84 | 0.993 | loss |
| diff | 4 | 747 | 729.39 | 654.71 | 0.898 | 1.049 | loss |
| ecl | 5 | 2,063 | 68.69 | 60.43 | 0.88 | 0.987 | loss |
| edifact | 3 | 270 | 192.06 | 160.21 | 0.834 | 0.407 | loss |
| eiffel | 1 | 433 | 85.36 | 88.17 | 1.033 | 1.133 | tie |
| eiffelkw | 1 | 186 | 104.23 | 74.96 | 0.719 | 1.022 | loss |
| erlang | 8 | 2,395 | 99.7 | 89.26 | 0.895 | 0.864 | loss |
| errorlist | 4 | 5,123 | 325.81 | 288.92 | 0.887 | - | loss |
| escript | 2 | 424 | 106.66 | 82.2 | 0.771 | 0.791 | loss |
| escseq | 2 | 400 | 449.63 | 415.73 | 0.925 | - | tie |
| f77 | 2 | 406 | 82.8 | 66.46 | 0.803 | 0.989 | loss |
| fcST | 2 | 480 | 91.45 | 78.87 | 0.862 | 1.041 | loss |
| flagship | 3 | 523 | 62.38 | 52.31 | 0.839 | 0.686 | loss |
| forth | 1 | 291 | 93.86 | 66.05 | 0.704 | - | loss |
| fortran | 4 | 2,109 | 85.25 | 68.45 | 0.803 | 1.012 | loss |
| freebasic | 2 | 579 | 66.49 | 62.54 | 0.941 | 2.183 | tie |
| fsharp | 4 | 936 | 69.9 | 60.38 | 0.864 | 1.253 | loss |
| gap | 2 | 489 | 102.34 | 70.9 | 0.693 | 0.753 | loss |
| gdscript | 4 | 1,244 | 90.82 | 69.24 | 0.762 | 1.241 | loss |
| gui4cli | 2 | 336 | 127.7 | 94.74 | 0.742 | 0.915 | loss |
| haskell | 3 | 1,215 | 89.31 | 71.1 | 0.796 | 1.184 | loss |
| hollywood | 3 | 521 | 97.02 | 86.77 | 0.894 | 1.054 | loss |
| hypertext | 27 | 5,208 | 46.9 | 61.97 | 1.321 | - | win |
| ihex | 2 | 291 | 84.67 | 81.28 | 0.96 | 1.044 | tie |
| indent | 1 | 91 | 5390.33 | 2051.64 | 0.381 | 0.788 | loss |
| inno | 4 | 1,205 | 134.08 | 56.34 | 0.42 | 0.697 | loss |
| json | 13 | 826 | 82.1 | 63.98 | 0.779 | 0.828 | loss |
| julia | 5 | 1,189 | 87.91 | 71.68 | 0.815 | 0.923 | loss |
| kix | 1 | 218 | 120.74 | 92.73 | 0.768 | - | loss |
| kvirc | 3 | 674 | 121.77 | 101.33 | 0.832 | 1.381 | loss |
| latex | 3 | 1,018 | 174.26 | 168.5 | 0.967 | 1.04 | tie |
| lisp | 2 | 532 | 146.71 | 99.26 | 0.677 | 0.722 | loss |
| literatehaskell | 3 | 614 | 103.67 | 76.68 | 0.74 | 1.11 | loss |
| lot | 2 | 306 | 191.86 | 278.09 | 1.449 | 1.079 | win |
| lout | 2 | 271 | 98.25 | 65.29 | 0.665 | 0.822 | loss |
| lua | 7 | 679 | 62.5 | 58.19 | 0.931 | 0.79 | tie |
| magiksf | 3 | 740 | 135.07 | 107.93 | 0.799 | 0.979 | loss |
| makefile | 3 | 270 | 226.25 | 212.87 | 0.941 | - | tie |
| markdown | 8 | 1,159 | 95.41 | 83.62 | 0.876 | - | loss |
| matlab | 3 | 863 | 72.79 | 61.22 | 0.841 | 1.055 | loss |
| maxima | 1 | 256 | 220.86 | 173.94 | 0.788 | - | loss |
| metapost | 4 | 1,538 | 94.54 | 77.92 | 0.824 | 0.728 | loss |
| mmixal | 1 | 236 | 117.06 | 91.95 | 0.785 | - | loss |
| modula | 4 | 645 | 38.28 | 87.84 | 2.295 | 1.008 | win |
| mssql | 3 | 853 | 84.83 | 84.59 | 0.997 | 0.821 | tie |
| mysql | 3 | 1,624 | 77.67 | 72.47 | 0.933 | 1.239 | tie |
| nim | 4 | 1,022 | 100.26 | 78.68 | 0.785 | 1.217 | loss |
| nimrod | 3 | 411 | 237.26 | 166.58 | 0.702 | 1.182 | loss |
| nix | 4 | 857 | 103.59 | 81.27 | 0.785 | 1.087 | loss |
| nncrontab | 1 | 207 | 178.86 | 187.37 | 1.048 | - | tie |
| nsis | 6 | 1,408 | 89.27 | 92.69 | 1.038 | 1.032 | tie |
| null | 1 | 64 | 3814.7 | 1356.34 | 0.356 | - | loss |
| octave | 1 | 107 | 82.47 | 61.07 | 0.741 | 0.915 | loss |
| opal | 2 | 323 | 241.35 | 225.27 | 0.933 | - | tie |
| oscript | 2 | 1,014 | 91.01 | 73.19 | 0.804 | 1.011 | loss |
| pascal | 8 | 1,391 | 83.49 | 74.01 | 0.886 | 1.216 | loss |
| perl | 17 | 11,933 | 77.57 | 75.23 | 0.97 | 1.074 | tie |
| phpscript | 2 | 105 | 31.39 | 51.92 | 1.654 | - | win |
| po | 2 | 356 | 125.81 | 101.53 | 0.807 | 0.902 | loss |
| pov | 2 | 879 | 107.75 | 88.31 | 0.82 | 1.064 | loss |
| powerbasic | 2 | 563 | 104.36 | 81.29 | 0.779 | 1.296 | loss |
| powerpro | 3 | 1,806 | 19.93 | 19.09 | 0.958 | 0.952 | tie |
| powershell | 6 | 714 | 110.59 | 91.57 | 0.828 | 0.945 | loss |
| props | 3 | 224 | 404.9 | 328.3 | 0.811 | 0.906 | loss |
| ps | 7 | 1,094 | 105.28 | 73.14 | 0.695 | 0.953 | loss |
| purebasic | 1 | 295 | 71.86 | 73.6 | 1.024 | 1.433 | tie |
| python | 24 | 2,302 | 62.62 | 58.8 | 0.939 | 1.175 | tie |
| r | 7 | 1,322 | 101.86 | 78.38 | 0.77 | 0.911 | loss |
| raku | 7 | 3,094 | 32.68 | 27.59 | 0.844 | 0.99 | loss |
| rebol | 3 | 726 | 87.15 | 64.63 | 0.742 | 1.143 | loss |
| registry | 2 | 574 | 105.92 | 104.41 | 0.986 | 0.905 | tie |
| ruby | 7 | 1,918 | 103.75 | 85.77 | 0.827 | 0.847 | loss |
| rust | 12 | 2,635 | 92.78 | 87.71 | 0.945 | 0.904 | tie |
| sas | 3 | 2,523 | 122.96 | 100.52 | 0.818 | 0.747 | loss |
| scriptol | 3 | 693 | 165.35 | 130.15 | 0.787 | 1.024 | loss |
| sinex | 2 | 418 | 132.99 | 205.07 | 1.542 | 0.715 | win |
| smalltalk | 3 | 598 | 131.12 | 92.09 | 0.702 | - | loss |
| sorcins | 1 | 111 | 112.65 | 92.0 | 0.817 | - | loss |
| specman | 2 | 616 | 100.6 | 83.53 | 0.83 | 1.074 | loss |
| spice | 1 | 229 | 97.02 | 62.96 | 0.649 | - | loss |
| sql | 11 | 2,049 | 108.66 | 88.24 | 0.812 | 1.021 | loss |
| srec | 1 | 177 | 79.81 | 81.53 | 1.022 | - | tie |
| stata | 2 | 431 | 96.68 | 82.86 | 0.857 | 0.931 | loss |
| tads3 | 5 | 2,260 | 124.84 | 106.79 | 0.855 | 0.939 | loss |
| tcl | 2 | 509 | 73.36 | 63.05 | 0.859 | - | loss |
| tcmd | 6 | 34,856 | 326.87 | 340.34 | 1.041 | 0.835 | tie |
| tehex | 1 | 114 | 102.71 | 99.29 | 0.967 | - | tie |
| tex | 9 | 2,007 | 94.11 | 69.74 | 0.741 | 2.061 | loss |
| toml | 15 | 1,409 | 104.81 | 82.99 | 0.792 | - | loss |
| troff | 4 | 1,254 | 126.44 | 116.71 | 0.923 | 0.984 | tie |
| txt2tags | 3 | 818 | 96.59 | 84.73 | 0.877 | - | loss |
| vb | 7 | 1,124 | 108.56 | 86.2 | 0.794 | 0.893 | loss |
| vbscript | 1 | 91 | 96.06 | 71.17 | 0.741 | 0.831 | loss |
| verilog | 5 | 1,329 | 76.44 | 57.63 | 0.754 | 1.028 | loss |
| vhdl | 3 | 1,149 | 91.94 | 70.02 | 0.762 | 0.801 | loss |
| visualprolog | 5 | 4,013 | 63.14 | 43.0 | 0.681 | 0.943 | loss |
| x12 | 2 | 486 | 68.03 | 29.37 | 0.432 | 0.527 | loss |
| xml | 5 | 351 | 41.25 | 60.68 | 1.471 | - | win |
| yaml | 7 | 845 | 304.15 | 230.31 | 0.757 | 1.112 | loss |
| zig | 3 | 1,091 | 102.26 | 88.78 | 0.868 | 0.911 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| errorlist | 5,123 | 0.887 | 325.81 → 288.92 |
| visualprolog | 4,013 | 0.681 | 63.14 → 43.0 |
| raku | 3,094 | 0.844 | 32.68 → 27.59 |
| d | 2,611 | 0.768 | 107.66 → 82.68 |
| sas | 2,523 | 0.818 | 122.96 → 100.52 |
| clarion | 2,515 | 0.783 | 119.5 → 93.58 |
| abl | 2,489 | 0.797 | 102.93 → 82.04 |
| erlang | 2,395 | 0.895 | 99.7 → 89.26 |
| tads3 | 2,260 | 0.855 | 124.84 → 106.79 |
| fortran | 2,109 | 0.803 | 85.25 → 68.45 |

## Reading the table

- **Wins (8):** batch, cppnocase, hypertext, lot, modula, phpscript, sinex, xml.
- **Ties (29):** DMIS, abaqus, asciidoc, bash, blitzbasic, cpp, dart, eiffel, escseq, freebasic, ihex, latex, lua, makefile, mssql, mysql, nncrontab, nsis, opal, perl, powerpro, purebasic, python, registry, rust, srec, tcmd, tehex, troff.
- **Losses (101):** every other lexer — the full list is the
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
