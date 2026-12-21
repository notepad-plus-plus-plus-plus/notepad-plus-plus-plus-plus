//! Byte-level Unicode analysis: strict UTF-8 validation, UTF-16 and UTF-32
//! structural detection, and BOM recognition.

/// A recognized byte order mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bom {
    Utf8,
    Utf16Le,
    Utf16Be,
    Utf32Le,
    Utf32Be,
}

/// Checks for a byte order mark at the start of `bytes`.
pub(crate) fn detect_bom(bytes: &[u8]) -> Option<Bom> {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        Some(Bom::Utf8)
    } else if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) {
        Some(Bom::Utf32Le)
    } else if bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        Some(Bom::Utf32Be)
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        Some(Bom::Utf16Le)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        Some(Bom::Utf16Be)
    } else {
        None
    }
}

/// The outcome of scanning bytes as UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Utf8Scan {
    /// Whether every sequence is valid UTF-8 (a truncated final sequence is
    /// reported separately and still counts as invalid here).
    pub valid: bool,
    /// Number of multi-byte sequences seen.
    pub multibyte_sequences: usize,
    /// Whether the input ends with a truncated (incomplete) sequence.
    pub truncated_tail: bool,
}

/// Scans `bytes` as UTF-8, collecting sequence statistics.
pub(crate) fn scan_utf8(bytes: &[u8]) -> Utf8Scan {
    let mut valid = true;
    let mut multibyte_sequences = 0usize;
    let mut truncated_tail = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        let len = if b < 0x80 {
            1
        } else if b & 0xE0 == 0xC0 {
            2
        } else if b & 0xF0 == 0xE0 {
            3
        } else if b & 0xF8 == 0xF0 {
            4
        } else {
            valid = false;
            break;
        };
        if len == 1 {
            i += 1;
            continue;
        }
        let end = i + len;
        if end > bytes.len() {
            truncated_tail = true;
            valid = false;
            break;
        }
        let mut ok = true;
        for &c in &bytes[i + 1..end] {
            if c & 0xC0 != 0x80 {
                ok = false;
            }
        }
        // Reject overlong encodings, surrogates, and out-of-range scalars.
        let value = match len {
            2 => ((b & 0x1F) as u32) << 6 | (bytes[i + 1] & 0x3F) as u32,
            3 => {
                ((b & 0x0F) as u32) << 12
                    | ((bytes[i + 1] & 0x3F) as u32) << 6
                    | (bytes[i + 2] & 0x3F) as u32
            }
            _ => {
                ((b & 0x07) as u32) << 18
                    | ((bytes[i + 1] & 0x3F) as u32) << 12
                    | ((bytes[i + 2] & 0x3F) as u32) << 6
                    | (bytes[i + 3] & 0x3F) as u32
            }
        };
        if ok
            && (match len {
                2 => value >= 0x80,
                3 => (0x800..=0xFFFF).contains(&value) && !(0xD800..=0xDFFF).contains(&value),
                _ => (0x10000..=0x10FFFF).contains(&value),
            })
        {
            multibyte_sequences += 1;
            i = end;
        } else {
            valid = false;
            break;
        }
    }
    Utf8Scan {
        valid,
        multibyte_sequences,
        truncated_tail,
    }
}

/// Statistics from structural UTF-16 analysis.
///
/// UTF-16 text for European and Middle-Eastern scripts (Latin, Greek,
/// Cyrillic, Hebrew, Arabic) has every other byte in a narrow low range
/// (0x00-0x08) on one side of the stream. The analysis measures how
/// concentrated the high side is, per alignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Utf16Pattern {
    /// Fraction of odd-position bytes that are plausible high bytes
    /// (0x00-0x08) — suggests UTF-16LE.
    pub le_narrow_ratio: f64,
    /// Fraction of even-position bytes that are plausible high bytes —
    /// suggests UTF-16BE.
    pub be_narrow_ratio: f64,
}

/// Measures high-side byte concentration over the first 4 KiB.
pub(crate) fn utf16_pattern(bytes: &[u8]) -> Utf16Pattern {
    let window = &bytes[..bytes.len().min(4096)];
    if window.len() < 4 {
        return Utf16Pattern {
            le_narrow_ratio: 0.0,
            be_narrow_ratio: 0.0,
        };
    }
    let mut odd_narrow = 0usize;
    let mut odd_total = 0usize;
    let mut even_narrow = 0usize;
    let mut even_total = 0usize;
    for (i, &b) in window.iter().enumerate() {
        if i % 2 == 0 {
            even_total += 1;
            if b <= 0x08 {
                even_narrow += 1;
            }
        } else {
            odd_total += 1;
            if b <= 0x08 {
                odd_narrow += 1;
            }
        }
    }
    Utf16Pattern {
        le_narrow_ratio: if odd_total == 0 {
            0.0
        } else {
            odd_narrow as f64 / odd_total as f64
        },
        be_narrow_ratio: if even_total == 0 {
            0.0
        } else {
            even_narrow as f64 / even_total as f64
        },
    }
}

/// Checks UTF-32 plausibility: zeros must appear at every fourth position
/// (LE: 0,1,2 for ASCII/Latin-heavy text means pattern is 3 zeros per 4
/// bytes at positions 1,2,3; BE: zeros at 0,1,2).
pub(crate) fn utf32_pattern(bytes: &[u8]) -> Option<(f64, f64)> {
    // Returns (le_score, be_score): fraction of 4-byte groups whose zero
    // count matches the expected pattern for ASCII-heavy text.
    if bytes.len() < 8 {
        return None;
    }
    let groups = bytes.len() / 4;
    let mut le = 0usize;
    let mut be = 0usize;
    for g in 0..groups {
        let quad = &bytes[g * 4..g * 4 + 4];
        let zeros = quad.iter().filter(|&&b| b == 0).count();
        if zeros == 3 && quad[3] != 0 {
            le += 1;
        }
        if zeros == 3 && quad[0] != 0 {
            be += 1;
        }
    }
    Some((le as f64 / groups as f64, be as f64 / groups as f64))
}
