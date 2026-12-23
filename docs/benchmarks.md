# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**92.41 MB/s**, ours **77.82 MB/s** —
ratio **0.842**. 8 wins, 22 ties,
108 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.23,
  median 0.79): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 919 ns vs reference 916 ns — a fixed overhead of roughly 3 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.3% of a full pass for us and 31.1% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 115.15 | 78.53 | 0.682 | 2.058 | loss |
| DMAP | 2 | 363 | 104.63 | 84.19 | 0.805 | 0.639 | loss |
| DMIS | 2 | 260 | 78.42 | 84.19 | 1.074 | 0.814 | tie |
| PL/M | 2 | 335 | 187.91 | 85.46 | 0.455 | 0.54 | loss |
| SML | 2 | 523 | 100.89 | 75.81 | 0.751 | - | loss |
| TACL | 2 | 279 | 161.33 | 112.62 | 0.698 | 0.699 | loss |
| TAL | 2 | 309 | 133.21 | 107.7 | 0.809 | 0.569 | loss |
| a68k | 2 | 525 | 102.06 | 79.01 | 0.774 | - | loss |
| abaqus | 3 | 893 | 133.81 | 124.01 | 0.927 | 0.751 | tie |
| abl | 4 | 2,489 | 102.24 | 81.01 | 0.792 | 0.631 | loss |
| ada | 4 | 1,574 | 93.46 | 62.24 | 0.666 | - | loss |
| apdl | 2 | 330 | 94.56 | 73.72 | 0.78 | 0.452 | loss |
| as | 1 | 299 | 59.76 | 46.34 | 0.775 | 0.671 | loss |
| asciidoc | 2 | 686 | 46.8 | 44.38 | 0.948 | - | tie |
| asm | 4 | 899 | 84.14 | 64.68 | 0.769 | 0.635 | loss |
| asn1 | 1 | 319 | 125.17 | 97.22 | 0.777 | - | loss |
| asy | 2 | 427 | 88.45 | 78.49 | 0.887 | 1.004 | loss |
| au3 | 4 | 1,161 | 25.22 | 21.5 | 0.852 | 1.049 | loss |
| ave | 2 | 286 | 79.06 | 70.93 | 0.897 | 0.638 | loss |
| avs | 2 | 392 | 63.51 | 72.25 | 1.138 | 0.757 | win |
| baan | 3 | 642 | 80.02 | 70.46 | 0.881 | 0.635 | loss |
| bash | 17 | 4,173 | 76.83 | 82.3 | 1.071 | 0.657 | tie |
| batch | 8 | 851 | 68.83 | 97.31 | 1.414 | - | win |
| blitzbasic | 1 | 243 | 59.72 | 57.63 | 0.965 | 1.186 | tie |
| bullant | 2 | 386 | 141.77 | 93.99 | 0.663 | - | loss |
| caml | 2 | 520 | 100.9 | 69.86 | 0.692 | - | loss |
| cil | 2 | 401 | 110.39 | 86.21 | 0.781 | 0.729 | loss |
| clarion | 4 | 2,515 | 77.23 | 99.96 | 1.294 | 0.767 | win |
| clarionnocase | 2 | 529 | 93.53 | 72.09 | 0.771 | 0.654 | loss |
| cmake | 7 | 1,077 | 110.49 | 58.73 | 0.532 | 0.556 | loss |
| coffeescript | 4 | 1,864 | 111.68 | 99.1 | 0.887 | 0.913 | loss |
| conf | 1 | 426 | 185.93 | 132.1 | 0.71 | - | loss |
| cpp | 42 | 8,824 | 53.29 | 51.26 | 0.962 | 0.638 | tie |
| cppnocase | 4 | 280 | 34.59 | 43.81 | 1.267 | 0.753 | win |
| csound | 2 | 350 | 83.08 | 60.52 | 0.728 | 0.681 | loss |
| css | 7 | 966 | 82.86 | 69.31 | 0.836 | 0.833 | loss |
| d | 6 | 2,611 | 116.74 | 87.05 | 0.746 | 0.715 | loss |
| dart | 4 | 906 | 99.36 | 81.94 | 0.825 | 0.68 | loss |
| dataflex | 3 | 1,087 | 99.66 | 91.09 | 0.914 | 0.766 | tie |
| diff | 4 | 747 | 729.09 | 654.89 | 0.898 | - | loss |
| ecl | 5 | 2,063 | 69.89 | 67.92 | 0.972 | 0.736 | tie |
| edifact | 3 | 270 | 202.51 | 159.21 | 0.786 | 0.405 | loss |
| eiffel | 1 | 433 | 116.21 | 89.97 | 0.774 | 0.595 | loss |
| eiffelkw | 1 | 186 | 102.39 | 76.55 | 0.748 | 0.517 | loss |
| erlang | 8 | 2,395 | 110.9 | 88.8 | 0.801 | 0.65 | loss |
| errorlist | 4 | 5,123 | 339.34 | 165.35 | 0.487 | - | loss |
| escript | 2 | 424 | 99.56 | 84.22 | 0.846 | 0.602 | loss |
| escseq | 2 | 400 | 465.6 | 407.34 | 0.875 | - | loss |
| f77 | 2 | 406 | 82.57 | 64.05 | 0.776 | 0.722 | loss |
| fcST | 2 | 480 | 89.99 | 79.35 | 0.882 | 0.871 | loss |
| flagship | 3 | 523 | 63.21 | 63.96 | 1.012 | 0.499 | tie |
| forth | 1 | 291 | 95.13 | 70.94 | 0.746 | - | loss |
| fortran | 4 | 2,109 | 84.76 | 67.09 | 0.792 | 0.742 | loss |
| freebasic | 2 | 579 | 65.74 | 61.08 | 0.929 | 1.545 | tie |
| fsharp | 4 | 936 | 70.01 | 60.99 | 0.871 | 0.836 | loss |
| gap | 2 | 489 | 98.59 | 68.38 | 0.694 | 0.582 | loss |
| gdscript | 4 | 1,244 | 91.26 | 72.36 | 0.793 | 1.169 | loss |
| gui4cli | 2 | 336 | 127.34 | 99.95 | 0.785 | 0.619 | loss |
| haskell | 3 | 1,215 | 89.93 | 69.43 | 0.772 | 0.967 | loss |
| hollywood | 3 | 521 | 96.39 | 91.49 | 0.949 | 0.817 | tie |
| hypertext | 27 | 5,208 | 47.18 | 46.82 | 0.992 | - | tie |
| ihex | 2 | 291 | 83.76 | 58.37 | 0.697 | 0.976 | loss |
| indent | 1 | 91 | 5424.02 | 2051.64 | 0.378 | 0.794 | loss |
| inno | 4 | 1,205 | 131.91 | 89.7 | 0.68 | 0.652 | loss |
| json | 13 | 826 | 81.01 | 74.68 | 0.922 | 0.504 | tie |
| julia | 5 | 1,189 | 86.94 | 72.68 | 0.836 | 0.711 | loss |
| kix | 1 | 218 | 120.66 | 92.01 | 0.763 | - | loss |
| kvirc | 3 | 674 | 122.59 | 96.09 | 0.784 | 0.747 | loss |
| latex | 3 | 1,018 | 172.19 | 122.99 | 0.714 | 0.748 | loss |
| lisp | 2 | 532 | 144.12 | 89.91 | 0.624 | 0.535 | loss |
| literatehaskell | 3 | 614 | 102.58 | 75.2 | 0.733 | 0.955 | loss |
| lot | 2 | 306 | 193.09 | 245.95 | 1.274 | 0.672 | win |
| lout | 2 | 271 | 96.44 | 66.59 | 0.69 | 0.598 | loss |
| lua | 7 | 679 | 62.09 | 55.83 | 0.899 | 0.669 | loss |
| magiksf | 3 | 740 | 135.62 | 103.78 | 0.765 | 0.859 | loss |
| makefile | 3 | 270 | 226.23 | 215.73 | 0.954 | - | tie |
| markdown | 8 | 1,159 | 95.3 | 82.64 | 0.867 | - | loss |
| matlab | 3 | 863 | 73.24 | 61.6 | 0.841 | 0.736 | loss |
| maxima | 1 | 256 | 221.36 | 126.31 | 0.571 | - | loss |
| metapost | 4 | 1,538 | 93.64 | 65.65 | 0.701 | 0.461 | loss |
| mmixal | 1 | 236 | 113.21 | 88.22 | 0.779 | - | loss |
| modula | 4 | 645 | 37.9 | 84.5 | 2.229 | 0.617 | win |
| mssql | 3 | 853 | 84.26 | 65.93 | 0.782 | 0.599 | loss |
| mysql | 3 | 1,624 | 76.78 | 70.17 | 0.914 | 0.837 | tie |
| nim | 4 | 1,022 | 97.7 | 80.77 | 0.827 | 1.052 | loss |
| nimrod | 3 | 411 | 237.97 | 135.31 | 0.569 | 1.047 | loss |
| nix | 4 | 857 | 103.24 | 72.66 | 0.704 | 0.721 | loss |
| nncrontab | 1 | 207 | 174.79 | 147.27 | 0.843 | - | loss |
| nsis | 6 | 1,408 | 85.89 | 67.55 | 0.786 | 0.686 | loss |
| null | 1 | 64 | 3767.6 | 1356.34 | 0.36 | - | loss |
| octave | 1 | 107 | 81.38 | 62.68 | 0.77 | 0.67 | loss |
| opal | 2 | 323 | 239.29 | 168.23 | 0.703 | - | loss |
| oscript | 2 | 1,014 | 89.77 | 70.54 | 0.786 | 0.7 | loss |
| pascal | 8 | 1,391 | 82.97 | 77.3 | 0.932 | 0.909 | tie |
| perl | 17 | 11,933 | 77.92 | 73.53 | 0.944 | 0.857 | tie |
| phpscript | 2 | 105 | 31.22 | 42.28 | 1.355 | - | win |
| po | 2 | 356 | 125.34 | 99.2 | 0.791 | 0.518 | loss |
| pov | 2 | 879 | 108.45 | 89.81 | 0.828 | 0.729 | loss |
| powerbasic | 2 | 563 | 103.7 | 83.12 | 0.801 | 0.681 | loss |
| powerpro | 3 | 1,806 | 19.73 | 19.47 | 0.987 | 0.748 | tie |
| powershell | 6 | 714 | 109.2 | 90.34 | 0.827 | 0.678 | loss |
| props | 3 | 224 | 404.44 | 331.61 | 0.82 | 0.623 | loss |
| ps | 7 | 1,094 | 104.5 | 67.91 | 0.65 | 0.679 | loss |
| purebasic | 1 | 295 | 70.78 | 72.29 | 1.021 | 1.317 | tie |
| python | 24 | 2,302 | 62.37 | 58.4 | 0.936 | 1.066 | tie |
| r | 7 | 1,322 | 97.21 | 78.85 | 0.811 | 0.593 | loss |
| raku | 7 | 3,094 | 32.73 | 30.01 | 0.917 | 0.712 | tie |
| rebol | 3 | 726 | 86.75 | 59.66 | 0.688 | 0.774 | loss |
| registry | 2 | 574 | 111.82 | 92.38 | 0.826 | 0.505 | loss |
| ruby | 7 | 1,918 | 103.89 | 64.03 | 0.616 | 0.613 | loss |
| rust | 12 | 2,635 | 93.35 | 71.05 | 0.761 | 0.6 | loss |
| sas | 3 | 2,523 | 122.57 | 106.44 | 0.868 | 0.543 | loss |
| scriptol | 3 | 693 | 162.69 | 99.22 | 0.61 | 0.609 | loss |
| sinex | 2 | 418 | 132.78 | 197.65 | 1.489 | 0.437 | win |
| smalltalk | 3 | 598 | 131.81 | 90.91 | 0.69 | - | loss |
| sorcins | 1 | 111 | 112.09 | 92.91 | 0.829 | - | loss |
| specman | 2 | 616 | 103.14 | 83.32 | 0.808 | 0.681 | loss |
| spice | 1 | 229 | 97.61 | 63.31 | 0.649 | - | loss |
| sql | 11 | 2,049 | 109.4 | 88.14 | 0.806 | 0.762 | loss |
| srec | 1 | 177 | 77.29 | 52.61 | 0.681 | - | loss |
| stata | 2 | 431 | 96.75 | 84.93 | 0.878 | 0.553 | loss |
| tads3 | 5 | 2,260 | 123.18 | 105.69 | 0.858 | 0.63 | loss |
| tcl | 2 | 509 | 73.49 | 61.33 | 0.835 | - | loss |
| tcmd | 6 | 34,856 | 326.13 | 219.92 | 0.674 | 0.416 | loss |
| tehex | 1 | 114 | 100.25 | 70.88 | 0.707 | - | loss |
| tex | 9 | 2,007 | 94.73 | 61.27 | 0.647 | 0.917 | loss |
| toml | 15 | 1,409 | 106.29 | 81.99 | 0.771 | - | loss |
| troff | 4 | 1,254 | 127.08 | 89.19 | 0.702 | 0.708 | loss |
| txt2tags | 3 | 818 | 97.37 | 79.72 | 0.819 | - | loss |
| vb | 7 | 1,124 | 110.7 | 84.38 | 0.762 | 0.542 | loss |
| vbscript | 1 | 91 | 91.66 | 71.06 | 0.775 | 0.532 | loss |
| verilog | 5 | 1,329 | 77.29 | 53.31 | 0.69 | 0.742 | loss |
| vhdl | 3 | 1,149 | 92.24 | 69.55 | 0.754 | 0.572 | loss |
| visualprolog | 5 | 4,013 | 63.33 | 43.19 | 0.682 | 0.568 | loss |
| x12 | 2 | 486 | 69.37 | 30.2 | 0.435 | 0.404 | loss |
| xml | 5 | 351 | 42.85 | 43.64 | 1.018 | - | tie |
| yaml | 7 | 845 | 308.3 | 225.64 | 0.732 | 0.973 | loss |
| zig | 3 | 1,091 | 103.44 | 86.21 | 0.833 | 0.836 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| tcmd | 34,856 | 0.674 | 326.13 → 219.92 |
| errorlist | 5,123 | 0.487 | 339.34 → 165.35 |
| visualprolog | 4,013 | 0.682 | 63.33 → 43.19 |
| rust | 2,635 | 0.761 | 93.35 → 71.05 |
| d | 2,611 | 0.746 | 116.74 → 87.05 |
| sas | 2,523 | 0.868 | 122.57 → 106.44 |
| abl | 2,489 | 0.792 | 102.24 → 81.01 |
| erlang | 2,395 | 0.801 | 110.9 → 88.8 |
| tads3 | 2,260 | 0.858 | 123.18 → 105.69 |
| fortran | 2,109 | 0.792 | 84.76 → 67.09 |

## Reading the table

- **Wins (8):** avs, batch, clarion, cppnocase, lot, modula, phpscript, sinex.
- **Ties (22):** DMIS, abaqus, asciidoc, bash, blitzbasic, cpp, dataflex, ecl, flagship, freebasic, hollywood, hypertext, json, makefile, mysql, pascal, perl, powerpro, purebasic, python, raku, xml.
- **Losses (108):** every other lexer — the full list is the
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
