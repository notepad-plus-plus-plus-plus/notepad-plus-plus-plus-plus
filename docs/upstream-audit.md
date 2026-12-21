# Upstream uchardet audit — reference for the TextDetect implementation

This document records the complete audit of upstream uchardet that was
performed before and during the Rust port. It is the engineering record of
what upstream does, why, and which behaviors TextDetect must preserve.

Upstream reference checkout: https://gitlab.freedesktop.org/uchardet/uchardet
(cloned with full history; 389 commits, 2011-07-10 through 2025-08-08).
The checkout is a development-time reference only. It is **not** a runtime
dependency of TextDetect and is never committed to this repository.

## 1. Upstream lineage

* 2001 — Mozilla "Universal charset detector" (Netscape Communicator code,
  ns* classes, tri-licensed MPL 1.1 / GPL 2.0 / LGPL 2.1).
* 2011 — BYVoid extracts uchardet: C API wrapper (`uchardet.h`) around the
  Mozilla detector, adds a CLI tool.
* 2015–2025 — Jehan and contributors rewrite most detection internals:
  per-language single-byte models generated from Wikipedia dumps
  (`script/BuildLangModel.py`), a generic Unicode language detector, CJK
  language classification, a new Big5 prober, candidate-list API, language
  weighting.

## 2. Upstream architecture

### 2.1 Public API (`uchardet.h`, `uchardet.cpp`)

| Function | Semantics |
| --- | --- |
| `uchardet_new` / `uchardet_delete` | detector lifetime |
| `uchardet_handle_data(ud, data, len)` | feed bytes; **no-op call when `len == 0`** (Issue #10 fix); returns non-zero only on allocation failure |
| `uchardet_data_end(ud)` | end-of-input; finalizes result |
| `uchardet_reset(ud)` | full state reset |
| `uchardet_get_charset(ud)` | deprecated; encoding of candidate 0, `""` when unknown |
| `uchardet_get_n_candidates(ud)` | number of reported candidates |
| `uchardet_get_encoding(ud, i)` | encoding name of candidate *i* |
| `uchardet_get_language(ud, i)` | language of candidate *i* (may be `NULL`) |
| `uchardet_get_confidence(ud, i)` | confidence of candidate *i* (0..1) |
| `uchardet_weigh_language(ud, lang, w)` | weight future results of a language |
| `uchardet_set_default_weight(ud, w)` | weight for unlisted languages |

`HandleUniversalDetector` (in `uchardet.cpp`) collects `Report(encoding,
language, confidence)` callbacks into a candidate list sorted by descending
confidence. Duplicate `(encoding, language)` pairs keep the higher
confidence. Language weights multiply confidences (`weight * confidence`),
default weight 1.0.

### 2.2 Orchestration (`nsUniversalDetector`)

`HandleData(buf, len)`:

1. If already done (`mDone`), return immediately.
2. `mGotData = true` when `len > 0`.
3. **BOM shortcut** (first non-empty call only, requires `len > 2`, or
   `len > 3` for the UTF-32 forms): `EF BB BF` → "UTF-8"; `FE FF` →
   "UTF-16"; `FF FE 00 00` → "UTF-32"; `FF FE` → "UTF-16"; `00 00 FE FF` →
   "UTF-32". Confidence 0.99, done immediately. Endianness is deliberately
   **not** stated (commit e5234d6 reverted the LE/BE suffixes).
4. Byte classification loop:
   * A byte with the high bit set **and** ≠ 0xA0 switches the input state to
     high-byte, destroys the escape prober, and creates the MBCS group
     prober (always) and the SBCS group prober (when the language filter
     allows non-CJK). The generic Latin-1 prober is **disabled upstream**
     (commented out) in favor of the per-language models.
   * 0xA0 (NBSP) sets `mNbspFound`.
   * In pure-ASCII state, ESC (0x1B) or `~{` switches to escape-ASCII
     state. `mLastChar` is only tracked for non-high bytes.
5. Escape state feeds the escape prober (whole buffer); high-byte state
   feeds the MBCS then SBCS group probers with the whole buffer. Any
   prober reaching certainty marks the detector done.

`DataEnd()`:

* No data at all → no report at all.
* Pure/escape ASCII: NBSP seen → "ISO-8859-1", else "ASCII"; confidence
  0.99 (this decision lives in `DataEnd`, not `HandleData` — Bug 101204
  fixed chunk-size-dependent results).
* Otherwise (high-byte): every group-prober candidate with confidence
  **strictly greater than 0.20** (MINIMUM_THRESHOLD) is reported through
  `Report`.

### 2.3 MBCS group prober (`nsMBCSGroupProber`)

Eight probers, created per language filter (default filter = all):

| idx | prober | encoding reported | language |
| --- | --- | --- | --- |
| 0 | UTF-8 | `UTF-8` | via language detection |
| 1 | Shift-JIS | `SHIFT_JIS` | `ja` |
| 2 | EUC-JP | `EUC-JP` | `ja` |
| 3 | GB18030 | `GB18030` | `zh` |
| 4 | EUC-KR | `UHC` | `ko` |
| 5 | Big5 | `BIG5` | `zh` |
| 6 | EUC-TW | `EUC-TW` | `zh` |
| 7 | Johab | `Johab` | `ko` |

Note: the EUC-KR prober reports **"UHC"** (commit 157de1d), and Big5 is
reported uppercase.

Input segmentation: only runs of high bytes (plus up to two adjacent ASCII
bytes on either side, the `mKeepNext` logic) are fed to the coding probers.
Isolated ASCII bytes are appended to per-prober code-point buffers for the
language detectors. A `(charset, language)` pair becomes a candidate when
`prober_confidence × language_confidence > 0.30` (CANDIDATE_THRESHOLD).
Only the UTF-8 prober decodes to Unicode, so only it carries the 39
language detectors (38 models + the CJK detector).

### 2.4 Coding state machines (`nsCodingStateMachine`, `nsPkgInt`)

Each encoding has a class table (byte → class, 4 bits packed) and a state
table (state × classFactor + class → next state), plus a per-class char
length table. Generic states: eStart=0, eError=1, eItsMe=2. Models:
UTF8, EUCJP, EUCKR, Johab, EUCTW, GB18030, SJIS (MBCS) and HZ,
ISO2022CN, ISO2022JP, ISO2022KR (escape). Char lengths: e.g. EUC-JP
classes produce 1/2/3-byte chars; GB18030 class 6 is length 2 (4-byte
forms are treated as 2+2 for frequency purposes only).

### 2.5 Character distribution analysis (`CharDistribution`)

For EUC-JP/SJIS (JIS table), EUC-KR, GB18030, EUC-TW and Johab (via
conversion to EUC-KR syllable indexes). Two-byte characters map to a
frequency order; `mFreqChars` counts orders below 512. Confidence:
`SURE_YES = 0.7` when `mFreqChars > mDataThreshold` and
`r = mFreqChars / ((mTotalChars - mFreqChars) * typicalRatio) >= 0.7`,
else `r`, else `SURE_NO = 0.01`. `mDataThreshold` is 4 (0 for the
preferred language). Enough data at 1024 chars. (Commit a7c5a16 dropped
the old 0.99 SURE_YES to 0.7.)

### 2.6 Japanese context analysis (`JpCntx`)

Hiragana two-character sequences (83×83 category table). SJIS hiragana is
`0x82 0x9F..0xF1`, EUC-JP `0xA4 0xA1..0xF3`. Confidence is
`(mTotalRel - mRelSample[0]) / mTotalRel`, or −1 ("don't know") below the
data threshold. SJIS/EUC-JP prober confidence is
`max(context, distribution)`.

### 2.7 Big5 prober (new implementation, commit cec8817)

No state machine: a manual two-byte scanner with six category counters
(symbol, ASCII letter, frequent, rare, graph, reserved). Invalid bytes
(single-byte outside 0x20–0x40 / 0x5C–0x60 / 0x7C–0x7E / letters /
0x81–0xFE, or a second byte outside the modeled ranges) immediately
reject the prober. Confidence is
`(freq + 0.5·rare − ascii − 2·reserved) / chars`. Several of the reserved
range checks are written so that some branches are unreachable (e.g. the
`0xA3` graph branch); the port preserves them exactly.

### 2.8 SBCS group prober (`nsSBCSGroupProber`)

122 probers over 120 generated `SequenceModel`s (plus the windows-1255
model used twice for logical/visual Hebrew and IBM-862 used twice):
Russian (6 charsets), Greek (3), Bulgarian (2), Hebrew (windows-1255
logical/visual via the Hebrew prober + IBM-862 logical/visual), Thai (2),
French, Spanish, Hungarian, German, Esperanto, Turkish, Arabic,
Vietnamese, Danish, Lithuanian, Latvian, Portuguese, Maltese, Czech,
Slovak, Polish, Finnish, Italian, Croatian, Estonian, Irish, Romanian,
Slovene, Swedish, Norwegian, English, Belarusian, Ukrainian, Serbian,
Macedonian, Catalan, Georgian (2).

The group applies `FilterWithoutEnglishLetters` (segments separated by
non-letters; a segment is kept when it contains a high byte, a space is
appended) and feeds **all active probers**. A prober hitting 0.95
confidence (after >1024 sequences) wins immediately; below 0.05 it is
deactivated. The group reports exactly **one** candidate: its best
prober.

`nsSingleByteCharSetProber`: order = `charToOrderMap[byte]`; illegal (255)
rejects the prober; control (254) counts `mCtrlChar`; orders below
`freqCharCount` count sequences into the 4-category precedence matrix
(positive/probable/neutral/negative), otherwise negative sequences.
Confidence (positive approach, commits 4f1c3ff/55b4f23/6436e1d/e0eec3b):

```
r  = (positive + probable/4 − negative×4) / totalSeqs / typicalPositiveRatio
r *= (totalChar − outChar − ctrlChar) / totalChar
r *= freqChar / totalChar
```

### 2.9 Hebrew logical/visual (`nsHebrewProber`)

Final-letter analysis (final Kaf/Mem/Nun/Pe/Tsadi) decides logical vs
visual order: score difference ≥ 5 decides, else the model confidences
(with ±0.01 dead zone), else final-letter sign, default logical. Names:
logical → "WINDOWS-1255", visual → "ISO-8859-8". IBM-862 logical/visual
probers use the model directly without the name prober.

### 2.10 Generic language detection (`nsLanguageDetector`, `nsCJKDetector`)

The UTF-8 prober decodes code points. Each of the 38 language models maps
code points to language-relative orders (binary search in a sorted
codepoint→order table) and scores two-character sequences with a
precedence matrix, very-frequent and low-frequent character ratios:

```
r  = (positive + probable/4 − negative×4) / totalSeqs
r *= (totalChar − outChar) / totalChar
r *= freqChar / (freqChar + outChar)
r *= 1 − |veryFreqRatio − model| / 4
r *= 1 − |lowFreqRatio − model| / 4
```

Controls, punctuation, and emoji are neutral and skipped. The CJK
detector classifies Hangul/Kana/Hanzi codepoint counts:
`confKo = hangul/all`, `confZh = hanzi/all`,
`confJa = (kana + hanzi/2)/all` (all = out + hanzi + hangul + kana).

### 2.11 Escape prober (`nsEscCharSetProber`)

Four escape state machines (HZ-GB-2312, ISO-2022-CN, ISO-2022-JP,
ISO-2022-KR). Any `eItsMe` wins immediately with confidence 0.99 and
language zh/ja/ko.

### 2.12 Latin-1 prober (`nsLatin1Prober`) — disabled upstream

Byte-class + class-pair model for windows-1252; confidence halved so
better detectors win. Present in the source but **not instantiated** by
`nsUniversalDetector` (commit d6c5c26). The Rust port implements it and
keeps it disabled, matching upstream behavior.

## 3. Feature inventory (complete)

Encodings reported by upstream (exact strings):

* Unicode: `UTF-8`, `UTF-16`, `UTF-32` (BOM or structural), `ASCII`,
  `ISO-8859-1` (ASCII + NBSP case).
* ISO-2022 family: `ISO-2022-JP`, `ISO-2022-KR`, `ISO-2022-CN`,
  `HZ-GB-2312`.
* Multibyte: `SHIFT_JIS`, `EUC-JP`, `GB18030`, `UHC` (EUC-KR content),
  `BIG5`, `EUC-TW`, `Johab`.
* Single-byte: `WINDOWS-1250/1251/1252/1253/1255/1256/1257/1258`,
  `ISO-8859-1/2/3/4/5/6/7/9/10/11/13/15/16`, `KOI8-R`, `IBM852`, `IBM855`,
  `IBM862`, `IBM865`, `IBM866`, `MAC-CENTRALEUROPE`, `MAC-CYRILLIC`,
  `CP737`, `GEORGIAN-ACADEMY`, `GEORGIAN-PS`, `TIS-620`, `VISCII`,
  `ISO-8859-8` (visual Hebrew via `WINDOWS-1255` model decision).

Languages (candidates may carry a language): ar, be, bg, ca, cs, da, de,
el, en, eo, es, et, fi, fr, ga, he, hi, hr, hu, it, ka, ko, lt, lv, mk,
mt, no, pl, pt, ro, ru, sk, sl, sr, sv, th, tr, uk, vi, zh, ja.

Not supported upstream (documented gaps that carry over): UTF-7, EBCDIC,
distinguishing windows-1252 from ISO-8859-1 on pure Latin text without
0x80–0x9F bytes (identical bytes), BOM-less UTF-16 with only non-Latin
text is unreliable (known-broken tests `ja:utf-16le`, `ja:utf-16be`),
ISO-8859-15 vs ISO-8859-1 confusions (`es:iso-8859-15`, `da:iso-8859-1`
known-broken), `he:iso-8859-8` (known-broken), GB18030 sample misdetects
as WINDOWS-1251/mk but GB18030 remains in the candidate list
(`zh:gb18030`).

Behavioral properties that must be preserved: incremental feeding with
64 KiB chunks (CLI behavior), shortcut thresholds (UTF-8: >256 multibyte
chars and confidence > 0.95; SB: >1024 sequences; CJK language: >4096
chars; language models: >2048 sequences), reset reusability, independent
concurrent instances (no shared state), `len == 0` no-op, BOM detection
requires the first non-empty chunk to be at least 3 bytes (4 for UTF-32
forms) — a deliberate upstream quirk.

## 4. Historical fixes that must not regress

| Commit | Year | Change | Regression test |
| --- | --- | --- | --- |
| 256d195 | 2015 | `uchardet_get_charset` never returns NULL; `""` on failure | empty input → no candidates |
| dc371f3/41f3b75/9d92570 | 2015 | iconv-compatible uppercase names | corpus assertions on exact names |
| 0289c2a | 2015 | ASCII distinguished from failure | `en/ascii.txt` → ASCII |
| 5ef6016 | 2015 | control chars stop detection early | ILL bytes → SB prober rejected |
| 4c8316f | 2015 | nearly-ASCII with NBSP is ISO-8859-1, not ASCII | NBSP-only high byte |
| e5234d6 | 2015 | UTF-16/UTF-32 names carry no endianness | BOM fixtures → `UTF-16`, `UTF-32` |
| 157de1d | 2016 | EUC-KR prober reports `UHC` | `ko/uhc.smi` → UHC |
| 98bf4d7 | 2017 | Bug 101204: chunk-size independence; ASCII decision in DataEnd | one-shot vs 1-byte chunks give same result |
| 94b10b9 | 2017 | Bug 101030: ISO-2022-JP buffer overflow | crafted escape sequences (memory safety inherent in Rust) |
| 5996bbd | 2017 | Bug 101033: i386 FP accuracy | f32 arithmetic throughout the port |
| 2694ba6 | 2019 | EUCTW table size overflow | EUC-TW corpus (bounds safety inherent in Rust) |
| 6c7f32a | 2020 | Issue #10: zero-length handle_data crash | `handle_data(&[])` no-op |
| 8118133/15fc8f0 | 2020 | candidate-list API | candidate list parity tests |
| 5257fc1/dac7cbd | 2021 | generic Unicode language detector on UTF-8 | UTF-8 language candidates parity |
| b725c0b | 2021 | nsCJKDetector | CJK language candidate parity |
| a7c5a16 | 2021 | CharDistribution SURE_YES 0.7 | confidence parity |
| b00c85a/bed459c | 2021 | UTF-8 confidence curve (0.5 per-char decay, 0.99 ≥ 6) | confidence parity |
| 0974920 | 2022 | Hebrew IBM-862 | `he/ibm862.*` corpus |
| cec8817 | 2022 | new Big5 prober | Big5 corpus + category quirks |
| 0fe51d3 | 2022 | Greek CP737 | `el/cp737.txt` |
| 7875272/d40e586 | 2022 | Georgian, Catalan | `ka/*`, `ca/*` corpus |
| bc93da8 | 2023 | Issue #32: binary search bounds in codepoint order lookup | fuzz-derived crafted codepoints |
| 9910941/baeefc0 | 2022-23 | codepoint buffer overflows → flush logic | long single-language runs > 1024 code points |
| ab1d2f1 | 2023 | long character sequences | large-input parity |
| 41d309e | 2022 | Russian UTF-8 support | `ru/utf-8.txt` language candidate |

## 5. Bug discovered during this port (December 2026)

While differentially testing long synthetic inputs, upstream uchardet
(both the `master` oracle build and a pristine rebuild) aborted with
glibc's `corrupted size vs. prev_size` heap error. An
AddressSanitizer build pinned it down:

```
ERROR: AddressSanitizer: heap-buffer-overflow, WRITE of size 4
    #0 nsUTF8Prober::HandleData          nsUTF8Prober.cpp:83
    #1 nsMBCSGroupProber::HandleData     nsMBCSGroupProber.cpp:383
```

Root cause: `nsMBCSGroupProber::HandleData`'s tail path — the block that
feeds the final high-byte run when the buffer ends inside one — calls
the UTF-8 prober's `HandleData` directly, *without* the pre-flush
(`codePointBufferIdx + sequenceLength > 1024`) and sub-segment loop that
upstream's issue-#33 fix (commit 9910941 and follow-ups) added to the
main feed path. When more than 1024 code points are pending, the prober
writes past the end of its 1024-entry buffer.

Trigger (verified): a file consisting of one long high-byte run with
more than ~1024 decodable code points and no trailing ASCII bytes, fed
in a single chunk. Upstream's own test corpus never ends a file inside a
high-byte run of that size, which is why upstream's CI does not see it.

TextDetect is immune (bounds-checked buffers, `unsafe` forbidden): the
tail path keeps upstream's single-call shape but pre-flushes pending
language data first, so the code-point buffer stays bounded. In the
regime where upstream does *not* overflow (pending code points + tail
length ≤ 1024) the behaviour is bit-for-bit identical to upstream
(verified differentially); in the overflow regime upstream is undefined
(it segfaults or corrupts allocator state — reproduced under ASan and
observed as SIGSEGV/"double free or corruption" in the plain build) and
TextDetect returns the well-defined outcome of upstream's algorithm
applied correctly. This is the single known behavioural divergence
class; regression tests
`tests/regression.rs::upstream_overflow_input_is_handled_safely` and
`tests/parity_exact.rs::upstream_overflow_regime_stays_well_defined`.

## 5b. Deterministic upstream quirks reproduced (not fixed)

Differential certification (see `docs/parity-certification.md`) verified
that these upstream behaviours are reproduced exactly:

- **Segment re-feed quirk**: the main feed path's sub-segment loop passes
  the loop-invariant `aBuf + start` on every iteration, so the first
  `min(1024, remaining)` bytes of any >1024-byte high-byte segment are
  re-processed and re-counted `ceil(len/1024)` times while bytes past
  1024 are never seen (`nsMBCSGroupProber.cpp:314-329`). Deterministic
  and memory-safe upstream behaviour — reproduced verbatim
  (`tests/parity_exact.rs::utf8_segment_refeed_quirk_is_reproduced`).
- The SM probers and Big5 receive each whole segment in a single
  `HandleData` call (`nsMBCSGroupProber.cpp:331-334`), never
  sub-segmented.
- The 39-duplicate candidate generation for non-Unicode MBCS probers
  (`CheckCandidates`), collapsed by the collector's `Report` dedup.
- Mixed f32/f64 arithmetic: the Big5 and CJK-ja confidences are computed
  in f64 and narrowed once (upstream's `0.5`/`2.0` double literals),
  the language detector's `fabs` factors in f64, everything else f32.
- `keepEnglishLetter` is carried on all 120 sequence models (80 true /
  40 false, matching upstream) even though the group filter ignores it,
  exactly like upstream.

## 6. Known-broken upstream tests (parity target, not "fixes")

`ja:utf-16le`, `ja:utf-16be` (BOM-less UTF-16 with Japanese content
detects as UTF-8), `es:iso-8859-15` (→ ISO-8859-1), `da:iso-8859-1`
(→ ISO-8859-15), `he:iso-8859-8` (→ WINDOWS-1255). Upstream's CTest skips
these. TextDetect reproduces upstream's actual outputs for these inputs
(recorded in the golden corpus) because the mission is replacement
parity; "improving" them would be a behavioral fork.

## 7. Licensing

Upstream files carry the Mozilla tri-license (MPL 1.1 / GPL 2.0 /
LGPL 2.1). The numeric model tables ported into TextDetect are data derived
from those files; each generated Rust table file records its upstream
origin and retains the required attribution notices (see
`crates/textdetect/src/data/README.md`, the corpus notice
`crates/textdetect/tests/CORPUS-PROVENANCE.md` and the file
`THIRD-PARTY-NOTICES.md` in the fixture
directories). The project-wide license decision for TextDetect itself
remains with the operator and is intentionally not made here.
