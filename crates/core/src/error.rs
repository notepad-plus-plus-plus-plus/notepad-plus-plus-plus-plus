//! Errors reported by document loading and saving.

use std::io;
use std::path::PathBuf;

use crate::encoding::Encoding;

/// Everything that can go wrong while decoding, loading, or saving a document.
///
/// Decoding errors never corrupt data: input bytes are only read, and a failed
/// operation leaves both the original bytes and the original file untouched.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DocumentError {
    /// Automatic encoding detection was inconclusive. The caller must pick an
    /// encoding explicitly (for example after asking the user), because
    /// guessing a legacy encoding silently would risk corrupting the text.
    #[error(
        "could not determine the text encoding confidently (best guess: {guess:?}); \
         select an encoding explicitly"
    )]
    AmbiguousEncoding {
        /// The encoding detection leaned towards, without confidence.
        guess: Encoding,
    },

    /// The input is not valid in the requested or detected encoding.
    #[error("input is not valid {encoding}: {reason} (at byte offset {offset})")]
    InvalidEncoding {
        /// The encoding the input failed to decode as.
        encoding: Encoding,
        /// Byte offset of the first malformed sequence.
        offset: usize,
        /// Short description of what is malformed at that offset.
        reason: &'static str,
    },

    /// The document contains a character that the target encoding cannot
    /// represent. Saving refuses to guess a replacement; the original file is
    /// left untouched.
    #[error(
        "cannot encode the document as {encoding}: character U+{code:04X} at char index \
         {index} has no {encoding} representation"
    )]
    UnencodableChar {
        /// The encoding the document was being saved as.
        encoding: Encoding,
        /// Character position in the encoded output stream.
        index: usize,
        /// The code point that has no representation.
        code: u32,
    },

    /// The path given to [`Document::save_to`](crate::Document::save_to) is
    /// not usable as a save destination.
    #[error("invalid save destination {}: {reason}", path.display())]
    InvalidDestination {
        /// The rejected destination path.
        path: PathBuf,
        /// Why the path was rejected.
        reason: &'static str,
    },

    /// A filesystem operation failed. The `context` describes which step of
    /// loading or saving failed; the original file is never destroyed by a
    /// failed save.
    #[error("{context}")]
    Io {
        /// What the failed operation was doing, including the paths involved.
        context: String,
        /// The underlying filesystem error.
        #[source]
        source: io::Error,
    },

    /// The requested encoding is not supported by this crate.
    #[error("unsupported encoding: {0:?}")]
    UnsupportedEncoding(Encoding),
}

impl DocumentError {
    pub(crate) fn io(context: impl Into<String>, source: io::Error) -> Self {
        DocumentError::Io {
            context: context.into(),
            source,
        }
    }
}
