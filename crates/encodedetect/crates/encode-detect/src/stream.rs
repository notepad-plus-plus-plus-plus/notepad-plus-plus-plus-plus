//! Streaming detection over `std::io::Read` sources.
//!
//! Two entry points, both thin layers over [`Detector`]:
//!
//! * [`detect_reader`] — one-shot: read a source to its end and get the
//!   ranked candidates back.
//! * [`DetectingReader`] — an [`io::Read`](Read) adapter that feeds
//!   everything read through it into a detector, for streams consumed
//!   for their own sake (decoding, copying, ...) while detection rides
//!   along.
//!
//! The Rust-side convenience only: the native C ABI is unchanged.

use std::io::{self, Read};

use crate::{Candidate, Detector};

/// The read granularity used by [`detect_reader`]: 64 KiB, the block
/// size the reference tool reads in.
const READ_CHUNK: usize = 64 * 1024;

/// Detects the encoding of everything readable from `reader`.
///
/// Reads the source to its end in fixed-size chunks and returns the
/// ranked candidates. A source smaller than one 64 KiB block is fed
/// as a single whole buffer, so the streamed answer is bit-identical
/// to [`crate::detect`] over the same bytes; a source that spans
/// blocks is a multi-chunk schedule, whose single-byte confidences
/// legitimately vary with the boundaries — the documented reference
/// behaviour (the ASCII / ISO-8859-1 decision is taken in
/// [`finish`](Detector::finish), not per chunk, and adversarially
/// mixed escape input can flip the top answer between schedules
/// exactly like the pinned reference). A source that is at EOF
/// immediately yields no candidates.
///
/// The read granularity is 64 KiB. Single-byte confidence values
/// vary slightly with chunk size — the documented reference
/// behaviour.
///
/// If reading fails mid-stream the `io::Error` is returned and no
/// candidates are produced; the bytes read before the error have been
/// consumed but are not scored into any result.
///
/// # Examples
///
/// ```
/// use encode_detect::detect_reader;
///
/// let text = "Утро в маленьком портовом городе".as_bytes().to_vec();
/// let candidates = detect_reader(std::io::Cursor::new(text)).unwrap();
/// assert_eq!(candidates[0].encoding, encode_detect::Encoding::Utf8);
///
/// // An empty source behaves like detect(&[]): nothing detected.
/// let empty = detect_reader(std::io::Cursor::new(Vec::new())).unwrap();
/// assert!(empty.is_empty());
/// ```
pub fn detect_reader<R: Read>(mut reader: R) -> io::Result<Vec<Candidate>> {
    let mut detector = Detector::new();
    let mut buffer = vec![0u8; READ_CHUNK];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        detector.feed(&buffer[..n]);
    }
    detector.finish();
    Ok(detector.candidates().to_vec())
}

/// An [`io::Read`](Read) adapter that detects the encoding of the bytes
/// read through it.
///
/// Wrap any reader, read through the adapter as usual — every byte
/// passing through is fed to an internal [`Detector`] — then call
/// [`finish`](Self::finish) after the stream is exhausted and read the
/// result with [`candidates`](Self::candidates) /
/// [`best`](Self::best).
///
/// `finish` must be called explicitly: `read` returning `Ok(0)` does
/// not by itself end a detection (`Read` allows zero-length reads
/// without EOF). Reading on after `finish` is allowed and ignored, like
/// [`Detector::feed`] after [`Detector::finish`].
///
/// # Examples
///
/// ```
/// use std::io::Read;
/// use encode_detect::DetectingReader;
///
/// let mut reader = DetectingReader::new(std::io::Cursor::new(
///     b"\xEF\xBB\xBFhello".to_vec(),
/// ));
/// let mut bytes = Vec::new();
/// reader.read_to_end(&mut bytes).unwrap();
/// reader.finish();
/// assert_eq!(reader.best().unwrap().encoding, encode_detect::Encoding::Utf8);
/// ```
pub struct DetectingReader<R> {
    inner: R,
    detector: Detector,
}

impl<R> DetectingReader<R> {
    /// Wraps `inner` with a fresh detector; all subsequent reads
    /// through the adapter feed it.
    pub fn new(inner: R) -> Self {
        DetectingReader {
            inner,
            detector: Detector::new(),
        }
    }

    /// The wrapped reader, by reference.
    pub fn get_ref(&self) -> &R {
        &self.inner
    }

    /// The wrapped reader, by mutable reference. Seeking or repositioning
    /// is the caller's affair; the detector keeps scoring whatever is
    /// subsequently read.
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    /// Unwraps the reader, discarding the detection (a finished result
    /// can be collected through [`Self::detector`] first).
    pub fn into_inner(self) -> R {
        self.inner
    }

    /// The detector receiving the bytes read through the adapter. Use
    /// its accessors — before [`Self::finish`] — to configure language
    /// weighting for the detection in progress.
    pub fn detector(&self) -> &Detector {
        &self.detector
    }

    /// Mutable access to the detector (e.g. to set language weights
    /// while the stream is still being read).
    pub fn detector_mut(&mut self) -> &mut Detector {
        &mut self.detector
    }

    /// Notifies the detector that the input is complete; call this once
    /// the source is exhausted, then read
    /// [`candidates`](Self::candidates) / [`best`](Self::best).
    ///
    /// Idempotent, like [`Detector::finish`].
    pub fn finish(&mut self) {
        self.detector.finish();
    }

    /// The ranked candidates of the finished detection (empty before the
    /// first [`finish`](Self::finish)).
    pub fn candidates(&self) -> &[Candidate] {
        self.detector.candidates()
    }

    /// The best candidate of the finished detection, or `None`.
    pub fn best(&self) -> Option<&Candidate> {
        self.detector.best()
    }
}

impl<R: Read> Read for DetectingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n > 0 {
            self.detector.feed(&buf[..n]);
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Cursor, Read};

    use super::*;
    use crate::detect;

    // Corpus sample used by the parity-style checks below (same file the
    // benchmark suite calls koi8-r).
    const KOI8_R: &[u8] = include_bytes!("../tests/corpus/ru/koi8-r.txt");
    const RU_UTF8: &[u8] = include_bytes!("../tests/corpus/ru/utf-8.txt");

    #[test]
    fn detect_reader_matches_whole_buffer() {
        // A corpus-sized file fits in one chunk, so the streamed and
        // one-shot detections must agree exactly.
        let streamed = detect_reader(Cursor::new(KOI8_R.to_vec())).unwrap();
        let oneshot = detect(KOI8_R);
        assert!(!streamed.is_empty());
        assert_eq!(streamed, oneshot);
        assert_eq!(streamed[0].encoding, crate::Encoding::Koi8R);
    }

    #[test]
    fn detect_reader_utf8_and_bom() {
        let candidates = detect_reader(Cursor::new(RU_UTF8.to_vec())).unwrap();
        assert_eq!(candidates[0].encoding, crate::Encoding::Utf8);

        let bom = b"\xEF\xBB\xBFhello".to_vec();
        let candidates = detect_reader(Cursor::new(bom)).unwrap();
        assert_eq!(candidates[0].encoding, crate::Encoding::Utf8);
        assert!((candidates[0].confidence - 0.99).abs() < 1e-6);
    }

    #[test]
    fn detect_reader_empty_source() {
        let candidates = detect_reader(Cursor::new(Vec::new())).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn detect_reader_propagates_read_errors() {
        struct Failing {
            data: &'static [u8],
            pos: usize,
        }
        impl Read for Failing {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.pos >= 8 {
                    // Fail only after some data was read.
                    return Err(io::Error::other("boom"));
                }
                let take = buf.len().min(8 - self.pos);
                buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
                self.pos += take;
                Ok(take)
            }
        }
        let r = Failing {
            data: RU_UTF8,
            pos: 0,
        };
        assert!(detect_reader(r).is_err());
    }

    #[test]
    fn detecting_reader_tees_bytes() {
        let mut reader = DetectingReader::new(Cursor::new(KOI8_R.to_vec()));
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, KOI8_R);
        reader.finish();
        // read_to_end grows its buffer, so the multi-chunk confidences
        // legitimately differ from the one-shot feed (documented); the
        // top answer does not.
        assert_eq!(reader.best().unwrap().encoding, crate::Encoding::Koi8R);
        assert_eq!(reader.best().unwrap().language, Some("ru"));
        assert_eq!(reader.best().unwrap().encoding, detect(KOI8_R)[0].encoding);
    }

    #[test]
    fn detecting_reader_bom_and_ascii() {
        let mut reader = DetectingReader::new(Cursor::new(b"\xEF\xBB\xBFhello".to_vec()));
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        reader.finish();
        assert_eq!(reader.best().unwrap().encoding, crate::Encoding::Utf8);

        let mut reader = DetectingReader::new(Cursor::new(b"plain text".to_vec()));
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        reader.finish();
        assert_eq!(reader.best().unwrap().encoding, crate::Encoding::Ascii);
    }

    #[test]
    fn detecting_reader_small_reads() {
        // Reading in tiny pieces must not change the answer: the ASCII
        // decision is taken in finish, not per chunk.
        let mut reader = DetectingReader::new(Cursor::new(b"plain ascii text".to_vec()));
        let mut piece = [0u8; 2];
        while reader.read(&mut piece).unwrap() != 0 {}
        reader.finish();
        assert_eq!(reader.best().unwrap().encoding, crate::Encoding::Ascii);
    }

    #[test]
    fn detecting_reader_zero_length_reads_are_inert() {
        // A reader that reports Ok(0) without EOF, then more data: the
        // Read contract lets callers keep looping (read_to_end would
        // legitimately stop; a manual loop must not), and the adapter
        // itself must treat the zero reads as inert.
        struct Interrupted {
            data: &'static [u8],
            pos: usize,
            interrupts: usize,
        }
        impl Read for Interrupted {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.interrupts > 0 {
                    self.interrupts -= 1;
                    return Ok(0);
                }
                if self.pos >= self.data.len() {
                    return Ok(0);
                }
                let take = buf.len().min(self.data.len() - self.pos);
                buf[..take].copy_from_slice(&self.data[self.pos..self.pos + take]);
                self.pos += take;
                Ok(take)
            }
        }
        let mut reader = DetectingReader::new(Interrupted {
            data: b"plain ascii text",
            pos: 0,
            interrupts: 3,
        });
        // 3 zero reads, then two 8-byte data reads, then EOF — all
        // observed explicitly.
        let mut piece = [0u8; 8];
        let mut sizes = Vec::new();
        for _ in 0..6 {
            sizes.push(reader.read(&mut piece).unwrap());
        }
        assert_eq!(sizes, vec![0, 0, 0, 8, 8, 0]);
        reader.finish();
        assert_eq!(reader.best().unwrap().encoding, crate::Encoding::Ascii);
    }

    #[test]
    fn detecting_reader_read_error_propagates() {
        struct FailAfter(&'static [u8]);
        impl Read for FailAfter {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.0.is_empty() {
                    return Err(io::Error::other("boom"));
                }
                let take = buf.len().min(self.0.len());
                buf[..take].copy_from_slice(&self.0[..take]);
                self.0 = &self.0[take..];
                Ok(take)
            }
        }
        let mut reader = DetectingReader::new(FailAfter(RU_UTF8));
        let mut bytes = Vec::new();
        let err = reader.read_to_end(&mut bytes).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Other);
    }

    #[test]
    fn detecting_reader_accessor_roundtrip() {
        let mut reader = DetectingReader::new(Cursor::new(b"data".to_vec()));
        assert_eq!(reader.get_ref().position(), 0);
        reader.get_mut().set_position(2);
        assert_eq!(reader.get_ref().position(), 2);
        let det_before = reader.detector().n_candidates();
        assert_eq!(det_before, 0);
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        reader.finish();
        assert!(reader.detector().n_candidates() > 0);
        let cursor = reader.into_inner();
        assert_eq!(cursor.into_inner(), b"data".to_vec());
    }

    #[test]
    fn detecting_reader_weights_apply() {
        // Language weighting through the detector accessor affects the
        // reported ranking, exactly as with a bare Detector.
        let text = "Утро в маленьком портовом городе начиналось тихо. \
                    Рыбаки проверяли сети, чинили лодки и спорили."
            .as_bytes();
        let unweighted = detect(text);
        let mut reader = DetectingReader::new(Cursor::new(text.to_vec()));
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        reader
            .detector_mut()
            .weigh_language(unweighted[0].language.unwrap(), 0.1);
        reader.finish();
        let best = reader.best().unwrap();
        // Down-weighting the top answer either demotes it or shrinks its
        // weighed confidence below the unweighed one.
        assert!(best.confidence <= unweighted[0].confidence);
    }

    #[test]
    fn reads_after_finish_are_ignored() {
        let mut reader = DetectingReader::new(Cursor::new(b"\xEF\xBB\xBFfirst".to_vec()));
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        reader.finish();
        let finished = reader.best().unwrap().encoding;
        // More data after finish: the detector ignores it.
        let mut more = Vec::new();
        reader.get_mut().set_position(0);
        reader.read_to_end(&mut more).unwrap();
        reader.finish();
        assert_eq!(reader.best().unwrap().encoding, finished);
    }
}
