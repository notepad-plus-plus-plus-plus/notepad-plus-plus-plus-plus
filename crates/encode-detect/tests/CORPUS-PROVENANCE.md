# Test corpus provenance

The 158 data files under `corpus/` are verbatim copies of the
[uchardet](https://gitlab.freedesktop.org/uchardet/uchardet) project's
`test/` data directory at revision
`06029ec3340cdf6bf9a6a537dafb3f39eda0560e` (byte-identical; the
behavioural parity certification ran against exactly these files).

They are redistributed under the Mozilla Public License 1.1 (the
branch EncodeDetect elects from upstream's MPL 1.1 / GPL 2.0 /
LGPL 2.1 tri-license), with the upstream attribution:

> The Original Code is Mozilla Universal charset detector code.
> The Initial Developer of the Original Code is Netscape
> Communications Corporation. Portions created by the Initial
> Developer are Copyright (C) 1998-2001 the Initial Developer.
> All Rights Reserved.
> Contributor(s): BYVoid, Jehan, and other uchardet contributors.

The full license text is at the repository root
([`LICENSE-MPL-1.1`](../../../LICENSE-MPL-1.1)); the complete
provenance record is in
[`THIRD-PARTY-NOTICES.md`](../../../THIRD-PARTY-NOTICES.md).

The corpus is test data only: it never ships in the built libraries,
and the detection engine does not embed it.

## The Phase-4 samples (2026-12; not upstream copies)

The 14 files added by the Phase-4 breadth work
(`uk/koi8-u.txt`, `th/windows-874.txt`, `cy/iso-8859-14.txt`,
`{fr,de,it}/mac-roman.txt`, and `{hy,kk,az,mn,eu,gl,id,cy}/utf-8.txt`)
are a different provenance class: they are excerpts of Wikipedia
article plaintext collected through the Wikimedia API by the committed
`tools/fetch-corpus.py` (attribution: the per-article title lists in
`tools/corpus-src/SOURCES.json`; licence **CC BY-SA 4.0** — see
`THIRD-PARTY-NOTICES.md` §7).

Selection rules (the generator applies them reproducibly):

* every sample is cut from the **held-out third** of its source text —
  the tests measure detection, not memorisation of the training text;
* single-byte samples are chosen as the **high-byte-densest window**
  (the single-byte probers only see runs that contain high bytes —
  the engine's English-letter filter — so a representative sample
  carries the discriminating bytes);
* the cp874 sample additionally contains bytes from the 0x85–0x99 zone
  that TIS-620/ISO-8859-11 leave undefined, so the Thai charsets
  separate by rejection rather than by near-tie prober order;
* the Welsh ISO-8859-14 sample is the **accent-densest lines** of the
  held-out text (Welsh diacritics are under 1% of letters; a
  contiguous slice carries almost no ŵ/ŷ evidence) — genuine text,
  selected for evidence density.

The corpus remains test data only: it never ships in the built
libraries and the detection engine does not embed it.
