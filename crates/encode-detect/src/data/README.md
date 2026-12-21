# Data table provenance

The Rust source files in this directory are **generated data tables**
mechanically ported from the upstream uchardet project
(https://gitlab.freedesktop.org/uchardet/uchardet):

* `sm.rs` from `src/nsMBCSSM.cpp` and `src/nsEscSM.cpp`
* `freq.rs` from `src/JISFreq.tab`, `src/EUCKRFreq.tab`,
  `src/GB2312Freq.tab`, `src/EUCTWFreq.tab`, `src/JohabFreq.tab`
* `jp_context.rs` from `src/JpCntx.cpp`
* `lang_models/` from `src/LangModels/*.cpp` (120 sequence models over 35
  single-byte charsets, 38 Unicode language models)

Upstream uchardet and its tables derive from the Mozilla Universal
Charset Detector and carry the Mozilla tri-license (MPL 1.1 / GPL 2.0 /
LGPL 2.1), with portions Copyright (C) 1998-2001 Netscape Communications
Corporation and uchardet contributors (BYVoid, Jehan, and others; see
upstream's AUTHORS file).

These files contain numeric data derived from that source. Each file
records its origin and carries the required MPL 1.1 Exhibit A notice.
EncodeDetect elects the MPL 1.1 branch of the upstream tri-license for
this data: the files in this directory are distributed under the
Mozilla Public License 1.1 (see LICENSE-MPL-1.1 at the repository
root), while the rest of the crate is MIT OR Apache-2.0. MPL 1.1
section 3.7 (Larger Works) permits this file-level combination.
Redistribution and modification of this data must comply with the MPL;
keep this notice and the per-file headers intact.

The generation and verification tooling lives outside this crate (it
needs a reference checkout of upstream); the checked-in Rust data is the
authoritative artifact used by the build.

The complete provenance record for the whole project is
THIRD-PARTY-NOTICES.md at the repository root.
