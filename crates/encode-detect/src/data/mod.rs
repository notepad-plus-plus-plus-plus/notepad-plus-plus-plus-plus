//! Data tables mechanically ported from upstream uchardet.
//!
//! See `README.md` in this directory for provenance and licensing. The
//! tables were generated from a reference checkout of upstream uchardet
//! and verified against a dump of the upstream C++ tables; the
//! generation tooling lives outside this repository and the checked-in
//! Rust data is the authoritative artifact used by the build.

pub mod freq;
pub mod jp_context;
pub mod lang_models;
pub mod sm;
