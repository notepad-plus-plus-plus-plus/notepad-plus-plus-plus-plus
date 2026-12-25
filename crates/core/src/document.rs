//! The [`Document`] type: decoded text in the first-party editing engine's
//! [`EngineDocument`], with encoding and line-ending metadata, plus a safe
//! atomic save.
//!
//! # The engine document as the single text representation
//!
//! A `Document` holds one [`EngineDocument`] built by the first-party
//! editing engine; that document *is* the text. The editor widget keeps its
//! own buffer, and the application hands its text to the document core
//! through [`crate::text::from_chunks`] when a document-level operation
//! needs the engine's view. Loading decodes bytes straight into the engine
//! document, and saving streams the document's lines through an encoder;
//! neither path materializes the whole document a second time.
//!
//! # Atomic save protocol
//!
//! [`Document::save_to`] never writes in place:
//!
//! 1. A uniquely named temporary file is created *in the destination
//!    directory* with `create_new`, so an existing file can never be opened
//!    for clobbering.
//! 2. The encoded text is streamed into the temporary file through a
//!    buffered writer.
//! 3. The file is flushed and `sync_all`'d (fsync).
//! 4. The file handle is closed and the temporary file is renamed over the
//!    destination.
//!
//! On any error before the rename — including encoding errors discovered
//! mid-stream — the original destination file is untouched and the partial
//! temporary file is deleted. After a successful rename the temporary path no
//! longer exists, so the cleanup guard becomes a no-op. Renaming over an
//! existing file is an atomic replace on Unix; on Windows `std::fs::rename`
//! replaces the destination via `MoveFileEx`, which is the closest portable
//! equivalent.

use std::fmt;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::EngineDocument;
use crate::encoding::{Detection, Encoding, decode_strict, detect_encoding, strip_bom};
use crate::error::DocumentError;
use crate::line_ending::{LineEnding, LineEndingCensus, Normalizer};
use crate::text::LineIter;

/// Size of the buffered writer and the transcoder output buffer used while
/// saving.
const WRITE_BUF_SIZE: usize = 64 * 1024;

/// Number of attempts to find an unused temporary file name before giving up.
const TEMP_NAME_ATTEMPTS: u32 = 8;

/// A decoded document.
///
/// The text lives in exactly one place: the engine document returned by
/// [`Document::text`]. Encoding metadata records how the text was loaded and
/// how it should be saved; see [`Document::detection`] and
/// [`Document::selected_encoding`].
pub struct Document {
    text: EngineDocument,
    detection: Detection,
    selected: Option<Encoding>,
}

impl Document {
    /// Decode raw bytes with automatic encoding detection.
    ///
    /// Confident detections (BOM present, or the input is valid UTF-8) are
    /// decoded strictly; malformed input is an error, never silently
    /// replaced. Ambiguous input — anything detection cannot classify with
    /// confidence, which includes all non-UTF-8 bytes without a BOM — is
    /// rejected with [`DocumentError::AmbiguousEncoding`] so that a legacy
    /// guess is never applied silently. Use
    /// [`Document::from_bytes_with_encoding`] after resolving the ambiguity.
    pub fn from_bytes(bytes: &[u8]) -> Result<Document, DocumentError> {
        let detection = detect_encoding(bytes);
        if !detection.confident {
            return Err(DocumentError::AmbiguousEncoding {
                guess: detection.encoding,
            });
        }
        Self::decode(bytes, detection.encoding, None)
    }

    /// Decode raw bytes as a specific encoding, chosen explicitly (typically
    /// by the user).
    ///
    /// Decoding is strict: invalid sequences are
    /// [`DocumentError::InvalidEncoding`] with the byte offset of the first
    /// problem. Latin-1 maps every byte to the code point with the same
    /// value, so it never fails to decode. The resulting document reports the
    /// choice through [`Document::selected_encoding`].
    pub fn from_bytes_with_encoding(
        bytes: &[u8],
        encoding: Encoding,
    ) -> Result<Document, DocumentError> {
        Self::decode(bytes, encoding, Some(encoding))
    }

    /// Wrap an engine document as a new document.
    ///
    /// The engine stores valid UTF-8, so the document is recorded as
    /// confidently UTF-8 without a BOM. If the text began with a BOM before
    /// it reached the engine, the caller must strip it and remember that
    /// fact; a `Document` built this way will save without a BOM. To rebuild
    /// a document with the format metadata it was loaded with — so saving
    /// preserves the file's original format — use
    /// [`Document::from_engine_with`].
    pub fn from_engine(text: EngineDocument) -> Document {
        Document {
            text,
            detection: Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true,
            },
            selected: None,
        }
    }

    /// Wrap an engine document with explicit format metadata.
    ///
    /// `detection` records what was found in the bytes the text came from;
    /// `selected` is the encoding a user explicitly chose, if any. The BOM
    /// is never part of the text: a `had_bom: true` document re-emits the
    /// BOM on save, exactly as a document decoded from bytes does.
    pub fn from_engine_with(
        text: EngineDocument,
        detection: Detection,
        selected: Option<Encoding>,
    ) -> Document {
        Document {
            text,
            detection,
            selected,
        }
    }

    fn decode(
        bytes: &[u8],
        encoding: Encoding,
        selected: Option<Encoding>,
    ) -> Result<Document, DocumentError> {
        let (had_bom, payload) = strip_bom(bytes, encoding);
        let text = match encoding {
            Encoding::Utf8 => match std::str::from_utf8(payload) {
                Ok(text) => crate::text::from_str(text),
                Err(err) => {
                    return Err(DocumentError::InvalidEncoding {
                        encoding,
                        offset: err.valid_up_to(),
                        reason: "malformed UTF-8 sequence",
                    });
                }
            },
            Encoding::Latin1 => {
                let mut text = String::with_capacity(payload.len());
                for &byte in payload {
                    text.push(byte as char);
                }
                crate::text::from_str(&text)
            }
            Encoding::Utf16Le => crate::text::from_str(&decode_strict(payload, Encoding::Utf16Le)?),
            Encoding::Utf16Be => crate::text::from_str(&decode_strict(payload, Encoding::Utf16Be)?),
            Encoding::Windows1252
            | Encoding::Windows1250
            | Encoding::Windows1251
            | Encoding::Koi8R
            | Encoding::ShiftJis
            | Encoding::EucKr
            | Encoding::Gbk
            | Encoding::Big5 => crate::text::from_str(&decode_strict(payload, encoding)?),
        };
        Ok(Document {
            text,
            detection: Detection {
                encoding,
                had_bom,
                confident: true,
            },
            selected,
        })
    }

    /// The document text, as the single authoritative engine document.
    pub fn text(&self) -> &EngineDocument {
        &self.text
    }

    /// Consume the document and return its engine document, e.g. to keep
    /// operating on it with the engine's API.
    pub fn into_text(self) -> EngineDocument {
        self.text
    }

    /// What encoding detection found in the original bytes.
    ///
    /// For explicitly decoded documents this reflects the bytes as loaded:
    /// `encoding` is the selected encoding and `had_bom` reports whether the
    /// input carried the BOM matching that encoding.
    pub fn detection(&self) -> Detection {
        self.detection
    }

    /// The encoding the user selected explicitly, if the document was decoded
    /// with [`Document::from_bytes_with_encoding`].
    ///
    /// This is how the UI distinguishes "detected as UTF-8" from "the user
    /// forced Latin-1" and keeps ambiguous auto-detection visible.
    pub fn selected_encoding(&self) -> Option<Encoding> {
        self.selected
    }

    /// Count every line terminator in the document and the total number of
    /// lines.
    ///
    /// The engine's own line index drives the count: every line after the
    /// first carries its terminator, read byte by byte without copying, and
    /// a trailing final terminator does not add an extra empty line. CRLF
    /// pairs are one line break in the engine's index, so they are counted
    /// once.
    pub fn line_endings(&self) -> LineEndingCensus {
        line_ending_census(&self.text)
    }

    /// Save the document to `path` in `encoding`.
    ///
    /// The write is atomic: a temporary file is created in the destination
    /// directory, streamed, flushed, fsynced, and renamed over the
    /// destination. A failed save leaves the original file byte-identical and
    /// removes the temporary file.
    ///
    /// BOM policy:
    ///
    /// - UTF-8 saves re-emit a BOM when the loaded document had one.
    /// - UTF-16 LE/BE saves always carry a BOM, matching common editor
    ///   behaviour for UTF-16 output.
    /// - Latin-1 saves never carry a BOM (the encoding defines none).
    ///
    /// `normalize` controls line endings: `None` preserves every original
    /// terminator exactly, mixed endings included; `Some(style)` rewrites all
    /// of them to `style`.
    ///
    /// Encoding is streaming: the document's lines pass through a single
    /// transcoder into a buffered writer, so the document is never
    /// materialized as a second full copy. If a character cannot be
    /// represented in the target encoding the save fails with
    /// [`DocumentError::UnencodableChar`] rather than guessing a
    /// replacement.
    pub fn save_to(
        &self,
        path: impl AsRef<Path>,
        encoding: Encoding,
        normalize: Option<LineEnding>,
    ) -> Result<(), DocumentError> {
        let path = path.as_ref();
        if path.file_name().is_none() {
            return Err(DocumentError::InvalidDestination {
                path: path.to_path_buf(),
                reason: "path has no file name to save under",
            });
        }
        let dir = match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
            _ => PathBuf::from("."),
        };

        let (temp_path, temp_file) = create_temp_beside(&dir, path)?;
        let guard = TempGuard { path: temp_path };
        let mut file = temp_file;

        // Any error past this point is reported after the guard has deleted
        // the partial temporary file.
        write_document(&mut file, self, encoding, normalize)?;
        if let Err(source) = file.sync_all() {
            return Err(DocumentError::io(
                format!("failed to flush the temporary file for {}", path.display()),
                source,
            ));
        }
        // Close the handle before renaming so the rename works on all
        // platforms.
        drop(file);

        fs::rename(&guard.path, path).map_err(|source| {
            DocumentError::io(
                format!(
                    "failed to replace {} with the freshly written file",
                    path.display()
                ),
                source,
            )
        })?;
        // After a successful rename the temporary path no longer exists;
        // dropping the guard then is a harmless no-op.
        Ok(())
    }
}

/// Counts every line terminator in an engine document and the total number
/// of lines, the census rules of
/// [`Document::line_endings`](Document::line_endings) over any borrowed
/// engine document.
pub fn line_ending_census(text: &EngineDocument) -> LineEndingCensus {
    let lines = text.line_count();
    // The engine's index always has one line; a document that ends with
    // a terminator carries a final empty line that is no line of text.
    let last = lines.saturating_sub(1);
    let ends_with_terminator = lines > 1 && text.line_length(last) == Ok(0);
    let mut census = LineEndingCensus::default();
    for line in 0..last {
        // The terminator of `line` sits between the line's content end
        // and the next line's start.
        let start = text.line_end_position(line).unwrap_or_default();
        let next = text.position_from_line(line + 1);
        let width = next - start;
        match (width, text.byte_at(start)) {
            (2, b'\r') => census.crlf += 1,
            (1, b'\n') => census.lf += 1,
            (1, b'\r') => census.cr += 1,
            // The engine's line model only produces these three
            // terminators; anything else is not counted.
            _ => {}
        }
    }
    // Terminators end their lines; a non-terminated final line with
    // content is a line of its own; an empty document has none.
    let trailing_content = !text.is_empty() && !ends_with_terminator;
    census.lines = census.total_endings() + u64::from(trailing_content);
    census
}

impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never dump the text.
        f.debug_struct("Document")
            .field("chars", &crate::text::char_count(&self.text))
            .field("bytes", &self.text.len())
            .field("detection", &self.detection)
            .field("selected_encoding", &self.selected)
            .finish()
    }
}

/// Creates a uniquely named temporary file in `dir` (the destination's
/// directory) using `create_new`, so nothing existing can be clobbered.
fn create_temp_beside(dir: &Path, dest: &Path) -> Result<(PathBuf, File), DocumentError> {
    let stem = dest
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let pid = std::process::id();
    for attempt in 0..TEMP_NAME_ATTEMPTS {
        let candidate = dir.join(format!(
            ".{}.tmp-{}-{}-{attempt}",
            stem.to_string_lossy(),
            pid,
            nanos
        ));
        match File::options()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(source) if source.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => {
                return Err(DocumentError::io(
                    format!(
                        "failed to create a temporary file beside {} in {}",
                        dest.display(),
                        dir.display()
                    ),
                    source,
                ));
            }
        }
    }
    Err(DocumentError::io(
        format!(
            "failed to find an unused temporary file name beside {} after {TEMP_NAME_ATTEMPTS} attempts",
            dest.display()
        ),
        std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "temporary file name collisions",
        ),
    ))
}

/// Deletes the temporary file it guards, unless it was already renamed away.
struct TempGuard {
    path: PathBuf,
}

impl Drop for TempGuard {
    fn drop(&mut self) {
        // After a successful rename this fails harmlessly; the path is gone.
        let _ = fs::remove_file(&self.path);
    }
}

/// Streams the whole document, encoded, into `file`.
fn write_document(
    file: &mut File,
    document: &Document,
    encoding: Encoding,
    normalize: Option<LineEnding>,
) -> Result<(), DocumentError> {
    let mut writer = BufWriter::with_capacity(WRITE_BUF_SIZE, file);

    let write_bom = match encoding {
        // Re-emit a BOM only when the loaded document had one.
        Encoding::Utf8 => document.detection().had_bom,
        // UTF-16 output always carries a BOM; the legacy encodings have none.
        Encoding::Utf16Le | Encoding::Utf16Be => true,
        Encoding::Latin1
        | Encoding::Windows1252
        | Encoding::Windows1250
        | Encoding::Windows1251
        | Encoding::Koi8R
        | Encoding::ShiftJis
        | Encoding::EucKr
        | Encoding::Gbk
        | Encoding::Big5 => false,
    };
    if write_bom {
        let Some(bom) = encoding.bom() else {
            return Err(DocumentError::UnsupportedEncoding(encoding));
        };
        writer
            .write_all(bom)
            .map_err(|source| DocumentError::io("failed to write the byte-order mark", source))?;
    }

    let mut encoder = OutputEncoder::new(encoding);
    match normalize {
        None => {
            for (content, terminator) in LineIter::new(document.text()) {
                encoder.push(&content, false, &mut writer)?;
                if let Some(style) = terminator {
                    encoder.push(style.as_str(), false, &mut writer)?;
                }
            }
        }
        Some(target) => {
            // The normalizer refills `segment` per chunk, so each pushed
            // chunk is written before the next clears it.
            let mut normalizer = Normalizer::new(target);
            let mut segment = String::new();
            for (content, terminator) in LineIter::new(document.text()) {
                normalizer.push_chunk(&content, &mut segment);
                if !segment.is_empty() {
                    encoder.push(&segment, false, &mut writer)?;
                }
                if let Some(style) = terminator {
                    normalizer.push_chunk(style.as_str(), &mut segment);
                    if !segment.is_empty() {
                        encoder.push(&segment, false, &mut writer)?;
                    }
                }
            }
            if normalizer.take_pending(&mut segment) {
                encoder.push(&segment, false, &mut writer)?;
            }
        }
    }
    encoder.finish(&mut writer)?;

    writer
        .flush()
        .map_err(|source| DocumentError::io("failed to write the document contents", source))?;
    Ok(())
}

/// Streaming text-to-bytes transcoder.
///
/// One instance per save: it owns the transcoder state so the text passes
/// through chunk by chunk without ever being materialized as a whole.
enum OutputEncoder {
    /// encoding_rs handles UTF-8 encoding and buffering; the variant exists
    /// so every save streams through the same push/finish protocol.
    Utf8 {
        encoder: encoding_rs::Encoder,
        dst: Vec<u8>,
    },
    /// encoding_rs deliberately provides no UTF-16 encoders (per the WHATWG
    /// encoding standard their output encoding is UTF-8), so UTF-16 output is
    /// produced directly, code unit by code unit.
    Utf16 { big_endian: bool, bytes: Vec<u8> },
    /// Latin-1 is a trivial byte-per-code-point map, done directly so that
    /// unencodable characters can be reported with their exact position.
    Latin1 {
        bytes: Vec<u8>,
        chars_emitted: usize,
    },
    /// The legacy encodings delegate to `encoding_rs` in strict mode, so
    /// unencodable characters are refused instead of silently replaced.
    EncodingRs {
        encoder: encoding_rs::Encoder,
        which: Encoding,
        dst: Vec<u8>,
        chars_emitted: usize,
    },
}

impl OutputEncoder {
    fn new(encoding: Encoding) -> OutputEncoder {
        match encoding {
            Encoding::Utf8 => OutputEncoder::Utf8 {
                encoder: encoding_rs::UTF_8.new_encoder(),
                // The slice handed to the encoder is the Vec's length, so
                // fill it up front instead of using `with_capacity`.
                dst: vec![0u8; WRITE_BUF_SIZE],
            },
            Encoding::Utf16Le => OutputEncoder::Utf16 {
                big_endian: false,
                bytes: Vec::with_capacity(WRITE_BUF_SIZE),
            },
            Encoding::Utf16Be => OutputEncoder::Utf16 {
                big_endian: true,
                bytes: Vec::with_capacity(WRITE_BUF_SIZE),
            },
            Encoding::Latin1 => OutputEncoder::Latin1 {
                bytes: Vec::with_capacity(WRITE_BUF_SIZE),
                chars_emitted: 0,
            },
            Encoding::Windows1252
            | Encoding::Windows1250
            | Encoding::Windows1251
            | Encoding::Koi8R
            | Encoding::ShiftJis
            | Encoding::EucKr
            | Encoding::Gbk
            | Encoding::Big5 => OutputEncoder::EncodingRs {
                encoder: encoding
                    .encoding_rs()
                    .expect("legacy encodings map to encoding_rs")
                    .new_encoder(),
                which: encoding,
                dst: vec![0u8; WRITE_BUF_SIZE],
                chars_emitted: 0,
            },
        }
    }

    /// Encode one segment and write the bytes to `writer`.
    ///
    /// Segments are always complete at char boundaries, so no transcoder
    /// state needs to survive between calls other than the internal buffers.
    fn push<W: Write>(
        &mut self,
        segment: &str,
        last: bool,
        writer: &mut W,
    ) -> Result<(), DocumentError> {
        match self {
            OutputEncoder::Utf8 { encoder, dst } => {
                let mut src = segment;
                loop {
                    let (result, read, written) =
                        encoder.encode_from_utf8_without_replacement(src, dst, last);
                    writer.write_all(&dst[..written]).map_err(|source| {
                        DocumentError::io("failed to write document contents", source)
                    })?;
                    src = &src[read..];
                    match result {
                        encoding_rs::EncoderResult::InputEmpty => return Ok(()),
                        encoding_rs::EncoderResult::OutputFull => {
                            if read == 0 && written == 0 {
                                // Cannot happen with a 64 KiB output buffer,
                                // but refuse to spin forever regardless.
                                return Err(DocumentError::io(
                                    "text encoder made no progress",
                                    std::io::Error::other("encoder stalled"),
                                ));
                            }
                        }
                        // The UTF-8 encoder maps every character; unreachable
                        // for valid text.
                        encoding_rs::EncoderResult::Unmappable(ch) => {
                            return Err(DocumentError::UnencodableChar {
                                encoding: Encoding::Utf8,
                                index: usize::MAX,
                                code: u32::from(ch),
                            });
                        }
                    }
                }
            }
            OutputEncoder::Utf16 { big_endian, bytes } => {
                for ch in segment.chars() {
                    let code = u32::from(ch);
                    if code < 0x10000 {
                        push_unit(bytes, code as u16, *big_endian);
                    } else {
                        let rest = code - 0x10000;
                        push_unit(bytes, (0xD800 + (rest >> 10)) as u16, *big_endian);
                        push_unit(bytes, (0xDC00 + (rest & 0x3FF)) as u16, *big_endian);
                    }
                    if bytes.len() >= WRITE_BUF_SIZE {
                        flush_bytes(bytes, writer)?;
                    }
                }
                flush_bytes(bytes, writer)?;
                Ok(())
            }
            OutputEncoder::Latin1 {
                bytes,
                chars_emitted,
            } => {
                for (byte_pos, ch) in segment.char_indices() {
                    let code = u32::from(ch);
                    if code > 0xFF {
                        let index = *chars_emitted + segment[..byte_pos].chars().count();
                        return Err(DocumentError::UnencodableChar {
                            encoding: Encoding::Latin1,
                            index,
                            code,
                        });
                    }
                    bytes.push(code as u8);
                }
                *chars_emitted += segment.chars().count();
                flush_bytes(bytes, writer)?;
                Ok(())
            }
            OutputEncoder::EncodingRs {
                encoder,
                which,
                dst,
                chars_emitted,
            } => {
                let mut src = segment;
                loop {
                    let (result, read, written) =
                        encoder.encode_from_utf8_without_replacement(src, dst, last);
                    writer.write_all(&dst[..written]).map_err(|source| {
                        DocumentError::io("failed to write document contents", source)
                    })?;
                    src = &src[read..];
                    match result {
                        encoding_rs::EncoderResult::InputEmpty => {
                            *chars_emitted += segment.chars().count();
                            return Ok(());
                        }
                        encoding_rs::EncoderResult::OutputFull => {
                            if read == 0 && written == 0 {
                                // Cannot happen with a 64 KiB output buffer,
                                // but refuse to spin forever regardless.
                                return Err(DocumentError::io(
                                    "text encoder made no progress",
                                    std::io::Error::other("encoder stalled"),
                                ));
                            }
                            // Chars before `src` were encoded and written;
                            // count them so a later Unmappable error points
                            // at the right character index.
                            let consumed_chars = segment.chars().count() - src.chars().count();
                            *chars_emitted += consumed_chars;
                        }
                        encoding_rs::EncoderResult::Unmappable(ch) => {
                            let consumed_chars = segment.chars().count() - src.chars().count();
                            return Err(DocumentError::UnencodableChar {
                                encoding: *which,
                                index: *chars_emitted + consumed_chars,
                                code: u32::from(ch),
                            });
                        }
                    }
                }
            }
        }
    }

    /// Finish the stream: flush any buffered bytes and close the transcoder.
    fn finish<W: Write>(&mut self, writer: &mut W) -> Result<(), DocumentError> {
        match self {
            OutputEncoder::Utf8 { encoder, dst } => {
                // Tell the encoder the stream ended; the UTF-8 transcoder
                // holds no bytes back, but honor the protocol anyway.
                let (result, read, written) =
                    encoder.encode_from_utf8_without_replacement("", dst, true);
                debug_assert!(
                    matches!(result, encoding_rs::EncoderResult::InputEmpty)
                        && read == 0
                        && written == 0
                );
                Ok(())
            }
            OutputEncoder::Utf16 { bytes, .. } => flush_bytes(bytes, writer),
            OutputEncoder::Latin1 { bytes, .. } => flush_bytes(bytes, writer),
            // The EncodingRs transcoder holds nothing back across calls:
            // every segment was fully encoded when it returned InputEmpty.
            OutputEncoder::EncodingRs { .. } => Ok(()),
        }
    }
}

fn push_unit(bytes: &mut Vec<u8>, unit: u16, big_endian: bool) {
    let pair = if big_endian {
        unit.to_be_bytes()
    } else {
        unit.to_le_bytes()
    };
    bytes.extend_from_slice(&pair);
}

fn flush_bytes<W: Write>(bytes: &mut Vec<u8>, writer: &mut W) -> Result<(), DocumentError> {
    if bytes.is_empty() {
        return Ok(());
    }
    writer
        .write_all(bytes)
        .map_err(|source| DocumentError::io("failed to write document contents", source))?;
    bytes.clear();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// A temporary directory that removes itself, so tests never commit
    /// fixtures nor leave droppings behind.
    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new(tag: &str) -> TempDirGuard {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock works")
                .as_nanos();
            let dir =
                std::env::temp_dir().join(format!("npp-core-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&dir).expect("create temporary directory");
            TempDirGuard(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn read(&self, name: &str) -> Vec<u8> {
            fs::read(self.path().join(name)).expect("read file created by the test")
        }

        fn write(&self, name: &str, contents: &[u8]) {
            fs::write(self.path().join(name), contents).expect("write test file");
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn utf16_bytes(text: &str, big_endian: bool) -> Vec<u8> {
        let mut bytes = vec![];
        for ch in text.chars() {
            let code = u32::from(ch);
            let mut push = |unit: u16| {
                if big_endian {
                    bytes.extend_from_slice(&unit.to_be_bytes());
                } else {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
            };
            if code < 0x10000 {
                push(code as u16);
            } else {
                let rest = code - 0x10000;
                push((0xD800 + (rest >> 10)) as u16);
                push((0xDC00 + (rest & 0x3FF)) as u16);
            }
        }
        bytes
    }

    fn files_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("list temporary directory")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn utf8_round_trip_without_bom() {
        let guard = TempDirGuard::new("utf8-nobom");
        let text = "hello\nworld\r\ncafé\n";
        let doc = Document::from_bytes(text.as_bytes()).expect("utf-8 decodes");
        assert_eq!(doc.detection().encoding, Encoding::Utf8);
        assert!(!doc.detection().had_bom);
        assert!(doc.detection().confident);
        assert_eq!(doc.selected_encoding(), None);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("out.txt"), text.as_bytes());
        assert_eq!(files_in(guard.path()), vec!["out.txt".to_string()]);
    }

    #[test]
    fn utf8_round_trip_with_bom() {
        let guard = TempDirGuard::new("utf8-bom");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("first\r\nsecond\r\n".as_bytes());
        let doc = Document::from_bytes(&bytes).expect("utf-8 with bom decodes");
        assert!(doc.detection().had_bom);
        assert_eq!(crate::text::to_string(doc.text()), "first\r\nsecond\r\n");

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn utf16le_round_trip_with_bom_is_byte_identical() {
        let guard = TempDirGuard::new("utf16le");
        let text = "héllo\r\nwörld\nmixed\rend\r\n🎉 astral\r\n";
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(&utf16_bytes(text, false));

        let doc = Document::from_bytes(&bytes).expect("utf-16 le with bom decodes");
        assert_eq!(doc.detection().encoding, Encoding::Utf16Le);
        assert!(doc.detection().had_bom);
        assert_eq!(crate::text::to_string(doc.text()), text);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf16Le, None).expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn utf16be_round_trip_with_bom_is_byte_identical() {
        let guard = TempDirGuard::new("utf16be");
        let text = "héllo\r\nwörld\nmixed\rend\r\n🎉 astral\r\n";
        let mut bytes = vec![0xFE, 0xFF];
        bytes.extend_from_slice(&utf16_bytes(text, true));

        let doc = Document::from_bytes(&bytes).expect("utf-16 be with bom decodes");
        assert_eq!(doc.detection().encoding, Encoding::Utf16Be);
        assert!(doc.detection().had_bom);
        assert_eq!(crate::text::to_string(doc.text()), text);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf16Be, None).expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn bomless_utf16_requires_explicit_selection_and_save_adds_bom() {
        let guard = TempDirGuard::new("utf16-nobom");
        // The text must contain a non-ASCII character: pure-ASCII text stored
        // as UTF-16 without a BOM is also valid UTF-8 and would be detected
        // as UTF-8 (see the detection contract in encoding.rs).
        let text = "explicité\r\nsélection\n";
        let le_bytes = utf16_bytes(text, false);

        assert!(matches!(
            Document::from_bytes(&le_bytes),
            Err(DocumentError::AmbiguousEncoding {
                guess: Encoding::Utf16Le
            })
        ));

        let doc =
            Document::from_bytes_with_encoding(&le_bytes, Encoding::Utf16Le).expect("explicit le");
        assert_eq!(doc.detection().encoding, Encoding::Utf16Le);
        assert!(!doc.detection().had_bom);
        assert_eq!(doc.selected_encoding(), Some(Encoding::Utf16Le));
        assert_eq!(crate::text::to_string(doc.text()), text);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf16Le, None).expect("save");
        let mut expected = vec![0xFF, 0xFE];
        expected.extend_from_slice(&le_bytes);
        assert_eq!(guard.read("out.txt"), expected);
    }

    #[test]
    fn latin1_is_explicit_selection_only() {
        let guard = TempDirGuard::new("latin1");
        let bytes = b"caf\xe9 na\xefve\r\nr\xe9sum\xe9\n".as_slice();

        let detection = detect_encoding(bytes);
        assert_eq!(detection.encoding, Encoding::Latin1);
        assert!(!detection.confident);
        assert!(matches!(
            Document::from_bytes(bytes),
            Err(DocumentError::AmbiguousEncoding {
                guess: Encoding::Latin1
            })
        ));

        let doc = Document::from_bytes_with_encoding(bytes, Encoding::Latin1)
            .expect("explicit latin-1 decodes");
        assert_eq!(doc.selected_encoding(), Some(Encoding::Latin1));
        assert!(!doc.detection().had_bom);
        assert_eq!(crate::text::to_string(doc.text()), "café naïve\r\nrésumé\n");

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Latin1, None).expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn windows_1252_round_trip_is_explicit_and_byte_identical() {
        let guard = TempDirGuard::new("cp1252");
        let text = "café naïve\r\nröle\r\n";
        // 0xE9 é / 0xEF ï / 0xF6 ö are not valid UTF-8, so detection stays
        // ambiguous and the selection must be explicit.
        let (bytes, _, had_errors) = encoding_rs::WINDOWS_1252.encode(text);
        assert!(!had_errors);

        let detection = detect_encoding(&bytes);
        assert!(!detection.confident);
        let doc = Document::from_bytes_with_encoding(&bytes, Encoding::Windows1252)
            .expect("explicit windows-1252 decodes");
        assert_eq!(crate::text::to_string(doc.text()), text);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Windows1252, None)
            .expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn shift_jis_round_trip_is_explicit_and_byte_identical() {
        let guard = TempDirGuard::new("sjis");
        let text = "日本語のテキスト\r\n二行目\n";
        let (bytes, _, had_errors) = encoding_rs::SHIFT_JIS.encode(text);
        assert!(!had_errors);

        let doc = Document::from_bytes_with_encoding(&bytes, Encoding::ShiftJis)
            .expect("explicit shift-jis decodes");
        assert_eq!(crate::text::to_string(doc.text()), text);

        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::ShiftJis, None).expect("save");
        assert_eq!(guard.read("out.txt"), bytes);
    }

    #[test]
    fn windows_1252_save_rejects_unencodable_characters() {
        let guard = TempDirGuard::new("cp1252-unencodable");
        let doc = Document::from_bytes("café 🎉 party\n".as_bytes()).expect("utf-8 decodes");
        let err = doc
            .save_to(guard.path().join("out.txt"), Encoding::Windows1252, None)
            .unwrap_err();
        assert!(matches!(
            err,
            DocumentError::UnencodableChar {
                encoding: Encoding::Windows1252,
                code: 0x1F389,
                ..
            }
        ));
        // Nothing partial was written.
        assert!(files_in(guard.path()).is_empty());
    }

    #[test]
    fn latin1_save_rejects_unencodable_characters_and_cleans_up() {
        let guard = TempDirGuard::new("latin1-unencodable");
        guard.write("precious.txt", b"original content\n");
        let doc = Document::from_bytes("café € euro\n".as_bytes()).expect("utf-8 decodes");

        let path = guard.path().join("precious.txt");
        let err = doc
            .save_to(&path, Encoding::Latin1, None)
            .expect_err("euro sign has no latin-1 representation");
        assert!(matches!(
            err,
            DocumentError::UnencodableChar {
                encoding: Encoding::Latin1,
                code: 0x20AC,
                ..
            }
        ));

        assert_eq!(guard.read("precious.txt"), b"original content\n");
        assert_eq!(files_in(guard.path()), vec!["precious.txt".to_string()]);
    }

    #[test]
    fn latin1_error_reports_char_index() {
        let guard = TempDirGuard::new("latin1-index");
        let doc = Document::from_bytes("ab€d\n".as_bytes()).expect("utf-8 decodes");
        let path = guard.path().join("out.txt");
        let err = doc
            .save_to(&path, Encoding::Latin1, None)
            .expect_err("unencodable");
        assert!(matches!(
            err,
            DocumentError::UnencodableChar {
                index: 2,
                code: 0x20AC,
                ..
            }
        ));
    }

    #[test]
    fn truncated_utf8_is_an_error() {
        // Auto-detection cannot decide what b"abc\xe4\xb8" is (a Latin-1
        // guess without confidence), so it is refused outright.
        assert!(matches!(
            Document::from_bytes(b"abc\xe4\xb8"),
            Err(DocumentError::AmbiguousEncoding { guess: _ })
        ));
        // Explicit selection must be strict: the truncated three-byte
        // sequence is reported with its offset.
        let err = Document::from_bytes_with_encoding(b"abc\xe4\xb8", Encoding::Utf8)
            .expect_err("invalid utf-8");
        assert!(matches!(
            err,
            DocumentError::InvalidEncoding {
                encoding: Encoding::Utf8,
                offset: 3,
                ..
            }
        ));
        // Invalid continuation byte.
        assert!(Document::from_bytes_with_encoding(&[b'a', 0xC3, b'z'], Encoding::Utf8).is_err());
    }

    #[test]
    fn invalid_utf16_is_an_error() {
        // BOM + lone high surrogate + valid text after it.
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(&[0x00, 0xD8, 0x41, 0x00]);
        assert!(matches!(
            Document::from_bytes(&bytes),
            Err(DocumentError::InvalidEncoding {
                encoding: Encoding::Utf16Le,
                ..
            })
        ));

        // Lone low surrogate via explicit selection: BE code unit 0xDC00.
        let mut bytes = vec![0xFE, 0xFF];
        bytes.extend_from_slice(&[0xDC, 0x00]);
        assert!(Document::from_bytes_with_encoding(&bytes, Encoding::Utf16Be).is_err());

        // Odd number of bytes.
        let bytes = vec![0xFF, 0xFE, 0x41, 0x00, 0x42];
        assert!(Document::from_bytes_with_encoding(&bytes, Encoding::Utf16Le).is_err());
        // Input slices are only read, never mutated.
        assert_eq!(bytes[0], 0xFF);
    }

    #[test]
    fn census_counts_pure_and_mixed_endings() {
        let doc = Document::from_bytes("a\nb\nc".as_bytes()).expect("decodes");
        assert_eq!(
            doc.line_endings(),
            LineEndingCensus {
                lf: 2,
                crlf: 0,
                cr: 0,
                lines: 3
            }
        );

        let doc = Document::from_bytes("a\r\nb\nc\rd\n".as_bytes()).expect("decodes");
        assert_eq!(
            doc.line_endings(),
            LineEndingCensus {
                lf: 2,
                crlf: 1,
                cr: 1,
                lines: 4
            }
        );

        let doc = Document::from_bytes("a\rb\rc\r".as_bytes()).expect("decodes");
        assert_eq!(
            doc.line_endings(),
            LineEndingCensus {
                lf: 0,
                crlf: 0,
                cr: 3,
                lines: 3
            }
        );

        let doc = Document::from_bytes("a\r\nb\r\n".as_bytes()).expect("decodes");
        assert_eq!(
            doc.line_endings(),
            LineEndingCensus {
                lf: 0,
                crlf: 2,
                cr: 0,
                lines: 2
            }
        );
    }

    #[test]
    fn save_preserves_mixed_endings_without_normalization() {
        let guard = TempDirGuard::new("mixed-keep");
        let mixed = "crlf\r\nlf\ncr\rend\r\n".as_bytes();
        let doc = Document::from_bytes(mixed).expect("decodes");

        let path = guard.path().join("mixed.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("mixed.txt"), mixed);
    }

    #[test]
    fn save_normalizes_all_endings() {
        let guard = TempDirGuard::new("mixed-normalize");
        let mixed = "crlf\r\nlf\ncr\rend\r\n".as_bytes();
        let doc = Document::from_bytes(mixed).expect("decodes");

        let path = guard.path().join("lf.txt");
        doc.save_to(&path, Encoding::Utf8, Some(LineEnding::Lf))
            .expect("save");
        assert_eq!(guard.read("lf.txt"), b"crlf\nlf\ncr\nend\n");

        let path = guard.path().join("crlf.txt");
        doc.save_to(&path, Encoding::Utf8, Some(LineEnding::Crlf))
            .expect("save");
        assert_eq!(guard.read("crlf.txt"), b"crlf\r\nlf\r\ncr\r\nend\r\n");

        let path = guard.path().join("cr.txt");
        doc.save_to(&path, Encoding::Utf8, Some(LineEnding::Cr))
            .expect("save");
        assert_eq!(guard.read("cr.txt"), b"crlf\rlf\rcr\rend\r");
    }

    #[test]
    fn save_replaces_existing_file_content() {
        let guard = TempDirGuard::new("replace");
        guard.write("doc.txt", b"old contents that must be replaced\n");
        let doc = Document::from_bytes(b"new contents\n").expect("decodes");

        let path = guard.path().join("doc.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("doc.txt"), b"new contents\n");
        assert_eq!(files_in(guard.path()), vec!["doc.txt".to_string()]);
    }

    #[test]
    fn save_fails_when_destination_parent_is_a_regular_file() {
        let guard = TempDirGuard::new("parent-is-file");
        guard.write("blocker.txt", b"just a file\n");
        // The parent of this path exists but is a file, not a directory.
        let path = guard.path().join("blocker.txt").join("inner.txt");
        let doc = Document::from_bytes(b"hello\n").expect("decodes");

        let err = doc
            .save_to(&path, Encoding::Utf8, None)
            .expect_err("cannot save");
        assert!(matches!(err, DocumentError::Io { .. }));
        // The blocker file is untouched and no temporary file was created
        // anywhere in the directory.
        assert_eq!(guard.read("blocker.txt"), b"just a file\n");
        assert_eq!(files_in(guard.path()), vec!["blocker.txt".to_string()]);
    }

    #[test]
    fn save_fails_when_destination_is_a_directory() {
        let guard = TempDirGuard::new("dest-is-dir");
        fs::create_dir(guard.path().join("dir.txt")).expect("create destination directory");
        let doc = Document::from_bytes(b"hello\n").expect("decodes");

        let path = guard.path().join("dir.txt");
        let err = doc
            .save_to(&path, Encoding::Utf8, None)
            .expect_err("rename onto a directory fails");
        assert!(matches!(err, DocumentError::Io { .. }));
        // The failed save left no temporary file behind.
        assert_eq!(files_in(guard.path()), vec!["dir.txt".to_string()]);
    }

    #[test]
    fn save_rejects_paths_without_a_file_name() {
        let doc = Document::from_bytes(b"hello\n").expect("decodes");
        let err = doc
            .save_to("/", Encoding::Utf8, None)
            .expect_err("root has no file name");
        assert!(matches!(err, DocumentError::InvalidDestination { .. }));
    }

    #[test]
    fn utf8_bom_reemitted_only_when_loaded_with_bom() {
        let guard = TempDirGuard::new("bom-policy");
        let doc = Document::from_bytes(b"\xEF\xBB\xBFtext\r\n".as_slice()).expect("decodes");
        let path = guard.path().join("with.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("with.txt"), b"\xEF\xBB\xBFtext\r\n");

        let doc = Document::from_bytes(b"text\r\n".as_slice()).expect("decodes");
        let path = guard.path().join("without.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("without.txt"), b"text\r\n");
    }

    #[test]
    fn debug_does_not_dump_text() {
        let doc = Document::from_bytes(b"secret contents inside\n").expect("decodes");
        let rendered = format!("{doc:?}");
        assert!(rendered.starts_with("Document"));
        assert!(!rendered.contains("secret"));
        assert!(rendered.contains("chars"));
    }

    #[test]
    fn the_engine_document_is_the_single_representation() {
        let text = "one\r\ntwo\nthree\r\n";
        let doc = Document::from_bytes(text.as_bytes()).expect("decodes");
        // Content is reachable through the rope only.
        assert_eq!(crate::text::to_string(doc.text()), text);
        assert_eq!(crate::text::to_string(doc.text()), text);
        // Moving the engine document in and out preserves it without a second copy.
        let engine = doc.into_text();
        let doc2 = Document::from_engine(engine);
        assert_eq!(crate::text::to_string(doc2.text()), text);
        assert_eq!(doc2.detection().encoding, Encoding::Utf8);
        assert_eq!(doc2.selected_encoding(), None);
    }

    #[test]
    fn large_document_round_trip() {
        let guard = TempDirGuard::new("large");
        // ~16 MiB of repeated 65-byte lines.
        let line = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ+-\n";
        let count = (16 * 1024 * 1024) / line.len();
        let data = line.repeat(count);
        assert!(data.len() >= 15 * 1024 * 1024);

        let doc = Document::from_bytes(data.as_bytes()).expect("decodes");
        let census = doc.line_endings();
        assert_eq!(census.lines, count as u64);
        assert_eq!(census.lf, count as u64);
        assert_eq!(census.crlf, 0);
        assert_eq!(census.cr, 0);
        assert_eq!(crate::text::char_count(doc.text()), data.chars().count());

        let path = guard.path().join("large.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        let saved = guard.read("large.txt");
        assert_eq!(saved.len(), data.len());
        assert_eq!(saved, data.as_bytes());
        assert_eq!(files_in(guard.path()), vec!["large.txt".to_string()]);
    }

    #[test]
    fn saved_bytes_are_fully_flushed_and_readable() {
        let guard = TempDirGuard::new("flush");
        let doc = Document::from_bytes("repeat\r\n".repeat(10_000).as_bytes()).expect("decodes");
        let path = guard.path().join("out.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        let mut file = File::open(&path).expect("open saved file");
        let mut contents = String::new();
        file.read_to_string(&mut contents).expect("read saved file");
        assert_eq!(contents, "repeat\r\n".repeat(10_000));
    }

    #[test]
    fn engine_round_trip_with_format_metadata_for_every_encoding() {
        let guard = TempDirGuard::new("rope-metadata");
        // Latin-1-representable on purpose, so the same text serves every
        // encoding case; it is still multi-byte in UTF-8 and UTF-16.
        let text = "métadonnées\r\ncafé naïve\nexplicité\n";

        // UTF-8 with a BOM: the BOM is not in the rope, but saving re-emits
        // it and the reloaded document reports it again.
        let doc = Document::from_engine_with(
            crate::text::from_str(text),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: true,
                confident: true,
            },
            None,
        );
        let path = guard.path().join("utf8-bom.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(text.as_bytes());
        assert_eq!(guard.read("utf8-bom.txt"), bytes);
        let reloaded = Document::from_bytes(&guard.read("utf8-bom.txt")).expect("reload");
        assert_eq!(reloaded.detection(), doc.detection());
        assert_eq!(reloaded.selected_encoding(), None);
        assert_eq!(crate::text::to_string(reloaded.text()), text);

        // UTF-8 without a BOM: no BOM is written.
        let doc = Document::from_engine_with(
            crate::text::from_str(text),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true,
            },
            None,
        );
        let path = guard.path().join("utf8-nobom.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("utf8-nobom.txt"), text.as_bytes());
        let reloaded = Document::from_bytes(&guard.read("utf8-nobom.txt")).expect("reload");
        assert!(!reloaded.detection().had_bom);
        assert_eq!(crate::text::to_string(reloaded.text()), text);

        // UTF-16 LE: saving always emits a BOM for UTF-16 output.
        let doc = Document::from_engine_with(
            crate::text::from_str(text),
            Detection {
                encoding: Encoding::Utf16Le,
                had_bom: true,
                confident: true,
            },
            None,
        );
        let path = guard.path().join("utf16le.txt");
        doc.save_to(&path, Encoding::Utf16Le, None).expect("save");
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend_from_slice(&utf16_bytes(text, false));
        assert_eq!(guard.read("utf16le.txt"), bytes);
        let reloaded = Document::from_bytes(&guard.read("utf16le.txt")).expect("reload");
        assert_eq!(reloaded.detection().encoding, Encoding::Utf16Le);
        assert!(reloaded.detection().had_bom);
        assert_eq!(crate::text::to_string(reloaded.text()), text);

        // UTF-16 BE, likewise.
        let doc = Document::from_engine_with(
            crate::text::from_str(text),
            Detection {
                encoding: Encoding::Utf16Be,
                had_bom: true,
                confident: true,
            },
            None,
        );
        let path = guard.path().join("utf16be.txt");
        doc.save_to(&path, Encoding::Utf16Be, None).expect("save");
        let mut bytes = vec![0xFE, 0xFF];
        bytes.extend_from_slice(&utf16_bytes(text, true));
        assert_eq!(guard.read("utf16be.txt"), bytes);
        let reloaded = Document::from_bytes(&guard.read("utf16be.txt")).expect("reload");
        assert_eq!(reloaded.detection().encoding, Encoding::Utf16Be);
        assert!(reloaded.detection().had_bom);
        assert_eq!(crate::text::to_string(reloaded.text()), text);

        // Latin-1: an explicit user choice, saved without a BOM; reloading
        // requires the same explicit selection because detection is
        // ambiguous for legacy bytes.
        let doc = Document::from_engine_with(
            crate::text::from_str(text),
            Detection {
                encoding: Encoding::Latin1,
                had_bom: false,
                confident: true,
            },
            Some(Encoding::Latin1),
        );
        let path = guard.path().join("latin1.txt");
        doc.save_to(&path, Encoding::Latin1, None).expect("save");
        let bytes: Vec<u8> = text.chars().map(|ch| u32::from(ch) as u8).collect();
        assert_eq!(guard.read("latin1.txt"), bytes);
        let reloaded =
            Document::from_bytes_with_encoding(&guard.read("latin1.txt"), Encoding::Latin1)
                .expect("reload");
        assert_eq!(reloaded.detection().encoding, Encoding::Latin1);
        assert!(!reloaded.detection().had_bom);
        assert_eq!(reloaded.selected_encoding(), Some(Encoding::Latin1));
        assert_eq!(crate::text::to_string(reloaded.text()), text);
    }

    #[test]
    fn utf8_bom_survives_rope_round_trip() {
        let guard = TempDirGuard::new("rope-bom");
        let mut original = vec![0xEF, 0xBB, 0xBF];
        original.extend_from_slice("first\r\nsecond 🎉\r\n".as_bytes());

        // The editor flow: decode, hand the rope to the buffer, and rebuild
        // the document from the rope with the metadata recorded at load
        // time. Saving must reproduce the file byte-for-byte, BOM included.
        let doc = Document::from_bytes(&original).expect("decodes");
        assert!(doc.detection().had_bom);
        let detection = doc.detection();
        let selected = doc.selected_encoding();
        let engine = doc.into_text();
        let rebuilt = Document::from_engine_with(engine, detection, selected);

        let path = guard.path().join("out.txt");
        rebuilt.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("out.txt"), original);
    }

    #[test]
    fn rope_round_trip_preserves_mixed_endings_and_normalizes_on_demand() {
        let guard = TempDirGuard::new("rope-endings");
        let mixed = "crlf\r\nlf\ncr\rend\r\n";
        let doc = Document::from_engine_with(
            crate::text::from_str(mixed),
            Detection {
                encoding: Encoding::Utf8,
                had_bom: false,
                confident: true,
            },
            None,
        );

        // Without normalization every terminator is preserved, mixed
        // endings included — same contract as byte-decoded documents.
        let path = guard.path().join("kept.txt");
        doc.save_to(&path, Encoding::Utf8, None).expect("save");
        assert_eq!(guard.read("kept.txt"), mixed.as_bytes());

        // With an explicit target all terminators are rewritten.
        let path = guard.path().join("lf.txt");
        doc.save_to(&path, Encoding::Utf8, Some(LineEnding::Lf))
            .expect("save");
        assert_eq!(guard.read("lf.txt"), b"crlf\nlf\ncr\nend\n");
    }

    #[test]
    fn rope_round_trip_latin1_save_rejects_unencodable_characters() {
        let guard = TempDirGuard::new("rope-latin1");
        let doc = Document::from_engine_with(
            crate::text::from_str("café € euro\n"),
            Detection {
                encoding: Encoding::Latin1,
                had_bom: false,
                confident: true,
            },
            Some(Encoding::Latin1),
        );

        let path = guard.path().join("out.txt");
        let err = doc
            .save_to(&path, Encoding::Latin1, None)
            .expect_err("euro sign has no latin-1 representation");
        assert!(matches!(
            err,
            DocumentError::UnencodableChar {
                encoding: Encoding::Latin1,
                code: 0x20AC,
                ..
            }
        ));
        // The failed save left no temporary file behind.
        assert_eq!(files_in(guard.path()), Vec::<String>::new());
    }

    #[test]
    fn from_engine_with_reports_exact_metadata() {
        let detection = Detection {
            encoding: Encoding::Utf16Be,
            had_bom: true,
            confident: true,
        };
        let doc = Document::from_engine_with(
            crate::text::from_str("metadata\r\n"),
            detection,
            Some(Encoding::Utf16Be),
        );
        assert_eq!(doc.detection(), detection);
        assert_eq!(doc.selected_encoding(), Some(Encoding::Utf16Be));

        let detection = Detection {
            encoding: Encoding::Latin1,
            had_bom: false,
            confident: true,
        };
        let doc = Document::from_engine_with(
            crate::text::from_str("metadata\r\n"),
            detection,
            Some(Encoding::Latin1),
        );
        assert_eq!(doc.detection(), detection);
        assert_eq!(doc.selected_encoding(), Some(Encoding::Latin1));
    }
}
