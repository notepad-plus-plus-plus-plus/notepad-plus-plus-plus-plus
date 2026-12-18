#![forbid(unsafe_code)]

//! Platform-independent search and Find in Files engine.
//!
//! Keep filesystem traversal and matching independent of GPUI. Deliver large
//! result sets through bounded or streaming interfaces and support cancellation.
