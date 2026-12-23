# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 589 cases / 182,744 bytes: reference
**92.43 MB/s**, ours **75.5 MB/s** —
ratio **0.817**. 5 wins, 19 ties,
114 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.11–2.02,
  median 0.75): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 1028 ns vs reference 912 ns — a fixed overhead of roughly 116 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 33.7% of a full pass for us and 31.4% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-23).
- **Documents.** All committed differential fixtures plus the corpus bench
  cases (589 compared, all selection):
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

## How the comparison works

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 124.97 | 80.97 | 0.648 | 1.781 | loss |
| DMAP | 2 | 363 | 107.89 | 79.21 | 0.734 | 0.577 | loss |
| DMIS | 2 | 260 | 77.64 | 78.7 | 1.014 | 0.757 | tie |
| PL/M | 2 | 335 | 186.08 | 84.06 | 0.452 | 0.481 | loss |
| SML | 2 | 523 | 103.98 | 74.35 | 0.715 | - | loss |
| TACL | 2 | 279 | 161.17 | 108.64 | 0.674 | 0.642 | loss |
| TAL | 2 | 309 | 133.18 | 104.48 | 0.784 | 0.515 | loss |
| a68k | 2 | 525 | 102.84 | 78.14 | 0.76 | - | loss |
| abaqus | 3 | 893 | 131.47 | 117.14 | 0.891 | 0.614 | loss |
| abl | 4 | 2,489 | 101.07 | 80.61 | 0.798 | 0.634 | loss |
| ada | 4 | 1,574 | 92.35 | 62.38 | 0.675 | - | loss |
| apdl | 2 | 330 | 94.94 | 70.73 | 0.745 | 0.384 | loss |
| as | 1 | 299 | 60.5 | 44.96 | 0.743 | 0.653 | loss |
| asciidoc | 2 | 686 | 46.86 | 48.61 | 1.037 | - | tie |
| asm | 4 | 899 | 84.16 | 63.7 | 0.757 | 0.6 | loss |
| asn1 | 1 | 319 | 126.82 | 94.74 | 0.747 | - | loss |
| asy | 2 | 427 | 60.01 | 75.32 | 1.255 | 0.857 | win |
| au3 | 4 | 1,161 | 24.07 | 21.32 | 0.886 | 0.808 | loss |
| ave | 2 | 286 | 80.25 | 66.08 | 0.823 | 0.449 | loss |
| avs | 2 | 392 | 91.76 | 68.56 | 0.747 | 0.622 | loss |
| baan | 3 | 642 | 80.97 | 68.46 | 0.846 | 0.59 | loss |
| bash | 17 | 4,173 | 76.81 | 74.17 | 0.966 | 0.586 | tie |
| batch | 8 | 851 | 68.83 | 81.24 | 1.18 | - | win |
| blitzbasic | 1 | 243 | 52.96 | 57.54 | 1.086 | 1.027 | tie |
| bullant | 2 | 386 | 142.07 | 89.22 | 0.628 | - | loss |
| caml | 2 | 520 | 104.43 | 69.03 | 0.661 | - | loss |
| cil | 2 | 401 | 110.24 | 81.85 | 0.742 | 0.646 | loss |
| clarion | 4 | 2,515 | 116.51 | 97.18 | 0.834 | 0.63 | loss |
| clarionnocase | 2 | 529 | 94.58 | 65.47 | 0.692 | 0.635 | loss |
| cmake | 7 | 1,077 | 90.04 | 57.35 | 0.637 | 0.509 | loss |
| coffeescript | 4 | 1,864 | 114.71 | 96.73 | 0.843 | 0.563 | loss |
| conf | 1 | 426 | 187.7 | 123.0 | 0.655 | - | loss |
| cpp | 42 | 8,824 | 53.8 | 49.35 | 0.917 | 0.566 | tie |
| cppnocase | 4 | 280 | 37.89 | 40.52 | 1.069 | 0.564 | tie |
| csound | 2 | 350 | 88.56 | 61.16 | 0.691 | 0.506 | loss |
| css | 7 | 966 | 85.47 | 60.44 | 0.707 | 0.459 | loss |
| d | 6 | 2,611 | 117.21 | 86.24 | 0.736 | 0.66 | loss |
| dart | 4 | 906 | 101.22 | 78.31 | 0.774 | 0.612 | loss |
| dataflex | 3 | 1,087 | 97.92 | 89.51 | 0.914 | 0.712 | tie |
| diff | 4 | 747 | 730.44 | 346.39 | 0.474 | - | loss |
| ecl | 5 | 2,063 | 70.44 | 61.74 | 0.876 | 0.699 | loss |
| edifact | 3 | 270 | 203.79 | 135.6 | 0.665 | 0.399 | loss |
| eiffel | 1 | 433 | 115.56 | 88.8 | 0.768 | 0.556 | loss |
| eiffelkw | 1 | 186 | 104.02 | 73.74 | 0.709 | 0.495 | loss |
| erlang | 7 | 2,136 | 110.45 | 85.07 | 0.77 | 0.58 | loss |
| errorlist | 4 | 5,123 | 338.5 | 170.04 | 0.502 | - | loss |
| escript | 2 | 424 | 107.53 | 80.02 | 0.744 | 0.502 | loss |
| escseq | 2 | 400 | 466.29 | 225.08 | 0.483 | - | loss |
| f77 | 2 | 406 | 82.6 | 60.55 | 0.733 | 0.692 | loss |
| fcST | 2 | 480 | 91.74 | 76.06 | 0.829 | 0.803 | loss |
| flagship | 3 | 523 | 62.57 | 60.52 | 0.967 | 0.381 | tie |
| forth | 1 | 291 | 95.0 | 68.41 | 0.72 | - | loss |
| fortran | 4 | 2,109 | 85.52 | 63.85 | 0.747 | 0.737 | loss |
| freebasic | 2 | 579 | 66.49 | 62.17 | 0.935 | 1.646 | tie |
| fsharp | 4 | 936 | 70.09 | 61.19 | 0.873 | 0.818 | loss |
| gap | 2 | 489 | 101.34 | 68.29 | 0.674 | 0.509 | loss |
| gdscript | 4 | 1,244 | 91.88 | 68.9 | 0.75 | 0.883 | loss |
| gui4cli | 2 | 336 | 127.69 | 100.65 | 0.788 | 0.501 | loss |
| haskell | 3 | 1,215 | 89.53 | 72.72 | 0.812 | 0.751 | loss |
| hollywood | 3 | 521 | 97.62 | 86.93 | 0.89 | 0.741 | loss |
| hypertext | 27 | 5,208 | 47.07 | 44.37 | 0.943 | - | tie |
| ihex | 2 | 291 | 83.67 | 56.88 | 0.68 | 0.63 | loss |
| indent | 1 | 91 | 5357.06 | 594.01 | 0.111 | 0.344 | loss |
| inno | 4 | 1,205 | 132.75 | 86.31 | 0.65 | 0.508 | loss |
| json | 13 | 826 | 81.29 | 65.91 | 0.811 | 0.432 | loss |
| julia | 5 | 1,189 | 87.28 | 71.64 | 0.821 | 0.697 | loss |
| kix | 1 | 218 | 118.66 | 85.54 | 0.721 | - | loss |
| kvirc | 3 | 674 | 121.49 | 92.68 | 0.763 | 0.676 | loss |
| latex | 3 | 1,018 | 175.95 | 121.24 | 0.689 | 0.719 | loss |
| lisp | 2 | 532 | 145.86 | 87.11 | 0.597 | 0.459 | loss |
| literatehaskell | 3 | 614 | 102.69 | 74.62 | 0.727 | 0.706 | loss |
| lot | 2 | 306 | 191.59 | 209.93 | 1.096 | 0.546 | tie |
| lout | 2 | 271 | 98.5 | 63.39 | 0.644 | 0.453 | loss |
| lua | 7 | 679 | 61.52 | 52.18 | 0.848 | 0.591 | loss |
| magiksf | 3 | 740 | 133.75 | 94.0 | 0.703 | 0.827 | loss |
| makefile | 3 | 270 | 226.37 | 163.17 | 0.721 | - | loss |
| markdown | 8 | 1,159 | 94.61 | 78.04 | 0.825 | - | loss |
| matlab | 3 | 863 | 72.98 | 61.06 | 0.837 | 0.647 | loss |
| maxima | 1 | 256 | 223.12 | 113.7 | 0.51 | - | loss |
| metapost | 4 | 1,538 | 94.24 | 62.45 | 0.663 | 0.428 | loss |
| mmixal | 1 | 236 | 118.58 | 88.68 | 0.748 | - | loss |
| modula | 4 | 645 | 38.32 | 77.37 | 2.019 | 0.603 | win |
| mssql | 3 | 853 | 84.63 | 62.31 | 0.736 | 0.522 | loss |
| mysql | 3 | 1,624 | 76.78 | 68.69 | 0.895 | 0.823 | loss |
| nim | 4 | 1,022 | 99.58 | 78.19 | 0.785 | 0.751 | loss |
| nimrod | 3 | 411 | 237.74 | 118.44 | 0.498 | 0.728 | loss |
| nix | 4 | 857 | 99.29 | 45.43 | 0.457 | 0.362 | loss |
| nncrontab | 1 | 207 | 173.55 | 145.49 | 0.838 | - | loss |
| nsis | 6 | 1,408 | 84.15 | 63.45 | 0.754 | 0.631 | loss |
| null | 1 | 64 | 3767.6 | 432.26 | 0.115 | - | loss |
| octave | 1 | 107 | 81.71 | 58.5 | 0.716 | 0.579 | loss |
| opal | 2 | 323 | 237.55 | 152.83 | 0.643 | - | loss |
| oscript | 2 | 1,014 | 89.64 | 70.68 | 0.789 | 0.666 | loss |
| pascal | 8 | 1,391 | 82.29 | 74.2 | 0.902 | 0.872 | tie |
| perl | 17 | 11,933 | 76.93 | 73.34 | 0.953 | 0.863 | tie |
| phpscript | 2 | 105 | 31.03 | 36.07 | 1.162 | - | win |
| po | 2 | 356 | 121.46 | 91.56 | 0.754 | 0.397 | loss |
| pov | 2 | 879 | 107.67 | 89.95 | 0.835 | 0.715 | loss |
| powerbasic | 2 | 563 | 103.07 | 82.01 | 0.796 | 0.627 | loss |
| powerpro | 3 | 1,806 | 19.41 | 19.39 | 0.999 | 0.731 | tie |
| powershell | 6 | 714 | 109.89 | 83.53 | 0.76 | 0.539 | loss |
| props | 3 | 224 | 401.92 | 203.16 | 0.505 | 0.493 | loss |
| ps | 7 | 1,094 | 102.09 | 65.9 | 0.646 | 0.542 | loss |
| purebasic | 1 | 295 | 69.27 | 71.93 | 1.039 | 1.272 | tie |
| python | 24 | 2,302 | 61.65 | 55.63 | 0.902 | 0.793 | tie |
| r | 7 | 1,322 | 91.2 | 75.56 | 0.828 | 0.585 | loss |
| raku | 7 | 3,094 | 32.48 | 30.22 | 0.93 | 0.708 | tie |
| rebol | 3 | 726 | 86.06 | 56.28 | 0.654 | 0.691 | loss |
| registry | 2 | 574 | 109.88 | 88.58 | 0.806 | 0.54 | loss |
| ruby | 7 | 1,918 | 103.88 | 65.15 | 0.627 | 0.653 | loss |
| rust | 12 | 2,635 | 93.02 | 70.44 | 0.757 | 0.514 | loss |
| sas | 3 | 2,523 | 122.78 | 100.36 | 0.817 | 0.555 | loss |
| scriptol | 3 | 693 | 162.5 | 96.15 | 0.592 | 0.554 | loss |
| sinex | 2 | 418 | 103.43 | 178.2 | 1.723 | 0.53 | win |
| smalltalk | 3 | 598 | 129.72 | 87.28 | 0.673 | - | loss |
| sorcins | 1 | 111 | 112.67 | 84.9 | 0.754 | - | loss |
| specman | 2 | 616 | 102.87 | 83.17 | 0.809 | 0.651 | loss |
| spice | 1 | 229 | 97.78 | 61.68 | 0.631 | - | loss |
| sql | 11 | 2,049 | 109.62 | 72.72 | 0.663 | 0.759 | loss |
| srec | 1 | 177 | 79.84 | 50.61 | 0.634 | - | loss |
| stata | 2 | 431 | 97.09 | 80.23 | 0.826 | 0.495 | loss |
| tads3 | 5 | 2,260 | 124.37 | 110.24 | 0.886 | 0.687 | loss |
| tcl | 2 | 509 | 73.08 | 56.84 | 0.778 | - | loss |
| tcmd | 6 | 34,856 | 325.73 | 229.38 | 0.704 | 0.518 | loss |
| tehex | 1 | 114 | 100.45 | 67.91 | 0.676 | - | loss |
| tex | 9 | 2,007 | 94.4 | 58.61 | 0.621 | 0.892 | loss |
| toml | 15 | 1,409 | 100.62 | 74.06 | 0.736 | 0.274 | loss |
| troff | 4 | 1,254 | 126.8 | 84.1 | 0.663 | 0.651 | loss |
| txt2tags | 3 | 818 | 88.88 | 82.28 | 0.926 | - | tie |
| vb | 7 | 1,124 | 107.38 | 81.7 | 0.761 | 0.489 | loss |
| vbscript | 1 | 91 | 95.15 | 67.2 | 0.706 | 0.453 | loss |
| verilog | 5 | 1,329 | 77.09 | 53.91 | 0.699 | 0.758 | loss |
| vhdl | 3 | 1,149 | 92.49 | 68.2 | 0.737 | 0.559 | loss |
| visualprolog | 5 | 4,013 | 63.38 | 43.28 | 0.683 | 0.588 | loss |
| x12 | 2 | 486 | 68.91 | 30.76 | 0.446 | 0.418 | loss |
| xml | 5 | 351 | 42.43 | 41.62 | 0.981 | - | tie |
| yaml | 7 | 845 | 305.06 | 166.15 | 0.545 | 0.634 | loss |
| zig | 3 | 1,091 | 102.01 | 79.38 | 0.778 | 0.743 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| tcmd | 34,856 | 0.704 | 325.73 → 229.38 |
| errorlist | 5,123 | 0.502 | 338.5 → 170.04 |
| visualprolog | 4,013 | 0.683 | 63.38 → 43.28 |
| rust | 2,635 | 0.757 | 93.02 → 70.44 |
| d | 2,611 | 0.736 | 117.21 → 86.24 |
| sas | 2,523 | 0.817 | 122.78 → 100.36 |
| clarion | 2,515 | 0.834 | 116.51 → 97.18 |
| abl | 2,489 | 0.798 | 101.07 → 80.61 |
| tads3 | 2,260 | 0.886 | 124.37 → 110.24 |
| erlang | 2,136 | 0.77 | 110.45 → 85.07 |

## Reading the table

- **Wins (5):** asy, batch, modula, phpscript, sinex.
- **Ties (19):** DMIS, asciidoc, bash, blitzbasic, cpp, cppnocase, dataflex, flagship, freebasic, hypertext, lot, pascal, perl, powerpro, purebasic, python, raku, txt2tags, xml.
- **Losses (114):** every other lexer — the full list is the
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
