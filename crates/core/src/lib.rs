#![forbid(unsafe_code)]

//! Platform-independent document I/O and text-format handling.
//!
//! The editor's GPUI Kit `EditorState` owns the live Ropey buffer. This crate
//! re-exports the matching Rope type so document services can integrate with
//! that buffer without introducing a second representation.
pub use ropey::Rope;
