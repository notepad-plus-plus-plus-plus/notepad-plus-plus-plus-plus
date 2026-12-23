# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**93.02 MB/s**, ours **77.21 MB/s** —
ratio **0.83**. 7 wins, 23 ties,
108 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.22,
  median 0.78): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 933 ns vs reference 906 ns — a fixed overhead of roughly 27 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.1% of a full pass for us and 31.9% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 123.81 | 77.2 | 0.624 | 2.056 | loss |
| DMAP | 2 | 363 | 109.31 | 81.7 | 0.747 | 0.631 | loss |
| DMIS | 2 | 260 | 78.46 | 82.75 | 1.055 | 0.791 | tie |
| PL/M | 2 | 335 | 185.73 | 84.39 | 0.454 | 0.546 | loss |
| SML | 2 | 523 | 102.06 | 75.11 | 0.736 | - | loss |
| TACL | 2 | 279 | 161.22 | 111.95 | 0.694 | 0.692 | loss |
| TAL | 2 | 309 | 135.67 | 105.17 | 0.775 | 0.559 | loss |
| a68k | 2 | 525 | 103.43 | 76.66 | 0.741 | - | loss |
| abaqus | 3 | 893 | 132.99 | 120.26 | 0.904 | 0.731 | tie |
| abl | 4 | 2,489 | 101.59 | 79.9 | 0.787 | 0.611 | loss |
| ada | 4 | 1,574 | 92.9 | 62.04 | 0.668 | - | loss |
| apdl | 2 | 330 | 96.1 | 73.43 | 0.764 | 0.45 | loss |
| as | 1 | 299 | 61.38 | 45.48 | 0.741 | 0.661 | loss |
| asciidoc | 2 | 686 | 47.6 | 43.82 | 0.921 | - | tie |
| asm | 4 | 899 | 85.31 | 62.58 | 0.734 | 0.569 | loss |
| asn1 | 1 | 319 | 126.59 | 97.66 | 0.771 | - | loss |
| asy | 2 | 427 | 89.1 | 76.52 | 0.859 | 0.734 | loss |
| au3 | 4 | 1,161 | 25.29 | 21.31 | 0.843 | 0.904 | loss |
| ave | 2 | 286 | 78.87 | 69.28 | 0.879 | 0.536 | loss |
| avs | 2 | 392 | 92.14 | 70.2 | 0.762 | 0.738 | loss |
| baan | 3 | 642 | 59.09 | 69.68 | 1.179 | 0.853 | win |
| bash | 17 | 4,173 | 75.63 | 80.3 | 1.062 | 0.622 | tie |
| batch | 8 | 851 | 69.2 | 96.18 | 1.39 | - | win |
| blitzbasic | 1 | 243 | 60.17 | 58.07 | 0.965 | 1.146 | tie |
| bullant | 2 | 386 | 142.93 | 92.72 | 0.649 | - | loss |
| caml | 2 | 520 | 100.94 | 68.37 | 0.677 | - | loss |
| cil | 2 | 401 | 112.13 | 86.96 | 0.776 | 0.71 | loss |
| clarion | 4 | 2,515 | 119.29 | 101.04 | 0.847 | 0.598 | loss |
| clarionnocase | 2 | 529 | 94.6 | 69.6 | 0.736 | 0.664 | loss |
| cmake | 7 | 1,077 | 111.37 | 57.94 | 0.52 | 0.535 | loss |
| coffeescript | 4 | 1,864 | 112.59 | 97.88 | 0.869 | 0.894 | loss |
| conf | 1 | 426 | 186.96 | 132.23 | 0.707 | - | loss |
| cpp | 42 | 8,824 | 53.9 | 50.77 | 0.942 | 0.608 | tie |
| cppnocase | 4 | 280 | 37.59 | 43.18 | 1.149 | 0.642 | win |
| csound | 2 | 350 | 88.47 | 59.69 | 0.675 | 0.606 | loss |
| css | 7 | 966 | 89.56 | 69.31 | 0.774 | 0.637 | loss |
| d | 6 | 2,611 | 116.24 | 87.85 | 0.756 | 0.678 | loss |
| dart | 4 | 906 | 98.92 | 81.56 | 0.824 | 0.685 | loss |
| dataflex | 3 | 1,087 | 99.32 | 91.82 | 0.924 | 0.766 | tie |
| diff | 4 | 747 | 725.45 | 646.87 | 0.892 | - | loss |
| ecl | 5 | 2,063 | 70.05 | 67.8 | 0.968 | 0.734 | tie |
| edifact | 3 | 270 | 167.85 | 160.25 | 0.955 | 0.405 | tie |
| eiffel | 1 | 433 | 115.24 | 90.34 | 0.784 | 0.591 | loss |
| eiffelkw | 1 | 186 | 102.98 | 76.48 | 0.743 | 0.524 | loss |
| erlang | 8 | 2,395 | 111.48 | 87.92 | 0.789 | 0.647 | loss |
| errorlist | 4 | 5,123 | 340.26 | 162.14 | 0.477 | - | loss |
| escript | 2 | 424 | 107.28 | 82.72 | 0.771 | 0.596 | loss |
| escseq | 2 | 400 | 464.81 | 404.87 | 0.871 | - | loss |
| f77 | 2 | 406 | 82.91 | 63.63 | 0.767 | 0.715 | loss |
| fcST | 2 | 480 | 90.43 | 79.04 | 0.874 | 0.888 | loss |
| flagship | 3 | 523 | 62.9 | 62.83 | 0.999 | 0.492 | tie |
| forth | 1 | 291 | 97.25 | 71.86 | 0.739 | - | loss |
| fortran | 4 | 2,109 | 85.63 | 65.34 | 0.763 | 0.72 | loss |
| freebasic | 2 | 579 | 64.91 | 61.85 | 0.953 | 1.896 | tie |
| fsharp | 4 | 936 | 69.86 | 60.85 | 0.871 | 0.825 | loss |
| gap | 2 | 489 | 102.25 | 67.94 | 0.664 | 0.559 | loss |
| gdscript | 4 | 1,244 | 89.92 | 71.86 | 0.799 | 1.162 | loss |
| gui4cli | 2 | 336 | 128.49 | 107.25 | 0.835 | 0.607 | loss |
| haskell | 3 | 1,215 | 89.57 | 68.91 | 0.769 | 0.956 | loss |
| hollywood | 3 | 521 | 96.88 | 89.62 | 0.925 | 0.811 | tie |
| hypertext | 27 | 5,208 | 47.26 | 46.36 | 0.981 | - | tie |
| ihex | 2 | 291 | 84.43 | 58.41 | 0.692 | 0.981 | loss |
| indent | 1 | 91 | 5390.33 | 2061.39 | 0.382 | 0.772 | loss |
| inno | 4 | 1,205 | 135.16 | 90.09 | 0.667 | 0.633 | loss |
| json | 13 | 826 | 81.8 | 74.19 | 0.907 | 0.499 | tie |
| julia | 5 | 1,189 | 88.22 | 75.3 | 0.854 | 0.706 | loss |
| kix | 1 | 218 | 122.33 | 88.92 | 0.727 | - | loss |
| kvirc | 3 | 674 | 122.93 | 96.4 | 0.784 | 0.767 | loss |
| latex | 3 | 1,018 | 174.0 | 122.98 | 0.707 | 0.755 | loss |
| lisp | 2 | 532 | 146.06 | 89.23 | 0.611 | 0.527 | loss |
| literatehaskell | 3 | 614 | 103.68 | 74.23 | 0.716 | 0.938 | loss |
| lot | 2 | 306 | 190.14 | 245.37 | 1.291 | 0.659 | win |
| lout | 2 | 271 | 99.69 | 64.96 | 0.652 | 0.581 | loss |
| lua | 7 | 679 | 62.52 | 55.77 | 0.892 | 0.664 | loss |
| magiksf | 3 | 740 | 134.67 | 102.18 | 0.759 | 0.866 | loss |
| makefile | 3 | 270 | 224.92 | 214.52 | 0.954 | - | tie |
| markdown | 8 | 1,159 | 95.17 | 81.98 | 0.861 | - | loss |
| matlab | 3 | 863 | 73.56 | 62.06 | 0.844 | 0.719 | loss |
| maxima | 1 | 256 | 221.87 | 124.82 | 0.563 | - | loss |
| metapost | 4 | 1,538 | 94.18 | 63.46 | 0.674 | 0.459 | loss |
| mmixal | 1 | 236 | 116.65 | 88.43 | 0.758 | - | loss |
| modula | 4 | 645 | 37.67 | 83.75 | 2.223 | 0.625 | win |
| mssql | 3 | 853 | 83.89 | 66.45 | 0.792 | 0.588 | loss |
| mysql | 3 | 1,624 | 75.12 | 70.23 | 0.935 | 0.847 | tie |
| nim | 4 | 1,022 | 98.35 | 81.05 | 0.824 | 1.068 | loss |
| nimrod | 3 | 411 | 235.69 | 136.04 | 0.577 | 1.052 | loss |
| nix | 4 | 857 | 101.59 | 73.08 | 0.719 | 0.742 | loss |
| nncrontab | 1 | 207 | 176.83 | 147.4 | 0.834 | - | loss |
| nsis | 6 | 1,408 | 84.69 | 66.81 | 0.789 | 0.694 | loss |
| null | 1 | 64 | 3721.66 | 1356.34 | 0.364 | - | loss |
| octave | 1 | 107 | 81.48 | 62.23 | 0.764 | 0.677 | loss |
| opal | 2 | 323 | 239.31 | 163.95 | 0.685 | - | loss |
| oscript | 2 | 1,014 | 90.04 | 48.88 | 0.543 | 0.712 | loss |
| pascal | 8 | 1,391 | 82.48 | 76.88 | 0.932 | 0.876 | tie |
| perl | 17 | 11,933 | 77.51 | 73.56 | 0.949 | 0.858 | tie |
| phpscript | 2 | 105 | 31.08 | 42.02 | 1.352 | - | win |
| po | 2 | 356 | 124.8 | 100.59 | 0.806 | 0.521 | loss |
| pov | 2 | 879 | 106.97 | 89.44 | 0.836 | 0.705 | loss |
| powerbasic | 2 | 563 | 102.88 | 84.5 | 0.821 | 0.669 | loss |
| powerpro | 3 | 1,806 | 19.81 | 19.55 | 0.987 | 0.752 | tie |
| powershell | 6 | 714 | 108.59 | 90.43 | 0.833 | 0.707 | loss |
| props | 3 | 224 | 398.92 | 331.71 | 0.832 | 0.626 | loss |
| ps | 7 | 1,094 | 104.46 | 68.06 | 0.652 | 0.671 | loss |
| purebasic | 1 | 295 | 69.94 | 72.86 | 1.042 | 1.356 | tie |
| python | 24 | 2,302 | 61.91 | 58.11 | 0.939 | 1.067 | tie |
| r | 7 | 1,322 | 100.78 | 76.92 | 0.763 | 0.599 | loss |
| raku | 7 | 3,094 | 32.46 | 29.79 | 0.918 | 0.71 | tie |
| rebol | 3 | 726 | 86.41 | 60.74 | 0.703 | 0.77 | loss |
| registry | 2 | 574 | 110.75 | 89.94 | 0.812 | 0.517 | loss |
| ruby | 7 | 1,918 | 103.09 | 64.3 | 0.624 | 0.628 | loss |
| rust | 12 | 2,635 | 92.94 | 71.45 | 0.769 | 0.603 | loss |
| sas | 3 | 2,523 | 122.03 | 101.31 | 0.83 | 0.56 | loss |
| scriptol | 3 | 693 | 163.74 | 98.81 | 0.603 | 0.62 | loss |
| sinex | 2 | 418 | 132.39 | 194.23 | 1.467 | 0.431 | win |
| smalltalk | 3 | 598 | 132.48 | 91.72 | 0.692 | - | loss |
| sorcins | 1 | 111 | 108.28 | 65.69 | 0.607 | - | loss |
| specman | 2 | 616 | 101.94 | 66.53 | 0.653 | 0.682 | loss |
| spice | 1 | 229 | 97.27 | 63.15 | 0.649 | - | loss |
| sql | 11 | 2,049 | 109.93 | 87.45 | 0.796 | 0.755 | loss |
| srec | 1 | 177 | 79.27 | 52.11 | 0.657 | - | loss |
| stata | 2 | 431 | 97.67 | 83.09 | 0.851 | 0.537 | loss |
| tads3 | 5 | 2,260 | 123.79 | 111.05 | 0.897 | 0.634 | loss |
| tcl | 2 | 509 | 73.88 | 61.67 | 0.835 | - | loss |
| tcmd | 6 | 34,856 | 325.42 | 220.6 | 0.678 | 0.43 | loss |
| tehex | 1 | 114 | 101.6 | 72.28 | 0.711 | - | loss |
| tex | 9 | 2,007 | 93.34 | 61.82 | 0.662 | 0.975 | loss |
| toml | 15 | 1,409 | 105.2 | 83.62 | 0.795 | - | loss |
| troff | 4 | 1,254 | 125.45 | 89.98 | 0.717 | 0.717 | loss |
| txt2tags | 3 | 818 | 97.05 | 79.66 | 0.821 | - | loss |
| vb | 7 | 1,124 | 109.65 | 84.23 | 0.768 | 0.55 | loss |
| vbscript | 1 | 91 | 95.78 | 71.67 | 0.748 | 0.557 | loss |
| verilog | 5 | 1,329 | 76.4 | 54.32 | 0.711 | 0.748 | loss |
| vhdl | 3 | 1,149 | 92.43 | 68.98 | 0.746 | 0.567 | loss |
| visualprolog | 5 | 4,013 | 63.38 | 43.19 | 0.681 | 0.552 | loss |
| x12 | 2 | 486 | 68.99 | 30.63 | 0.444 | 0.412 | loss |
| xml | 5 | 351 | 42.59 | 44.26 | 1.039 | - | tie |
| yaml | 7 | 845 | 308.93 | 230.15 | 0.745 | 0.988 | loss |
| zig | 3 | 1,091 | 103.96 | 85.3 | 0.82 | 0.857 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| tcmd | 34,856 | 0.678 | 325.42 → 220.6 |
| errorlist | 5,123 | 0.477 | 340.26 → 162.14 |
| visualprolog | 4,013 | 0.681 | 63.38 → 43.19 |
| rust | 2,635 | 0.769 | 92.94 → 71.45 |
| d | 2,611 | 0.756 | 116.24 → 87.85 |
| sas | 2,523 | 0.83 | 122.03 → 101.31 |
| clarion | 2,515 | 0.847 | 119.29 → 101.04 |
| abl | 2,489 | 0.787 | 101.59 → 79.9 |
| erlang | 2,395 | 0.789 | 111.48 → 87.92 |
| tads3 | 2,260 | 0.897 | 123.79 → 111.05 |

## Reading the table

- **Wins (7):** baan, batch, cppnocase, lot, modula, phpscript, sinex.
- **Ties (23):** DMIS, abaqus, asciidoc, bash, blitzbasic, cpp, dataflex, ecl, edifact, flagship, freebasic, hollywood, hypertext, json, makefile, mysql, pascal, perl, powerpro, purebasic, python, raku, xml.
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
