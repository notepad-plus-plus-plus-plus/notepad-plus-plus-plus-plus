//! A first-party character encoding detection library for Notepad++++.
//!
//! `rust-ced` is the Notepad++++ project's own replacement for the uchardet
//! functionality the editor uses to decide how to open files. Detection is
//! **evidence-based**: every conclusion carries a confidence level and the
//! evidence that produced it, and uncertain results are never presented as
//! guaranteed.
//!
//! # Example
//!
//! ```
//! use rust_ced::{detect, Confidence, Encoding};
//!
//! // A byte order mark is decisive.
//! let d = detect(b"\xEF\xBB\xBFhello").unwrap();
//! assert_eq!(d.encoding, Encoding::Utf8);
//! assert_eq!(d.confidence, Confidence::Certain);
//!
//! // Valid multi-byte UTF-8 is strong (but not BOM-level) evidence. This
//! // short sample is capped at Medium by the small-sample rule.
//! let d = detect("héllo wörld — déjà vu".as_bytes()).unwrap();
//! assert_eq!(d.encoding, Encoding::Utf8);
//! assert_eq!(d.confidence, Confidence::Medium);
//!
//! // Pure ASCII is reported as ASCII; it is trivially valid UTF-8 and
//! // compatible with every ASCII-family encoding, which the evidence notes.
//! let d = detect(b"plain text").unwrap();
//! assert_eq!(d.encoding, Encoding::Ascii);
//!
//! // Russian text in KOI8-R is identified by its letter distribution.
//! let koi8 = b"\xf5\xd4\xd2\xcf\x20\xd7\x20\xcd\xc1\xcc\xc5\xce\xd8\xcb\xcf\xcd\x20\xd0\xcf\xd2\xd4\xcf\xd7\xcf\xcd\x20\xc7\xcf\xd2\xcf\xc4\xc5\x20\xce\xc1\xde\xc9\xce\xc1\xcc\xcf\xd3\xd8\x20\xd4\xc9\xc8\xcf\x2e\x20\xf2\xd9\xc2\xc1\xcb\xc9\x20\xd0\xd2\xcf\xd7\xc5\xd2\xd1\xcc\xc9\x20\xd3\xc5\xd4\xc9\x2c\x20\xde\xc9\xce\xc9\xcc\xc9\x20\xcc\xcf\xc4\xcb\xc9\x20\xc9\x20\xd3\xd0\xcf\xd2\xc9\xcc\xc9";
//! let d = detect(koi8).unwrap();
//! assert_eq!(d.encoding, Encoding::Koi8R);
//!
//! // Ambiguous input is labelled as such, never guessed silently.
//! let d = detect(&[]).unwrap();
//! assert_eq!(d.encoding, Encoding::Unknown);
//! ```
//!
//! # How detection works
//!
//! 1. **BOM check** — a recognized BOM yields `Certain`.
//! 2. **UTF-32 / UTF-16 structural check** — zero-byte alignment patterns
//!    over the sample yield `High` when consistent (BOM-less UTF-16 with
//!    non-Latin text is detected here).
//! 3. **Strict UTF-8 validation** — valid multi-byte sequences are strong
//!    evidence (`High`); a truncated final sequence is recorded as evidence
//!    and the valid prefix still decides. Pure ASCII reports `Ascii`
//!    (`Certain`) with a note that every ASCII-compatible encoding remains
//!    possible.
//! 4. **Single-byte legacy candidates** (windows-1252, ISO-8859-1,
//!    windows-1251, KOI8-R) are decoded with generated Unicode tables and
//!    scored: letter ratio, control-character penalty, undefined-position
//!    penalty, language-model fit (chi-square over letter frequencies), and
//!    common-word hits. When windows-1252 and ISO-8859-1 decode identically
//!    (no 0x80-0x9F bytes), the result lists the other as compatible rather
//!    than pretending to distinguish them.
//! 5. **Multi-byte CJK candidates** (Shift-JIS, EUC-JP, GBK, Big5, EUC-KR)
//!    are checked structurally (lead/trail ranges) and scored by how their
//!    lead bytes concentrate in the bands each encoding's common characters
//!    actually occupy (kana bands, Hangul band, GB2312 level-1 hanzi band,
//!    Big5 common band). Close calls are reported with alternatives.
//!
//! # Confidence levels
//!
//! | Level | Meaning |
//! | --- | --- |
//! | `Certain` | Structural proof (BOM); not a guess |
//! | `High` | Strong, self-consistent evidence |
//! | `Medium` | Plausible leader with competing candidates |
//! | `Low` | Weak evidence; treat as a hint only |
//!
//! Short samples cap the confidence: below 16 bytes the result is at most
//! `Low` (unless a BOM proves it), below 64 bytes at most `Medium`.
//!
//! The supported encoding set is intentionally smaller than uchardet's
//! (notably: other ISO-8859 parts, windows-125x parts beyond 1251/1252,
//! ISO-2022 family, UTF-7, TIS-620, and Hebrew/Arabic/Greek code pages are
//! not yet modelled). Unknown-by-us input is reported as
//! [`Encoding::Unknown`] rather than forced into a wrong answer.
//!
//! The crate has no dependencies and forbids `unsafe` code.

#![forbid(unsafe_code)]

mod multibyte;
mod singlebyte;
mod tables;
mod unicode;

use std::fmt;

/// The encodings this library can report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Encoding {
    /// UTF-8 (with or without BOM; see [`Detection::had_bom`]).
    Utf8,
    /// Pure ASCII (valid in UTF-8 and every ASCII-compatible encoding).
    Ascii,
    /// UTF-16, little endian.
    Utf16Le,
    /// UTF-16, big endian.
    Utf16Be,
    /// UTF-32, little endian.
    Utf32Le,
    /// UTF-32, big endian.
    Utf32Be,
    /// Windows code page 1252 (Western European).
    Windows1252,
    /// ISO-8859-1 (Latin-1).
    Iso8859_1,
    /// Windows code page 1251 (Cyrillic).
    Windows1251,
    /// KOI8-R (Cyrillic).
    Koi8R,
    /// Shift-JIS (Windows-31J / CP932 compatible).
    ShiftJis,
    /// EUC-JP.
    EucJp,
    /// GBK / GB2312 supersets.
    Gbk,
    /// Big5.
    Big5,
    /// EUC-KR (KS X 1001).
    EucKr,
    /// No conclusion from the available evidence.
    Unknown,
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Encoding::Utf8 => "UTF-8",
            Encoding::Ascii => "ASCII",
            Encoding::Utf16Le => "UTF-16LE",
            Encoding::Utf16Be => "UTF-16BE",
            Encoding::Utf32Le => "UTF-32LE",
            Encoding::Utf32Be => "UTF-32BE",
            Encoding::Windows1252 => "windows-1252",
            Encoding::Iso8859_1 => "ISO-8859-1",
            Encoding::Windows1251 => "windows-1251",
            Encoding::Koi8R => "KOI8-R",
            Encoding::ShiftJis => "Shift_JIS",
            Encoding::EucJp => "EUC-JP",
            Encoding::Gbk => "GBK",
            Encoding::Big5 => "Big5",
            Encoding::EucKr => "EUC-KR",
            Encoding::Unknown => "unknown",
        };
        f.write_str(name)
    }
}

/// How much the evidence supports the reported encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    /// Weak evidence; a hint, not a conclusion.
    Low,
    /// A plausible leader with competing candidates.
    Medium,
    /// Strong, self-consistent evidence.
    High,
    /// Structural proof (byte order mark).
    Certain,
}

/// The result of detecting the encoding of a byte buffer.
#[derive(Debug, Clone, PartialEq)]
pub struct Detection {
    /// The best-supported encoding.
    pub encoding: Encoding,
    /// The confidence in that encoding.
    pub confidence: Confidence,
    /// Whether a byte order mark was present.
    pub had_bom: bool,
    /// Other encodings that decode this input identically (or nearly so);
    /// for example ISO-8859-1 vs windows-1252 when no 0x80-0x9F bytes
    /// appear.
    pub also_compatible: Vec<Encoding>,
    /// The evidence trail, in evaluation order.
    pub evidence: Vec<String>,
}

/// Detects the encoding of `bytes`.
///
/// Never fails: insufficient evidence yields [`Encoding::Unknown`] with the
/// evidence explaining why.
pub fn detect(bytes: &[u8]) -> Result<Detection, std::convert::Infallible> {
    Ok(detect_inner(bytes))
}

fn detect_inner(bytes: &[u8]) -> Detection {
    let mut evidence = Vec::new();
    let cap = if bytes.len() < 16 {
        Confidence::Low
    } else if bytes.len() < 64 {
        Confidence::Medium
    } else {
        Confidence::Certain
    };

    // 1. BOM.
    if let Some(bom) = unicode::detect_bom(bytes) {
        let encoding = match bom {
            unicode::Bom::Utf8 => Encoding::Utf8,
            unicode::Bom::Utf16Le => Encoding::Utf16Le,
            unicode::Bom::Utf16Be => Encoding::Utf16Be,
            unicode::Bom::Utf32Le => Encoding::Utf32Le,
            unicode::Bom::Utf32Be => Encoding::Utf32Be,
        };
        evidence.push(format!("byte order mark for {encoding}"));
        return Detection {
            encoding,
            confidence: Confidence::Certain,
            had_bom: true,
            also_compatible: Vec::new(),
            evidence,
        };
    }
    evidence.push("no byte order mark".to_string());

    if bytes.is_empty() {
        evidence.push("empty input".to_string());
        return unknown(evidence);
    }

    // 2. UTF-32 structural.
    if let Some((le, be)) = unicode::utf32_pattern(bytes)
        && (le >= 0.9 || be >= 0.9)
    {
        let encoding = if le >= be {
            Encoding::Utf32Le
        } else {
            Encoding::Utf32Be
        };
        let score = le.max(be);
        evidence.push(format!(
            "{:.0}% of 4-byte groups match the UTF-32 {endianness} zero pattern",
            score * 100.0,
            endianness = if encoding == Encoding::Utf32Le {
                "LE"
            } else {
                "BE"
            }
        ));
        return Detection {
            encoding,
            confidence: Confidence::High.min(cap),
            had_bom: false,
            also_compatible: Vec::new(),
            evidence,
        };
    }

    // 3. UTF-16 structural (needs a decent sample).
    if bytes.len() >= 32 {
        let pattern = unicode::utf16_pattern(bytes);
        if pattern.le_narrow_ratio >= 0.85 || pattern.be_narrow_ratio >= 0.85 {
            let encoding = if pattern.le_narrow_ratio > pattern.be_narrow_ratio {
                Encoding::Utf16Le
            } else {
                Encoding::Utf16Be
            };
            let ratio = pattern.le_narrow_ratio.max(pattern.be_narrow_ratio);
            evidence.push(format!(
                "{:.0}% of {}-position bytes are in the 0x00-0x08 high-byte range (UTF-16{} pattern)",
                ratio * 100.0,
                if encoding == Encoding::Utf16Le { "odd" } else { "even" },
                if encoding == Encoding::Utf16Le { "LE" } else { "BE" },
            ));
            return Detection {
                encoding,
                confidence: Confidence::High.min(cap),
                had_bom: false,
                also_compatible: Vec::new(),
                evidence,
            };
        }
    }

    // 4. Strict UTF-8.
    let scan = unicode::scan_utf8(bytes);
    if scan.valid {
        if scan.multibyte_sequences == 0 {
            evidence
                .push("pure ASCII: valid as UTF-8 and every ASCII-compatible encoding".to_string());
            return Detection {
                encoding: Encoding::Ascii,
                confidence: Confidence::Certain,
                had_bom: false,
                also_compatible: vec![Encoding::Utf8],
                evidence,
            };
        }
        evidence.push(format!(
            "valid UTF-8 with {} multi-byte sequence(s)",
            scan.multibyte_sequences
        ));
        return Detection {
            encoding: Encoding::Utf8,
            confidence: Confidence::High.min(cap),
            had_bom: false,
            also_compatible: Vec::new(),
            evidence,
        };
    }
    evidence.push("not valid UTF-8".to_string());
    if scan.truncated_tail {
        evidence.push("input ends inside a multi-byte sequence (truncated write?)".to_string());
    }

    let has_high = bytes.iter().any(|&b| b >= 0x80);
    if !has_high {
        // Invalid UTF-8 without high bytes cannot happen; unreachable in
        // practice but kept honest.
        evidence.push("no high bytes present".to_string());
        return unknown(evidence);
    }

    // 5. Single-byte candidates.
    let single = singlebyte::analyze(bytes);
    let mut ranked: Vec<(singlebyte::SingleByte, f64, usize)> = single
        .iter()
        .map(|(enc, s)| (*enc, s.quality(), s.word_hits))
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best_sb = ranked[0];
    let second_sb = ranked[1];

    // 6. Multi-byte candidates. They only apply when the sample is
    // genuinely high-byte heavy; Latin text with a few accents is
    // structurally "valid" in several CJK encodings and must not be
    // hijacked by them.
    let high_ratio =
        bytes.iter().filter(|&&b| b >= 0x80).count() as f64 / bytes.len().max(1) as f64;
    let mut ranked_mb: Vec<(multibyte::MultiByte, f64)> = Vec::new();
    if high_ratio >= 0.20 {
        ranked_mb = multibyte::all()
            .iter()
            .map(|&enc| {
                let s = multibyte::analyze(bytes, enc);
                (enc, s.quality())
            })
            .collect();
        ranked_mb.sort_by(|a, b| b.1.total_cmp(&a.1));
    } else {
        evidence.push(format!(
            "only {:.0}% high bytes: multi-byte encodings not considered",
            high_ratio * 100.0
        ));
    }
    let best_mb = ranked_mb.first().copied();
    let second_mb = ranked_mb.get(1).copied();

    // Prefer the multi-byte candidate when it is structurally convincing
    // (a valid_ratio near 1 means every sequence fits that encoding) and
    // its lead bytes actually sit in the expected band.
    if let Some((best_enc, best_quality)) = best_mb {
        let mb_score = multibyte::analyze(bytes, best_enc);
        if mb_score.valid_ratio >= 0.98
            && mb_score.feature >= multibyte::min_feature(best_enc)
            && best_quality > best_sb.1
        {
            let margin = best_quality - second_mb.map(|(_, q)| q).unwrap_or(0.0);
            let encoding = mb_encoding(best_enc);
            evidence.push(format!(
                "{encoding}: {:.0}% of bytes form valid sequences; {:.0}% of double-byte characters in the expected band",
                mb_score.valid_ratio * 100.0,
                mb_score.feature * 100.0
            ));
            let confidence = if margin >= 0.08 {
                Confidence::High
            } else if margin >= 0.02 {
                Confidence::Medium
            } else {
                Confidence::Low
            };
            let also_compatible = if margin < 0.08 {
                second_mb
                    .map(|(e, _)| vec![mb_encoding(e)])
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            return Detection {
                encoding,
                confidence: confidence.min(cap),
                had_bom: false,
                also_compatible,
                evidence,
            };
        }
    }

    // Fall back to the single-byte leader.
    let encoding = sb_encoding(best_sb.0);
    let margin = best_sb.1 - second_sb.1;
    let score = single
        .iter()
        .find(|(e, _)| *e == best_sb.0)
        .map(|(_, s)| s)
        .expect("best candidate exists in the list");
    evidence.push(format!(
        "best single-byte fit {encoding}: {:.0}% letters, chi2 {:.1}, {} common word(s)",
        score.letters * 100.0,
        score.chi,
        score.word_hits
    ));

    let mut also_compatible = Vec::new();
    let mut confidence = if best_sb.1 >= 0.6 && margin >= 0.15 {
        Confidence::High
    } else if best_sb.1 >= 0.35 && margin >= 0.05 {
        Confidence::Medium
    } else {
        Confidence::Low
    };

    // windows-1252 vs ISO-8859-1: identical decodings when no 0x80-0x9F
    // bytes appear. Never pretend to distinguish them.
    let uses_80_9f = bytes.iter().any(|&b| (0x80..=0x9F).contains(&b));
    if best_sb.0 == singlebyte::SingleByte::Windows1252 {
        if !uses_80_9f {
            also_compatible.push(Encoding::Iso8859_1);
            evidence.push(
                "no 0x80-0x9F bytes: windows-1252 and ISO-8859-1 decode identically".to_string(),
            );
            confidence = confidence.min(Confidence::Medium);
        } else {
            evidence.push(
                "0x80-0x9F bytes decode to printable punctuation in windows-1252 (C1 controls in ISO-8859-1)"
                    .to_string(),
            );
            // The 0x80-0x9F range is decisive against ISO-8859-1 (control
            // characters), and Latin word evidence rules out the Cyrillic
            // code page, which shares most of these punctuation positions.
            if best_sb.1 >= 0.45 {
                confidence = Confidence::High;
            }
        }
    } else if best_sb.0 == singlebyte::SingleByte::Iso8859_1 && !uses_80_9f {
        also_compatible.push(Encoding::Windows1252);
        confidence = confidence.min(Confidence::Medium);
    }

    if confidence == Confidence::Low && best_sb.1 < 0.2 {
        evidence.push("no candidate scores meaningfully".to_string());
        return unknown(evidence);
    }

    Detection {
        encoding,
        confidence: confidence.min(cap),
        had_bom: false,
        also_compatible,
        evidence,
    }
}

fn sb_encoding(enc: singlebyte::SingleByte) -> Encoding {
    match enc {
        singlebyte::SingleByte::Windows1252 => Encoding::Windows1252,
        singlebyte::SingleByte::Iso8859_1 => Encoding::Iso8859_1,
        singlebyte::SingleByte::Windows1251 => Encoding::Windows1251,
        singlebyte::SingleByte::Koi8R => Encoding::Koi8R,
    }
}

fn mb_encoding(enc: multibyte::MultiByte) -> Encoding {
    match enc {
        multibyte::MultiByte::ShiftJis => Encoding::ShiftJis,
        multibyte::MultiByte::EucJp => Encoding::EucJp,
        multibyte::MultiByte::Gbk => Encoding::Gbk,
        multibyte::MultiByte::Big5 => Encoding::Big5,
        multibyte::MultiByte::EucKr => Encoding::EucKr,
    }
}

fn unknown(evidence: Vec<String>) -> Detection {
    Detection {
        encoding: Encoding::Unknown,
        confidence: Confidence::Low,
        had_bom: false,
        also_compatible: Vec::new(),
        evidence,
    }
}
