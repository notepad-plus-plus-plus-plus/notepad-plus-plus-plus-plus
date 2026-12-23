// First-party Phase-4 model data: generated, never hand-edited.
//
// The tables in this module are produced by the committed generator
// `tools/gen-lang-model.py` from licence-clean Wikipedia plain text
// (collected by `tools/fetch-corpus.py` into `tools/corpus-src/`;
// CC-BY-SA 4.0 with per-article attribution recorded in
// `tools/corpus-src/SOURCES.json` — see THIRD-PARTY-NOTICES.md §7).
// Every file carries its own provenance header describing the method;
// `REPORT.json` records the measured generation facts (class counts,
// holdout confidences).
//
// These tables are EncodeDetect original data (the algorithm and the
// statistics are ours; no upstream uchardet matrix was read or
// reproduced): MIT OR Apache-2.0, in contrast to the MPL-1.1 upstream
// ports isolated in `../lang_models/`.
//
// Activation: the SBCS models run in Modern mode always and in the
// compat pipeline only behind the `full-breadth` feature; the eight
// language models likewise (Modern always, compat via the feature).
// See `sbcs.rs` and `mbcs.rs` for the gating and `docs/compatibility.md`
// for the contract.

#![allow(clippy::all)]
#![allow(dead_code)]

pub mod armenian;
pub mod azerbaijani;
pub mod basque;
pub mod galician;
pub mod indonesian;
pub mod iso_8859_14;
pub mod kazakh;
pub mod koi8_u;
pub mod mac_roman;
pub mod mongolian;
pub mod welsh;
pub mod windows_874;

pub use armenian::*;
pub use azerbaijani::*;
pub use basque::*;
pub use galician::*;
pub use indonesian::*;
pub use iso_8859_14::*;
pub use kazakh::*;
pub use koi8_u::*;
pub use mac_roman::*;
pub use mongolian::*;
pub use welsh::*;
pub use windows_874::*;
