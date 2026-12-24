# Benchmarks — measured head-to-head against the C++ reference

This report answers one question: **is the Rust engine faster or slower
than the compiled reference lexer library, per lexer, measured on the
same machine?** No smoothing; the raw per-lexer table is below.

## Headline

Aggregate over 590 cases / 183,003 bytes: reference
**91.83 MB/s**, ours **91.48 MB/s** —
ratio **0.996**. 23 wins, 61 ties,
54 losses of 138 lexers. Two structural
observations, both inputs to the Phase 6 performance programme:

- The per-lexer ratios cluster tightly (0.36–2.63,
  median 0.93): the gap is **systematic, not
  algorithmic** — a common cost driver across ports (dyn-dispatch and
  bounds-checked style plumbing in the runtime) rather than any lexer's
  logic. Fixing the common driver lifts the whole distribution at once;
  that is the first Phase 6 target.
- The distribution's floor is set by tiny documents: the two ~0.10
  ratios (`null`, `indent`) are reference fast paths that style whole
  documents through single `SetStyleFor` calls, where the fixed call
  cost dominates.
- **Per-call cost** (median over the 171 documents under 100 bytes): ours 821 ns vs reference 914 ns — a fixed overhead of roughly -94 ns per `lex` call, before any bytes flow. On 555 self-authored fixtures averaging ~230 bytes this overhead is a visible share of the ratio; on realistic documents it is noise.

- **Re-lex windows:** over 244 comparable cases, the median window costs 31.2% of a full pass for us and 31.8% for the reference — the incremental-processing behaviour is equivalent, so the gap is whole-document throughput, not restart machinery.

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

## Phase 6, step 6 (2026-12-24, 0.6.5): the per-byte multi-byte call

Measuring the `StyleContext` machinery in isolation (a bare `forward()`
walk with no lexer attached) read 7.2 ns/byte — a raw loop over the
same data is 0.23 ns/byte. The cause: the harness document reports
UTF-8 (`CodePage` 65001, exactly like the reference's own test
document), so `multi_byte_access` is on and **every** `get_next_char`
paid a dynamic `get_character_and_width` call — even for pure-ASCII
text, where the answer is always "this byte, width 1".

The fix is three lines: read the next byte inline from the accessor
window and only a non-ASCII lead byte (0x80+) pays the dynamic
multi-byte query. Behaviour is identical by construction — an ASCII
byte is one byte wide with the same value the query returns — and the
differential suite re-ran green after both the change and the
measurement. The reference pays the virtual call per byte in UTF-8
mode; we no longer do, which is the point.

| | before (0.6.4) | after (0.6.5) |
| --- | --- | --- |
| bare `forward()` walk | 138 MB/s | **176 MB/s** |
| aggregate (A/B pair) | 0.901x | **0.987x** (0.985x re-run) |
| ours | 82.5 MB/s | **91.1-91.4 MB/s** (+10.5%) |
| median lexer ratio | 0.861 | **0.923-0.935** |
| wins | 14 | **20-21** |
| ihex | 0.959x | **1.724x** |
| fsharp | 0.918x | **1.321x** |
| cpp | 0.809x | **1.167x** |
| indent | 0.444x | **0.796x** |
| avs | 0.526x | **0.875x** |
| nix | 0.641x | **0.901x** |
| tehex / PL/M | 0.44-0.96x | 0.67-1.20x |

Six lexers moved down 0.05-0.27x against the pair's baseline reading
(ada, apdl, as, ecl, hollywood, nimrod) — but that baseline run itself
read them high (ada 1.278x against a 0.85-1.29x historical swing, `as`
1.253x against 0.9-1.7x), and both after-runs read them above their
historical means. The subset baseline (one fixture per lexer plus the
corpus) measured **1.026x** — the first above-parity gate reading.

## Phase 6, step 7 (2026-12-24, 0.6.6): per-word kilobyte memsets

`GetCurrent` zero-fills its whole destination before copying the word
(exact parity with the reference's `GetRange` memset) and callers then
scan for the NUL to learn the length. For the seven lexers that fetch
words into 1000-byte buffers — visualprolog, d, ecl, sas, progress,
coffeescript — that is a kilobyte of memset per word where only the
word itself matters. A length-returning `get_current_len` /
`get_current_lowered_len` pair now copies the word, NUL-terminates it
and returns the length: no zero fill, no scan. Nine sites converted;
progress keeps the zero-filled form deliberately (its fold reads bytes
past the word length, and the reference's zeroed tail is what those
reads compare against — converting would diverge).

The pair's baseline run happened to catch the reference 4.4% slow
(87.9 vs its usual 91.8 MB/s), inflating it to 1.049x; ours stayed
flat across the pair (92.2 -> 91.5 MB/s, within noise). The
converted lexers' readings: sas 1.06x -> 1.23x, ecl 0.97x -> 1.04x;
d, visualprolog and coffeescript moved within their noise (the memset
was real but small next to their state machines; micro: d +4%,
visualprolog +5%).

The CI gate gained an absolute floor: a lexer measuring at or above
0.75x the reference on the runner is never a confident regression,
whatever the baseline read. tcmd's 33KB subset case reads 0.74-0.86
on the CI runner against 0.9-2.0 locally (a 1.96x local baseline made
the 0.55 relative threshold mathematically unreachable — the step-6
CI failed on it twice while its aggregate read a healthy 0.992-1.049).
Real slides still fail: they land below both the floor and the
relative threshold, and the aggregate gate covers collective drift.
The step-6 baseline was also an outlier-high local reading; this
step's regenerated baseline reads tcmd 1.021x / aggregate 0.977x.

## Per-lexer results

| lexer | cases | bytes | ref MB/s | ours MB/s | lex ratio | fold ratio | verdict |
| --- | --- | --- | --- | --- | --- | --- | --- |
| COBOL | 3 | 632 | 125.77 | 111.19 | 0.884 | 2.937 | loss |
| DMAP | 2 | 363 | 108.45 | 93.31 | 0.86 | 0.899 | loss |
| DMIS | 2 | 260 | 78.14 | 89.01 | 1.139 | 0.955 | win |
| PL/M | 2 | 335 | 187.62 | 129.48 | 0.69 | 0.72 | loss |
| SML | 2 | 523 | 102.24 | 78.83 | 0.771 | - | loss |
| TACL | 2 | 279 | 160.36 | 123.16 | 0.768 | 0.919 | loss |
| TAL | 2 | 309 | 134.24 | 122.36 | 0.911 | 0.713 | tie |
| a68k | 2 | 525 | 102.82 | 86.65 | 0.843 | - | loss |
| abaqus | 3 | 893 | 133.77 | 149.52 | 1.118 | 1.075 | win |
| abl | 4 | 2,489 | 102.12 | 100.43 | 0.983 | 0.879 | tie |
| ada | 4 | 1,574 | 93.53 | 99.47 | 1.063 | - | tie |
| apdl | 2 | 330 | 95.68 | 75.83 | 0.793 | 0.987 | loss |
| as | 1 | 299 | 60.74 | 61.28 | 1.009 | 0.927 | tie |
| asciidoc | 2 | 686 | 47.37 | 49.46 | 1.044 | - | tie |
| asm | 4 | 899 | 84.72 | 79.67 | 0.94 | 0.918 | tie |
| asn1 | 1 | 319 | 126.59 | 108.53 | 0.857 | - | loss |
| asy | 2 | 427 | 88.85 | 86.97 | 0.979 | 1.008 | tie |
| au3 | 4 | 1,161 | 25.27 | 21.89 | 0.866 | 1.096 | loss |
| ave | 2 | 286 | 79.08 | 75.06 | 0.949 | 0.759 | tie |
| avs | 2 | 392 | 91.58 | 79.98 | 0.873 | 0.948 | loss |
| baan | 3 | 642 | 80.37 | 49.42 | 0.615 | 0.672 | loss |
| bash | 17 | 4,173 | 76.95 | 95.64 | 1.243 | 0.967 | win |
| batch | 8 | 851 | 68.94 | 88.47 | 1.283 | - | win |
| blitzbasic | 1 | 243 | 60.14 | 76.0 | 1.264 | 1.418 | win |
| bullant | 2 | 386 | 142.63 | 110.66 | 0.776 | - | loss |
| caml | 2 | 520 | 101.02 | 93.41 | 0.925 | - | tie |
| cil | 2 | 401 | 107.64 | 98.19 | 0.912 | 0.979 | tie |
| clarion | 4 | 2,515 | 120.24 | 110.22 | 0.917 | 0.834 | tie |
| clarionnocase | 2 | 529 | 94.58 | 67.79 | 0.717 | 0.866 | loss |
| cmake | 7 | 1,077 | 112.44 | 79.92 | 0.711 | 0.89 | loss |
| coffeescript | 4 | 1,864 | 115.02 | 102.66 | 0.893 | 1.168 | loss |
| conf | 1 | 426 | 187.13 | 161.55 | 0.863 | - | loss |
| cpp | 42 | 8,824 | 54.26 | 59.58 | 1.098 | 0.702 | tie |
| cppnocase | 4 | 280 | 37.3 | 49.03 | 1.315 | 0.78 | win |
| csound | 2 | 350 | 89.04 | 82.0 | 0.921 | 0.976 | tie |
| css | 7 | 966 | 90.62 | 84.29 | 0.93 | 0.874 | tie |
| d | 6 | 2,611 | 116.59 | 103.8 | 0.89 | 0.951 | loss |
| dart | 4 | 906 | 100.26 | 93.0 | 0.928 | 1.065 | tie |
| dataflex | 3 | 1,087 | 99.97 | 92.52 | 0.925 | 0.989 | tie |
| diff | 4 | 747 | 730.14 | 646.16 | 0.885 | - | loss |
| ecl | 5 | 2,063 | 70.43 | 73.44 | 1.043 | 0.929 | tie |
| edifact | 3 | 270 | 204.21 | 160.98 | 0.788 | 0.401 | loss |
| eiffel | 1 | 433 | 114.18 | 113.16 | 0.991 | 1.048 | tie |
| eiffelkw | 1 | 186 | 103.2 | 99.89 | 0.968 | 0.788 | tie |
| erlang | 8 | 2,395 | 111.72 | 101.49 | 0.908 | 0.898 | tie |
| errorlist | 4 | 5,123 | 339.08 | 271.24 | 0.8 | - | loss |
| escript | 2 | 424 | 107.77 | 92.69 | 0.86 | 0.809 | loss |
| escseq | 2 | 400 | 465.15 | 420.35 | 0.904 | - | tie |
| f77 | 2 | 406 | 83.35 | 80.5 | 0.966 | 1.031 | tie |
| fcST | 2 | 480 | 89.41 | 88.73 | 0.992 | 1.037 | tie |
| flagship | 3 | 523 | 62.63 | 58.47 | 0.934 | 0.769 | tie |
| forth | 1 | 291 | 94.8 | 83.17 | 0.877 | - | loss |
| fortran | 4 | 2,109 | 86.06 | 75.21 | 0.874 | 0.969 | loss |
| freebasic | 2 | 579 | 66.21 | 76.48 | 1.155 | 2.234 | win |
| fsharp | 4 | 936 | 69.72 | 65.52 | 0.94 | 1.249 | tie |
| gap | 2 | 489 | 102.7 | 92.03 | 0.896 | 0.765 | loss |
| gdscript | 4 | 1,244 | 92.26 | 83.88 | 0.909 | 1.27 | tie |
| gui4cli | 2 | 336 | 128.4 | 112.36 | 0.875 | 0.929 | loss |
| haskell | 3 | 1,215 | 89.96 | 81.65 | 0.908 | 1.175 | tie |
| hollywood | 3 | 521 | 97.25 | 96.76 | 0.995 | 1.048 | tie |
| hypertext | 27 | 5,208 | 47.29 | 61.97 | 1.31 | - | win |
| ihex | 2 | 291 | 84.74 | 94.79 | 1.119 | 0.956 | win |
| indent | 1 | 91 | 5424.02 | 2056.5 | 0.379 | 0.801 | loss |
| inno | 4 | 1,205 | 132.08 | 103.15 | 0.781 | 0.984 | loss |
| json | 13 | 826 | 81.24 | 71.77 | 0.883 | 0.825 | loss |
| julia | 5 | 1,189 | 86.7 | 77.36 | 0.892 | 0.92 | loss |
| kix | 1 | 218 | 120.25 | 114.79 | 0.955 | - | tie |
| kvirc | 3 | 674 | 120.7 | 113.45 | 0.94 | 1.328 | tie |
| latex | 3 | 1,018 | 173.59 | 170.67 | 0.983 | 1.027 | tie |
| lisp | 2 | 532 | 145.28 | 123.33 | 0.849 | 0.742 | loss |
| literatehaskell | 3 | 614 | 103.07 | 87.97 | 0.853 | 1.095 | loss |
| lot | 2 | 306 | 139.88 | 276.06 | 1.974 | 1.205 | win |
| lout | 2 | 271 | 98.28 | 93.97 | 0.956 | 0.845 | tie |
| lua | 7 | 679 | 62.53 | 63.56 | 1.016 | 0.797 | tie |
| magiksf | 3 | 740 | 133.15 | 111.45 | 0.837 | 0.98 | loss |
| makefile | 3 | 270 | 226.57 | 227.53 | 1.004 | - | tie |
| markdown | 8 | 1,159 | 95.47 | 97.25 | 1.019 | - | tie |
| matlab | 3 | 863 | 73.01 | 77.24 | 1.058 | 1.072 | tie |
| maxima | 1 | 256 | 219.08 | 174.39 | 0.796 | - | loss |
| metapost | 4 | 1,538 | 94.54 | 92.44 | 0.978 | 0.74 | tie |
| mmixal | 1 | 236 | 117.65 | 119.04 | 1.012 | - | tie |
| modula | 4 | 645 | 37.94 | 99.9 | 2.634 | 1.016 | win |
| mssql | 3 | 853 | 84.53 | 81.28 | 0.962 | 0.779 | tie |
| mysql | 3 | 1,624 | 47.56 | 76.58 | 1.61 | 1.999 | win |
| nim | 4 | 1,022 | 97.84 | 95.61 | 0.977 | 1.265 | tie |
| nimrod | 3 | 411 | 238.13 | 165.3 | 0.694 | 1.222 | loss |
| nix | 4 | 857 | 102.01 | 92.73 | 0.909 | 1.092 | tie |
| nncrontab | 1 | 207 | 178.57 | 187.31 | 1.049 | - | tie |
| nsis | 6 | 1,408 | 89.48 | 93.07 | 1.04 | 1.029 | tie |
| null | 1 | 64 | 3814.7 | 1359.36 | 0.356 | - | loss |
| octave | 1 | 107 | 81.32 | 79.31 | 0.975 | 0.947 | tie |
| opal | 2 | 323 | 238.81 | 224.5 | 0.94 | - | tie |
| oscript | 2 | 1,014 | 91.17 | 77.84 | 0.854 | 0.984 | loss |
| pascal | 8 | 1,391 | 83.05 | 81.24 | 0.978 | 1.22 | tie |
| perl | 17 | 11,933 | 76.03 | 86.38 | 1.136 | 1.062 | win |
| phpscript | 2 | 105 | 30.47 | 52.55 | 1.725 | - | win |
| po | 2 | 356 | 124.32 | 114.27 | 0.919 | 0.86 | tie |
| pov | 2 | 879 | 107.05 | 108.38 | 1.012 | 1.068 | tie |
| powerbasic | 2 | 563 | 103.49 | 91.95 | 0.889 | 1.263 | loss |
| powerpro | 3 | 1,806 | 19.8 | 20.22 | 1.021 | 0.966 | tie |
| powershell | 6 | 714 | 108.23 | 96.64 | 0.893 | 0.886 | loss |
| props | 3 | 224 | 400.94 | 252.75 | 0.63 | 0.909 | loss |
| ps | 7 | 1,094 | 104.37 | 89.94 | 0.862 | 0.965 | loss |
| purebasic | 1 | 295 | 69.73 | 88.07 | 1.263 | 1.425 | win |
| python | 24 | 2,302 | 58.28 | 62.8 | 1.078 | 0.989 | tie |
| r | 7 | 1,322 | 101.35 | 101.6 | 1.002 | 0.931 | tie |
| raku | 7 | 3,094 | 32.64 | 29.51 | 0.904 | 0.989 | tie |
| rebol | 3 | 726 | 87.33 | 78.2 | 0.895 | 1.183 | loss |
| registry | 2 | 574 | 111.72 | 128.96 | 1.154 | 0.899 | win |
| ruby | 7 | 1,918 | 104.22 | 82.24 | 0.789 | 0.714 | loss |
| rust | 12 | 2,635 | 83.09 | 88.35 | 1.063 | 1.035 | tie |
| sas | 3 | 2,523 | 112.18 | 138.42 | 1.234 | 0.856 | win |
| scriptol | 3 | 693 | 165.18 | 96.68 | 0.585 | 0.732 | loss |
| sinex | 2 | 418 | 133.03 | 198.55 | 1.493 | 0.73 | win |
| smalltalk | 3 | 598 | 132.37 | 113.12 | 0.855 | - | loss |
| sorcins | 1 | 111 | 111.82 | 105.44 | 0.943 | - | tie |
| specman | 2 | 616 | 103.05 | 91.87 | 0.891 | 1.024 | loss |
| spice | 1 | 229 | 97.57 | 84.66 | 0.868 | - | loss |
| sql | 11 | 2,049 | 109.61 | 96.43 | 0.88 | 1.044 | loss |
| srec | 1 | 177 | 79.74 | 93.0 | 1.166 | - | win |
| stata | 2 | 431 | 94.57 | 98.29 | 1.039 | 0.822 | tie |
| tads3 | 5 | 2,260 | 124.94 | 105.52 | 0.845 | 0.754 | loss |
| tcl | 2 | 509 | 73.06 | 70.07 | 0.959 | - | tie |
| tcmd | 6 | 34,856 | 324.52 | 339.61 | 1.047 | 0.918 | tie |
| tehex | 1 | 114 | 101.35 | 122.42 | 1.208 | - | win |
| tex | 9 | 2,007 | 94.85 | 79.96 | 0.843 | 2.023 | loss |
| toml | 15 | 1,409 | 106.39 | 99.27 | 0.933 | - | tie |
| troff | 4 | 1,254 | 126.94 | 115.71 | 0.912 | 0.971 | tie |
| txt2tags | 3 | 818 | 71.3 | 63.77 | 0.894 | - | loss |
| vb | 7 | 1,124 | 81.46 | 96.84 | 1.189 | 1.19 | win |
| vbscript | 1 | 91 | 57.82 | 80.01 | 1.384 | 1.44 | win |
| verilog | 5 | 1,329 | 63.61 | 64.95 | 1.021 | 1.345 | tie |
| vhdl | 3 | 1,149 | 92.66 | 81.75 | 0.882 | 0.881 | loss |
| visualprolog | 5 | 4,013 | 63.99 | 47.58 | 0.743 | 0.935 | loss |
| x12 | 2 | 486 | 68.96 | 29.32 | 0.425 | 0.419 | loss |
| xml | 5 | 351 | 42.75 | 60.37 | 1.412 | - | win |
| yaml | 7 | 845 | 305.48 | 230.47 | 0.754 | 1.15 | loss |
| zig | 3 | 1,091 | 102.63 | 99.07 | 0.965 | 0.804 | tie |

## The ten biggest byte-weighted losses (Phase 6 priority order)

| lexer | bytes | ratio | ref → ours MB/s |
| --- | --- | --- | --- |
| errorlist | 5,123 | 0.8 | 339.08 → 271.24 |
| visualprolog | 4,013 | 0.743 | 63.99 → 47.58 |
| d | 2,611 | 0.89 | 116.59 → 103.8 |
| tads3 | 2,260 | 0.845 | 124.94 → 105.52 |
| fortran | 2,109 | 0.874 | 86.06 → 75.21 |
| sql | 2,049 | 0.88 | 109.61 → 96.43 |
| tex | 2,007 | 0.843 | 94.85 → 79.96 |
| ruby | 1,918 | 0.789 | 104.22 → 82.24 |
| coffeescript | 1,864 | 0.893 | 115.02 → 102.66 |
| inno | 1,205 | 0.781 | 132.08 → 103.15 |

## Reading the table

- **Wins (23):** DMIS, abaqus, bash, batch, blitzbasic, cppnocase, freebasic, hypertext, ihex, lot, modula, mysql, perl, phpscript, purebasic, registry, sas, sinex, srec, tehex, vb, vbscript, xml.
- **Ties (61):** TAL, abl, ada, as, asciidoc, asm, asy, ave, caml, cil, clarion, cpp, csound, css, dart, dataflex, ecl, eiffel, eiffelkw, erlang, escseq, f77, fcST, flagship, fsharp, gdscript, haskell, hollywood, kix, kvirc, latex, lout, lua, makefile, markdown, matlab, metapost, mmixal, mssql, nim, nix, nncrontab, nsis, octave, opal, pascal, po, pov, powerpro, python, r, raku, rust, sorcins, stata, tcl, tcmd, toml, troff, verilog, zig.
- **Losses (54):** every other lexer — the full list is the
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
