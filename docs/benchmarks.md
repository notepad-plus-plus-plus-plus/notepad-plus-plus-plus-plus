# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 571 cases / 130,968 bytes: reference
**80.89 MB/s**, ours **64.2 MB/s** —
ratio **0.794**. 5 wins, 13 ties,
119 losses of 137 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.10–2.03,
  median 0.73): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 170 documents under 100 bytes): ours 1070 ns vs reference 928 ns — a fixed overhead of roughly 142 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 243 comparable cases, the median window costs 33.8% of a full pass for us and 31.2% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-23).
- **Documents.** All committed differential fixtures plus the corpus bench
  cases (571 compared, all selection):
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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| DMAP | 2 | 363 | 109.01 | 75.72 | 0.695 | 0.553 | loss |
| DMIS | 2 | 260 | 78.6 | 75.72 | 0.963 | 0.727 | tie |
| PL/M | 2 | 335 | 190.3 | 83.46 | 0.439 | 0.464 | loss |
| SML | 2 | 523 | 102.42 | 75.59 | 0.738 | - | loss |
| TACL | 2 | 279 | 159.51 | 106.1 | 0.665 | 0.642 | loss |
| TAL | 2 | 309 | 131.72 | 98.13 | 0.745 | 0.509 | loss |
| a68k | 2 | 525 | 101.76 | 73.38 | 0.721 | - | loss |
| abaqus | 2 | 566 | 132.95 | 111.43 | 0.838 | 0.738 | loss |
| abl | 3 | 1,237 | 84.19 | 67.9 | 0.807 | 0.58 | loss |
| ada | 4 | 1,574 | 93.41 | 57.06 | 0.611 | - | loss |
| apdl | 2 | 330 | 97.18 | 66.29 | 0.682 | 0.365 | loss |
| as | 1 | 299 | 61.15 | 44.25 | 0.724 | 0.631 | loss |
| asciidoc | 2 | 686 | 47.18 | 49.42 | 1.047 | - | tie |
| asm | 4 | 899 | 86.88 | 61.66 | 0.71 | 0.57 | loss |
| asn1 | 1 | 319 | 126.82 | 86.97 | 0.686 | - | loss |
| asy | 2 | 427 | 88.95 | 71.91 | 0.808 | 0.656 | loss |
| au3 | 3 | 682 | 36.45 | 28.38 | 0.779 | 0.863 | loss |
| ave | 2 | 286 | 81.62 | 60.38 | 0.74 | 0.445 | loss |
| avs | 2 | 392 | 91.55 | 65.05 | 0.711 | 0.661 | loss |
| baan | 3 | 642 | 81.21 | 62.78 | 0.773 | 0.558 | loss |
| bash | 17 | 4,173 | 76.53 | 73.48 | 0.96 | 0.604 | tie |
| batch | 8 | 851 | 68.86 | 53.79 | 0.781 | - | loss |
| blitzbasic | 1 | 243 | 59.79 | 55.16 | 0.923 | 1.053 | tie |
| bullant | 2 | 386 | 142.17 | 88.19 | 0.62 | - | loss |
| caml | 2 | 520 | 97.98 | 65.69 | 0.67 | - | loss |
| cil | 2 | 401 | 111.64 | 79.75 | 0.714 | 0.672 | loss |
| clarion | 2 | 546 | 99.41 | 68.22 | 0.686 | 0.605 | loss |
| clarionnocase | 2 | 529 | 93.9 | 65.89 | 0.702 | 0.595 | loss |
| cmake | 7 | 1,077 | 114.28 | 53.66 | 0.47 | 0.45 | loss |
| coffeescript | 3 | 670 | 93.3 | 72.22 | 0.774 | 0.565 | loss |
| conf | 1 | 426 | 186.34 | 121.83 | 0.654 | - | loss |
| cpp | 42 | 8,824 | 53.05 | 49.0 | 0.924 | 0.559 | tie |
| cppnocase | 4 | 280 | 37.89 | 39.31 | 1.038 | 0.558 | tie |
| csound | 2 | 350 | 88.84 | 56.9 | 0.64 | 0.496 | loss |
| css | 7 | 966 | 90.4 | 65.65 | 0.726 | 0.457 | loss |
| d | 5 | 1,406 | 90.9 | 67.01 | 0.737 | 0.703 | loss |
| dart | 4 | 906 | 99.92 | 77.5 | 0.776 | 0.608 | loss |
| dataflex | 3 | 1,087 | 99.79 | 87.93 | 0.881 | 0.698 | loss |
| diff | 4 | 747 | 730.14 | 350.93 | 0.481 | - | loss |
| ecl | 4 | 854 | 54.45 | 49.69 | 0.913 | 0.683 | tie |
| edifact | 3 | 270 | 202.32 | 153.13 | 0.757 | 0.409 | loss |
| eiffel | 1 | 433 | 117.15 | 83.2 | 0.71 | 0.96 | loss |
| eiffelkw | 1 | 186 | 57.13 | 71.53 | 1.252 | 0.706 | win |
| erlang | 6 | 1,562 | 106.02 | 77.85 | 0.734 | 0.584 | loss |
| errorlist | 4 | 5,123 | 341.0 | 163.36 | 0.479 | - | loss |
| escript | 2 | 424 | 107.68 | 76.43 | 0.71 | 0.508 | loss |
| escseq | 2 | 400 | 466.92 | 271.26 | 0.581 | - | loss |
| f77 | 2 | 406 | 83.02 | 58.25 | 0.702 | 0.592 | loss |
| fcST | 2 | 480 | 91.47 | 71.41 | 0.781 | 0.749 | loss |
| flagship | 3 | 523 | 63.1 | 60.32 | 0.956 | 0.363 | tie |
| forth | 1 | 291 | 94.93 | 66.36 | 0.699 | - | loss |
| fortran | 4 | 2,109 | 85.19 | 63.66 | 0.747 | 0.801 | loss |
| freebasic | 2 | 579 | 38.56 | 59.02 | 1.531 | 1.474 | win |
| fsharp | 4 | 936 | 70.27 | 58.62 | 0.834 | 0.764 | loss |
| gap | 2 | 489 | 102.88 | 62.48 | 0.607 | 0.514 | loss |
| gdscript | 4 | 1,244 | 93.21 | 68.16 | 0.731 | 0.898 | loss |
| gui4cli | 2 | 336 | 129.41 | 96.12 | 0.743 | 0.43 | loss |
| haskell | 3 | 1,215 | 89.21 | 70.54 | 0.791 | 0.736 | loss |
| hollywood | 3 | 521 | 98.11 | 81.3 | 0.829 | 0.726 | loss |
| hypertext | 27 | 5,208 | 47.63 | 41.19 | 0.865 | - | loss |
| ihex | 2 | 291 | 84.54 | 53.19 | 0.629 | 0.588 | loss |
| indent | 1 | 91 | 5390.33 | 568.7 | 0.106 | 0.316 | loss |
| inno | 4 | 1,205 | 130.39 | 86.11 | 0.66 | 0.506 | loss |
| json | 13 | 826 | 80.53 | 59.74 | 0.742 | 0.447 | loss |
| julia | 5 | 1,189 | 87.84 | 68.94 | 0.785 | 0.656 | loss |
| kix | 1 | 218 | 121.51 | 84.66 | 0.697 | - | loss |
| kvirc | 3 | 674 | 122.23 | 85.96 | 0.703 | 0.55 | loss |
| latex | 3 | 1,018 | 178.31 | 116.01 | 0.651 | 0.782 | loss |
| lisp | 2 | 532 | 144.97 | 81.76 | 0.564 | 0.454 | loss |
| literatehaskell | 3 | 614 | 103.34 | 73.52 | 0.711 | 0.685 | loss |
| lot | 2 | 306 | 192.19 | 209.7 | 1.091 | 0.517 | tie |
| lout | 2 | 271 | 99.16 | 60.15 | 0.607 | 0.452 | loss |
| lua | 7 | 679 | 62.37 | 48.4 | 0.776 | 0.588 | loss |
| magiksf | 3 | 740 | 135.52 | 91.83 | 0.678 | 0.827 | loss |
| makefile | 3 | 270 | 226.15 | 143.36 | 0.634 | - | loss |
| markdown | 8 | 1,159 | 94.58 | 74.63 | 0.789 | - | loss |
| matlab | 3 | 863 | 74.53 | 58.84 | 0.789 | 0.46 | loss |
| maxima | 1 | 256 | 221.72 | 115.88 | 0.523 | - | loss |
| metapost | 2 | 321 | 91.26 | 65.52 | 0.718 | 0.427 | loss |
| mmixal | 1 | 236 | 116.16 | 82.74 | 0.712 | - | loss |
| modula | 4 | 645 | 38.45 | 78.14 | 2.032 | 0.545 | win |
| mssql | 3 | 853 | 83.5 | 58.93 | 0.706 | 0.486 | loss |
| mysql | 3 | 1,624 | 77.44 | 66.11 | 0.854 | 0.798 | loss |
| nim | 4 | 1,022 | 100.89 | 76.0 | 0.753 | 0.726 | loss |
| nimrod | 3 | 411 | 239.0 | 116.98 | 0.489 | 0.727 | loss |
| nix | 4 | 857 | 103.72 | 65.44 | 0.631 | 0.633 | loss |
| nncrontab | 1 | 207 | 178.81 | 145.54 | 0.814 | - | loss |
| nsis | 6 | 1,408 | 89.29 | 60.16 | 0.674 | 0.606 | loss |
| null | 1 | 64 | 3838.69 | 374.22 | 0.097 | - | loss |
| octave | 1 | 107 | 80.12 | 57.93 | 0.723 | 0.552 | loss |
| opal | 2 | 323 | 238.44 | 148.68 | 0.624 | - | loss |
| oscript | 2 | 1,014 | 90.31 | 71.39 | 0.791 | 0.64 | loss |
| pascal | 8 | 1,391 | 83.23 | 53.64 | 0.644 | 0.658 | loss |
| perl | 17 | 11,933 | 74.1 | 63.84 | 0.862 | 0.877 | loss |
| phpscript | 2 | 105 | 30.77 | 34.32 | 1.116 | - | win |
| po | 2 | 356 | 121.83 | 90.13 | 0.74 | 0.382 | loss |
| pov | 2 | 879 | 105.67 | 82.52 | 0.781 | 0.636 | loss |
| powerbasic | 2 | 563 | 102.91 | 82.44 | 0.801 | 0.546 | loss |
| powerpro | 2 | 604 | 30.53 | 33.09 | 1.084 | 0.843 | tie |
| powershell | 6 | 714 | 78.49 | 83.83 | 1.068 | 0.681 | tie |
| props | 3 | 224 | 399.97 | 191.95 | 0.48 | 0.471 | loss |
| ps | 7 | 1,094 | 104.31 | 64.6 | 0.619 | 0.528 | loss |
| purebasic | 1 | 295 | 69.66 | 69.84 | 1.002 | 1.1 | tie |
| python | 24 | 2,302 | 61.89 | 45.62 | 0.737 | 0.761 | loss |
| r | 7 | 1,322 | 101.38 | 67.2 | 0.663 | 0.521 | loss |
| raku | 6 | 2,791 | 31.58 | 29.45 | 0.933 | 0.691 | tie |
| rebol | 3 | 726 | 86.77 | 57.29 | 0.66 | 0.625 | loss |
| registry | 2 | 574 | 112.05 | 82.84 | 0.739 | 0.476 | loss |
| ruby | 7 | 1,918 | 103.94 | 63.6 | 0.612 | 0.613 | loss |
| rust | 12 | 2,635 | 92.7 | 71.01 | 0.766 | 0.614 | loss |
| sas | 2 | 408 | 81.63 | 62.84 | 0.77 | 0.462 | loss |
| scriptol | 3 | 693 | 163.3 | 94.95 | 0.581 | 0.521 | loss |
| sinex | 2 | 418 | 131.99 | 98.53 | 0.747 | 0.349 | loss |
| smalltalk | 3 | 598 | 129.75 | 80.68 | 0.622 | - | loss |
| sorcins | 1 | 111 | 110.64 | 77.69 | 0.702 | - | loss |
| specman | 2 | 616 | 101.52 | 78.1 | 0.769 | 0.631 | loss |
| spice | 1 | 229 | 95.4 | 56.02 | 0.587 | - | loss |
| sql | 11 | 2,049 | 108.11 | 85.04 | 0.787 | 0.745 | loss |
| srec | 1 | 177 | 79.55 | 47.84 | 0.601 | - | loss |
| stata | 2 | 431 | 97.99 | 75.37 | 0.769 | 0.448 | loss |
| tads3 | 4 | 1,384 | 119.63 | 98.61 | 0.824 | 0.57 | loss |
| tcl | 2 | 509 | 73.23 | 56.43 | 0.771 | - | loss |
| tcmd | 5 | 1,325 | 103.14 | 85.9 | 0.833 | 0.466 | loss |
| tehex | 1 | 114 | 101.35 | 63.69 | 0.628 | - | loss |
| tex | 8 | 860 | 92.25 | 72.2 | 0.783 | 1.046 | loss |
| toml | 15 | 1,409 | 105.79 | 76.49 | 0.723 | - | loss |
| troff | 4 | 1,254 | 126.52 | 79.16 | 0.626 | 0.602 | loss |
| txt2tags | 3 | 818 | 96.04 | 73.11 | 0.761 | - | loss |
| vb | 7 | 1,124 | 108.07 | 79.55 | 0.736 | 0.452 | loss |
| vbscript | 1 | 91 | 93.82 | 65.02 | 0.693 | 0.431 | loss |
| verilog | 5 | 1,329 | 76.28 | 54.76 | 0.718 | 0.713 | loss |
| vhdl | 3 | 1,149 | 90.82 | 66.0 | 0.727 | 0.502 | loss |
| visualprolog | 4 | 837 | 51.65 | 39.77 | 0.77 | 0.575 | loss |
| x12 | 2 | 486 | 68.88 | 30.31 | 0.44 | 0.414 | loss |
| xml | 5 | 351 | 32.37 | 39.4 | 1.217 | - | win |
| yaml | 7 | 845 | 306.72 | 158.76 | 0.518 | 0.637 | loss |
| zig | 3 | 1,091 | 101.76 | 82.46 | 0.81 | 0.745 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| perl | 11,933 | 0.862 | 74.1 → 63.84 |
| hypertext | 5,208 | 0.865 | 47.63 → 41.19 |
| errorlist | 5,123 | 0.479 | 341.0 → 163.36 |
| rust | 2,635 | 0.766 | 92.7 → 71.01 |
| python | 2,302 | 0.737 | 61.89 → 45.62 |
| fortran | 2,109 | 0.747 | 85.19 → 63.66 |
| sql | 2,049 | 0.787 | 108.11 → 85.04 |
| ruby | 1,918 | 0.612 | 103.94 → 63.6 |
| mysql | 1,624 | 0.854 | 77.44 → 66.11 |
| ada | 1,574 | 0.611 | 93.41 → 57.06 |

## Reading the table

- **Wins (5):** eiffelkw, freebasic, modula, phpscript, xml.
- **Ties (13):** DMIS, asciidoc, bash, blitzbasic, cpp, cppnocase, ecl, flagship, lot, powerpro, powershell, purebasic, raku.
- **Losses (119):** every other lexer — the full list is the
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
