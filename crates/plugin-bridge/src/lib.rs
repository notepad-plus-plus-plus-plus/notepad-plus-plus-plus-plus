//! The Notepad++ plugin bridge.
//!
//! This crate hosts the compatibility layer that lets existing
//! Notepad++ plugin DLLs load into Notepad and work against this
//! application without source changes. The end-to-end design lives in
//! `docs/plugin-bridge.md`; this crate implements it milestone by
//! milestone.
//!
//! Milestone status:
//!
//! - **M0 (done): `abi` + `marshal`.** The wire format is locked: every
//!   `#[repr(C)]` structure a plugin can see, the message/notification
//!   constants generated from the reference headers, and the two-call
//!   string protocol with its UTF-16 conversion and truncation rules.
//!   Everything is portable and unsafe-free; the layout tests pin the
//!   x64 numbers.
//! - **M1 (done): `host` + `sink` + `menu` + app wiring.** The
//!   plugin manager and window sinks landed in five tranches; the
//!   M1 acceptance (the "hello" conformance plugin) is proven in
//!   Windows CI. See `docs/plugin-bridge.md` §9 for the tranche
//!   history.
//! - **M2 (in progress): `sci` Phase A + `notify` core.** The
//!   Scintilla gateway drives the first-party engine's
//!   `Editor::dispatch` behind each view's SciCompat window: the
//!   live-state mirror (widget edits in, engine patches out, the
//!   undo pairing rule), the per-message IO classification, and
//!   the notification pump with its per-plugin copy delivery and
//!   flag filter. The portable core is testable everywhere; the
//!   Windows shell (the SciCompat window procedure) and the app
//!   adapter follow.
//! - Later milestones add the NPPM gateway, docking, and guest
//!   editors, per the design document's milestone table.
//!
//! Provenance: the plugin interface is treated as an observable
//! behavioural contract. Message ordinals, struct field orders, and
//! protocol rules are interface facts; all prose and code here are
//! original (see `docs/plugin-bridge.md` §13).

pub mod abi;
pub mod alloc;
pub mod discovery;
pub mod host;
pub mod interop;
pub mod marshal;
pub mod menu;
pub mod notify;
pub mod pe;
pub mod sci;
pub mod sink;
