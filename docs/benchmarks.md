# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 572 cases / 131,542 bytes: reference
**81.49 MB/s**, ours **63.51 MB/s** —
ratio **0.779**. 4 wins, 13 ties,
120 losses of 137 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.10–2.06,
  median 0.74): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 170 documents under 100 bytes): ours 1080 ns vs reference 908 ns — a fixed overhead of roughly 172 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 243 comparable cases, the median window costs 33.6% of a full pass for us and 32.0% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

## Methodology

- **Engines.** Ours: `notepadrust-syntax` built by `cargo bench`
  (release profile with `lto = "thin"`; cargo 1.100.1 (3acc79c0c 2026-11-05)). Reference: the
  pinned Lexilla reference sources compiled
  with `g++ (Debian 14.2.0-19) 14.2.0 (-O2)` — the same operator-provided tree
  the differential-fixture generator uses; it is never a dependency of
  anything shipped.
- **Machine.** Intel(R) Xeon(R) Processor, 2 cores (2026-12-23).
- **Documents.** All committed differential fixtures plus the corpus bench
  cases (572 compared, all selection):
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
| DMAP | 2 | 363 | 104.15 | 77.33 | 0.742 | 0.547 | loss |
| DMIS | 2 | 260 | 78.7 | 76.74 | 0.975 | 0.734 | tie |
| PL/M | 2 | 335 | 192.93 | 83.16 | 0.431 | 0.493 | loss |
| SML | 2 | 523 | 102.55 | 75.63 | 0.737 | - | loss |
| TACL | 2 | 279 | 162.5 | 107.15 | 0.659 | 0.621 | loss |
| TAL | 2 | 309 | 135.48 | 97.3 | 0.718 | 0.505 | loss |
| a68k | 2 | 525 | 103.26 | 73.93 | 0.716 | - | loss |
| abaqus | 2 | 566 | 133.83 | 112.09 | 0.838 | 0.66 | loss |
| abl | 3 | 1,237 | 85.65 | 68.98 | 0.805 | 0.563 | loss |
| ada | 4 | 1,574 | 93.28 | 57.52 | 0.617 | - | loss |
| apdl | 2 | 330 | 97.11 | 67.05 | 0.69 | 0.359 | loss |
| as | 1 | 299 | 63.71 | 44.62 | 0.7 | 0.623 | loss |
| asciidoc | 2 | 686 | 47.78 | 50.2 | 1.051 | - | tie |
| asm | 4 | 899 | 87.16 | 62.22 | 0.714 | 0.576 | loss |
| asn1 | 1 | 319 | 124.47 | 90.22 | 0.725 | - | loss |
| asy | 2 | 427 | 89.47 | 73.6 | 0.823 | 0.664 | loss |
| au3 | 3 | 682 | 36.02 | 21.69 | 0.602 | 0.893 | loss |
| ave | 2 | 286 | 80.67 | 61.1 | 0.757 | 0.468 | loss |
| avs | 2 | 392 | 91.2 | 65.97 | 0.723 | 0.633 | loss |
| baan | 3 | 642 | 80.59 | 65.68 | 0.815 | 0.551 | loss |
| bash | 17 | 4,173 | 77.67 | 72.32 | 0.931 | 0.61 | tie |
| batch | 8 | 851 | 69.08 | 53.51 | 0.775 | - | loss |
| blitzbasic | 1 | 243 | 60.35 | 55.65 | 0.922 | 0.935 | tie |
| bullant | 2 | 386 | 140.66 | 86.84 | 0.617 | - | loss |
| caml | 2 | 520 | 102.14 | 65.18 | 0.638 | - | loss |
| cil | 2 | 401 | 111.41 | 79.67 | 0.715 | 0.647 | loss |
| clarion | 2 | 546 | 98.47 | 66.44 | 0.675 | 0.588 | loss |
| clarionnocase | 2 | 529 | 94.01 | 64.45 | 0.686 | 0.619 | loss |
| cmake | 7 | 1,077 | 114.69 | 54.46 | 0.475 | 0.435 | loss |
| coffeescript | 3 | 670 | 94.39 | 72.9 | 0.772 | 0.558 | loss |
| conf | 1 | 426 | 188.19 | 123.04 | 0.654 | - | loss |
| cpp | 42 | 8,824 | 54.53 | 49.15 | 0.901 | 0.537 | tie |
| cppnocase | 4 | 280 | 38.21 | 39.36 | 1.03 | 0.543 | tie |
| csound | 2 | 350 | 88.41 | 57.31 | 0.648 | 0.5 | loss |
| css | 7 | 966 | 90.12 | 67.23 | 0.746 | 0.466 | loss |
| d | 5 | 1,406 | 104.45 | 67.39 | 0.645 | 0.639 | loss |
| dart | 4 | 906 | 100.9 | 77.7 | 0.77 | 0.612 | loss |
| dataflex | 3 | 1,087 | 99.66 | 87.72 | 0.88 | 0.697 | loss |
| diff | 4 | 747 | 729.76 | 292.74 | 0.401 | - | loss |
| ecl | 4 | 854 | 54.71 | 50.29 | 0.919 | 0.666 | tie |
| edifact | 3 | 270 | 204.05 | 145.33 | 0.712 | 0.402 | loss |
| eiffel | 1 | 433 | 112.18 | 82.76 | 0.738 | 0.511 | loss |
| eiffelkw | 1 | 186 | 103.2 | 71.29 | 0.691 | 0.494 | loss |
| erlang | 7 | 2,136 | 110.34 | 81.46 | 0.738 | 0.565 | loss |
| errorlist | 4 | 5,123 | 340.17 | 161.8 | 0.476 | - | loss |
| escript | 2 | 424 | 107.81 | 76.5 | 0.71 | 0.498 | loss |
| escseq | 2 | 400 | 467.77 | 269.9 | 0.577 | - | loss |
| f77 | 2 | 406 | 83.41 | 59.48 | 0.713 | 0.61 | loss |
| fcST | 2 | 480 | 91.53 | 73.49 | 0.803 | 0.739 | loss |
| flagship | 3 | 523 | 61.99 | 61.01 | 0.984 | 0.393 | tie |
| forth | 1 | 291 | 96.83 | 66.09 | 0.683 | - | loss |
| fortran | 4 | 2,109 | 85.67 | 64.04 | 0.748 | 0.66 | loss |
| freebasic | 2 | 579 | 65.9 | 59.56 | 0.904 | 1.566 | tie |
| fsharp | 4 | 936 | 69.88 | 59.39 | 0.85 | 0.782 | loss |
| gap | 2 | 489 | 100.63 | 65.12 | 0.647 | 0.527 | loss |
| gdscript | 4 | 1,244 | 93.34 | 68.52 | 0.734 | 0.903 | loss |
| gui4cli | 2 | 336 | 128.52 | 97.28 | 0.757 | 0.457 | loss |
| haskell | 3 | 1,215 | 89.64 | 72.06 | 0.804 | 0.753 | loss |
| hollywood | 3 | 521 | 97.11 | 81.72 | 0.841 | 0.735 | loss |
| hypertext | 27 | 5,208 | 47.29 | 41.4 | 0.876 | - | loss |
| ihex | 2 | 291 | 83.29 | 53.98 | 0.648 | 0.6 | loss |
| indent | 1 | 91 | 5424.02 | 572.08 | 0.105 | 0.323 | loss |
| inno | 4 | 1,205 | 133.43 | 86.07 | 0.645 | 0.504 | loss |
| json | 13 | 826 | 75.51 | 62.24 | 0.824 | 0.465 | loss |
| julia | 5 | 1,189 | 87.73 | 67.43 | 0.769 | 0.649 | loss |
| kix | 1 | 218 | 120.93 | 84.25 | 0.697 | - | loss |
| kvirc | 3 | 674 | 122.22 | 88.63 | 0.725 | 0.547 | loss |
| latex | 3 | 1,018 | 176.9 | 117.1 | 0.662 | 0.816 | loss |
| lisp | 2 | 532 | 147.58 | 82.81 | 0.561 | 0.454 | loss |
| literatehaskell | 3 | 614 | 102.55 | 74.12 | 0.723 | 0.694 | loss |
| lot | 2 | 306 | 193.26 | 211.36 | 1.094 | 0.524 | tie |
| lout | 2 | 271 | 97.9 | 59.06 | 0.603 | 0.445 | loss |
| lua | 7 | 679 | 56.06 | 49.11 | 0.876 | 0.668 | loss |
| magiksf | 3 | 740 | 128.23 | 88.82 | 0.693 | 0.809 | loss |
| makefile | 3 | 270 | 224.84 | 143.91 | 0.64 | - | loss |
| markdown | 8 | 1,159 | 94.89 | 74.99 | 0.79 | - | loss |
| matlab | 3 | 863 | 73.36 | 58.93 | 0.803 | 0.644 | loss |
| maxima | 1 | 256 | 221.89 | 118.54 | 0.534 | - | loss |
| metapost | 2 | 321 | 89.22 | 64.54 | 0.723 | 0.414 | loss |
| mmixal | 1 | 236 | 116.54 | 81.01 | 0.695 | - | loss |
| modula | 4 | 645 | 38.09 | 78.6 | 2.064 | 0.554 | win |
| mssql | 3 | 853 | 79.73 | 58.69 | 0.736 | 0.547 | loss |
| mysql | 3 | 1,624 | 50.56 | 65.99 | 1.305 | 1.327 | win |
| nim | 4 | 1,022 | 100.28 | 75.96 | 0.757 | 0.742 | loss |
| nimrod | 3 | 411 | 195.25 | 117.64 | 0.603 | 0.88 | loss |
| nix | 4 | 857 | 103.51 | 67.29 | 0.65 | 0.63 | loss |
| nncrontab | 1 | 207 | 177.53 | 141.51 | 0.797 | - | loss |
| nsis | 6 | 1,408 | 89.23 | 60.31 | 0.676 | 0.61 | loss |
| null | 1 | 64 | 3814.7 | 398.4 | 0.104 | - | loss |
| octave | 1 | 107 | 81.03 | 58.23 | 0.719 | 0.563 | loss |
| opal | 2 | 323 | 138.84 | 150.8 | 1.086 | - | tie |
| oscript | 2 | 1,014 | 90.64 | 72.51 | 0.8 | 0.637 | loss |
| pascal | 8 | 1,391 | 83.62 | 70.72 | 0.846 | 0.833 | loss |
| perl | 17 | 11,933 | 77.56 | 61.53 | 0.793 | 0.865 | loss |
| phpscript | 2 | 105 | 25.46 | 34.67 | 1.362 | - | win |
| po | 2 | 356 | 125.7 | 92.41 | 0.735 | 0.384 | loss |
| pov | 2 | 879 | 105.73 | 85.07 | 0.805 | 0.636 | loss |
| powerbasic | 2 | 563 | 102.91 | 82.49 | 0.802 | 0.599 | loss |
| powerpro | 2 | 604 | 26.28 | 34.37 | 1.308 | 0.814 | win |
| powershell | 6 | 714 | 109.66 | 83.3 | 0.76 | 0.529 | loss |
| props | 3 | 224 | 404.21 | 197.32 | 0.488 | 0.481 | loss |
| ps | 7 | 1,094 | 104.2 | 64.51 | 0.619 | 0.524 | loss |
| purebasic | 1 | 295 | 71.79 | 69.83 | 0.973 | 1.117 | tie |
| python | 24 | 2,302 | 62.55 | 44.47 | 0.711 | 0.721 | loss |
| r | 7 | 1,322 | 100.78 | 67.9 | 0.674 | 0.524 | loss |
| raku | 6 | 2,791 | 31.56 | 23.96 | 0.759 | 0.67 | loss |
| rebol | 3 | 726 | 86.26 | 57.05 | 0.661 | 0.626 | loss |
| registry | 2 | 574 | 111.74 | 85.88 | 0.769 | 0.481 | loss |
| ruby | 7 | 1,918 | 104.64 | 55.56 | 0.531 | 0.549 | loss |
| rust | 12 | 2,635 | 92.99 | 70.48 | 0.758 | 0.603 | loss |
| sas | 2 | 408 | 82.18 | 63.96 | 0.778 | 0.494 | loss |
| scriptol | 3 | 693 | 163.18 | 97.39 | 0.597 | 0.525 | loss |
| sinex | 2 | 418 | 132.94 | 100.36 | 0.755 | 0.361 | loss |
| smalltalk | 3 | 598 | 132.66 | 81.64 | 0.615 | - | loss |
| sorcins | 1 | 111 | 109.78 | 81.23 | 0.74 | - | loss |
| specman | 2 | 616 | 99.52 | 79.5 | 0.799 | 0.655 | loss |
| spice | 1 | 229 | 96.75 | 58.61 | 0.606 | - | loss |
| sql | 11 | 2,049 | 109.79 | 86.53 | 0.788 | 0.733 | loss |
| srec | 1 | 177 | 79.41 | 48.77 | 0.614 | - | loss |
| stata | 2 | 431 | 95.86 | 78.1 | 0.815 | 0.501 | loss |
| tads3 | 4 | 1,384 | 120.34 | 84.13 | 0.699 | 0.466 | loss |
| tcl | 2 | 509 | 73.41 | 57.41 | 0.782 | - | loss |
| tcmd | 5 | 1,325 | 103.86 | 86.74 | 0.835 | 0.436 | loss |
| tehex | 1 | 114 | 101.33 | 65.0 | 0.641 | - | loss |
| tex | 8 | 860 | 91.63 | 74.59 | 0.814 | 1.058 | loss |
| toml | 15 | 1,409 | 105.79 | 79.65 | 0.753 | - | loss |
| troff | 4 | 1,254 | 126.17 | 85.69 | 0.679 | 0.643 | loss |
| txt2tags | 3 | 818 | 97.15 | 77.16 | 0.794 | - | loss |
| vb | 7 | 1,124 | 109.45 | 81.11 | 0.741 | 0.467 | loss |
| vbscript | 1 | 91 | 93.36 | 65.37 | 0.7 | 0.456 | loss |
| verilog | 5 | 1,329 | 76.5 | 55.24 | 0.722 | 0.726 | loss |
| vhdl | 3 | 1,149 | 90.6 | 67.51 | 0.745 | 0.495 | loss |
| visualprolog | 4 | 837 | 51.98 | 40.55 | 0.78 | 0.584 | loss |
| x12 | 2 | 486 | 69.28 | 30.46 | 0.44 | 0.418 | loss |
| xml | 5 | 351 | 42.76 | 40.31 | 0.943 | - | tie |
| yaml | 7 | 845 | 308.24 | 163.75 | 0.531 | 0.684 | loss |
| zig | 3 | 1,091 | 104.21 | 83.87 | 0.805 | 0.762 | loss |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| perl | 11,933 | 0.793 | 77.56 → 61.53 |
| hypertext | 5,208 | 0.876 | 47.29 → 41.4 |
| errorlist | 5,123 | 0.476 | 340.17 → 161.8 |
| raku | 2,791 | 0.759 | 31.56 → 23.96 |
| rust | 2,635 | 0.758 | 92.99 → 70.48 |
| python | 2,302 | 0.711 | 62.55 → 44.47 |
| erlang | 2,136 | 0.738 | 110.34 → 81.46 |
| fortran | 2,109 | 0.748 | 85.67 → 64.04 |
| sql | 2,049 | 0.788 | 109.79 → 86.53 |
| ruby | 1,918 | 0.531 | 104.64 → 55.56 |

## Reading the table

- **Wins (4):** modula, mysql, phpscript, powerpro.
- **Ties (13):** DMIS, asciidoc, bash, blitzbasic, cpp, cppnocase, ecl, flagship, freebasic, lot, opal, purebasic, xml.
- **Losses (120):** every other lexer — the full list is the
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
