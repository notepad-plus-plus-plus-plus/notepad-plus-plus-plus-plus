# Third-party notices

EncodeDetect is an independent character encoding detection library.
Its original code — the detection engine, the FFI layer, the CLI, the
build system, the examples and this documentation — is licensed under
your choice of **MIT** or **Apache-2.0**
([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).

A small, narrowly-scoped set of files in this repository originates
from third-party sources and carries additional obligations. Those
obligations apply only to the listed files, not to the project as a
whole.

## Summary

| Material | Files | License |
| --- | --- | --- |
| Original EncodeDetect code | everything except the rows below | MIT OR Apache-2.0 |
| Detection data tables (numeric ports) | `crates/encode-detect/src/data/{sm,freq,jp_context,lang_models}` | MPL-1.1 |
| Verbatim compatibility header | `include/uchardet.h` | Mozilla tri-license, upstream notice preserved in the file |
| Test corpus (uchardet copies) | `crates/encode-detect/tests/corpus/**` (the 158 upstream files) | MPL-1.1 |
| Encoding label data (factual data) | `crates/encode-detect/src/encoding.rs` (label tables only) | factual data, permissive sources — see §4 |
| Charset-difference byte sets (factual data) | `crates/encode-detect/src/modern.rs` (tie-break byte sets only) | factual data, permissive sources — see §5 |
| TLD→region and region-profile data (factual data + first-party editorial) | `crates/encode-detect/src/hints.rs` (the `TLD_REGIONS` table and region profiles only) | factual data, permissive sources — see §6 |
| First-party generated models + their corpus samples | `crates/encode-detect/src/data/new_models/**`, `tools/corpus-src/**`, the Phase-4 corpus files in `tests/corpus/**` | derived statistics MIT OR Apache-2.0; source text CC-BY-SA 4.0 — see §7 |
| `encoding_rs` (runtime dependency of the optional bridge crate) | `crates/encode-detect-encoding-rs/Cargo.toml` (pinned `=0.8.44`, registry) | Apache-2.0 OR MIT, Mozilla — see §9 |

The Mozilla Public License 1.1 text is in
[LICENSE-MPL-1.1](LICENSE-MPL-1.1).

## Source of the third-party material

The first three categories above originate from the uchardet project
(<https://gitlab.freedesktop.org/uchardet/uchardet>, pinned revision
`06029ec3340cdf6bf9a6a537dafb3f39eda0560e`), which itself derives
from the Mozilla Universal Charset Detector. Upstream's source files
carry the Mozilla tri-license (MPL 1.1 / GPL 2.0 / LGPL 2.1) with the
following attribution:

> The Original Code is Mozilla Universal charset detector code.
> The Initial Developer of the Original Code is Netscape
> Communications Corporation. Portions created by the Initial
> Developer are Copyright (C) 1998-2001 the Initial Developer.
> All Rights Reserved.
> Contributor(s): BYVoid, Jehan, and other uchardet contributors.

Where material was taken from upstream, EncodeDetect elects the
**MPL 1.1** branch of the tri-license (expressly permitted by the
license headers' "Alternatively" clause). MPL 1.1 §3.7 keeps the rest
of the project distributable under MIT OR Apache-2.0 as a Larger
Work.

### 1. Detection data tables — `crates/encode-detect/src/data/**`

The generated Rust data tables are numeric ports of upstream's
generated tables (the numbers are identical; no upstream code is
linked or executed):

| EncodeDetect file | Upstream source |
| --- | --- |
| `src/data/sm.rs` | `src/nsMBCSSM.cpp`, `src/nsEscSM.cpp` |
| `src/data/freq.rs` | `src/JISFreq.tab`, `src/EUCKRFreq.tab`, `src/GB2312Freq.tab`, `src/EUCTWFreq.tab`, `src/JohabFreq.tab` |
| `src/data/jp_context.rs` | `src/JpCntx.cpp` |
| `src/data/lang_models/*.rs` | `src/LangModels/Lang*Model.cpp` |

Each file carries the required MPL 1.1 notice in its header. See also
[`crates/encode-detect/src/data/README.md`](crates/encode-detect/src/data/README.md).

These tables are what make EncodeDetect's detection results match the
established behaviour of this detector family (and its C ABI
compatibility interface) exactly. They are data, not program logic.

### 2. Verbatim compatibility header — `include/uchardet.h`

This file is upstream's own `src/uchardet.h`, kept byte-identical
(including its complete license block) so that existing uchardet
consumers compile and link unchanged. It is distributed under
upstream's tri-license; the notice is preserved in the file itself.

### 3. Test corpus — `crates/encode-detect/tests/corpus/**`

The 158 files are byte-identical copies of upstream's `test/` data at
the pinned revision. They are redistributed under the MPL 1.1 branch
of upstream's tri-license with the attribution above. See
[`crates/encode-detect/tests/CORPUS-PROVENANCE.md`](crates/encode-detect/tests/CORPUS-PROVENANCE.md).

### 4. Encoding label data — `crates/encode-detect/src/encoding.rs`

The label tables (the `LABELS` and `ENCODINGS` static data of the typed
encoding registry) are **factual data** assembled from public,
permissively-usable sources; no code was copied from any of them:

* the WHATWG Encoding Standard's machine-readable label list
  (<https://encoding.spec.whatwg.org/encodings.json>) for the
  encodings EncodeDetect shares with the WHATWG registry (verified
  against the file as of 2026-12; the label list is published factual
  data),
* the IANA Charset Registry
  (<https://www.iana.org/assignments/character-sets/>) for the
  preferred names and aliases of the encodings the WHATWG registry
  does not carry (EUC-TW, Johab, VISCII, the Georgian charsets, the
  IBM code pages, HZ-GB-2312, ISO-2022-CN/-KR),
* glibc's iconv alias table (public documentation of de-facto alias
  spellings) for spellings the registries don't fix, e.g.
  `mac-centraleurope`, `cp1361`.

Factual data (names and aliases of encodings) is not copyrightable
subject matter in these sources to the extent it is standard
nomenclature; the tables are included here as original selection and
arrangement in an original Rust registry. The label sets were
additionally filtered by first-party editorial decisions (the
WHATWG-fold deviations documented in the module): labels are only
carried where they unambiguously resolve to the detector's result
values.

### 5. Charset-difference byte sets — `crates/encode-detect/src/modern.rs`

The Modern-mode tie-break byte sets (the positions where ISO-8859-1
and ISO-8859-15 differ, the windows-1252 C1 area, and the
language-distinctive letter byte values per Cyrillic charset) are
**factual data** read off the published charset definitions (the same
registry sources as §4): which byte value maps to which character in
which charset is standard, published fact, and the sets record only
those relationships. No code or table was copied from any third
party; the *selection* of which differences are decisive evidence
(for example, excluding the fraction positions ¼ ½ ¾ as
ISO-8859-15 differentiators because they are common in ISO-8859-1
prose) is a first-party editorial decision, measured against the
labelled corpus and pinned by tests.

### 6. TLD→region table and region profiles — `crates/encode-detect/src/hints.rs`

The two-letter TLD strings in the `TLD_REGIONS` table are the
IANA ccTLD identifiers (the ISO 3166-1 alpha-2 country codes, as
published by IANA's root zone database and ISO's publicly
documented country-code list) — **factual data**: which string is
which country's ccTLD is published fact, and the table records only
those identifiers plus a region classification. The region taxonomy
(`Cis`, `Balkans`, `Nordic`, `SimplifiedChinese`, …) and the region
profiles (which languages and encodings a region typicalises, and
with which mild multiplier a prior tilts the ranking) are
**first-party editorial decisions** authored for EncodeDetect's own
model coverage (50 encodings, 38 languages), informed by public
geographic and charset-use knowledge; no third-party table was
copied, and every profile value is pinned by tests
(`tests/hints.rs` asserts the measured confidence lifts). Membership
facts that overlap with any other region-aware detector's table
(`ru` → a Cyrillic region, `cn` → a Simplified-Chinese region) are
unavoidable factual classification, not copying: a country's TLD and
its dominant script are facts.

### 7. First-party model corpus — Wikipedia plain text (CC-BY-SA 4.0)

The Phase-4 model tables (`src/data/new_models/**`) and their test
corpus samples are **derived statistics from Wikipedia article text**,
collected through the Wikimedia API by the committed
`tools/fetch-corpus.py`:

* **Source and licence**: article plaintext from the Wikipedia
  editions listed in `tools/corpus-src/SOURCES.json` (uk, th, cy, fr,
  de, it, hy, kk, az, mn, eu, gl, id). Wikipedia text is licensed
  **CC BY-SA 4.0**; the per-article title lists in SOURCES.json are
  the attribution record. The raw text is kept in
  `tools/corpus-src/*.txt` for reproducibility, and the corpus
  samples committed under `tests/corpus/` (koi8-u, windows-874,
  iso-8859-14, mac-roman, and the new languages' utf-8 files) are
  derived excerpts of the same articles, carrying the same licence
  obligation (CC-BY-SA 4.0 attribution/share-alike for the text
  content).
* **What was derived**: unigram frequency ranks, PMI-bucketed
  bigram categories and measured ratio facts, computed by the
  committed first-party generator `tools/gen-lang-model.py`. The
  numeric tables are statistics of the text, produced by
  EncodeDetect's own algorithm; **no upstream uchardet, chardetng or
  encoding_rs matrix was read or reproduced** (the roadmap's Phase-4
  rule). The generated `.rs` files carry MIT OR Apache-2.0 headers
  and record their source in-file; `REPORT.json` records the
  measured generation facts.
* **Factual data used**: the byte→character mappings of the KOI8-U,
  mac-roman (macintosh), windows-874 and ISO-8859-14 charsets (as
  published in the charset registries; consumed through Python's
  standard codecs) — the same factual-data category as §5.

### 7b. Derived ASCII order tables — Phase-6 layout transformation

The `ascii_orders: &'static [i32; 128]` tables now present in every
model file under `src/data/lang_models/` and `src/data/new_models/`
are a **compile-time layout transformation of the §1 tables**: each
entry is the binary-search result for that ASCII code point in the
same file's `char_order_table` (see `lang_detect::ascii_orders`). No
new values are introduced — the transformation is deterministic,
verified by a pinned test over every model and every ASCII code point
— and the MPL-1.1 notices and isolation of §1 cover them unchanged.

### 8. Dev-time comparison oracles — uchardet and chardetng

The Phase-5 accuracy bake-off (`tools/detect-bench/`, results in
`docs/accuracy.md`) compares EncodeDetect against the two reference
detectors. Both oracles are build-time comparison tools only —
never compiled into, linked with, or distributed as part of any
EncodeDetect artifact:

* **uchardet** at the pinned revision
  `06029ec3340cdf6bf9a6a537dafb3f39eda0560e` (MPL-1.1/GPL/LGPL as
  upstream) is cloned and compiled by `tools/build-oracle.sh` into a
  gitignored `tools/detect-bench/oracle/libuchardet.so`, driven
  through its public C API by `tools/detect-bench/bench.py` (the
  same pin the differential ABI suite uses).
* **chardetng** v1.0.0 (Apache-2.0 OR MIT) is fetched from crates.io
  by `tools/build-chardetng-oracle.sh` into a temporary out-of-tree
  project using the committed wrapper source
  `tools/detect-bench/chardetng-oracle-src/`. It never becomes a
  dependency of any crate in this repository.

The roadmap §11 invariant holds: comparison harnesses are dev-time
tooling, never engine dependencies.

### 9. The optional `encoding_rs` bridge dependency

The Phase-8 interop bridge crate
(`crates/encode-detect-encoding-rs`, roadmap §9) is the one place a
carried runtime dependency exists: `encoding_rs` 0.8.44 (by Mozilla,
Apache-2.0 OR MIT), the Rust implementation of the WHATWG Encoding
Standard, pinned exactly (`"=0.8.44"`) in the bridge's manifest and
reviewed against that version's published source.

The isolation guarantees:

* The bridge is a workspace member but **not** a default member —
  the engine, the FFI crates and every default workspace build link
  no third-party code; `encoding_rs` is pulled in only when the
  bridge crate is named explicitly or the full `--workspace` is
  built.
* No `encoding_rs` code is copied into this repository; the crate is
  consumed as a registry dependency. The behavioural reference for
  the mapping is the WHATWG Encoding Standard itself (label tables,
  decoder algorithms) — factual specification data.
* The published C ABI artifacts (`libtextdetect`, `libuchardet`, the
  CLI) do not depend on the bridge: no binary distribution links
  `encoding_rs`.
* `encoding_rs` carries its own licence and notice headers (WHATWG
  label data under its own terms inside that crate); users of the
  bridge crate are responsible for that crate's terms, as with any
  Rust dependency.

## About the engine

The detection engine (`crates/encode-detect/src/**` except `src/data/`)
is original Rust code written for EncodeDetect. It implements the
published statistical detection methodology of the Mozilla/uchardet
detector family (coding state machines, character-frequency and
sequence-precedence models, language models), and its output was
verified to match the pinned reference implementation exactly
([`docs/compatibility.md`](docs/compatibility.md)).

Behavioural equivalence with a reference implementation does not make
this repository's original code a copy of it, and no upstream code is
compiled, linked or executed here. Whether a court would treat any
particular reimplementation of published algorithms as a derivative
work is a legal question that cannot be answered definitively from
this repository alone; the numeric tables above are the one category
where material was taken directly, and they are licensed accordingly.

## Binary distributions

The prebuilt `libtextdetect` / `libuchardet` binaries compile the
MPL-1.1-covered data tables into the library. Redistributors of the
binaries must comply with MPL 1.1 §3.2–3.6 for that content: include
a copy of the MPL 1.1 text, the notice that the library contains
MPL-covered data derived from the Mozilla Universal Charset Detector
and uchardet, and make the corresponding source available. The CMake
install ships the license texts in `share/licenses/textdetect/` for
this purpose.
