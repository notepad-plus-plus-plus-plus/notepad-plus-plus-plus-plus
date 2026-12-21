# Third-party notices

TextDetect is an independent character encoding detection library
written in Rust. Its original code is licensed under the MIT or
Apache-2.0 licenses at the recipient's choice. Some files in this
repository derive from third-party sources and carry additional
obligations, documented exhaustively below.

## Licensing overview

| Material | Files | License |
| --- | --- | --- |
| Original Rust engine, FFI layer, CLI, tests, examples, docs | everything except the rows below | MIT OR Apache-2.0 |
| Mechanically ported detection data tables | `crates/textdetect/src/data/**` | MPL-1.1 (elected from the Mozilla tri-license) |
| Verbatim uchardet public header | `include/uchardet.h` | MPL-1.1 / GPL-2.0+ / LGPL-2.1+ tri-license, upstream notice preserved |
| Test corpus copied from upstream | `crates/textdetect/tests/corpus/**` | MPL-1.1 (elected from the Mozilla tri-license) |

The MIT and Apache-2.0 texts are in [`LICENSE-MIT`](LICENSE-MIT) and
[`LICENSE-APACHE`](LICENSE-APACHE); the Mozilla Public License 1.1
text is in [`LICENSE-MPL-1.1`](LICENSE-MPL-1.1).

## Upstream uchardet

**Source**: <https://gitlab.freedesktop.org/uchardet/uchardet>
**Pinned reference revision**:
`06029ec3340cdf6bf9a6a537dafb3f39eda0560e`

Upstream uchardet and its detection tables derive from the Mozilla
Universal Charset Detector. Upstream's source files carry the Mozilla
tri-license (MPL 1.1 / GPL 2.0 / LGPL 2.1) with the following
attribution:

> The Original Code is Mozilla Universal charset detector code.
> The Initial Developer of the Original Code is Netscape
> Communications Corporation. Portions created by the Initial
> Developer are Copyright (C) 1998-2001 the Initial Developer.
> All Rights Reserved.
> Contributor(s): BYVoid, Jehan, and other uchardet contributors.

TextDetect used the pinned upstream revision as its behavioural
reference and compatibility target. Where material was taken from it,
TextDetect elects the **MPL 1.1** branch of the tri-license
(expressly permitted by the license headers' "Alternatively" clause),
keeping the rest of this project free under MIT OR Apache-2.0
(MPL 1.1 §3.7, Larger Works).

### 1. Ported detection data tables

The generated Rust data tables in `crates/textdetect/src/data/` are
mechanical ports of upstream's generated tables (numeric content only;
no upstream code is linked or executed):

| TextDetect file | Upstream source |
| --- | --- |
| `src/data/sm.rs` | `src/nsMBCSSM.cpp`, `src/nsEscSM.cpp` |
| `src/data/freq.rs` | `src/JISFreq.tab`, `src/EUCKRFreq.tab`, `src/GB2312Freq.tab`, `src/EUCTWFreq.tab`, `src/JohabFreq.tab` |
| `src/data/jp_context.rs` | `src/JpCntx.cpp` |
| `src/data/lang_models/*.rs` | `src/LangModels/Lang*Model.cpp` |

Each file carries an MPL 1.1 notice in its header with the upstream
attribution. See also
[`crates/textdetect/src/data/README.md`](crates/textdetect/src/data/README.md).

### 2. Verbatim public header

`include/uchardet.h` is upstream's own `src/uchardet.h`, kept
byte-identical (including its complete license block) so that
existing uchardet consumers compile and link unchanged. It is
distributed under upstream's tri-license; the notice is preserved in
the file itself.

### 3. Test corpus

The 158 files under `crates/textdetect/tests/corpus/` are verbatim
copies of upstream uchardet's `test/` data at the pinned revision
(byte-identical; the parity certification ran against exactly these
files). They are redistributed under the MPL 1.1 branch of upstream's
tri-license with the attribution above. See
[`crates/textdetect/tests/CORPUS-PROVENANCE.md`](crates/textdetect/tests/CORPUS-PROVENANCE.md).

### 4. Behavioural reference

The detection engine itself is original Rust code. Upstream served as
the behavioural specification: the certified parity guarantees that
for the same inputs TextDetect reports the same candidates,
languages, confidences and ordering as the pinned upstream revision
wherever upstream behaviour is defined. Algorithms and constants were
reimplemented from close study of the upstream sources; the numeric
tables above are the only mechanically copied material.

## Binary distributions

Binaries of TextDetect (libtextdetect / libuchardet built by this
repository) compile the MPL-1.1-covered data tables into the library.
Redistributors of the binaries must comply with MPL 1.1 §3.2–3.6 for
that content: include a copy of the MPL 1.1 text, the notice that the
library contains MPL-covered code derived from the Mozilla Universal
Charset Detector and uchardet, and make the corresponding source
available. The CMake install ships the license texts in
`share/licenses/textdetect/` for this purpose.
