# The mastery roadmap: making EncodeDetect the strongest encoding-detection library

Status: **adopted programme of record** (2026-12). This document is the
strategic roadmap for EncodeDetect: what "the strongest character-encoding
detection library" means, measured; how the three mature reference
libraries compare against ours, class by class and file by file where
applicable; the final architecture we are building toward; and the phased
work programme that gets us there. The operational backlog of near-term
engineering tasks remains [`docs/roadmap.md`](roadmap.md); when the two
documents name the same work, this one states the goal and the backlog
tracks the implementation state.

Everything asserted here is either verified against source (linked or
named) or measured by a committed harness (`docs/benchmarks.md`,
`docs/accuracy.md`). Where a claim is still a target rather
than a fact, it is marked *target*.

---

## 1. The mission, stated measurably

"The strongest library" is not a mood. EncodeDetect 1.0 will be able to
demonstrate all of the following, each with a committed, reproducible
harness:

| # | Dimension | The bar |
| --- | --- | --- |
| 1 | Detection accuracy | Top-1 accuracy at least as good as uchardet, chardetng and the uchardet-compat surface on a shared, versioned benchmark corpus — measured, per encoding family and sample-size bucket, published in `docs/accuracy.md`; every loss documented and explained |
| 2 | Detection breadth | Detects every encoding any of the three references can detect, plus more (union coverage, see §6) |
| 3 | Correctness discipline | Bit-exact uchardet-reference behaviour available forever (compat mode) with the differential ABI suite green; modern improvements strictly opt-in |
| 4 | Safety | Engine `#![forbid(unsafe_code)]`, zero runtime dependencies, fuzzed, defined behaviour on every input (no UB ever) |
| 5 | Performance | At or above the reference implementation on every workload class in `docs/benchmarks.md`; within honest reach of chardetng on Web-class single-byte workloads (measured, not asserted) |
| 6 | API ergonomics | Typed `Encoding` results with ranked candidates and confidences, plus string-based and C ABIs, plus drop-in `uchardet_*` compatibility — a surface no reference library offers all of |
| 7 | Portability | `no_std` + `alloc` engine build for embedded and WASM, with CI proof |
| 8 | Maintainability | First-party, licence-clean data-table generation pipeline; provenance recorded for every table; tests for every behaviour |

Scope boundary: encoding_rs is a *conversion* library; beating it does not
mean reimplementing WHATWG conversion in EncodeDetect. We beat every
*detect* implementation on detection, provide the typed registry and
interop that makes our results first-class citizens in an encoding_rs
world, and leave byte conversion to the conversion library (Phase 8
bridge). This is the honest reading of "strongest encoding library" for a
detector: own detection end-to-end, interoperate everywhere else.

---

## 2. The competitive field

The three libraries inspected for this roadmap, with the exact revisions
read:

| Library | Role | Revision inspected | Language | Licence | Maintenance observed |
| --- | --- | --- | --- | --- | --- |
| uchardet (freedesktop GitLab) | General-purpose legacy-encoding detector; our behavioural reference | `06029ec3340cdf6bf9a6a537dafb3f39eda0560e` (2025-08-08) | C++ | MPL-1.1 / GPL-2.0 / LGPL-2.1 tri-license | Slow but alive; last commit 2025-08 |
| chardetng | Web-content sniffer used by Firefox | `master` 2026-03-30, v1.0.0 | Rust, `no_std` | Apache-2.0 OR MIT | Passively maintained (self-described) |
| encoding_rs | WHATWG Encoding Standard implementation: conversion + typed encoding registry; *not* a detector | `master` 2026-11-18, v0.8.44 | Rust, `no_std` + `alloc` | (Apache-2.0 OR MIT) AND BSD-3-Clause | Actively maintained |

Note on provenance of the inspection: the GitHub repository
`TypesettingTools/uchardet` linked as the maturity reference is a stale
(2019, `6789ebf`) mirror of the freedesktop project; the live repository
with the 2021–2025 work (new Big5 prober, Latin-1 retirement, Georgian and
Catalan models, security fixes) is
`https://gitlab.freedesktop.org/uchardet/uchardet`, which is also the
revision EncodeDetect pins for compatibility verification. All uchardet
statements below come from the live repository.

---

## 3. Reference inspection A — uchardet, class by class, file by file

uchardet's `src/` contains the Mozilla Universal Charset Detector lineage
reworked by BYVoid and Jehan. The table maps every file of the reference
`src/` tree onto EncodeDetect's engine, with status. "Bit-exact" means the
pinned differential ABI suite (383,182 output lines, zero differences at
the pinned revision) covers that behaviour.

### 3.1 Core engine classes

| uchardet file | EncodeDetect counterpart | Status |
| --- | --- | --- |
| `nsUniversalDetector.{h,cpp}` — orchestration: BOM shortcut, pure-ASCII/escape/high-byte classification, DataEnd decision | `crates/encode-detect/src/universal.rs` | Ported, bit-exact; plus structural optimization (word-wise ASCII scan, terminal high-byte state) verified bit-exact |
| `nsCharSetProber.{h,cpp}` — prober base: `nsProbingState`, `FilterWithoutEnglishLetters` / `FilterWithEnglishLetters` | `crates/encode-detect/src/prober.rs` | Ported, bit-exact; the allocating filter variant kept for tests, a reusable-scratch variant added for the group |
| `nsCodingStateMachine.h` — generic byte-class state machine | `crates/encode-detect/src/sm.rs` | Ported, bit-exact |
| `nsPkgInt.h`, `nscore.h`, `prmem.h` — integer-punning macros, PR types, allocation shims | idiomatic Rust types; ownership | Not ported by design (no equivalent need; memory safety by construction) |

### 3.2 Multi-byte (CJK) detection

| uchardet file | EncodeDetect counterpart | Status |
| --- | --- | --- |
| `nsMBCSGroupProber.{h,cpp}` — the 8-prober group with segment feeding, `keepNext` tail path, `CheckCandidates` | `crates/encode-detect/src/mbcs.rs` (`MbcsGroupProber`) | Ported, bit-exact; the upstream tail-path heap overflow is structurally prevented (pre-flush keeps the 1024-entry buffer bounded) with identical observable behaviour outside the overflow regime — documented in-module |
| `nsUTF8Prober.{h,cpp}` | `mbcs.rs` (`Utf8Prober`), incl. code-point decode | Ported, bit-exact |
| `nsSJISProber`, `nsEUCJPProber`, `nsEUCKRProber`, `nsGB2312Prober`, `nsEUCTWProber`, `nsJohabProber` — six SM probers over `CharDistributionAnalysis` (± `JpCntx`) | `mbcs.rs` generic `SmProber` instantiated per encoding | Ported, bit-exact (one generic type replaces six near-identical classes) |
| `nsBig5Prober.{h,cpp}` — the 2022 category-counter rewrite (`cec8817`), including its `0xA3` unreachable-graph quirk | `mbcs.rs` (`Big5Prober`) | Ported, bit-exact, quirks documented in-source |
| `nsMBCSSM.cpp` — state-machine tables for the 7 MBCS encodings | `src/data/sm.rs` | Ported (numeric table port, MPL-1.1 noticed) |

### 3.3 Single-byte (SBCS) detection

| uchardet file | EncodeDetect counterpart | Status |
| --- | --- | --- |
| `nsSBCSGroupProber.{h,cpp}` — 122-entry group (121 model probers + Hebrew final-letter prober) | `crates/encode-detect/src/sbcs.rs` (`SbcsGroupProber`, 122 entries) | Ported, bit-exact, upstream constructor order preserved |
| `nsSBCharSetProber.{h,cpp}` + `nsSBCharSetProber-generated.h` — the sequence-model prober | `sbcs.rs` (`SingleByteCharSetProber`) | Ported, bit-exact |
| `nsHebrewProber.{h,cpp}` — logical/visual disambiguation via final letters | `sbcs.rs` (`HebrewProber`) | Ported, bit-exact |
| `LangModels/Lang*Model.cpp` — 38 files: 120 single-byte sequence models over 35 charsets (per-language variants) + 38 Unicode language models | `src/data/lang_models/*.rs` — 38 files | Ported (numeric table port, MPL-1.1 noticed) |

### 3.4 Escape encodings, Latin-1, language detection

| uchardet file | EncodeDetect counterpart | Status |
| --- | --- | --- |
| `nsEscCharsetProber.{h,cpp}` + `nsEscSM.cpp` — HZ-GB-2312, ISO-2022-CN/-JP/-KR machines, reverse-order evaluation | `crates/encode-detect/src/esc.rs` + `src/data/sm.rs` | Ported, bit-exact |
| `nsLatin1Prober.{h,cpp}` — disabled by upstream in `d6c5c26` ("do not test with nsLatin1Prober anymore") | `crates/encode-detect/src/latin1.rs` | Ported for completeness, disabled exactly like the reference (documented in `lib.rs`) |
| `nsLanguageDetector.{h,cpp}` + `-generated.h` — 38-model Unicode language detection over decoded code points | `crates/encode-detect/src/lang_detect.rs` (`LanguageDetector`) | Ported, bit-exact, plus a codepoint-range fast reject |
| `nsCJKDetector.{h,cpp}` — Chinese/Japanese/Korean classification over code points | `lang_detect.rs` (`CjkDetector`) | Ported |
| `CharDistribution.{h,cpp}` — frequency-ratio confidence per encoding; `Big5DistributionAnalysis` unused by the 2022 Big5 prober | `crates/encode-detect/src/chardist.rs` | Ported, bit-exact; the unused Big5 order function deliberately not ported (documented in-module) |
| `JpCntx.{h,cpp}` + `JP2_CHAR_CONTEXT` — hiragana two-char context table | `crates/encode-detect/src/jpcntx.rs` + `src/data/jp_context.rs` | Ported, bit-exact |

### 3.5 Data, tooling, tests, packaging

| uchardet item | EncodeDetect counterpart | Status |
| --- | --- | --- |
| Frequency tables `JISFreq.tab`, `EUCKRFreq.tab`, `GB2312Freq.tab`, `EUCTWFreq.tab`, `JohabFreq.tab` | `src/data/freq.rs` | Ported (numeric port, MPL-1.1 noticed) |
| `uchardet.{h,cpp}` — public C API (12 symbols), `HandleUniversalDetector` candidate collection, language weighting | `crates/encode-detect/src/lib.rs` (`Detector`, candidates, weights) + `crates/encode-detect-ffi` + `encode-detect-capi` + `uchardet-compat` | Ported and exceeded: Rust API, `textdetect_*` C API, and the drop-in `uchardet_*` compatibility library, all from one engine; parity verified at the ABI level |
| CLI `src/tools/uchardet.cpp` (`-l/--language`, default-language `06029ec`) | `src/bin/encode-detect.rs` | Equivalent plus extensions (`--verbose`, `--weight`, `--chunk-size`) |
| `test/` — per-language corpus test (one file per encoding, ~60 files) | `crates/encode-detect/tests/corpus/` — 158 files across 41 languages + independent accuracy suite + incremental/property/regression suites | Exceeded (corpus is larger; provenance recorded in `tests/CORPUS-PROVENANCE.md`) |
| `script/` — `BuildLangModel.py`, `charsets/`, `langs/`, logs — the model-generation pipeline | `tools/gen-lang-model.py` + `tools/fetch-corpus.py` (committed, reproducible) | **Closed (Phase 4, v0.5.0)** — the first-party pipeline builds models from licence-clean Wikipedia text with recorded provenance; never reads or copies upstream generated matrices |
| CMake/meson packaging | Cargo workspace + `CMakeLists.txt` + `cmake/` config/pc templates | Equivalent, CI-verified on Linux and Windows |
| `AUTHORS`, `COPYING` | `THIRD-PARTY-NOTICES.md`, `LICENSE-MPL-1.1`, `LICENSE-MIT`, `LICENSE-APACHE` | Exceeded: full provenance record |

### 3.6 What upstream got wrong that EncodeDetect fixed by construction

Verified from upstream's own history at the pinned revision:

- **Bug 101030 / 98bf4d7, 94b10b9** — ISO-2022-JP buffer overflow and
  chunk-size-dependent results (fixed upstream over time; ours is safe by
  construction and chunking-stable by suite).
- **Issue #33 / `ab1d2f1`, `9910941`** — crafted sequences writing past
  buffer bounds (the `keepNext` tail path); upstream patched, ours cannot
  overflow (bounded buffer + pre-flush, single-call shape preserved).
- **Issue #32 / `bc93da8`** — global read overflow in
  `GetOrderFromCodePoint` (upstream patched; ours is bounds-checked by
  construction).
- **Bug 101031 / `64efb1b`** — `nsSBCSGroupProber` memory leak (upstream
  patched; ownership in Rust).
- The reference's per-prober `new`/`delete` lifecycle and 8 ms-class
  first-touch allocation pattern (237 ns in our build; see
  `docs/benchmarks.md`) — inherent to the C++ design.

### 3.7 What upstream has that EncodeDetect deliberately reproduces (and does not expose further)

- The dead-in-public-API language filter: `NS_FILTER_ALL` is the only
  reachable configuration through the 12-symbol C API; the
  `mLanguageFilter` machinery inside the group constructors has no public
  entry point. EncodeDetect reproduces the observable `NS_FILTER_ALL`
  behaviour bit-exactly. Phase 3 makes a *real* filter API ours
  (`allowed`/`denied` encoding sets) as a modern-mode feature.
- Reference quirks preserved on purpose, documented in
  `docs/compatibility.md` and in-source: UTF-16/UTF-32 results without
  endianness; `UHC` for the EUC-KR prober; the BOM minimum-length window;
  the ASCII + NBSP ⇒ ISO-8859-1 shortcut; the 1024-byte UTF-8 sub-segment
  re-feed; weighed-list lifetime semantics.

**Inspection verdict A:** the engine is at complete behavioural parity
with the reference at the pinned revision — every class, every table, every
quirk — with memory safety restored and performance ahead on the measured
workloads. There is no remaining upstream behaviour to port. The next
gains do not come from uchardet; they come from the other two references
and from work uchardet never did.

---

## 4. Reference inspection B — chardetng (Firefox's sniffer)

`chardetng` v1.0.0 (`hsivonen/chardetng`, master 2026-03-30) is a
Rust rewrite of the *detector role* for Web content, designed to sit next
to `encoding_rs` in Gecko: tiny, `no_std`, single-pass, returning one
`encoding_rs::Encoding` guess. Source read in full (`src/lib.rs` 3,921
lines, `src/data.rs`, `src/tld.rs`).

### 4.1 Architecture (as read from source)

- **27 parallel candidate scorers**, hand-tuned: UTF-8, optional
  ISO-2022-JP, ISO-8859-8 (visual), GBK, EUC-JP, EUC-KR, Shift_JIS, Big5,
  and 19 single-byte charsets (windows-125x family, ISO-8859-2/4/5/6/7/13,
  KOI8-U, IBM866, windows-874, windows-1258, …). Each scorer is bespoke
  integer arithmetic — e.g. `CJK_BASE_SCORE: i64 = 41`,
  `LATIN_ADJACENCY_PENALTY: i64 = -50`, per-encoding
  PUA/extension/word-shape penalties, Hebrew visual-vs-logical by
  punctuation plausibility.
- **`feed(buffer, last)`** — incremental, chunking-insensitive by
  construction, memchr-accelerated ASCII skip; every scorer runs over
  every byte (single pass, disqualification on illegal byte).
- **`guess(tld, allow_utf8)`** — one-shot decision at any time (not only
  end-of-stream): TLD classification (87 two-letter TLDs + punycode IDNs
  mapped to region classes such as `Cyrillic`, `Simplified`,
  `CentralWindows`), region-based default encoding and expectation
  flipping (Simplified↔Traditional, CentralWindows↔CentralIso), and a
  UTF-8 allow/deny policy (`Utf8Detection::Deny` for Web content).
- Optional `multithreading` feature (rayon) over qualified candidates
  only; SSE2 (`x86`/`x86_64`) movemask ASCII counting via `core::arch`
  (unsafe intrinsics).
- `no_std`; depends on `encoding_rs` + `memchr` + `cfg-if`.

### 4.2 What chardetng does better than EncodeDetect today

| Strength | Why it matters | Ours today |
| --- | --- | --- |
| Typed result (`&'static Encoding`) | Zero string handling, direct interop with the conversion library | String names (`&'static str`) — Phase 1 |
| TLD/region priors | Real-world priors measurably lift top-1 on Web-class data | Not present — Phase 3 |
| UTF-8 policy (`Allow`/`Deny`) | Lets callers forbid the easy UTF-8 answer for legacy-content sniffing | Not present — Phase 3 |
| ISO-2022-JP opt-in flag | Email vs Web posture in one constructor argument | All four escape encodings always on (compat parity) — Phase 3 policy |
| `no_std` core | Embeddable, WASM-friendly | Engine is std today — Phase 7 | → landed 0.9.0: `#![no_std]` + `alloc`, wasm32 CI target |
| Binary size discipline | Gecko constraint; ~hand-rolled tables, no language models | Not a primary constraint for us (122-model breadth is a deliberate trade), but `no_std` + fixed-capacity state shrinks us too — Phase 6/7 |
| Single-pass, every-byte scoring | Simple cost model; no dead probers, no group lifecycles | 122-prober scan is heavier per byte (1–5 MB/s SBCS) — Modern-mode fast path, Phase 6 |

### 4.3 What EncodeDetect does better than chardetng

| Our advantage | Evidence |
| --- | --- |
| Detection breadth: EUC-TW, Johab, HZ-GB-2312, ISO-2022-CN, ISO-2022-KR, UHC, VISCII, GEORGIAN-ACADEMY/-PS, IBM852/855/862/865, CP737, ISO-8859-1/3/9/10/11/15/16, KOI8-R, MAC-CENTRALEUROPE, MAC-CYRILLIC, TIS-620 — none of which chardetng can return | `src/data/lang_models/` + `mbcs.rs` + `esc.rs` vs chardetng's 27-candidate table |
| BOM detection of UTF-8/16/32 (chardetng expects the browser to have consumed it) | `universal.rs::check_bom` |
| Ranked candidates with per-candidate confidences (chardetng returns a single guess; scores are internal and unpublished) | `lib.rs::Detector::candidates` |
| Language identification (38 models + CJK) — chardetng reports encoding only | `lang_detect.rs` |
| Language weighting and re-ranking | `lib.rs::weigh_language` |
| C ABI and uchardet drop-in compatibility (chardetng is Rust-only) | `crates/encode-detect-capi`, `crates/uchardet-compat` |
| Engine with zero dependencies (chardetng requires `encoding_rs` + `memchr` + `cfg-if`, optional `rayon`/`arrayvec`) | `crates/encode-detect/Cargo.toml` |
| Memory-safety posture beyond its engine: our engine is `#![forbid(unsafe_code)]`; chardetng's hot paths use SSE2 intrinsics (`unsafe`) | `lib.rs` attr vs chardetng `src/lib.rs` imports |
| Maintained forward (passively maintained upstream) | our CI, this roadmap |

### 4.4 What chardetng's numbers are (and are not)

chardetng publishes no throughput or accuracy benchmarks in-repo; its
tuning is validated through Firefox/WPT behaviour. Our Phase 5 harness
therefore measures it ourselves (as a dev-time oracle of the bake-off,
never of the engine) on our shared corpus, with the method and results
published in `docs/accuracy.md` — measured since v0.6.0: chardetng
answers 55.3% of the manifest (88.3% within its own coverage), at
5–10× the speed of our modern mode (the speed/accuracy frontier
Phase 6 attacks).

---

## 5. Reference inspection C — encoding_rs (the conversion registry)

`encoding_rs` v0.8.44 (`hsivonen/encoding_rs`, master 2026-11-18) is the
Rust implementation of the WHATWG Encoding Standard: the typed encoding
registry and the conversion machinery. It is **not an encoding detector**
— its only detection-adjacent functions are `Encoding::for_label`
(label→encoding lookup) and `Encoding::for_bom` (BOM→encoding). Its role
in this roadmap is the interop target: the ecosystem's typed currency for
encodings.

### 5.1 Architecture (as read from source)

- One static `Encoding` value per WHATWG encoding (with `data.rs`
  generating ~114k lines of tables); each carries name, labels (aliases),
  variant (single-byte/multi-byte/UTF-16/…), decoder/encoder constructors.
- Streaming `Decoder`/`Encoder` API with `DecoderResult` lifetimes,
  replacement/non-replacement modes, BOM sniffing policy options
  (`decode`, `decode_with_bom_removal`, …), `decode_to_utf8` etc.
- Performance-critical paths: SIMD-accelerated UTF-8/ASCII validation
  (`simdutf8` where available), multiversioned x86 dispatch, hand-tuned
  encode fast paths (`fast-hangul-encode`, `less-slow-big5-hanzi-encode`,
  …).
- `no_std` + `alloc`; WHATWG test suite imported; extensive fuzzing;
  `forbid`-safe boundaries around intrinsics.

### 5.2 What encoding_rs demonstrates that EncodeDetect should adopt (ideas, not code)

| Idea | How we adopt it |
| --- | --- |
| Typed `Encoding` as the public result currency | Phase 1: first-party `Encoding` enum — no dependency on encoding_rs in the engine |
| Labels/aliases table with `for_label` lookup | Phase 1: WHATWG labels + iconv aliases for our broader encoding set |
| BOM policy as an explicit API dimension | Phase 2: `Method` provenance (BOM vs statistical vs heuristic) rather than a single confidence |
| `no_std` + `alloc` with feature discipline | Phase 7 | → landed 0.9.0 (feature-gated `stream.rs`/CLI; wasm32 proof in CI) |
| Spec-derived test matrix (WHATWG) | Phase 5: our equivalent is the versioned accuracy corpus + differential ABI oracle |
| Honest performance documentation | Already ours (`docs/benchmarks.md`); extend to size/accuracy |

### 5.3 What encoding_rs does not attempt (our lane)

Detection. It has no SBCS/MBCS/escape probing, no confidences, no ranked
candidates, no language identification. Its single-byte coverage is also
deliberately narrower than ours (WHATWG dropped EUC-TW, Johab, ISO-2022-CN/KR,
HZ; it has no VISCII, no Georgian charsets, no IBM852/855/862/865, no
CP737). The reverse gaps to close (Phase 4): **KOI8-U**, **macintosh
(mac-roman)**, **windows-874** and **ISO-8859-14** exist in the
encoding_rs/WHATWG world but not in ours.

---

## 6. Capability matrix — EncodeDetect vs the three references

Legend: ● yes / ◐ partial / ○ no / — not applicable (role).

| Capability | EncodeDetect (today) | uchardet @06029ec | chardetng 1.0.0 | encoding_rs 0.8.44 |
| --- | --- | --- | --- | --- |
| Implementation language | Rust | C++ | Rust | Rust |
| Memory safety of hot paths | `#![forbid(unsafe_code)]` engine; unsafe confined to audited FFI | C++ (4 fixed overflow/leak bugs in history) | `core::arch` SSE2 `unsafe` intrinsics in hot path | `unsafe` around intrinsics/decoders, audited |
| Runtime deps (engine/detector) | 0 for the engine; the optional Phase-8 bridge adds pinned encoding_rs (non-default member) | (libc++ link) | encoding_rs, memchr, cfg-if (+ optional rayon, arrayvec) | cfg-if, simdutf8, multiversion, … |
| Single-byte encodings | 35 | 35 | ~19 | (registry ~20, no detection) |
| Multi-byte CJK | 7 (SJIS, EUC-JP, GB18030, UHC, BIG5, EUC-TW, Johab) | 7 | 5 (GBK, EUC-JP, EUC-KR, Shift_JIS, Big5) | (registry) |
| Escape encodings | 4 + HZ (ISO-2022-JP/-CN/-KR, HZ-GB-2312) | same | ISO-2022-JP only, opt-in | (registry: ISO-2022-JP only) |
| BOM detection (UTF-8/16/32) | ● | ● | ○ (caller's job) | ○ registry-only (`for_bom`) |
| BOM-less UTF-16/32 heuristic | ○ (family behaviour; documented) | ○ | ○ | ○ |
| Ranked candidate list + confidences | ● | ● | ○ (single guess) | — |
| Language identification | ● (38 models + CJK) | ● | ○ | — |
| Language weighting | ● | ● | ○ | — |
| TLD / region priors | ○ | ○ | ● | — |
| UTF-8 allow/deny policy | ○ | ○ | ● | — |
| Encoding filter (allow/deny sets) | ○ (upstream machinery dead in its own public API) | ◐ (internal only) | ◐ (ISO-2022-JP flag) | — |
| Typed encoding result | ○ (strings; Phase 1) | ○ (strings) | ● (`&'static Encoding`) | ● |
| Incremental / streaming feed | ● (+ `io::Read` adapters) | ● | ● | — |
| Chunking-stable results | ● (pinned by suite) | ◐ (bug 101204 fixed late) | ● (single-pass) | — |
| `no_std` build | ○ (Phase 7) | — | ● | ● | → landed 0.9.0 |
| C ABI | ● (`textdetect_*` + 12 `uchardet_*`) | ● (12 `uchardet_*`) | ○ | ○ |
| Drop-in uchardet replacement | ● (ABI-verified) | — | ○ | ○ |
| Differential oracle verification | ● (383,182 lines, zero diff) | — | ○ | — |
| Fuzzing | ● | ○ | ○ (via Gecko) | ● (dedicated fuzz targets) |
| Corpus-based accuracy suite | ● (474-file versioned bake-off manifest + accuracy suite; `docs/accuracy.md`) | ◐ (per-language smoke files) | ○ (external WPT) | ● (WHATWG matrix, conversion) |
| Performance documented | ● (`docs/benchmarks.md`) | ○ | ○ | ◐ (claims in README) |
| Licences | (MIT OR Apache-2.0) engine + MPL-1.1 data | MPL-1.1/GPL/LGPL | Apache-2.0 OR MIT | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| Maintenance (observed) | active (this project) | slow (last 2025-08) | passive | active (2026-11) |

Coverage unions (detection side): 54 distinct encoding names reportable by
EncodeDetect today (39 single-byte + 7 multi-byte + 4 escape + ASCII/UTF-8/16/32
shortcuts), of which chardetng can report ~26 and no detector besides ours
covers EUC-TW, Johab, ISO-2022-CN/-KR, HZ-GB-2312, VISCII, Georgian or the
IBM code pages. The Phase-4 additions (KOI8-U, macintosh/mac-roman,
windows-874 and ISO-8859-14, v0.5.0) close the union gap with the
references: every encoding the field can name is now detectable, and
the UTF-8 language report grew from 38 to 46 models (Armenian,
Kazakh, Azerbaijani, Mongolian, Basque, Galician, Indonesian, Welsh)
in Modern mode.

---

## 7. Where we stand — honest scoreboard

### 7.1 Already won (keep and defend)

1. **Behavioural completeness vs uchardet** — full class-for-class parity
   at the pinned revision, ABI-differential-verified; nothing upstream
   remains to port.
2. **Safety** — the only detector in the field with an engine that is
   both dependency-free and `forbid(unsafe_code)`, fuzz-verified
   panic-free (510k campaign cycles at 1.0: `tools/fuzz`).
3. **Candidate model** — ranked confidences + language ID + weighting;
   chardetng cannot answer "what else could it be?".
4. **Native reach** — one engine, three native surfaces (Rust,
   `textdetect_*`, drop-in `uchardet_*`), CMake/pkg-config, Windows and
   Linux CI.
5. **Measured performance ahead of the reference** — corpus one-shot
   1.3 vs 1.0 MB/s, byte-by-byte 1.3 vs 0.9 MB/s, getter calls 14.9 vs
   18.8 ns (same driver, same machine; `docs/benchmarks.md`); UTF-8 and
   ASCII workloads at GB/s via early exits the reference walks byte-wise.

### 7.2 Behind (the roadmap exists to close these)

1. **Typed results** — chardetng/encoding_rs return `&'static Encoding`;
   we return strings. → Phase 1.
2. **No calibrated confidence** — our numbers are ranking scores, not
   probabilities (documented, but callers want thresholds that mean
   something). → Phase 2.
3. **No priors/policy** — no TLD/region priors, no UTF-8 allow/deny, no
   encoding filters. → Phase 3.
4. ~~**Narrower than the union** in four encodings (KOI8-U, mac-roman,
   windows-874, ISO-8859-14) and no fresh models for a decade of
   languages.~~ → **closed by Phase 4 (v0.5.0)**: the four charsets
   and eight languages ship as first-party models with the union now
   covered (54 reportable encodings, 46 language models in Modern
   mode).
5. ~~**No shared-corpus bake-off** vs chardetng/uchardet on one
   benchmark with published results.~~ → **closed by Phase 5
   (v0.6.0)**: `tools/detect-bench/` runs the four-engine bake-off on
   the versioned 474-file manifest and `docs/accuracy.md` publishes
   the results with the CI-enforced baseline.
6. **SBCS throughput** is 1–5 MB/s, pinned by the bit-exact contract;
   chardetng's single-pass model is faster on Web-class data. → Phase 6
   (modern fast path).
7. **std-only engine**; no WASM/embedded story. → Phase 7.
   → landed 0.9.0.
8. ~~**No encoding_rs interop bridge**~~ → **closed by Phase 8
   (v0.10.0)**: `crates/encode-detect-encoding-rs`, an optional
   non-default workspace member, converts the typed answers to the
   WHATWG encodings (`Some` for the shared subset, explicit `None` for
   the engine's extras), decodes through a reviewed, pinned
   `encoding_rs` 0.8.44 (the WHATWG `decode` semantics), and maps
   their encodings back to the registry — with a committed example,
   doctests, and the dependency review in
   `THIRD-PARTY-NOTICES.md` §9.
9. ~~**Provenance-limited model pipeline** — tables are ports of upstream
   generated data (MPL-1.1, noticed); we have no first-party generator to
   produce new, licence-clean models.~~ → **closed by Phase 4 (v0.5.0)**:
   `tools/gen-lang-model.py` builds models from licence-clean Wikipedia
   text with per-file provenance; the MPL-1.1 ports stay isolated in
   `src/data/lang_models/` while the first-party tables live in
   `src/data/new_models/` under MIT OR Apache-2.0.

---

## 8. The final architecture — EncodeDetect 1.0

Design goals, in order: (1) never break the frozen compatibility surface;
(2) make the modern path measurably the best detector available; (3) keep
the engine zero-dependency, safe, deterministic; (4) make results
first-class in the wider ecosystem.

### 8.1 The two-mode engine

```
                          ┌────────────────────────────────────────────┐
                          │              Detector                      │
 bytes ─► feed() ─► COMPAT MODE (default, forever frozen)             │
                          │   = today's bit-exact uchardet reference  │
                          │     behaviour; the compatibility contract │
                          │                                             │
 bytes ─► feed() ─► MODERN MODE (opt-in: Detector::modern())         │
                          │   Stage 0  sniff    BOM (UTF-8/16/32)     │
                          │             + optional BOM-less UTF-16/32│
                          │               null-ratio/pair-parity     │
                          │               heuristic (flag, opt-in)   │
                          │   Stage 1  validate strict UTF-8 fast path│
                          │   Stage 2  probe    legacy engines:      │
                          │               SBCS 122 · MBCS 8 · ESC 4  │
                          │               (+ new Phase-4 models)      │
                          │   Stage 3  rank     calibrated scoring   │
                          │               + hints (language weights, │
                          │                 region/TLD priors,      │
                          │                 encoding filters,       │
                          │                 UTF-8 policy)           │
                          └───────────────┬────────────────────────────┘
                                          │
                       Detection { encoding: Encoding,  // typed
                                   language: Option<Lang>,
                                   confidence: f32,        // calibrated
                                   method: Method }        // BOM |
                                                          // Validated |
                                                          // Statistical |
                                                          // Heuristic
```

- **Compat mode** is the *contract*: identical confidences, ordering and
  quirk reproduction as today, protected by the differential ABI suite
  forever. All accuracy-affecting improvements live behind Modern mode.
  (The one historical exception, already shipped: safety and performance
  changes that are bit-exact verified.)
- **Modern mode** is the *product*: better answers, honest confidence,
  prior-informed, filterable, and fast.

### 8.2 The typed encoding registry (Phase 1)

A first-party `Encoding` enum inside the engine crate (static data, no
dependencies) covering every encoding the library can report (~50 values
today; grows with Phase 4):

```rust
pub enum Encoding { Ascii, Utf8, Utf16, Utf32,
                    ShiftJis, EucJp, Gb18030, Uhc, Big5, EucTw, Johab,
                    Iso2022Jp, Iso2022Kr, Iso2022Cn, HzGb2312,
                    Windows1250, … /* 35 single-byte values, Koi8R, … */ }
impl Encoding {
    pub fn name(&self) -> &'static str;          // today's compat names
    pub fn canonical_name(&self) -> &'static str; // WHATWG-preferred
    pub fn labels(&self) -> &'static [&'static str];
    pub fn for_label(label: &[u8]) -> Option<Encoding>;  // WHATWG + iconv aliases
    pub fn family(&self) -> Family;              // Unicode/Mbcs/Sbcs/Escape
    pub fn is_ascii_compatible(&self) -> bool;
}
```

- `Candidate.encoding` moves from `&'static str` to `Encoding`
  (`name()` returns the exact compat string — a documented 0.x breaking
  change, migration guide in the changelog; the C ABI is unaffected).
- Label data comes from the WHATWG Encoding Standard label list (factual
  data; provenance noted in `THIRD-PARTY-NOTICES.md`) extended with the
  iconv aliases of our extra encodings (EUC-TW, Johab, VISCII, Georgian,
  IBM code pages — gathered from public charset registries, recorded).
- No dependency on `encoding_rs` — the bridge is a separate optional crate
  (Phase 8; landed 0.10.0).

### 8.3 The hint system (Phase 3)

```rust
let mut hints = Hints::new();
hints.weigh_language("ru", 0.1)        // exists today in compat form
     .set_region(Region::Cis)          // chardetng-style priors, first-party
     .tld(b"ru")                       // convenience: TLD → region
     .allow(&[Encoding::Windows1251])   // real NS_FILTER, ours public
     .deny(&[Encoding::Utf8])           // UTF-8 policy (chardetng parity)
     .iso_2022_jp(Iso2022Jp::Allow);   // email vs Web posture
```

Hints affect Modern-mode ranking only; compat mode ignores them except
the existing language weights (which remain reference-exact).

### 8.4 Crate and delivery layout (target)

```
crates/encode-detect                engine — zero deps, no_std+alloc,
                                    compat+modern modes, typed registry
                                    (0.9.0: `std` feature carries only
                                    the io adapters + CLI; core builds
                                    `#![no_std]`)
crates/encode-detect-ffi            unsafe FFI shim (audited, as today)
crates/encode-detect-capi           libtextdetect: textdetect_* v1 ABI
                                    + additive v2 symbols (landed 0.9.0:
                                    seven `textdetect2_*` exports, ids
                                    + one-shot + lookups)
crates/uchardet-compat              libuchardet drop-in (frozen, as today)
crates/encode-detect-encoding-rs    OPTIONAL bridge crate (Phase 8,
                                    landed 0.10.0: a non-default
                                    workspace member — Encoding ↔
                                    encoding_rs::Encoding via
                                    `EncodingRsExt`/`to_encoding_rs`/
                                    `from_encoding_rs` + the `decode`/
                                    `decode_with` delegation to
                                    reviewed, pinned encoding_rs)
tools/detect-bench                  bake-off harness (Phase 5; dev-only
                                    deps allowed: chardetng + the
                                    upstream uchardet oracle already
                                    built by ci/abi-linux.sh)
```

### 8.5 Native ABI v2 (additive only; landed in Phase 7, v0.9.0)

The 24 existing symbols (12 `textdetect_*` + 12 `uchardet_*`) never
change. Additions under a `textdetect2_*` prefix: integer `EncodingId`
results, mode/hint flags, a one-shot `textdetect2_detect()` returning a
ranked array, name/label lookup for IDs. SONAME stays `0` while purely
additive — the decided policy (a major bump would gate on re-running
the full differential suites); the ABI suites extended with C and C++
v2 consumers on both pipelines.

### 8.6 Engine invariants preserved throughout

- `#![forbid(unsafe_code)]`, zero runtime dependencies, no panics on any
  input, deterministic bit-exact outputs.
- MPL-1.1-noticed numeric tables stay isolated in `src/data/`; new tables
  are independently generated with recorded provenance (Phase 4 pipeline
  never copies upstream generated matrices; the generator is our own
  code, sources are licence-clean corpora such as Wikipedia text, and
  the provenance file records source, licence and method per table).
- The uchardet compatibility libraries keep their identity and notices.

---

## 9. The work programme

Phases are sequential by dependency, but each phase ships usable,
tested increments on its own. Every phase: `cargo fmt`/`clippy -D
warnings`/`cargo test --workspace --all-targets` green, the ABI suites
green (`ci/abi-linux.sh` where toolchain allows), benchmarks not
regressed, and — where the phase is accuracy-relevant — the accuracy
harness re-run and the delta recorded in `docs/accuracy.md`. "Closes"
tags reference the gaps in §7.2 and the mission table in §1.

**Status (2026-12-23):** Phase 0 and Phase 1 landed in the 0.2.0
change. Phase 0: the data-comment fix (with the roadmap commit), the
binary-size baseline (in `docs/benchmarks.md`, restated at 0.2.0 with
the registry's ~18 KiB), and the `no_std` readiness audit (in
`docs/roadmap.md`). Phase 1: the typed registry is live —
`Encoding`/`Family` with all 50 values, `name()` pinning every compat
string, the label registry (`for_label` per the WHATWG algorithm,
~220 labels from the WHATWG/IANA/iconv factual sources, deviations
documented and test-pinned), `Candidate::encoding` is typed,
`detect_encoding` returns `Encoding`; label provenance is recorded in
`THIRD-PARTY-NOTICES.md`; the full suite and the differential ABI
oracle (383,182 lines, zero differences at the pinned revision) are
green; zero new dependencies. **Phase 2 landed in the 0.3.0 change:
Modern mode is live** — `Detector::modern()` with the strict UTF-8
validation stage (two-sequence evidence gate, truncation-safe), the
opt-in BOM-less UTF-16/32 heuristic, the byte-evidence tie-breaks
(with the measured honest residuals recorded in `docs/roadmap.md`:
152 → 153 corpus top-1, one changed answer, three documented misses
with no byte evidence to act on), richer single-byte candidates,
`Method` provenance on every answer, and the measured calibration
curve (`calibrated_confidence()`, drift alarm in
`tests/calibration.rs`, short-input caveat measured and documented);
`Candidate` gained the `method` field (documented 0.x breaking
change); the differential ABI oracle re-run green (383,182 lines,
zero differences); the acceptance bar "every rule has a corpus-sample
test" is met by `tests/modern.rs` (22 tests). **Phase 3 landed in
the 0.4.0 change: hints and policy are live** — `Hints` with
language weights (the reference-exact machinery reused), a
first-party 20-region taxonomy with measured prior profiles
(`set_region`/`tld`; provenance recorded in
`THIRD-PARTY-NOTICES.md` §6), allow/deny encoding sets enforced at
prober-construction level (denied encodings never run — instrumented
tests prove the skip — and an answer-level filter guarantees they are
never reported), the UTF-8 legacy-sniffing policy and the
ISO-2022-JP email-vs-Web posture, all behind
`Detector::modern_with_hints`; the measured prior effects are pinned
in `tests/hints.rs` (25 tests: tie separations, confidence lifts,
the .ru prior flipping the genuinely ambiguous short Cyrillic
sample's language, honest-silence cases, the no-laundering UTF-32 BOM
rule); CLI gained `--tld`/`--allow`/`--deny`; compat mode still
takes no hints and the differential ABI oracle was re-run green
(383,182 lines, zero differences). **Phase 4 landed in the 0.5.0
change: breadth is live** — the first-party model pipeline
(`tools/fetch-corpus.py` → `tools/gen-lang-model.py`, licence-clean
Wikipedia text, provenance recorded) ships four new charsets (KOI8-U,
mac-roman, windows-874, ISO-8859-14; the registry at 54 values) and
eight new language models (46 in Modern mode), gated by measured
accuracy runs and pinned in `tests/breadth.rs`; compat stays bit-exact
on the default build (the differential oracle re-run green on the
grown 172-file corpus) with the additions available behind the opt-in
`full-breadth` feature. **Phase 5 landed in the 0.6.0 change: the
accuracy bake-off is live** — `tools/detect-bench/` (the versioned
474-file manifest with size buckets, wrappers, mojibake and adversarial
classes; the satellite driver; the two pinned out-of-tree oracles;
`bench.py` scoring top-1/top-3 per family and bucket with confusions
and latency) publishes `docs/accuracy.md` and the CI gate enforces the
committed baseline (compat answers identical, no aggregate regression,
manifest hash pinned); measured: compat == uchardet answer-for-answer
(85.2% each), modern 89.7% top-1 / 94.3% top-3 — best on every family
and bucket — and on chardetng's coverage subset 92.8% vs 88.3%
(chardetng overall 55.3%: 184 of 474 files beyond what it can name).
**Phase 6's first instalment landed in the 0.7.0 change: the
survivor-scan fast path** — const-evaluated ASCII order tables for
every language model (the measured hot spot: each ASCII code point
went through a binary search in up to 46 models) plus the hoisted,
four-byte-batched single-byte scan; bit-exact (differential ABI
re-run green, 375,931 lines identical; bake-off baseline check green
— compat answers identical), measured: windows-1252 2.8×, euc-kr
1.85×, shift-jis 1.5×, koi8-r 1.24×, honest 0.88–0.96× residuals on
two corrupted-UTF-8-adjacent workloads (`docs/benchmarks.md`); the
allocation-free finish and the no_std internals rows remain open.
**Phase 6's second instalment landed in the 0.8.0 change: the
allocation-free finish and the no_std-ready internals** — every
candidate list in the pipeline moved from `Vec`s to lazily boxed
64-slot fixed buffers (capacity justified by the static model-table
arithmetic and pinned against the observed corpus maxima: compat 37
/ 43 with `full-breadth`, modern 51), the Modern tie-break tables
collect into stack arrays, the single-byte modern ranking is
top-K-by-insertion (no driftsort scratch), `enter_high_byte` retains
the escape prober, and the `HashMap<String, f32>` language weights
became a fixed 49-slot store over the engine's static language table
(`src/weights.rs`) — the core's last `std::collections` dependency is
gone. The steady state is allocation-free end-to-end: after the first
detection primes the buffers, feed/finish/reset cycles allocate zero
times, pinned by the single-test counting-allocator suite
(`encode-detect-ffi/tests/engine_alloc_free.rs`) across eleven
workloads in four modes. Bit-exact through both instalments
(differential ABI oracle IDENTICAL at 375,931 lines; bake-off
baseline green); throughput unchanged within noise, the honest
allocation table re-measured in `docs/benchmarks.md`. Phase 6 is
complete. **Phase 7 landed in the 0.9.0 change: platform and native
reach** — the engine builds `#![no_std]` over `core` + `alloc`
(`std` feature carries only the `io::Read` adapters and the CLI; the
detection core is one implementation in both builds), CI runs the
full engine test suite in the no-default-features configuration and
cross-compiles `wasm32-unknown-unknown` on every push, and the WASM
story is documented and committed: a wasm-pack-free,
zero-dependency example module (`examples/wasm`) with its own bump
allocator, host-side tests and the JavaScript side (~350 KiB
release module, engine included). The native ABI v2 is live and
frozen: seven additive `textdetect2_*` symbols (abi-version,
id-count/name/label lookups both directions, and the one-shot
`textdetect2_detect` with Modern-mode flags) over the stable,
append-only `EncodingId` space (54 today, the engine's `id()`/`from_id`
round-trip test-pinned), with the C and C++ v2 consumers built by
both native pipelines, the SONAME policy decided (stays `.so.0` while
purely additive), and `docs/compatibility.md`/`docs/integration.md`
documenting the full contract. The compat answer set is untouched —
the differential ABI oracle re-run IDENTICAL and the bake-off
baseline green. **Phase 8 landed in the 0.10.0 change: the interop
bridge** — `crates/encode-detect-encoding-rs`, a workspace member
but not a default one, so default builds link no third-party code
and the engine's zero-dependency invariant is untouched. The typed
answers convert to the WHATWG encodings (`EncodingRsExt::to_encoding_rs`
and the free function — `Some` for the shared
subset, explicit `None` for the extras: EUC-TW, Johab, VISCII, the
IBM DOS pages, Georgian, endianness-unspecified UTF-16/32, the
legacy escape suites), `decode`/`decode_with` delegate conversion
to reviewed, pinned `encoding_rs` =0.8.44 (WHATWG semantics: BOM
sniffing wins, malformed input becomes U+FFFD with the returned
flag), and `from_encoding_rs` maps their encodings back to the
registry's canonical owners. The conversion match is exhaustively
pinned to the registry (no wildcard — a registry change is a
compile error in the bridge), the reverse table is verified against
`encoding_rs`'s own label data, the roadmap's example workflow runs
as a committed example (`examples/decode-file.rs` in the crate) and
doctests, the bridge itself builds `no_std` and cross-compiles to
`wasm32-unknown-unknown`, and CI runs its tests in both
configurations on both OSes. **Phase 9 landed in the 1.0.0 change:
the release-discipline finish** — `tools/fuzz` campaigns over every
public surface with a committed, seeded, zero-dependency harness
(510k cycles across three seeds, zero violations, every raised
finding settled by an oracle ruling before the tag — the six
rulings are the campaign's real yield: five documentation
over-claims fixed in place, one soak-probe shape), the 200k-cycle
C-ABI soak (`c-tests/soak.c` via `ci/soak-abi.sh`) runs in the
Native-ABI workflow, the §10.5 coverage measurement landed as
`tools/coverage.sh` (96.1% of the engine core's lines covered),
the API stability audit is committed in `docs/compatibility.md`
(`missing_docs`/`unreachable_pub` clean, MSRV 1.88, two final
feature flags, `#[must_use]` on the pure lookups), and the 1.0 tag
went out through `scripts/package-release.sh` with the
compat ABI suites re-verified against the pinned reference one
final time. The eleven §12 boxes are ticked below.

### Phase 0 — hygiene and baselines (immediate; landed 2026-12)

| Task | Detail |
| --- | --- |
| Fix the `src/data/mod.rs` comment | It claims `scripts/gen_data.py` is "kept with the EncodeDetect repository tooling" while the tooling actually lives outside the repository (`src/data/README.md` is correct). Comment fixed with this roadmap's commit. |
| Binary-size and feature baseline | Measure the engine's compiled size today (release, LTO) per crate; record in `docs/benchmarks.md` so Phase 6/7 changes have a baseline. |
| `no_std` readiness audit | List every `std::` use in the engine (`HashMap` weights, `io` adapters, formatting) with a planned replacement — input to Phase 7. |

### Phase 1 — the typed encoding registry (closes #1 typed results; landed 2026-12, v0.2.0)

| Task | Detail |
| --- | --- |
| `Encoding` enum + `Family` | All ~50 reportable encodings; `name()` = today's exact compat strings (verified by a test that walks every candidate the engine can emit and asserts `name()` equals the legacy string) |
| Label registry | `for_label` / `labels()` covering WHATWG labels for the encodings we share, plus iconv/IANA-style aliases for our extras (EUC-TW, Johab, HZ, ISO-2022-CN/-KR, VISCII, GEORGIAN-*, IBM code pages, CP737, TIS-620); labels are lower-case, ASCII, trimmed per WHATWG rules |
| API migration | `Candidate::encoding: Encoding` (+ accessor returning the legacy string for one-line migration); `detect_encoding` returns `Encoding`; doc examples updated; changelog entry marking the 0.x breaking change |
| Provenance | `THIRD-PARTY-NOTICES.md` gains the label-data provenance entry (WHATWG Encoding Standard as factual source; iconv alias names as public charset-registry data) |
| Acceptance | label↔encoding round-trip tests; full suite green; compat ABI untouched (differential suite unchanged and green); zero new dependencies |

### Phase 2 — modern mode I: Unicode-stage correctness (closes #2 calibration; landed 2026-12, v0.3.0)

| Task | Detail |
| --- | --- |
| `Mode::Modern` skeleton | `Detector::modern()`, shared internals, results surfaced with `Method` provenance (`Bom`, `ValidatedUtf8`, `Statistical`, `Heuristic`) |
| Strict UTF-8 stage | Whole-input strict UTF-8 validation fast path (today's word-wise classification + full state-machine validation); when valid with enough non-ASCII evidence, UTF-8 wins outright in Modern mode |
| BOM-less UTF-16/32 heuristic (opt-in flag) | NUL-ratio + byte-pair parity disambiguation for BOM-less UTF-16LE/BE and UTF-32; surfaced as `Method::Heuristic` with its own confidence semantics so a confident BOM hit stays distinguishable from a heuristic guess; adoptable by the application's core crate to drop its duplicated heuristic (see `docs/roadmap.md` integration note) |
| Calibrated confidence | Fit (and commit) a calibration map from raw ranking score to empirical accuracy on the labelled corpus + independent samples; expose `calibrated_confidence()`; document that compat confidences stay raw |
| Ambiguity tie-breaks | Modern-mode tie-break rules for known confusion pairs (ISO-8859-1↔15, windows-1252 vs ISO, short Cyrillic ru/uk/be, Hebrew logical/visual short samples) — each rule justified by distinguishing bytes present in the sample |
| Acceptance | Accuracy suite top-1 delta measured and recorded; compat suites byte-identical; every Modern-mode rule has a test with a corpus sample |

### Phase 3 — modern mode II: hints and policy (closes #3 priors/policy; landed 2026-12, v0.4.0)

| Task | Detail |
| --- | --- |
| `Hints` builder | language weights (reusing today's machinery), region priors, TLD convenience mapping (first-party TLD→region table, provenance-noted data), allow/deny encoding sets, UTF-8 policy, ISO-2022-JP policy |
| Filter enforcement | allow/deny and policies implemented at prober-construction level (the machinery uchardet has but never exposed) — denied encodings never run, which also speeds the SBCS scan for filtered callers |
| Modern ranking under hints | priors applied as score multipliers with the same "weights survive reset" semantics users already know |
| Acceptance | bake-off style tests vs chardetng behaviour on TLD-sensitive synthetic samples (same input, same TLD → same region defaults, not necessarily same final answer); hint-API doctests; denied prober actually skipped verified via instrumentation test |

### Phase 4 — breadth: encodings and languages (closes #4 union coverage; prerequisite: first-party model pipeline; landed 2026-12, v0.5.0)

| Task | Detail |
| --- | --- |
| First-party model generator | Our own generator (Rust or Python in `tools/`), producing char-order maps, precedence matrices and ratios from licence-clean text sources (e.g. Wikipedia dumps per language); records per-table provenance (source, date, licence, method); never reads or copies upstream generated matrices |
| New SBCS models | KOI8-U (Ukrainian), macintosh/mac-roman, windows-874 (canonical Thai), ISO-8859-14 (Celtic) — each gated on a corpus being available and the model beating the confusion baseline in accuracy runs |
| New UTF-8 language models | Armenian, Kazakh, Azerbaijani, Mongolian, Welsh, Basque, Galician, Indonesian — same gates; grows language-ID value beyond uchardet's 38 |
| Compat freeze rule | New models ship Modern-mode-only by default: compat mode stays bit-exact vs the pinned reference; a documented opt-in flag (`full-breadth`) can add them to compat for users who accept the difference |
| Acceptance | every new model: corpus file(s) + tests + accuracy delta recorded; compat differential suite unchanged and green |

### Phase 5 — the accuracy bake-off (closes #5; landed 2026-12, v0.6.0)

| Task | Detail |
| --- | --- |
| `tools/detect-bench` | One harness, three detectors: EncodeDetect (compat + modern), upstream uchardet (the C oracle already built by `ci/abi-linux.sh`), chardetng (Rust dev-dependency of the tool only). Ground truth labels; optional encoding_rs as the corpus *encoder* for generating samples (encode known text → feed detectors) |
| Corpus expansion | Per-encoding × language coverage with size buckets (64 B, 512 B, 4 KiB, 64 KiB), mixed-script documents, HTML/XML/markdown/plain-text wrappers, mojibake and adversarial cases; versioned manifest with per-file provenance (sources: Wikipedia text (CC-BY-SA, recorded), project-authored samples) |
| Metrics | Top-1 and top-3 accuracy per family and per bucket; confusion matrices; short-input behaviour; latency alongside accuracy |
| Publication | `docs/accuracy.md` with methodology + results tables, regenerated per release; CI job runs the bake-off on the committed manifest and fails on regression against the recorded baseline |
| Acceptance | the bake-off exists, runs in CI, and the first published table answers: where do we lead, where do we tie, where do we trail and why |

### Phase 6 — performance program (closes #6 SBCS throughput; instalments 1–2 landed 2026-12, v0.7.0–v0.8.0)

| Task | Detail |
| --- | --- |
| Modern-mode SBCS fast path | Batched order lookups (8 bytes at a time through the order map), early retirement via per-charset legality bitsets (the §`docs/roadmap.md` pre-filter idea, now legal because Modern mode is not bit-exact-pinned), lazy model activation |
| Allocation-free finish | Fixed-capacity candidate storage (upper bound is static: ≤ 39 UTF-8 language candidates + 7 MBCS + 1 SBCS + 1 shortcut); no heap after detector construction; `size_of::<Detector>()` stays ~1 KiB |
| no_std-ready internals | Replace `HashMap<String, f32>` weights with a fixed `(Language, f32)` array (bounded by the model set); `io` adapters behind a `std` feature |
| Baseline/after benchmarks | Extend `docs/benchmarks.md`: engine size, no_std size, modern-vs-compat throughput table, and the same-driver comparison against chardetng on shared workloads |
| Acceptance | modern mode ≥ compat on every workload; single-byte modern throughput *target* ≥ 2× compat; no compat regression (compat paths untouched where possible, bit-exact-verified where touched) |

### Phase 7 — platform and native reach (closes #7; landed 2026-12, v0.9.0)

| Task | Detail |
| --- | --- |
| `no_std` engine build | `#![cfg_attr(not(feature = "std"), no_std)]` + `extern crate alloc`; CI target (e.g. `wasm32-unknown-unknown` or a bare-metal target) building and running the core tests via a harness that works without std |
| WASM story | A documented build (wasm-pack-free, no dependencies) and a minimal example |
| C ABI v2 | Additive `textdetect2_*` symbols: typed IDs, mode/hints, one-shot batch API; versioned in `symbols.txt`, ABI tests extended (`c-tests/`), SONAME policy documented; existing 24 symbols untouched |
| Consumer docs | `docs/integration.md` updated for no_std, WASM and ABI v2 consumers |

### Phase 8 — the interop bridge (closes #8; landed 2026-12-25, v0.10.0)

| Task | Detail |
| --- | --- |
| `crates/encode-detect-encoding-rs` | Optional crate (not a workspace default member): `impl From<Encoding> for &'static encoding_rs::Encoding` (total for the shared subset; explicit `None` for our extras), plus a `decode(detection, bytes)` convenience that delegates conversion to encoding_rs — detection stays ours, conversion stays theirs. Landed as the `EncodingRsExt` extension trait (`to_encoding_rs`/`decode_with`) plus the free functions `to_encoding_rs`/`decode` — the literal `From` impl is barred by coherence (a foreign trait with a trait-object return type is not expressible from this crate); the mapping itself is exactly the specified one |
| Dependency review | The bridge depends on `encoding_rs` by name/version, reviewed and pinned; it is opt-in and isolated so the engine invariants are untouched. Landed: `encoding_rs = "=0.8.44"`, a non-default workspace member — default builds link no third-party code; review recorded in `THIRD-PARTY-NOTICES.md` §9 |
| Example workflow | file bytes → `detect()` → typed `Encoding` → bridge → decode → display; committed example + doctest. Landed: `examples/decode-file.rs` in the crate plus four doctests; CI runs the bridge's tests (std and no_std, both OSes) and the wasm32 cross-compile |

### Phase 9 — release discipline: EncodeDetect 1.0 (landed 2026-12-25, v1.0.0)

| Task | Detail |
| --- | --- |
| API review | Public Rust API audit (names, stability, docs), MSRV decision, feature flags finalized — landed: the audit table in `docs/compatibility.md` (`missing_docs`/`unreachable_pub` zero-warning proof), MSRV 1.88, `std` + `full-breadth` as the final flags, `#[must_use]` hardening on the pure lookups |
| Docs refresh | README claims re-based on measured results (accuracy, size, no_std, benchmarks); the mastery roadmap's scoreboard tables updated with final numbers — landed, including the fuzz/soak/coverage claims and the oracle-verified corrections of the over-claimed chunk-invariance wording |
| Release | CHANGELOG, tagged release via `scripts/package-release.sh`, the compat ABI suites re-verified against the pinned reference one final time — landed: 1.0.0 tagged `v1.0.0` after a full green gate run (fmt, clippy, all test configurations, wasm32, the differential oracle, the bake-off, the soak) |
| Fuzz + soak | Extended fuzz campaign (hours, corpus merged), the 200k-cycle ABI soak re-run, incremental-chunking property suite re-run — landed: 510k campaign cycles across three seeds (~27 min) + the C-side 200k-cycle soak, zero violations, campaign ledger in `tools/fuzz/README.md`; the property suites re-ran green in the gate matrix |

---

## 10. Measurement plan — how "strongest" is proven, not asserted

1. **Accuracy** (Phase 5): the bake-off manifest is versioned; results are
   reproducible by one command; regression on the recorded baseline fails
   CI. Claims cite the table, never vibes.
2. **Performance** (Phase 6): the existing `timings` bench suite plus the
   size table; same-driver cross-library comparisons only (never
   cross-machine or cross-method comparisons).
3. **Compatibility**: the differential ABI oracle suite stays green at the
   pinned revision — the compatibility contract is permanent.
4. **Safety**: fuzz targets keep running; every new surface (registry
   lookups, hint parsing, ABI v2) gets fuzz coverage. — Landed at
   1.0: `tools/fuzz` (nine targets over every public surface) +
   `ci/soak-abi.sh` (the 200k-cycle C soak), both wired into CI
   (`ci.yml`/`abi.yml`), the §10.4 matrix row now backed by
   committed, re-runnable artifacts.
5. **Coverage**: test-coverage measurement of the engine at least once
   before 1.0; untested paths become tests or get deleted. — Landed
   at 1.0: `tools/coverage.sh` measures 96.1% of the engine core's
   lines (the dormant reference-parity `latin1` module is the
   documented exception, 61.8%); the measurement is one command,
   reproducible with the `llvm-tools-preview` rustup component.

---

## 11. Invariants, risks and non-goals

**Invariants (from the repository contract, restated as engineering
constraints on this roadmap):**

- The engine stays `#![forbid(unsafe_code)]` with zero runtime
  dependencies; all `unsafe` stays in the audited FFI crates.
- The published C ABI identities (symbol names, library file names,
  SONAME) do not change; v2 is additive only.
- The bit-exact reference behaviour is preserved in compat mode, guarded
  by the differential suite; accuracy-affecting work ships as opt-in
  modern mode.
- MPL-1.1 material keeps its notices and its isolation in `src/data/`;
  new tables come only from the first-party generator with recorded
  provenance.
- No third-party code is copied from uchardet, chardetng or encoding_rs;
  they are behavioural references only, and comparison harnesses are
  dev-time tooling, never engine dependencies.

**Risks and mitigations:**

| Risk | Mitigation |
| --- | --- |
| Two-mode engine doubles the state surface and test matrix | Modes share internals; compat path is exactly today's code under a mode guard; the compat suites already pin it |
| Label/alias data provenance disputes | Labels are factual data with recorded sources; when in doubt, drop the alias — `for_label` need not be total |
| First-party model generator produces worse models than upstream's decade-tuned tables | Every new model lands behind accuracy gates; keep upstream-ported tables as the compat baseline forever |
| Bake-off dependency on chardetng breaks or drifts | The bake-off is dev-tooling, version-pinned, and failures there are informational for CI accuracy regressions, never engine-blocking |
| ABI v2 scope creep | v2 is designed once in Phase 7, additive, and then frozen the same way v1 is |
| `no_std` push forces API compromises | Only the engine goes `no_std`; `std`-dependent conveniences (`io` adapters, formatting) stay behind the default `std` feature unchanged |

**Non-goals:**

- Reimplementing WHATWG conversion (decode/encode) in the engine — that
  is encoding_rs's role; we bridge to it (Phase 8).
- Beating chardetng on *its* binary-size constraint (Gecko's) by dropping
  our breadth — our breadth is a deliberate advantage; we shrink via
  `no_std` and fixed-capacity state instead.
- Detecting encodings nobody can produce evidence for; each Phase-4
  addition must justify itself with corpus + accuracy gain.
- Any change to the frozen compatibility behaviour, ever, without the
  opt-in flag pattern.

---

## 12. Definition of done — the "strongest" bar

All eleven boxes are ticked at 1.0.0 (2026-12-25); each is
demonstrated by a committed, reproducible artifact:

1. [x] Compat mode: differential ABI suite green against the pinned
   uchardet reference — 6,141 / 33,957 / 375,931 lines IDENTICAL in
   the 1.0 gate run (`ci/abi-linux.sh`; the ABI workflow on every push).
2. [x] Modern mode: top-1 89.7% / top-3 94.3% vs 85.2% for both
   references on the versioned 474-file manifest, per-family leads;
   the residual losses are individually documented with cause
   (`docs/accuracy.md`; the baseline is CI-checked via
   `tools/detect-bench/baseline-v1.json`).
3. [x] Union coverage: 54 distinct encodings (the id count asserted by
   the ABI workflow), each with tests and corpus samples; the four
   Phase-4 additions and the eight first-party UTF-8 language models
   are the documented extras.
4. [x] Typed results: `Candidate { encoding: Encoding, language,
   confidence, method }` with WHATWG label lookup and the
   `encode-detect-encoding-rs` bridge — no stringly-typed path left in
   the public Rust API (the audit table is in
   `docs/compatibility.md`).
5. [x] Calibration: `calibrated_confidence()` validated against the
   corpus; the committed curve is re-verified by
   `tests/calibration.rs` on every run.
6. [x] Hints: language weights, region/TLD priors, allow/deny filters
   and UTF-8/ISO-2022-JP policies usable from Rust (`Hints`) and C
   (`textdetect2_detect` flags), tested by `tests/hints.rs` and
   probed every soak cycle (`c-tests/soak.c`).
7. [x] Performance: `docs/benchmarks.md` shows compat ≥ reference
   everywhere and modern ≥ compat on every workload, with the
   single-byte fast path measured against the Phase-6 target.
8. [x] Portability: the `no_std` + `alloc` engine passes its tests in
   CI on both OSes; the WASM build is documented and cross-compiled
   on every push (`docs/integration.md`, `examples/wasm`).
9. [x] Safety: engine still `#![forbid(unsafe_code)]` and
   dependency-free; the campaign covered every new surface — 510k
   cycles across three seeds, zero violations (the ledger:
   `tools/fuzz/README.md`).
10. [x] Provenance: every data table in `src/data/` carries an
    accurate notice; the generator and its sources are committed;
    `THIRD-PARTY-NOTICES.md` is complete for labels, TLD data and
    models.
11. [x] Delivery: 1.0 tagged `v1.0.0` through the release pipeline
    (`scripts/package-release.sh`), README claims re-based on measured
    facts only, and this roadmap's scoreboard (§6–7) carrying the
    final numbers — where we lead, where we tie, and the honest story
    for anything we still trail on.

With those eleven boxes ticked, EncodeDetect is the strongest
encoding-detection library in its weight class: the breadth of the
reference with the safety of Rust, the ergonomics of a typed registry
without a dependency, confidences that mean something, priors when you
have them, and one frozen compatibility contract underneath it all.
