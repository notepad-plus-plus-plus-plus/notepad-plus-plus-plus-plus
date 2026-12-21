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
LGPL 2.1), with portions Copyright (C) 1998/2001 Netscape Communications
Corporation and uchardet contributors (BYVoid, Jehan, and others; see
upstream's AUTHORS file).

These files contain numeric data derived from that source. Each file
records its origin. Redistribution and modification of this data must
comply with the upstream license terms; keep this notice and the
per-file headers intact.

The generation and verification tooling lives outside this crate (it
needs a reference checkout of upstream); the checked-in Rust data is the
authoritative artifact used by the build.

The project-wide license choice for TextDetect as a whole has not been
made yet and remains a decision for the project operators.
