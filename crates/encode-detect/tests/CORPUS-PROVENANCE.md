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
