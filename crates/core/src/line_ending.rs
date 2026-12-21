//! Line-ending detection, census, and normalization.
//!
//! LF, CRLF, and CR are all preserved as-is; nothing in this crate rewrites
//! line endings unless the caller explicitly asks for normalization.

/// A line terminator style.
///
/// Interoperates with the Edit engine's `EolMode` through [`From`]:
/// document analysis in this crate speaks `LineEnding`, while the
/// editing engine's message surface speaks `EolMode`; the conversion
/// keeps the two vocabularies consistent without coupling the crates
/// beyond the type mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// Unix-style line feed.
    Lf,
    /// Windows-style carriage return + line feed.
    Crlf,
    /// Classic Mac-style carriage return.
    Cr,
}

impl LineEnding {
    /// The terminator as text, e.g. `"\r\n"`.
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "\n",
            LineEnding::Crlf => "\r\n",
            LineEnding::Cr => "\r",
        }
    }
}

impl From<notepadrust_edit::EolMode> for LineEnding {
    fn from(mode: notepadrust_edit::EolMode) -> Self {
        match mode {
            notepadrust_edit::EolMode::Crlf => LineEnding::Crlf,
            notepadrust_edit::EolMode::Cr => LineEnding::Cr,
            notepadrust_edit::EolMode::Lf => LineEnding::Lf,
        }
    }
}

impl From<LineEnding> for notepadrust_edit::EolMode {
    fn from(ending: LineEnding) -> Self {
        match ending {
            LineEnding::Crlf => notepadrust_edit::EolMode::Crlf,
            LineEnding::Cr => notepadrust_edit::EolMode::Cr,
            LineEnding::Lf => notepadrust_edit::EolMode::Lf,
        }
    }
}

/// Counts of every line terminator in a document, plus the total number of
/// lines.
///
/// A trailing final newline does not add an extra empty line, and an empty
/// document has zero lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LineEndingCensus {
    /// Number of lone LF terminators.
    pub lf: u64,
    /// Number of CRLF terminators (never double-counted as CR + LF).
    pub crlf: u64,
    /// Number of lone CR terminators.
    pub cr: u64,
    /// Total number of lines the terminators produce.
    pub lines: u64,
}

impl LineEndingCensus {
    /// Total number of line terminators of all styles.
    pub fn total_endings(&self) -> u64 {
        self.lf + self.crlf + self.cr
    }
}

/// Scans text chunk by chunk and produces a [`LineEndingCensus`].
///
/// Chunks may split a CRLF pair across their boundary; the scanner carries a
/// pending CR between chunks so the pair is counted once.
pub(crate) struct CensusScanner {
    lf: u64,
    crlf: u64,
    cr: u64,
    pending_cr: bool,
    saw_any_byte: bool,
    last_byte: u8,
}

impl CensusScanner {
    pub(crate) fn new() -> Self {
        CensusScanner {
            lf: 0,
            crlf: 0,
            cr: 0,
            pending_cr: false,
            saw_any_byte: false,
            last_byte: 0,
        }
    }

    pub(crate) fn push_chunk(&mut self, chunk: &str) {
        for &byte in chunk.as_bytes() {
            self.saw_any_byte = true;
            self.last_byte = byte;
            match byte {
                b'\r' => {
                    if self.pending_cr {
                        self.cr += 1;
                    }
                    self.pending_cr = true;
                }
                b'\n' => {
                    if self.pending_cr {
                        self.crlf += 1;
                    } else {
                        self.lf += 1;
                    }
                    self.pending_cr = false;
                }
                _ => {
                    if self.pending_cr {
                        self.cr += 1;
                    }
                    self.pending_cr = false;
                }
            }
        }
    }

    pub(crate) fn finish(self) -> LineEndingCensus {
        // A CR still pending at end of text is a real CR terminator.
        let cr = if self.pending_cr {
            self.cr + 1
        } else {
            self.cr
        };
        let total = self.lf + self.crlf + cr;
        let ends_with_break = self.saw_any_byte && (self.pending_cr || self.last_byte == b'\n');
        let lines = if self.saw_any_byte && !ends_with_break {
            total + 1
        } else {
            total
        };
        LineEndingCensus {
            lf: self.lf,
            crlf: self.crlf,
            cr,
            lines,
        }
    }
}

/// Rewrites every line ending to a single target style while streaming text
/// through chunk by chunk.
///
/// Carries a pending CR between chunks so a CRLF pair split across a chunk
/// boundary collapses into one terminator instead of two.
pub(crate) struct Normalizer {
    target: LineEnding,
    pending_cr: bool,
}

impl Normalizer {
    pub(crate) fn new(target: LineEnding) -> Self {
        Normalizer {
            target,
            pending_cr: false,
        }
    }

    /// Transform one chunk. `out` is cleared and filled with the normalized
    /// text for this chunk; it may be empty when the chunk is empty.
    pub(crate) fn push_chunk(&mut self, chunk: &str, out: &mut String) {
        out.clear();
        let mut held = std::mem::replace(&mut self.pending_cr, false);
        for ch in chunk.chars() {
            if held {
                // Resolve a CR held back from an earlier chunk: together with
                // a LF it forms one CRLF terminator, otherwise it stands
                // alone. Either way the held CR becomes one terminator.
                held = false;
                out.push_str(self.target.as_str());
                if ch == '\n' {
                    continue;
                }
            }
            match ch {
                '\r' => held = true,
                '\n' => out.push_str(self.target.as_str()),
                other => out.push(other),
            }
        }
        self.pending_cr = held;
    }

    /// If a CR is still pending at end of text, emit its terminator and
    /// return `true`; otherwise clear `out` and return `false`.
    pub(crate) fn take_pending(&mut self, out: &mut String) -> bool {
        out.clear();
        if self.pending_cr {
            self.pending_cr = false;
            out.push_str(self.target.as_str());
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn census(text: &str) -> LineEndingCensus {
        let mut scanner = CensusScanner::new();
        scanner.push_chunk(text);
        scanner.finish()
    }

    fn split_chunks(text: &str, size: usize) -> Vec<&str> {
        let mut chunks = Vec::new();
        let mut rest = text;
        while !rest.is_empty() {
            let take = rest
                .char_indices()
                .nth(size)
                .map_or(rest.len(), |(idx, ch)| idx + ch.len_utf8());
            let (chunk, remainder) = rest.split_at(take.min(rest.len()));
            chunks.push(chunk);
            rest = remainder;
        }
        chunks
    }

    fn census_chunked(text: &str, size: usize) -> LineEndingCensus {
        let mut scanner = CensusScanner::new();
        for chunk in split_chunks(text, size) {
            scanner.push_chunk(chunk);
        }
        scanner.finish()
    }

    #[test]
    fn pure_endings_counted() {
        assert_eq!(
            census("a\nb\nc"),
            LineEndingCensus {
                lf: 2,
                crlf: 0,
                cr: 0,
                lines: 3
            }
        );
        assert_eq!(
            census("a\r\nb\r\nc\r\n"),
            LineEndingCensus {
                lf: 0,
                crlf: 3,
                cr: 0,
                lines: 3
            }
        );
        assert_eq!(
            census("a\rb\rc\r"),
            LineEndingCensus {
                lf: 0,
                crlf: 0,
                cr: 3,
                lines: 3
            }
        );
    }

    #[test]
    fn trailing_newline_does_not_add_a_line() {
        assert_eq!(
            census("one\n"),
            LineEndingCensus {
                lf: 1,
                crlf: 0,
                cr: 0,
                lines: 1
            }
        );
        assert_eq!(
            census(""),
            LineEndingCensus {
                lf: 0,
                crlf: 0,
                cr: 0,
                lines: 0
            }
        );
        assert_eq!(
            census("just text"),
            LineEndingCensus {
                lf: 0,
                crlf: 0,
                cr: 0,
                lines: 1
            }
        );
        assert_eq!(
            census("\n"),
            LineEndingCensus {
                lf: 1,
                crlf: 0,
                cr: 0,
                lines: 1
            }
        );
    }

    #[test]
    fn mixed_endings_counted_exactly() {
        // a CRLF b LF c CR d LF
        assert_eq!(
            census("a\r\nb\nc\rd\n"),
            LineEndingCensus {
                lf: 2,
                crlf: 1,
                cr: 1,
                lines: 4
            }
        );
        assert_eq!(
            census("\r\r\n\r"),
            LineEndingCensus {
                lf: 0,
                crlf: 1,
                cr: 2,
                lines: 3
            }
        );
    }

    #[test]
    fn census_is_chunk_boundary_safe() {
        let text = "alpha\r\nbeta\ngamma\rdelta\rend";
        let whole = census(text);
        for size in 1..40 {
            assert_eq!(census_chunked(text, size), whole, "chunk size {size}");
        }
    }

    #[test]
    fn normalizer_rewrites_all_endings() {
        let mut normalizer = Normalizer::new(LineEnding::Lf);
        let mut out = String::new();
        normalizer.push_chunk("a\r\nb\rc\n", &mut out);
        assert_eq!(out, "a\nb\nc\n");
        assert!(!normalizer.take_pending(&mut out));
    }

    #[test]
    fn normalizer_collapses_crlf_across_chunk_boundary() {
        for target in [LineEnding::Lf, LineEnding::Crlf, LineEnding::Cr] {
            let mut normalizer = Normalizer::new(target);
            let mut out = String::new();
            let mut joined = String::new();
            normalizer.push_chunk("abc\r", &mut out);
            joined.push_str(&out);
            normalizer.push_chunk("\ndef", &mut out);
            joined.push_str(&out);
            assert!(!normalizer.take_pending(&mut out));
            joined.push_str(&out);
            assert_eq!(joined, format!("abc{}def", target.as_str()));
        }
    }

    #[test]
    fn normalizer_handles_trailing_cr() {
        let mut normalizer = Normalizer::new(LineEnding::Crlf);
        let mut out = String::new();
        normalizer.push_chunk("text\r", &mut out);
        assert_eq!(out, "text");
        assert!(normalizer.take_pending(&mut out));
        assert_eq!(out, "\r\n");
        assert!(!normalizer.take_pending(&mut out));
    }

    #[test]
    fn normalizer_keeps_double_cr_as_two_endings() {
        let mut normalizer = Normalizer::new(LineEnding::Lf);
        let mut out = String::new();
        normalizer.push_chunk("a\r\r\nb", &mut out);
        assert_eq!(out, "a\n\nb");
    }
}
