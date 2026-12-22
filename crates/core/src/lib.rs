#![forbid(unsafe_code)]

//! Platform-independent document I/O and text-format handling.
//!
//! This crate owns everything a document needs before it reaches the editor
//! UI: decoding bytes into text, detecting encodings and byte-order marks,
//! counting line endings, transforming text on demand (case, whitespace,
//! blank lines, line order, line endings), editing lines as units
//! (duplicating, deleting, moving, joining, splitting, blank insertion),
//! summarizing documents, and saving text back to disk safely. It also
//! hosts the text-oriented utility tools (hashing, Base64, URL encoding,
//! hex conversion) behind [`tools`]. It does not depend on GPUI.
//!
//! # One rope per document
//!
//! The editor's GPUI Kit `EditorState` owns the live Ropey buffer. This crate
//! re-exports the matching [`Rope`] type and stores decoded text in exactly
//! one [`Rope`] per [`Document`]:
//!
//! - [`Document::rope`] hands the authoritative representation to callers;
//! - [`Document::into_rope`] / [`Document::from_rope`] move a buffer between
//!   a `Document` and an editor without a second full copy;
//! - loading decodes straight into the rope and saving streams the rope's
//!   chunks through a single transcoder, so the document is never
//!   materialized twice.
//!
//! # Detected versus selected encodings
//!
//! [`detect_encoding`] reports [`Detection`] with a `confident` flag. Only a
//! byte-order mark or strictly valid UTF-8 earns confidence; anything else
//! (legacy single-byte text, BOM-less UTF-16) is a guess with
//! `confident: false`. [`Document::from_bytes`] refuses ambiguous input with
//! [`DocumentError::AmbiguousEncoding`] instead of silently decoding it as,
//! say, Latin-1 — the caller resolves the ambiguity (typically by asking the
//! user) and calls [`Document::from_bytes_with_encoding`]. The difference
//! stays visible afterwards: [`Document::detection`] reports what was found
//! in the bytes, [`Document::selected_encoding`] reports a user choice, and
//! it is `None` for auto-detected documents.
//!
//! Decoding is always strict. Malformed UTF-8 or UTF-16 input (truncated
//! sequences, unpaired surrogates) is an error, never a
//! replacement-character rewrite.
//!
//! # Atomic save protocol
//!
//! [`Document::save_to`] writes to a uniquely named temporary file in the
//! destination directory, streams the encoded text through a buffered
//! writer, flushes and fsyncs it, and only then renames it over the
//! destination. Any failure — filesystem errors, or a character the target
//! encoding cannot represent — leaves the original file byte-identical and
//! deletes the partial temporary file. Line endings are preserved exactly
//! (mixed endings included) unless the caller passes an explicit
//! normalization choice.
//!
//! # Line endings
//!
//! LF, CRLF, and CR are all first-class. [`Document::line_endings`] returns
//! a [`LineEndingCensus`] computed by scanning rope chunks, without
//! materializing the text.

pub use blank_ops::{
    collapse_blank_lines, remove_blank_lines, remove_empty_lines, trim_all_whitespace,
    trim_leading_whitespace,
};
pub use braces::matching_brace;
pub use column::{ColumnValue, insert_column_at};
pub use comments::{StreamCommentEdit, stream_comment, stream_uncomment, toggle_line_comments};
pub use completion::{CANDIDATES_MAX, WORD_MAX_BYTES, collect_word_candidates, word_range};
pub use encoding::{Detection, Encoding, detect_encoding};
pub use error::DocumentError;
pub use indent::{IndentUnit, decrease_indent, increase_indent, spaces_to_tabs, tabs_to_spaces};
// The first-party lexical analysis bridge.
pub use lexing::{Analysis, LexLanguage, StyleRun, analyse};
pub use line_ending::{LineEnding, LineEndingCensus};
pub use line_ops::{
    collect_marked_lines_text, delete_lines, delete_marked_lines, duplicate_lines,
    insert_blank_line_above, insert_blank_line_below, join_lines, line_count, move_lines_down,
    move_lines_up, split_lines,
};
pub use netcolor::{
    dec_to_ipv4, hex_color_to_rgb, hex_to_ipv4, hex_to_ipv6, hsl_color_to_rgb, ipv4_to_dec,
    ipv4_to_hex, ipv6_compress, ipv6_expand, ipv6_to_hex, rgb_color_to_hex, rgb_color_to_hsl,
};
pub use stats::{DocumentStats, document_stats};
pub use tools::{
    ToolError, ascii_to_hex, base64_decode, base64_encode, hex_to_ascii, md5_hex, sha1_hex,
    sha256_hex, sha512_hex, url_decode, url_encode,
};
pub use transform::{
    DecimalSeparator, SortMode, SortOptions, SortOrder, convert_line_endings,
    remove_duplicate_lines, sort_lines, sort_lines_decimal, to_invert_case, to_lower,
    to_random_case, to_sentence_case, to_title_case, to_upper, trim_trailing_whitespace,
};

mod blank_ops;
mod braces;
mod column;
mod comments;
mod completion;
mod document;
mod encoding;
mod error;
mod indent;
mod lexing;
mod line_ending;
mod line_ops;
mod netcolor;
mod stats;
mod tools;
mod transform;

pub use document::Document;

/// The rope text representation shared with the editor's GPUI Kit
/// `EditorState`.
pub use ropey::{LineType, Rope};
