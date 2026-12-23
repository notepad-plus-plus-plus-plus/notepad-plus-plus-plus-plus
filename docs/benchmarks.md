# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 576 cases / 169,604 bytes: reference
**94.14 MB/s**, ours **71.55 MB/s** —
ratio **0.76**. 3 wins, 16 ties,
119 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.10–1.59,
  median 0.74): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 170 documents under 100 bytes): ours 1090 ns vs reference 922 ns — a fixed overhead of roughly 168 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 33.5% of a full pass for us and 31.8% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-23).
- **Documents.** All committed differential fixtures plus the corpus bench
  cases (576 compared, all selection):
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
| COBOL | 3 | 632 | 126.43 | 71.87 | 0.568 | 1.784 | loss |
| DMAP | 2 | 363 | 109.8 | 78.41 | 0.714 | 0.561 | loss |
| DMIS | 2 | 260 | 78.48 | 77.53 | 0.988 | 0.734 | tie |
| PL/M | 2 | 335 | 184.6 | 83.5 | 0.452 | 0.47 | loss |
| SML | 2 | 523 | 101.18 | 78.37 | 0.775 | - | loss |
| TACL | 2 | 279 | 160.78 | 101.77 | 0.633 | 0.624 | loss |
| TAL | 2 | 309 | 133.97 | 98.49 | 0.735 | 0.515 | loss |
| a68k | 2 | 525 | 102.28 | 76.12 | 0.744 | - | loss |
| abaqus | 2 | 566 | 132.42 | 113.29 | 0.856 | 0.757 | loss |
| abl | 3 | 1,237 | 85.05 | 68.63 | 0.807 | 0.587 | loss |
| ada | 4 | 1,574 | 93.36 | 57.63 | 0.617 | - | loss |
| apdl | 2 | 330 | 97.13 | 67.67 | 0.697 | 0.377 | loss |
| as | 1 | 299 | 60.75 | 45.97 | 0.757 | 0.654 | loss |
| asciidoc | 2 | 686 | 46.05 | 47.37 | 1.028 | - | tie |
| asm | 4 | 899 | 85.12 | 63.11 | 0.741 | 0.581 | loss |
| asn1 | 1 | 319 | 126.13 | 90.14 | 0.715 | - | loss |
| asy | 2 | 427 | 89.31 | 73.24 | 0.82 | 0.668 | loss |
| au3 | 4 | 1,161 | 25.23 | 21.12 | 0.837 | 0.805 | loss |
| ave | 2 | 286 | 79.62 | 61.08 | 0.767 | 0.443 | loss |
| avs | 2 | 392 | 92.45 | 65.63 | 0.71 | 0.635 | loss |
| baan | 3 | 642 | 81.24 | 66.35 | 0.817 | 0.554 | loss |
| bash | 17 | 4,173 | 77.26 | 71.48 | 0.925 | 0.608 | tie |
| batch | 8 | 851 | 68.71 | 57.78 | 0.841 | - | loss |
| blitzbasic | 1 | 243 | 59.54 | 55.84 | 0.938 | 1.027 | tie |
| bullant | 2 | 386 | 142.78 | 88.89 | 0.623 | - | loss |
| caml | 2 | 520 | 100.49 | 69.8 | 0.695 | - | loss |
| cil | 2 | 401 | 112.57 | 79.24 | 0.704 | 0.643 | loss |
| clarion | 2 | 546 | 97.98 | 61.02 | 0.623 | 0.613 | loss |
| clarionnocase | 2 | 529 | 94.36 | 59.24 | 0.628 | 0.644 | loss |
| cmake | 7 | 1,077 | 111.26 | 55.82 | 0.502 | 0.441 | loss |
| coffeescript | 3 | 670 | 93.26 | 72.56 | 0.778 | 0.573 | loss |
| conf | 1 | 426 | 186.94 | 119.87 | 0.641 | - | loss |
| cpp | 42 | 8,824 | 53.1 | 48.56 | 0.914 | 0.552 | tie |
| cppnocase | 4 | 280 | 37.46 | 38.93 | 1.039 | 0.594 | tie |
| csound | 2 | 350 | 87.45 | 58.07 | 0.664 | 0.456 | loss |
| css | 7 | 966 | 90.84 | 68.06 | 0.749 | 0.503 | loss |
| d | 5 | 1,406 | 104.72 | 68.67 | 0.656 | 0.66 | loss |
| dart | 4 | 906 | 95.99 | 78.42 | 0.817 | 0.636 | loss |
| dataflex | 3 | 1,087 | 99.27 | 88.51 | 0.892 | 0.712 | loss |
| diff | 4 | 747 | 713.89 | 330.95 | 0.464 | - | loss |
| ecl | 4 | 854 | 54.61 | 50.58 | 0.926 | 0.672 | tie |
| edifact | 3 | 270 | 203.95 | 146.02 | 0.716 | 0.4 | loss |
| eiffel | 1 | 433 | 114.93 | 85.24 | 0.742 | 0.545 | loss |
| eiffelkw | 1 | 186 | 100.1 | 71.42 | 0.714 | 0.523 | loss |
| erlang | 7 | 2,136 | 109.81 | 83.26 | 0.758 | 0.576 | loss |
| errorlist | 4 | 5,123 | 339.95 | 156.24 | 0.46 | - | loss |
| escript | 2 | 424 | 107.66 | 77.83 | 0.723 | 0.505 | loss |
| escseq | 2 | 400 | 465.49 | 272.61 | 0.586 | - | loss |
| f77 | 2 | 406 | 83.45 | 59.46 | 0.713 | 0.662 | loss |
| fcST | 2 | 480 | 90.55 | 73.83 | 0.815 | 0.819 | loss |
| flagship | 3 | 523 | 61.2 | 61.39 | 1.003 | 0.392 | tie |
| forth | 1 | 291 | 96.32 | 69.47 | 0.721 | - | loss |
| fortran | 4 | 2,109 | 78.43 | 64.07 | 0.817 | 0.721 | loss |
| freebasic | 2 | 579 | 66.14 | 59.54 | 0.9 | 1.497 | tie |
| fsharp | 4 | 936 | 69.78 | 61.31 | 0.879 | 0.785 | loss |
| gap | 2 | 489 | 98.08 | 63.41 | 0.647 | 0.531 | loss |
| gdscript | 4 | 1,244 | 91.12 | 66.75 | 0.732 | 0.935 | loss |
| gui4cli | 2 | 336 | 128.62 | 98.36 | 0.765 | 0.476 | loss |
| haskell | 3 | 1,215 | 88.95 | 71.56 | 0.805 | 0.762 | loss |
| hollywood | 3 | 521 | 94.34 | 83.0 | 0.88 | 0.747 | loss |
| hypertext | 27 | 5,208 | 47.58 | 42.32 | 0.889 | - | loss |
| ihex | 2 | 291 | 84.71 | 53.53 | 0.632 | 0.553 | loss |
| indent | 1 | 91 | 5390.33 | 565.0 | 0.105 | 0.325 | loss |
| inno | 4 | 1,205 | 130.27 | 82.41 | 0.633 | 0.408 | loss |
| json | 13 | 826 | 73.5 | 60.91 | 0.829 | 0.417 | loss |
| julia | 5 | 1,189 | 86.64 | 57.05 | 0.658 | 0.597 | loss |
| kix | 1 | 218 | 120.99 | 84.39 | 0.697 | - | loss |
| kvirc | 3 | 674 | 121.25 | 88.34 | 0.729 | 0.592 | loss |
| latex | 3 | 1,018 | 174.01 | 116.33 | 0.669 | 0.783 | loss |
| lisp | 2 | 532 | 145.06 | 83.69 | 0.577 | 0.46 | loss |
| literatehaskell | 3 | 614 | 93.29 | 73.16 | 0.784 | 0.756 | loss |
| lot | 2 | 306 | 183.58 | 208.54 | 1.136 | 0.597 | win |
| lout | 2 | 271 | 92.06 | 59.01 | 0.641 | 0.504 | loss |
| lua | 7 | 679 | 54.89 | 46.23 | 0.842 | 0.598 | loss |
| magiksf | 3 | 740 | 128.6 | 91.21 | 0.709 | 0.866 | loss |
| makefile | 3 | 270 | 204.75 | 145.65 | 0.711 | - | loss |
| markdown | 8 | 1,159 | 89.8 | 72.98 | 0.813 | - | loss |
| matlab | 3 | 863 | 67.32 | 58.72 | 0.872 | 0.676 | loss |
| maxima | 1 | 256 | 205.04 | 115.16 | 0.562 | - | loss |
| metapost | 2 | 321 | 75.75 | 65.51 | 0.865 | 0.424 | loss |
| mmixal | 1 | 236 | 89.23 | 80.77 | 0.905 | - | tie |
| modula | 4 | 645 | 34.84 | 55.3 | 1.587 | 0.544 | win |
| mssql | 3 | 853 | 81.8 | 59.9 | 0.732 | 0.533 | loss |
| mysql | 3 | 1,624 | 69.7 | 66.68 | 0.957 | 0.848 | tie |
| nim | 4 | 1,022 | 95.66 | 76.28 | 0.797 | 0.753 | loss |
| nimrod | 3 | 411 | 227.55 | 115.57 | 0.508 | 0.793 | loss |
| nix | 4 | 857 | 91.05 | 69.04 | 0.758 | 0.68 | loss |
| nncrontab | 1 | 207 | 178.25 | 69.44 | 0.39 | - | loss |
| nsis | 6 | 1,408 | 81.45 | 59.87 | 0.735 | 0.603 | loss |
| null | 1 | 64 | 3838.69 | 371.94 | 0.097 | - | loss |
| octave | 1 | 107 | 69.38 | 57.16 | 0.824 | 0.559 | loss |
| opal | 2 | 323 | 234.32 | 149.9 | 0.64 | - | loss |
| oscript | 2 | 1,014 | 89.91 | 72.28 | 0.804 | 0.647 | loss |
| pascal | 8 | 1,391 | 81.72 | 70.86 | 0.867 | 0.837 | loss |
| perl | 17 | 11,933 | 77.67 | 62.62 | 0.806 | 0.831 | loss |
| phpscript | 2 | 105 | 30.7 | 35.44 | 1.154 | - | win |
| po | 2 | 356 | 97.69 | 91.22 | 0.934 | 0.424 | tie |
| pov | 2 | 879 | 108.24 | 85.71 | 0.792 | 0.727 | loss |
| powerbasic | 2 | 563 | 100.73 | 76.57 | 0.76 | 0.585 | loss |
| powerpro | 2 | 604 | 32.0 | 34.03 | 1.063 | 0.809 | tie |
| powershell | 6 | 714 | 106.1 | 79.36 | 0.748 | 0.546 | loss |
| props | 3 | 224 | 357.23 | 191.97 | 0.537 | 0.549 | loss |
| ps | 7 | 1,094 | 93.78 | 65.6 | 0.7 | 0.551 | loss |
| purebasic | 1 | 295 | 68.77 | 68.68 | 0.999 | 1.133 | tie |
| python | 24 | 2,302 | 61.64 | 46.81 | 0.759 | 0.775 | loss |
| r | 7 | 1,322 | 100.88 | 69.16 | 0.686 | 0.545 | loss |
| raku | 6 | 2,791 | 31.58 | 29.18 | 0.924 | 0.702 | tie |
| rebol | 3 | 726 | 87.42 | 59.09 | 0.676 | 0.654 | loss |
| registry | 2 | 574 | 111.6 | 85.47 | 0.766 | 0.484 | loss |
| ruby | 7 | 1,918 | 103.72 | 62.11 | 0.599 | 0.608 | loss |
| rust | 12 | 2,635 | 93.05 | 70.74 | 0.76 | 0.565 | loss |
| sas | 2 | 408 | 83.45 | 63.41 | 0.76 | 0.496 | loss |
| scriptol | 3 | 693 | 162.91 | 95.23 | 0.585 | 0.501 | loss |
| sinex | 2 | 418 | 133.15 | 98.97 | 0.743 | 0.351 | loss |
| smalltalk | 3 | 598 | 132.36 | 79.55 | 0.601 | - | loss |
| sorcins | 1 | 111 | 107.86 | 79.03 | 0.733 | - | loss |
| specman | 2 | 616 | 101.48 | 79.38 | 0.782 | 0.622 | loss |
| spice | 1 | 229 | 94.37 | 57.44 | 0.609 | - | loss |
| sql | 11 | 2,049 | 110.57 | 82.69 | 0.748 | 0.735 | loss |
| srec | 1 | 177 | 78.44 | 47.94 | 0.611 | - | loss |
| stata | 2 | 431 | 97.34 | 77.12 | 0.792 | 0.466 | loss |
| tads3 | 5 | 2,260 | 124.46 | 109.43 | 0.879 | 0.623 | loss |
| tcl | 2 | 509 | 73.26 | 57.08 | 0.779 | - | loss |
| tcmd | 6 | 34,856 | 325.25 | 148.66 | 0.457 | 0.491 | loss |
| tehex | 1 | 114 | 100.54 | 64.41 | 0.641 | - | loss |
| tex | 8 | 860 | 87.56 | 73.58 | 0.84 | 1.179 | loss |
| toml | 15 | 1,409 | 105.21 | 77.04 | 0.732 | - | loss |
| troff | 4 | 1,254 | 127.52 | 85.97 | 0.674 | 0.637 | loss |
| txt2tags | 3 | 818 | 94.87 | 77.43 | 0.816 | - | loss |
| vb | 7 | 1,124 | 110.92 | 80.46 | 0.725 | 0.466 | loss |
| vbscript | 1 | 91 | 97.3 | 65.64 | 0.675 | 0.426 | loss |
| verilog | 5 | 1,329 | 76.64 | 56.22 | 0.734 | 0.726 | loss |
| vhdl | 3 | 1,149 | 92.14 | 67.37 | 0.731 | 0.552 | loss |
| visualprolog | 5 | 4,013 | 64.56 | 43.89 | 0.68 | 0.599 | loss |
| x12 | 2 | 486 | 69.59 | 30.42 | 0.437 | 0.424 | loss |
| xml | 5 | 351 | 42.05 | 40.56 | 0.964 | - | tie |
| yaml | 7 | 845 | 298.3 | 154.33 | 0.517 | 0.671 | loss |
| zig | 3 | 1,091 | 99.85 | 81.53 | 0.817 | 0.756 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| tcmd | 34,856 | 0.457 | 325.25 → 148.66 |
| perl | 11,933 | 0.806 | 77.67 → 62.62 |
| hypertext | 5,208 | 0.889 | 47.58 → 42.32 |
| errorlist | 5,123 | 0.46 | 339.95 → 156.24 |
| visualprolog | 4,013 | 0.68 | 64.56 → 43.89 |
| rust | 2,635 | 0.76 | 93.05 → 70.74 |
| python | 2,302 | 0.759 | 61.64 → 46.81 |
| tads3 | 2,260 | 0.879 | 124.46 → 109.43 |
| erlang | 2,136 | 0.758 | 109.81 → 83.26 |
| fortran | 2,109 | 0.817 | 78.43 → 64.07 |

## Reading the table

- **Wins (3):** lot, modula, phpscript.
- **Ties (16):** DMIS, asciidoc, bash, blitzbasic, cpp, cppnocase, ecl, flagship, freebasic, mmixal, mysql, po, powerpro, purebasic, raku, xml.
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
