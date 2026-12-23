//! Text utilities over the first-party editing engine's document.
//!
//! The editing engine ([`EngineDocument`](notepadrust_edit::Document)) owns
//! the text: a UTF-8 gap-buffer document with line indexing. This module
//! gives the rest of the crate — and the application — the small set of
//! helpers every text operation needs on top of the engine's own API:
//!
//! * construction from a plain string or from chunks
//!   ([`from_str`], [`from_chunks`]);
//! * one-shot materialization ([`to_string`]) for the editor write-back
//!   boundary;
//! * the character count ([`char_count`]) the status bar and cursor
//!   positions measure;
//! * the line stream ([`lines`]) every text operation iterates;
//! * the segment buffer ([`SegBuffer`]) that assembles output text in
//!   bounded memory and feeds it to the engine in large pieces.
//!
//! Nothing here materializes a whole document: input is walked line by
//! line (one small line `String` at a time, exactly the profile the
//! rope-based operations had before) and output is flushed to the engine
//! in [`SEGMENT_FLUSH`]-byte segments.

use notepadrust_edit::Document as EngineDocument;

use crate::line_ending::LineEnding;

/// Output segment size at which the buffer is handed to the engine, in
/// bytes.
///
/// Small enough that memory stays bounded by a constant, large enough that
/// the engine is not fed per-character or per-line fragments.
pub(crate) const SEGMENT_FLUSH: usize = 8 * 1024;

/// Builds an engine document from a string in one insert.
///
/// The caller already holds the text in memory, so handing it to the
/// engine as one valid-UTF-8 insert adds no intermediate copies; the
/// engine's bulk line-start indexing runs once over the whole text.
/// Undo collection is off for the build and the load-time edit events
/// are drained, so a freshly built document neither keeps an undo step
/// per insert nor carries notifications nobody reads.
pub fn from_str(text: &str) -> EngineDocument {
    let mut document = EngineDocument::new();
    if text.is_empty() {
        return document;
    }
    document.set_undo_collection(false);
    document
        .insert_bytes(0, text.as_bytes())
        .expect("a &str is valid UTF-8");
    document.set_undo_collection(true);
    document.drain_modifications();
    document.empty_undo_buffer();
    document
}

/// Builds an engine document from string chunks, for example the chunks of
/// the editor buffer being handed to the engine.
///
/// Chunks are concatenated into [`SEGMENT_FLUSH`]-byte segments before they
/// reach the engine, so a rope-sized number of chunks does not become a
/// rope-sized number of engine edits. Every chunk must be valid UTF-8
/// (rope chunks always are); a chunk that is not is skipped, the same
/// defensive stance the engine's own `insert_str` takes.
pub fn from_chunks<'a>(chunks: impl Iterator<Item = &'a str>) -> EngineDocument {
    let mut document = EngineDocument::new();
    let mut pending: Vec<u8> = Vec::with_capacity(SEGMENT_FLUSH);
    for chunk in chunks {
        pending.extend_from_slice(chunk.as_bytes());
        if pending.len() >= SEGMENT_FLUSH {
            take_pending(&mut pending, &mut document);
        }
    }
    if !pending.is_empty() {
        let segment = std::mem::take(&mut pending);
        document
            .insert_bytes(document.len(), &segment)
            .expect("appending valid UTF-8 at the document end");
    }
    document
}

/// The document's text as one `String`, the write-back boundary's
/// one-shot materialization.
pub fn to_string(document: &EngineDocument) -> String {
    let len = document.len();
    let bytes = document
        .slice_copy(0..len)
        .expect("the whole document is in range");
    String::from_utf8(bytes).expect("the engine stores valid UTF-8")
}

/// The number of characters (Unicode scalar values) in the document.
///
/// Streams the bytes once; nothing is materialized.
pub fn char_count(document: &EngineDocument) -> usize {
    let mut count = 0usize;
    let len = document.len();
    let mut at = 0usize;
    while at < len {
        // Byte at `at` starts a character: its width is the length of the
        // UTF-8 sequence it leads.
        let first = document.byte_at(at);
        let width = utf8_width(first);
        count += 1;
        at += width;
    }
    count
}

/// Iterates an engine document's characters, line terminators included,
/// in document order.
///
/// The stream is exactly the characters of [`lines`]: every line's content
/// followed by its terminator, so the sequence equals the document's text.
/// One small line `String` is live at a time.
pub(crate) fn chars(document: &EngineDocument) -> Chars<'_> {
    Chars {
        lines: LineIter::new(document),
        current: String::new(),
        at: 0,
    }
}

/// The character stream of [`chars`].
pub(crate) struct Chars<'a> {
    lines: LineIter<'a>,
    current: String,
    at: usize,
}

impl Iterator for Chars<'_> {
    type Item = char;

    fn next(&mut self) -> Option<char> {
        loop {
            if self.at < self.current.len() {
                let ch = self.current[self.at..].chars().next()?;
                self.at += ch.len_utf8();
                return Some(ch);
            }
            let (content, terminator) = self.lines.next()?;
            let mut line = content;
            if let Some(style) = terminator {
                line.push_str(style.as_str());
            }
            self.current = line;
            self.at = 0;
        }
    }
}

/// Flushes the front of `pending` into `document` and clears what was
/// taken.
fn take_pending(pending: &mut Vec<u8>, document: &mut EngineDocument) {
    if pending.is_empty() {
        return;
    }
    let mut end = pending.len().min(SEGMENT_FLUSH);
    while end > 0 && end < pending.len() && !is_boundary(pending, end) {
        end -= 1;
    }
    let segment: Vec<u8> = pending.drain(..end).collect();
    flush_segment(document, &segment);
}

/// Appends one valid-UTF-8 segment at the document end.
fn flush_segment(document: &mut EngineDocument, segment: &[u8]) {
    document
        .insert_bytes(document.len(), segment)
        .expect("appending valid UTF-8 at the document end");
}

/// True when `at` is a UTF-8 character boundary of `bytes`.
fn is_boundary(bytes: &[u8], at: usize) -> bool {
    at == 0 || at == bytes.len() || !is_continuation(bytes[at])
}

/// True for a UTF-8 continuation byte (`10xxxxxx`).
fn is_continuation(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// The width of the UTF-8 sequence led by `first`.
fn utf8_width(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

/// A line of text and the terminator that followed it.
///
/// The terminator is `None` only for the final line of a text that does
/// not end with a terminator. The pairing matches the counting rules of
/// [`LineEndingCensus`](crate::LineEndingCensus): a trailing terminator
/// adds no extra empty line, and an empty document has no lines.
pub(crate) type Line = (String, Option<LineEnding>);

/// Iterates an engine document line by line.
///
/// The engine's own line index (line starts over `\n`, `\r`, and `\r\n`)
/// drives the iteration; each line is copied out once as a small `String`,
/// the same per-line profile the rope-based operations had. The final
/// line, when the document ends with a terminator, is not yielded: the
/// trailing terminator does not open an extra empty line.
pub(crate) struct LineIter<'a> {
    document: &'a EngineDocument,
    line: usize,
    lines: usize,
}

impl<'a> LineIter<'a> {
    pub(crate) fn new(document: &'a EngineDocument) -> LineIter<'a> {
        LineIter {
            document,
            line: 0,
            lines: document.line_count(),
        }
    }
}

impl Iterator for LineIter<'_> {
    type Item = Line;

    fn next(&mut self) -> Option<Line> {
        // The line to produce, or `None` when the document is exhausted.
        // A document that ends with a terminator carries a final empty
        // line in the engine's index; it is not a line of text.
        while self.line < self.lines {
            let index = self.line;
            self.line += 1;
            let raw = self.document.line_bytes(index).ok()?;
            let last = index == self.lines - 1;
            if last {
                // The engine always reports one line; an empty document's
                // single line is no line of text.
                if raw.is_empty() {
                    continue;
                }
                let content = String::from_utf8(raw).expect("the engine stores valid UTF-8");
                return Some((content, None));
            }
            let terminator = terminator_of(&raw);
            let content_len = raw.len() - terminator_len(&terminator);
            let content = String::from_utf8(raw[..content_len].to_vec())
                .expect("the engine stores valid UTF-8");
            return Some((content, terminator));
        }
        None
    }
}

/// The terminator at the end of a raw engine line, which includes it.
fn terminator_of(raw: &[u8]) -> Option<LineEnding> {
    match raw.last() {
        Some(b'\n') => {
            if raw.len() >= 2 && raw[raw.len() - 2] == b'\r' {
                Some(LineEnding::Crlf)
            } else {
                Some(LineEnding::Lf)
            }
        }
        Some(b'\r') => Some(LineEnding::Cr),
        _ => None,
    }
}

/// The byte length of a terminator.
fn terminator_len(terminator: &Option<LineEnding>) -> usize {
    match terminator {
        None => 0,
        Some(LineEnding::Cr) | Some(LineEnding::Lf) => 1,
        Some(LineEnding::Crlf) => 2,
    }
}

/// Accumulates output text and feeds the engine in large segments.
pub(crate) struct SegBuffer {
    buf: String,
    out: EngineDocument,
}

impl SegBuffer {
    pub(crate) fn new() -> SegBuffer {
        SegBuffer {
            buf: String::new(),
            out: EngineDocument::new(),
        }
    }

    pub(crate) fn push_str(&mut self, text: &str) {
        self.buf.push_str(text);
        if self.buf.len() >= SEGMENT_FLUSH {
            self.flush();
        }
    }

    pub(crate) fn push_char(&mut self, ch: char) {
        self.buf.push(ch);
        if self.buf.len() >= SEGMENT_FLUSH {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.buf.is_empty() {
            return;
        }
        // A split of `buf` at a character boundary keeps every engine edit
        // valid; the buffer contents are valid UTF-8, so any `char_indices`
        // boundary works.
        let mut take = self.buf.len();
        while take > SEGMENT_FLUSH && !self.buf.is_char_boundary(take) {
            take -= 1;
        }
        let segment: String = self.buf.drain(..take).collect();
        self.out
            .insert_bytes(self.out.len(), segment.as_bytes())
            .expect("appending valid UTF-8 at the document end");
    }

    pub(crate) fn finish(mut self) -> EngineDocument {
        self.flush();
        if !self.buf.is_empty() {
            self.out
                .insert_bytes(self.out.len(), self.buf.as_bytes())
                .expect("appending valid UTF-8 at the document end");
        }
        self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(text: &str) -> Vec<Line> {
        LineIter::new(&from_str(text)).collect()
    }

    #[test]
    fn lines_split_on_all_three_terminators() {
        assert_eq!(
            lines_of("a\r\nb\rc\nd"),
            vec![
                ("a".to_owned(), Some(LineEnding::Crlf)),
                ("b".to_owned(), Some(LineEnding::Cr)),
                ("c".to_owned(), Some(LineEnding::Lf)),
                ("d".to_owned(), None),
            ]
        );
    }

    #[test]
    fn a_trailing_terminator_opens_no_extra_line() {
        assert_eq!(
            lines_of("a\n"),
            vec![("a".to_owned(), Some(LineEnding::Lf))]
        );
        assert_eq!(
            lines_of("a\n\n"),
            vec![
                ("a".to_owned(), Some(LineEnding::Lf)),
                (String::new(), Some(LineEnding::Lf)),
            ]
        );
        assert_eq!(lines_of(""), vec![]);
        assert_eq!(lines_of("\n"), vec![(String::new(), Some(LineEnding::Lf))]);
    }

    #[test]
    fn round_trip_preserves_the_text() {
        for text in [
            "",
            "hello",
            "héllo wörld",
            "a\r\nb\rc\nd\n",
            "日本語の文章\n",
            "🙂🇦🇶\r\n",
        ] {
            assert_eq!(to_string(&from_str(text)), text);
            assert_eq!(to_string(&from_chunks([text].into_iter())), text);
        }
    }

    #[test]
    fn char_counts_count_scalars_not_bytes() {
        assert_eq!(char_count(&from_str("héllo")), 5);
        assert_eq!(char_count(&from_str("日本語")), 3);
        assert_eq!(char_count(&from_str("🙂")), 1);
        assert_eq!(char_count(&from_str("")), 0);
    }

    #[test]
    fn segments_never_split_characters() {
        let text = "é".repeat(SEGMENT_FLUSH * 2 + 3);
        let document = from_str(&text);
        assert_eq!(document.len(), text.len());
        assert_eq!(to_string(&document), text);
    }

    #[test]
    fn seg_buffer_finishes_small_and_large_outputs() {
        let mut buffer = SegBuffer::new();
        buffer.push_str("one");
        buffer.push_char('!');
        assert_eq!(to_string(&buffer.finish()), "one!");

        let text = "é".repeat(SEGMENT_FLUSH);
        let mut buffer = SegBuffer::new();
        buffer.push_str(&text);
        buffer.push_str("!");
        assert_eq!(to_string(&buffer.finish()), format!("{text}!"));
    }

    #[test]
    fn empty_engine_documents_have_one_index_line() {
        let document = from_str("");
        assert_eq!(document.line_count(), 1);
        assert_eq!(document.len(), 0);
    }
}

#[cfg(test)]
mod bench_debug {
    use super::*;

    #[test]
    fn time_large_build_phases() {
        let line = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ+-\n";
        for (mib, chunk) in [(2usize, "a".repeat(1024)), (2, line.to_owned())] {
            let count = (mib * 1024 * 1024) / chunk.len();
            let data = chunk.repeat(count);
            let t0 = std::time::Instant::now();
            let mut probe = EngineDocument::new();
            probe.set_undo_collection(false);
            probe.insert_bytes(0, data.as_bytes()).expect("valid");
            eprintln!(
                "PHASE {mib}MiB chunk={} lines={} raw insert {:?}",
                chunk.len(),
                probe.line_count(),
                t0.elapsed()
            );
        }
        let count = (16 * 1024 * 1024) / line.len();
        let data = line.repeat(count);
        let t0 = std::time::Instant::now();
        let mut probe = EngineDocument::new();
        probe.set_undo_collection(false);
        probe.insert_bytes(0, data.as_bytes()).expect("valid");
        let t_probe = std::time::Instant::now();
        eprintln!("PHASE raw insert {:?}", t_probe - t0);
        let document = from_str(&data);
        let t1 = std::time::Instant::now();
        eprintln!("PHASE from_str {:?}", t1 - t_probe);
        let census_lines = document.line_count();
        let t2 = std::time::Instant::now();
        let lines = LineIter::new(&document).count();
        let t3 = std::time::Instant::now();
        let chars = char_count(&document);
        let t4 = std::time::Instant::now();
        eprintln!(
            "build={:?} line_count={} ({:?}) lineiter={} ({:?}) char_count={} ({:?})",
            t1 - t0,
            census_lines,
            t2 - t1,
            lines,
            t3 - t2,
            chars,
            t4 - t3
        );
    }
}
