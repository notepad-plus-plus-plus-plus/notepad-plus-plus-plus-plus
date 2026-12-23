//! Word completion over the engine document: the candidate collection the reference
//! application's `AutoCompletion::showWordComplete` performs.
//!
//! The reference scans the whole document with
//! `\<prefix[^ \t\n\r.,;:"(){}=<>'+!?\[\]]+` — every maximal run of
//! non-separator bytes that starts with the typed prefix — skips the word
//! already under the caret, deduplicates first occurrences, sorts
//! case-sensitively, and caps both each word's length (a 256-byte buffer)
//! and the list it shows. Numbers are skipped when the "Ignore numbers"
//! preference is set and the prefix is all digits. This module ports those
//! rules onto the engine's document without materializing it: candidate
//! words stream out of the document's lines.
//!
//! The separators are the reference's exact set, so underscore, hyphen,
//! slash, and other code punctuation count as word characters here just as
//! there — `left-pad`, `snake_case`, and `CamelCase` are whole words, and
//! UTF-8 sequences are never split (every byte above 0x7F is a word byte).

use crate::EngineDocument;
use crate::text::LineIter;

/// The longest word the collector will return, the reference's 256-byte
/// stack buffer. Longer words are skipped, never truncated.
pub const WORD_MAX_BYTES: usize = 256;

/// The longest candidate list collected, the practical bound the reference
/// implies with Scintilla's auto-completion list; the rest of the document
/// is still scanned, results beyond the cap are dropped.
pub const CANDIDATES_MAX: usize = 1000;

/// Whether `byte` continues a word: anything but the reference's separator
/// set. Space, tab, and the three terminators separate; so do
/// `.,;:"(){}=<>'+!?[]`.
const fn is_word_byte(byte: u8) -> bool {
    !matches!(
        byte,
        b' ' | b'\t'
            | b'\n'
            | b'\r'
            | b'.'
            | b','
            | b';'
            | b':'
            | b'"'
            | b'('
            | b')'
            | b'{'
            | b'}'
            | b'='
            | b'<'
            | b'>'
            | b'\''
            | b'+'
            | b'!'
            | b'?'
            | b'['
            | b']'
    )
}

/// The byte offsets of the word surrounding `caret`: the maximal word run
/// covering it, `(start, end)` with `start <= caret <= end`.
///
/// The run grows left over word bytes in front of the caret and right
/// over word bytes after it, like the reference's
/// WORDSTARTPOSITION/WORDENDPOSITION pair: a caret just past `abc`'s c
/// still carries `abc`, a caret at a word's start carries the word to its
/// right, and a caret between two separator bytes is the empty word at
/// that offset. Callers slice their own prefix (`start..caret`) and
/// exclude word (`start..end`) out of the range.
pub fn word_range(text: &EngineDocument, caret: usize) -> (usize, usize) {
    let len = text.len();
    let caret = caret.min(len);
    let mut start = caret;
    while start > 0 && is_word_byte(text.byte_at(start - 1)) {
        start -= 1;
    }
    let mut end = caret;
    while end < len && is_word_byte(text.byte_at(end)) {
        end += 1;
    }
    (start, end)
}

/// Whether every byte of `bytes` is an ASCII digit, the reference's
/// `isAllDigits` behind the "Ignore numbers" preference.
fn all_digits(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|byte| byte.is_ascii_digit())
}

/// Collects the document's completion candidates for the word `prefix`
/// extends: every word that starts with `prefix`, except `exclude` (the
/// full word already under the caret, so an already-complete word does
/// not offer itself), deduplicated, first occurrences kept, sorted
/// case-sensitively like the reference's plain-text scan, and capped.
///
/// `ignore_numbers` drops everything when the prefix is all digits, the
/// reference's "Ignore numbers" checkbox; `prefix` empty yields nothing,
/// like the reference's `curPos == startPos` guard.
pub fn collect_word_candidates(
    text: &EngineDocument,
    prefix: &[u8],
    exclude: &[u8],
    ignore_numbers: bool,
) -> Vec<String> {
    if prefix.is_empty() || prefix.len() >= WORD_MAX_BYTES {
        return Vec::new();
    }
    if ignore_numbers && all_digits(prefix) {
        return Vec::new();
    }
    let mut words: Vec<String> = Vec::new();
    let mut word = Vec::with_capacity(WORD_MAX_BYTES);
    let mut too_long = false;
    for (content, terminator) in LineIter::new(text) {
        for byte in content.bytes() {
            feed_word_byte(byte, &mut word, &mut too_long, prefix, exclude, &mut words);
        }
        if let Some(style) = terminator {
            // A terminator is a separator set member, so it closes any
            // open word exactly the way the byte stream did.
            for byte in style.as_str().bytes() {
                feed_word_byte(byte, &mut word, &mut too_long, prefix, exclude, &mut words);
            }
        }
    }
    flush_word(&mut word, &mut too_long, prefix, exclude, &mut words);
    // Case-sensitive byte order, the reference's std::sort on the
    // case-matched word list.
    words.sort_unstable();
    words.truncate(CANDIDATES_MAX);
    words
}

/// Feeds one document byte to the word collector.
fn feed_word_byte(
    byte: u8,
    word: &mut Vec<u8>,
    too_long: &mut bool,
    prefix: &[u8],
    exclude: &[u8],
    words: &mut Vec<String>,
) {
    if is_word_byte(byte) {
        if word.len() < WORD_MAX_BYTES {
            word.push(byte);
        } else {
            *too_long = true;
        }
    } else if !word.is_empty() {
        flush_word(word, too_long, prefix, exclude, words);
    }
}

/// Offers one finished word to the candidate list: not over the length
/// cap, starting with the prefix, not the excluded word, and not seen
/// before. Over-long words are skipped whole, never truncated — the
/// reference's fixed 256-byte buffer behaves the same way.
fn flush_word(
    word: &mut Vec<u8>,
    too_long: &mut bool,
    prefix: &[u8],
    exclude: &[u8],
    words: &mut Vec<String>,
) {
    if !*too_long {
        let candidate = word.as_slice();
        if candidate.starts_with(prefix)
            && candidate != exclude
            && words.len() < CANDIDATES_MAX
            && !words.iter().any(|seen| seen.as_bytes() == candidate)
        {
            words.push(String::from_utf8_lossy(candidate).into_owned());
        }
    }
    *too_long = false;
    word.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rope(text: &str) -> EngineDocument {
        crate::text::from_str(text)
    }

    #[test]
    fn the_reference_separators_shape_words() {
        let text = rope("foo_bar snake-case a/b:c?d!e'f\"g");
        let (start, end) = word_range(&text, 3);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "foo_bar");
        let (start, end) = word_range(&text, 8);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "snake-case");
        // Slash and hyphen are NOT in the reference's separator set —
        // "a/b" and "snake-case" are whole words — while the punctuation
        // that is in the set breaks them.
        let (start, end) = word_range(&text, 21);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "a/b");
        let (start, end) = word_range(&text, 24);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "c");
        let (start, end) = word_range(&text, 30);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "f");
    }

    #[test]
    fn a_caret_between_separators_is_an_empty_word() {
        let text = rope("a  b");
        let (start, end) = word_range(&text, 2);
        assert_eq!((start, end), (2, 2), "between the two spaces");
        // A caret just past a word still carries it — typing extends the
        // word to the left — and a caret at a word start carries the word
        // to its right, the reference's WORD*POSITION pair.
        let text = rope("abc def");
        let (start, end) = word_range(&text, 3);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "abc");
        let (start, end) = word_range(&text, 4);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "def");
        let (start, end) = word_range(&text, 7);
        assert_eq!(text.slice_str(start..end).unwrap_or_default(), "def");
        assert_eq!(
            word_range(&text, 100),
            (4, 7),
            "a clamped caret lands at the end and still carries the last word"
        );
    }

    #[test]
    fn candidates_start_with_the_prefix_and_dedupe() {
        let text = rope("rust rocks rusty rust rusted");
        let words = collect_word_candidates(&text, b"rust", b"rust", false);
        assert_eq!(
            words,
            vec!["rusted".to_string(), "rusty".to_string()],
            "the complete word under the caret never offers itself"
        );
    }

    #[test]
    fn an_incomplete_word_offers_itself_when_it_differs_from_the_prefix() {
        let text = rope("rust rusty");
        // The caret after "rust" (start of a longer word not present):
        // prefix "rust", exclude "rust" — so rusty comes back.
        let words = collect_word_candidates(&text, b"rust", b"rust", false);
        assert_eq!(words, vec!["rusty".to_string()]);
        // A prefix that extends into the word: caret after "rust" in
        // "rusty"'s first four bytes makes prefix "rust" and word "rusty".
        let words = collect_word_candidates(&text, b"rust", b"rusty", false);
        assert_eq!(words, vec!["rust".to_string()], "the document's own word");
    }

    #[test]
    fn case_sensitive_prefixes_like_plain_text() {
        let text = rope("Rust rust RUST");
        let words = collect_word_candidates(&text, b"R", b"", false);
        assert_eq!(words, vec!["RUST".to_string(), "Rust".to_string()]);
        let words = collect_word_candidates(&text, b"r", b"", false);
        assert_eq!(words, vec!["rust".to_string()]);
    }

    #[test]
    fn digit_prefixes_yield_nothing_when_numbers_are_ignored() {
        let text = rope("42 421 9");
        assert_eq!(
            collect_word_candidates(&text, b"4", b"42", true),
            Vec::<String>::new(),
            "the reference skips all-digit prefixes"
        );
        // The preference off keeps them: the full word under the caret
        // ("42") is excluded, so 421 is the only candidate.
        assert_eq!(
            collect_word_candidates(&text, b"4", b"42", false),
            vec!["421".to_string()]
        );
        // A mixed prefix is not all digits: typing "4x" at the end of
        // "4xy" keeps the scan alive and offers 4xz (the full word under
        // the caret excluded).
        let text = rope("4xy 4xz");
        assert_eq!(
            collect_word_candidates(&text, b"4x", b"4xy", true),
            vec!["4xz".to_string()]
        );
        // But the prefix "4" alone is all digits, so the preference
        // hides the list even though letters follow the caret.
        assert_eq!(
            collect_word_candidates(&text, b"4", b"4xy", true),
            Vec::<String>::new()
        );
    }

    #[test]
    fn an_empty_prefix_yields_nothing() {
        let text = rope("abc");
        assert_eq!(
            collect_word_candidates(&text, b"", b"", false),
            Vec::<String>::new()
        );
    }

    #[test]
    fn over_long_words_are_skipped_whole() {
        let long = "x".repeat(WORD_MAX_BYTES);
        let longer = "y".repeat(WORD_MAX_BYTES + 1);
        let text = rope(&format!("{longer} {long}"));
        let words = collect_word_candidates(&text, b"y", b"", false);
        assert!(
            words.is_empty(),
            "the over-long word never appears, truncated or whole"
        );
        let words = collect_word_candidates(&text, b"x", b"", false);
        assert_eq!(words, vec![long], "the in-limit word still appears");
    }

    #[test]
    fn the_candidate_cap_is_enforced() {
        let items: Vec<String> = (0..CANDIDATES_MAX + 10)
            .map(|index| format!("w{index}"))
            .collect();
        let text = rope(&items.join(" "));
        let words = collect_word_candidates(&text, b"w", b"", false);
        assert_eq!(words.len(), CANDIDATES_MAX);
        assert!(words.contains(&"w0".to_string()));
    }

    #[test]
    fn utf8_words_survive_collection() {
        let text = rope("héllo hélloß héllo_wörld");
        let words = collect_word_candidates(&text, "héllo".as_bytes(), "héllo".as_bytes(), false);
        assert_eq!(
            words,
            vec!["héllo_wörld".to_string(), "hélloß".to_string(),],
            "multibyte bytes are word bytes, and never split"
        );
    }

    #[test]
    fn words_across_chunk_boundaries_collect() {
        // A rope wide enough to span several chunks, with candidates at
        // every seam.
        let mut body = String::new();
        for _ in 0..400 {
            body.push_str("supercalifragilistic ");
        }
        body.push_str("superb");
        let text = rope(&body);
        let words = collect_word_candidates(&text, b"super", b"superb", false);
        assert_eq!(words, vec!["supercalifragilistic".to_string()]);
    }
}
