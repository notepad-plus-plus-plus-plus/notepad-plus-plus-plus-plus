//! Evidence-based scoring for single-byte legacy encodings.
//!
//! Two script models are used: a Latin model (windows-1252, ISO-8859-1)
//! scored on letters, typographic punctuation, and common European words;
//! and a Cyrillic model (windows-1251, KOI8-R) scored on letters, Russian
//! letter-frequency fit, and Russian words. The Cyrillic chi-square is what
//! separates KOI8-R from windows-1251: decoding with the wrong code page
//! scrambles the letter distribution.

use crate::tables::{CP1251_HI, CP1252_HI, KOI8R_HI};

/// A single-byte encoding candidate we know how to decode and score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SingleByte {
    Windows1252,
    Iso8859_1,
    Windows1251,
    Koi8R,
}

/// Decodes the high bytes of a document with a candidate's table. ASCII
/// passes through; bytes with no mapping decode to the replacement
/// character (undefined positions are evidence against the candidate).
pub(crate) fn decode(bytes: &[u8], enc: SingleByte) -> Vec<char> {
    let table: &[char; 128] = match enc {
        SingleByte::Windows1252 | SingleByte::Iso8859_1 => &CP1252_HI,
        SingleByte::Windows1251 => &CP1251_HI,
        SingleByte::Koi8R => &KOI8R_HI,
    };
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                char::from(b)
            } else if enc == SingleByte::Iso8859_1 && (0x80..=0x9F).contains(&b) {
                // ISO-8859-1 defines C1 controls here, where windows-1252
                // defines printable punctuation.
                char::from_u32(b as u32).unwrap_or('\u{fffd}')
            } else {
                table[(b - 0x80) as usize]
            }
        })
        .collect()
}

/// Russian letter order by frequency.
const RUSSIAN_ORDER: &str = "оеаинтсрвлкмдпуяызбгчйхжшюцщэфъё";

/// Common European words for the Latin model (English, French, German,
/// Spanish shapes; every entry is space-padded to avoid substring noise).
const LATIN_WORDS: &[&str] = &[
    " the ", " and ", " of ", " to ", " in ", " is ", " was ", " for ", " on ", " with ", " le ",
    " la ", " les ", " des ", " une ", " est ", " dans ", " pour ", " que ", " qui ", " der ",
    " die ", " und ", " den ", " mit ", " nicht ", " ist ", " für ", " el ", " los ", " las ",
    " por ", " con ", " para ",
];

/// Common Russian words.
const RUSSIAN_WORDS: &[&str] = &[
    " и ", " в ", " не ", " на ", " что ", " с ", " как ", " а ", " то ", " все ", " но ", " его ",
];

/// Typographic punctuation that windows-1252/1251 define for 0x80-0x9F —
/// realistic printable text, unlike ISO-8859-1's C1 controls.
fn is_typographic(c: char) -> bool {
    matches!(
        c,
        '‘' | '’'
            | '“'
            | '”'
            | '„'
            | '‚'
            | '–'
            | '—'
            | '•'
            | '…'
            | '†'
            | '‡'
            | '‹'
            | '›'
            | '™'
            | '€'
    )
}

/// The score of one candidate decoding.
pub(crate) struct SingleByteScore {
    pub letters: f64,
    pub typographic: f64,
    pub controls: f64,
    pub undefined: f64,
    pub chi: f64,
    pub observed_letters: usize,
    pub word_hits: usize,
    pub cyrillic_model: bool,
}

/// Scores a decoding of the high bytes.
fn score_chars(chars: &[char], russian: bool) -> SingleByteScore {
    let model: Vec<char> = if russian {
        RUSSIAN_ORDER.chars().collect()
    } else {
        Vec::new()
    };
    let expected: Vec<f64> = if russian {
        let raw: Vec<f64> = (0..model.len())
            .map(|i| 0.1_f64 / (i as f64 + 1.15))
            .collect();
        let total: f64 = raw.iter().sum();
        raw.iter().map(|e| e / total).collect()
    } else {
        Vec::new()
    };

    let high: Vec<char> = chars.iter().copied().filter(|&c| !c.is_ascii()).collect();
    let mut letters = 0usize;
    let mut typographic = 0usize;
    let mut controls = 0usize;
    let mut undefined = 0usize;
    let mut counts = vec![0usize; model.len()];
    for &c in &high {
        if c == '\u{fffd}' {
            undefined += 1;
        } else if c.is_control() {
            controls += 1;
        } else if is_typographic(c) {
            typographic += 1;
        } else if c.is_alphabetic() {
            letters += 1;
            if let Some(pos) = model.iter().position(|&m| m == c) {
                counts[pos] += 1;
            }
        }
    }
    let n = high.len();
    let ratio = |x: usize| if n == 0 { 0.0 } else { x as f64 / n as f64 };
    let observed_total = counts.iter().sum::<usize>();
    let chi = if !russian || observed_total == 0 {
        f64::INFINITY
    } else {
        counts
            .iter()
            .zip(&expected)
            .map(|(&obs, &exp)| {
                let e = exp * observed_total as f64;
                let o = obs as f64;
                (o - e) * (o - e) / e
            })
            .sum()
    };
    let text: String = chars.iter().collect();
    let words = if russian { RUSSIAN_WORDS } else { LATIN_WORDS };
    let word_hits = words.iter().filter(|w| text.contains(*w)).count();
    SingleByteScore {
        letters: ratio(letters),
        typographic: ratio(typographic),
        controls: ratio(controls),
        undefined: ratio(undefined),
        chi,
        observed_letters: observed_total,
        word_hits,
        cyrillic_model: russian,
    }
}

impl SingleByteScore {
    /// A combined quality score; higher is better.
    pub(crate) fn quality(&self) -> f64 {
        let words = (self.word_hits as f64 / 10.0).min(1.0);
        let base = if self.cyrillic_model {
            // Chi-square needs a decent number of observed letters to mean
            // anything; the strength term scales it in.
            let strength = (self.observed_letters as f64 / 40.0).min(1.0);
            let chi_fit = if self.chi.is_finite() {
                1.0 / (1.0 + self.chi / 100.0)
            } else {
                0.0
            };
            0.35 * self.letters + 0.35 * chi_fit * strength + 0.30 * words
        } else {
            0.45 * self.letters + 0.25 * self.typographic + 0.30 * words
        };
        (base - 0.8 * self.controls - 1.5 * self.undefined).max(0.0)
    }
}

/// Scores every single-byte candidate over the sample.
pub(crate) fn analyze(bytes: &[u8]) -> Vec<(SingleByte, SingleByteScore)> {
    let sample = &bytes[..bytes.len().min(8192)];
    vec![
        (
            SingleByte::Windows1252,
            score_chars(&decode(sample, SingleByte::Windows1252), false),
        ),
        (
            SingleByte::Iso8859_1,
            score_chars(&decode(sample, SingleByte::Iso8859_1), false),
        ),
        (
            SingleByte::Windows1251,
            score_chars(&decode(sample, SingleByte::Windows1251), true),
        ),
        (
            SingleByte::Koi8R,
            score_chars(&decode(sample, SingleByte::Koi8R), true),
        ),
    ]
}
