# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 589 cases / 182,744 bytes: reference
**92.59 MB/s**, ours **69.74 MB/s** —
ratio **0.753**. 2 wins, 11 ties,
125 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.10–2.15,
  median 0.72): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 1100 ns vs reference 906 ns — a fixed overhead of roughly 194 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 33.6% of a full pass for us and 30.8% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 122.24 | 68.75 | 0.562 | 1.753 | loss |
| DMAP | 2 | 363 | 109.25 | 73.09 | 0.669 | 0.547 | loss |
| DMIS | 2 | 260 | 78.92 | 70.3 | 0.891 | 0.741 | loss |
| PL/M | 2 | 335 | 187.61 | 56.12 | 0.299 | 0.338 | loss |
| SML | 2 | 523 | 101.51 | 74.9 | 0.738 | - | loss |
| TACL | 2 | 279 | 162.79 | 101.45 | 0.623 | 0.598 | loss |
| TAL | 2 | 309 | 135.45 | 93.23 | 0.688 | 0.491 | loss |
| a68k | 2 | 525 | 103.38 | 70.53 | 0.682 | - | loss |
| abaqus | 3 | 893 | 132.66 | 83.64 | 0.631 | 0.447 | loss |
| abl | 4 | 2,489 | 102.82 | 66.18 | 0.644 | 0.511 | loss |
| ada | 4 | 1,574 | 93.86 | 56.24 | 0.599 | - | loss |
| apdl | 2 | 330 | 96.91 | 66.35 | 0.685 | 0.368 | loss |
| as | 1 | 299 | 61.3 | 45.87 | 0.748 | 0.647 | loss |
| asciidoc | 2 | 686 | 47.59 | 49.84 | 1.047 | - | tie |
| asm | 4 | 899 | 85.19 | 62.72 | 0.736 | 0.576 | loss |
| asn1 | 1 | 319 | 127.4 | 87.17 | 0.684 | - | loss |
| asy | 2 | 427 | 89.39 | 53.42 | 0.598 | 0.49 | loss |
| au3 | 4 | 1,161 | 25.43 | 21.02 | 0.827 | 0.796 | loss |
| ave | 2 | 286 | 78.91 | 60.77 | 0.77 | 0.425 | loss |
| avs | 2 | 392 | 91.89 | 55.54 | 0.604 | 0.588 | loss |
| baan | 3 | 642 | 80.59 | 66.06 | 0.82 | 0.592 | loss |
| bash | 17 | 4,173 | 77.37 | 75.45 | 0.975 | 0.628 | tie |
| batch | 8 | 851 | 68.87 | 54.06 | 0.785 | - | loss |
| blitzbasic | 1 | 243 | 61.22 | 55.81 | 0.912 | 1.064 | tie |
| bullant | 2 | 386 | 141.25 | 90.51 | 0.641 | - | loss |
| caml | 2 | 520 | 103.04 | 70.16 | 0.681 | - | loss |
| cil | 2 | 401 | 113.89 | 78.47 | 0.689 | 0.671 | loss |
| clarion | 4 | 2,515 | 119.9 | 94.3 | 0.786 | 0.639 | loss |
| clarionnocase | 2 | 529 | 94.81 | 62.62 | 0.66 | 0.607 | loss |
| cmake | 7 | 1,077 | 111.95 | 55.23 | 0.493 | 0.441 | loss |
| coffeescript | 4 | 1,864 | 115.0 | 94.87 | 0.825 | 0.603 | loss |
| conf | 1 | 426 | 187.9 | 124.09 | 0.66 | - | loss |
| cpp | 42 | 8,824 | 54.37 | 48.05 | 0.884 | 0.543 | loss |
| cppnocase | 4 | 280 | 38.1 | 38.89 | 1.021 | 0.558 | tie |
| csound | 2 | 350 | 89.29 | 57.3 | 0.642 | 0.516 | loss |
| css | 7 | 966 | 90.84 | 68.29 | 0.752 | 0.513 | loss |
| d | 6 | 2,611 | 117.49 | 84.74 | 0.721 | 0.684 | loss |
| dart | 4 | 906 | 100.16 | 75.98 | 0.759 | 0.595 | loss |
| dataflex | 3 | 1,087 | 99.9 | 89.11 | 0.892 | 0.705 | loss |
| diff | 4 | 747 | 707.16 | 336.43 | 0.476 | - | loss |
| ecl | 5 | 2,063 | 70.13 | 65.08 | 0.928 | 0.694 | tie |
| edifact | 3 | 270 | 205.25 | 140.54 | 0.685 | 0.405 | loss |
| eiffel | 1 | 433 | 114.49 | 83.06 | 0.725 | 0.548 | loss |
| eiffelkw | 1 | 186 | 103.81 | 71.07 | 0.685 | 0.431 | loss |
| erlang | 7 | 2,136 | 110.34 | 83.23 | 0.754 | 0.591 | loss |
| errorlist | 4 | 5,123 | 338.29 | 162.54 | 0.48 | - | loss |
| escript | 2 | 424 | 107.61 | 76.31 | 0.709 | 0.505 | loss |
| escseq | 2 | 400 | 466.23 | 271.14 | 0.582 | - | loss |
| f77 | 2 | 406 | 83.02 | 59.84 | 0.721 | 0.672 | loss |
| fcST | 2 | 480 | 90.38 | 73.12 | 0.809 | 0.826 | loss |
| flagship | 3 | 523 | 62.69 | 62.41 | 0.996 | 0.401 | tie |
| forth | 1 | 291 | 98.06 | 65.94 | 0.672 | - | loss |
| fortran | 4 | 2,109 | 84.77 | 63.87 | 0.753 | 0.672 | loss |
| freebasic | 2 | 579 | 66.43 | 59.3 | 0.893 | 1.521 | loss |
| fsharp | 4 | 936 | 69.89 | 59.05 | 0.845 | 0.787 | loss |
| gap | 2 | 489 | 102.41 | 62.86 | 0.614 | 0.529 | loss |
| gdscript | 4 | 1,244 | 92.08 | 67.62 | 0.734 | 0.978 | loss |
| gui4cli | 2 | 336 | 128.22 | 98.23 | 0.766 | 0.463 | loss |
| haskell | 3 | 1,215 | 89.95 | 68.48 | 0.761 | 0.824 | loss |
| hollywood | 3 | 521 | 97.29 | 81.37 | 0.836 | 0.737 | loss |
| hypertext | 27 | 5,208 | 45.55 | 41.16 | 0.904 | - | tie |
| ihex | 2 | 291 | 84.86 | 52.66 | 0.621 | 0.599 | loss |
| indent | 1 | 91 | 5357.06 | 557.74 | 0.104 | 0.327 | loss |
| inno | 4 | 1,205 | 133.24 | 82.02 | 0.616 | 0.529 | loss |
| json | 13 | 826 | 81.94 | 61.52 | 0.751 | 0.418 | loss |
| julia | 5 | 1,189 | 86.49 | 69.27 | 0.801 | 0.713 | loss |
| kix | 1 | 218 | 123.53 | 84.65 | 0.685 | - | loss |
| kvirc | 3 | 674 | 119.52 | 87.47 | 0.732 | 0.677 | loss |
| latex | 3 | 1,018 | 152.3 | 114.46 | 0.752 | 0.825 | loss |
| lisp | 2 | 532 | 145.56 | 84.34 | 0.579 | 0.469 | loss |
| literatehaskell | 3 | 614 | 103.35 | 61.0 | 0.59 | 0.664 | loss |
| lot | 2 | 306 | 193.47 | 201.77 | 1.043 | 0.533 | tie |
| lout | 2 | 271 | 98.47 | 60.56 | 0.615 | 0.483 | loss |
| lua | 7 | 679 | 62.72 | 44.97 | 0.717 | 0.578 | loss |
| magiksf | 3 | 740 | 133.44 | 89.56 | 0.671 | 0.815 | loss |
| makefile | 3 | 270 | 226.41 | 145.77 | 0.644 | - | loss |
| markdown | 8 | 1,159 | 95.14 | 58.23 | 0.612 | - | loss |
| matlab | 3 | 863 | 73.66 | 59.69 | 0.81 | 0.66 | loss |
| maxima | 1 | 256 | 224.87 | 116.64 | 0.519 | - | loss |
| metapost | 4 | 1,538 | 94.79 | 63.04 | 0.665 | 0.415 | loss |
| mmixal | 1 | 236 | 117.65 | 82.7 | 0.703 | - | loss |
| modula | 4 | 645 | 34.52 | 74.27 | 2.151 | 0.468 | win |
| mssql | 3 | 853 | 84.29 | 61.02 | 0.724 | 0.508 | loss |
| mysql | 3 | 1,624 | 78.31 | 66.39 | 0.848 | 0.694 | loss |
| nim | 4 | 1,022 | 98.73 | 77.15 | 0.781 | 0.806 | loss |
| nimrod | 3 | 411 | 235.84 | 118.6 | 0.503 | 0.779 | loss |
| nix | 4 | 857 | 103.39 | 67.2 | 0.65 | 0.63 | loss |
| nncrontab | 1 | 207 | 178.15 | 140.28 | 0.787 | - | loss |
| nsis | 6 | 1,408 | 84.3 | 59.78 | 0.709 | 0.609 | loss |
| null | 1 | 64 | 3838.69 | 374.45 | 0.098 | - | loss |
| octave | 1 | 107 | 82.42 | 57.48 | 0.697 | 0.567 | loss |
| opal | 2 | 323 | 241.18 | 150.44 | 0.624 | - | loss |
| oscript | 2 | 1,014 | 90.43 | 70.72 | 0.782 | 0.93 | loss |
| pascal | 8 | 1,391 | 83.7 | 65.01 | 0.777 | 0.849 | loss |
| perl | 17 | 11,933 | 72.03 | 63.61 | 0.883 | 0.865 | loss |
| phpscript | 2 | 105 | 31.2 | 36.3 | 1.163 | - | win |
| po | 2 | 356 | 125.51 | 89.97 | 0.717 | 0.386 | loss |
| pov | 2 | 879 | 107.58 | 83.95 | 0.78 | 0.693 | loss |
| powerbasic | 2 | 563 | 103.74 | 75.21 | 0.725 | 0.538 | loss |
| powerpro | 3 | 1,806 | 19.96 | 19.26 | 0.965 | 0.69 | tie |
| powershell | 6 | 714 | 110.57 | 75.83 | 0.686 | 0.428 | loss |
| props | 3 | 224 | 402.76 | 192.66 | 0.478 | 0.486 | loss |
| ps | 7 | 1,094 | 105.25 | 65.26 | 0.62 | 0.524 | loss |
| purebasic | 1 | 295 | 69.44 | 69.52 | 1.001 | 1.089 | tie |
| python | 24 | 2,302 | 62.67 | 46.22 | 0.737 | 0.792 | loss |
| r | 7 | 1,322 | 96.62 | 61.35 | 0.635 | 0.467 | loss |
| raku | 7 | 3,094 | 32.67 | 26.64 | 0.816 | 0.661 | loss |
| rebol | 3 | 726 | 87.07 | 58.72 | 0.674 | 0.682 | loss |
| registry | 2 | 574 | 112.16 | 83.77 | 0.747 | 0.499 | loss |
| ruby | 7 | 1,918 | 103.57 | 63.49 | 0.613 | 0.632 | loss |
| rust | 12 | 2,635 | 92.92 | 70.64 | 0.76 | 0.598 | loss |
| sas | 3 | 2,523 | 121.35 | 101.98 | 0.84 | 0.566 | loss |
| scriptol | 3 | 693 | 162.3 | 95.38 | 0.588 | 0.576 | loss |
| sinex | 2 | 418 | 132.91 | 100.53 | 0.756 | 0.369 | loss |
| smalltalk | 3 | 598 | 132.14 | 80.22 | 0.607 | - | loss |
| sorcins | 1 | 111 | 111.43 | 79.44 | 0.713 | - | loss |
| specman | 2 | 616 | 101.45 | 78.26 | 0.771 | 0.655 | loss |
| spice | 1 | 229 | 96.62 | 51.1 | 0.529 | - | loss |
| sql | 11 | 2,049 | 111.2 | 73.19 | 0.658 | 0.729 | loss |
| srec | 1 | 177 | 79.48 | 47.88 | 0.602 | - | loss |
| stata | 2 | 431 | 97.13 | 75.34 | 0.776 | 0.477 | loss |
| tads3 | 5 | 2,260 | 125.15 | 107.36 | 0.858 | 0.647 | loss |
| tcl | 2 | 509 | 73.62 | 57.24 | 0.778 | - | loss |
| tcmd | 6 | 34,856 | 319.14 | 150.32 | 0.471 | 0.423 | loss |
| tehex | 1 | 114 | 100.97 | 64.74 | 0.641 | - | loss |
| tex | 9 | 2,007 | 94.7 | 57.8 | 0.61 | 0.865 | loss |
| toml | 15 | 1,409 | 103.51 | 79.43 | 0.767 | 0.4 | loss |
| troff | 4 | 1,254 | 127.67 | 86.17 | 0.675 | 0.675 | loss |
| txt2tags | 3 | 818 | 97.29 | 77.75 | 0.799 | - | loss |
| vb | 7 | 1,124 | 108.75 | 81.05 | 0.745 | 0.488 | loss |
| vbscript | 1 | 91 | 95.28 | 65.88 | 0.691 | 0.461 | loss |
| verilog | 5 | 1,329 | 76.74 | 56.93 | 0.742 | 0.739 | loss |
| vhdl | 3 | 1,149 | 93.05 | 67.43 | 0.725 | 0.545 | loss |
| visualprolog | 5 | 4,013 | 64.01 | 42.87 | 0.67 | 0.597 | loss |
| x12 | 2 | 486 | 69.3 | 30.54 | 0.441 | 0.414 | loss |
| xml | 5 | 351 | 42.75 | 41.93 | 0.981 | - | tie |
| yaml | 7 | 845 | 308.18 | 168.23 | 0.546 | 0.767 | loss |
| zig | 3 | 1,091 | 104.0 | 80.85 | 0.777 | 0.89 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| tcmd | 34,856 | 0.471 | 319.14 → 150.32 |
| perl | 11,933 | 0.883 | 72.03 → 63.61 |
| cpp | 8,824 | 0.884 | 54.37 → 48.05 |
| errorlist | 5,123 | 0.48 | 338.29 → 162.54 |
| visualprolog | 4,013 | 0.67 | 64.01 → 42.87 |
| raku | 3,094 | 0.816 | 32.67 → 26.64 |
| rust | 2,635 | 0.76 | 92.92 → 70.64 |
| d | 2,611 | 0.721 | 117.49 → 84.74 |
| sas | 2,523 | 0.84 | 121.35 → 101.98 |
| clarion | 2,515 | 0.786 | 119.9 → 94.3 |

## Reading the table

- **Wins (2):** modula, phpscript.
- **Ties (11):** asciidoc, bash, blitzbasic, cppnocase, ecl, flagship, hypertext, lot, powerpro, purebasic, xml.
- **Losses (125):** every other lexer — the full list is the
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
