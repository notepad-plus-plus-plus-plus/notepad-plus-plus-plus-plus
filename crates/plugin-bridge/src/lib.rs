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
//! - **M0 (this release): `abi` + `marshal`.** The wire format is
//!   locked: every `#[repr(C)]` structure a plugin can see, the
//!   message/notification constants generated from the reference
//!   headers, and the two-call string protocol with its UTF-16
//!   conversion and truncation rules. Everything is portable and
//!   unsafe-free; the layout tests pin the x64 numbers.
//! - Later milestones add the Windows-side loader, window sinks, the
//!   Scintilla and NPPM gateways over the first-party engines, the
//!   notification pump, docking, and guest editors, per the design
//!   document's milestone table.
//!
//! Provenance: the plugin interface is treated as an observable
//! behavioural contract. Message ordinals, struct field orders, and
//! protocol rules are interface facts; all prose and code here are
//! original (see `docs/plugin-bridge.md` §13).

pub mod abi;
pub mod alloc;
pub mod discovery;
pub mod marshal;
pub mod menu;
pub mod pe;
