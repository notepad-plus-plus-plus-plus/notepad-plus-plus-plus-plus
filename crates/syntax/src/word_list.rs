//! Sorted word lists with fast membership tests.
//!
//! Port of Lexilla's `WordList.cxx`. The list is stored sorted by bytes and a
//! `starts` table records the first index for each possible leading byte, so
//! membership tests only scan words sharing the first byte.
//!
//! List elements are either exact matches or prefixes: an element starting
//! with `^` matches every string that starts with the remainder, so `^GTK_`
//! matches `GTK_X`, `GTK_MAJOR_VERSION`, and `GTK_`.
//!
//! The exact behavioural parity tests live in the inline `mod tests` at
//! the end of this file, mirroring upstream `test/unit/testWordList.cxx`.

/// A sorted list of words.
///
/// Each word contains at least one character.
use crate::alloc_compat::*;
#[derive(Debug, Clone)]
pub struct WordList {
    words: Vec<Vec<u8>>,
    /// Delimited by any white space or only line ends.
    only_line_ends: bool,
    /// For each byte value, the index of the first word starting with that
    /// byte, or -1 when no word starts with it.
    starts: [i32; 256],
}

impl WordList {
    /// Create an empty list. When `only_line_ends` is true, words are
    /// separated by line ends only; otherwise any white space separates words.
    #[must_use]
    pub fn new(only_line_ends: bool) -> Self {
        Self {
            words: Vec::new(),
            only_line_ends,
            starts: [-1; 256],
        }
    }

    /// Number of words in the list.
    #[must_use]
    pub fn len(&self) -> usize {
        self.words.len()
    }

    /// True when the list holds no words.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// True when the list holds at least one word (`operator bool`).
    #[must_use]
    pub fn exists(&self) -> bool {
        !self.words.is_empty()
    }

    /// Remove all words.
    pub fn clear(&mut self) {
        self.words.clear();
        self.starts = [-1; 256];
    }

    /// Replace the contents with the words of `s`, returning whether the
    /// effective list changed.
    ///
    /// Words are separated by white space (or line ends only, see
    /// [`WordList::new`]). With `lower_case`, the input is folded to lower
    /// case first. The result is stored sorted.
    pub fn set(&mut self, s: &[u8], lower_case: bool) -> bool {
        let mut list: Vec<u8> = s.to_vec();
        if lower_case {
            for b in &mut list {
                *b = crate::character_set::make_lower_case_byte(*b);
            }
        }

        let words_temp = array_from_word_list(&list, self.only_line_ends);
        let mut words_temp: Vec<Vec<u8>> = words_temp;
        words_temp.sort_unstable();

        if words_temp.len() == self.words.len()
            && words_temp
                .iter()
                .zip(self.words.iter())
                .all(|(a, b)| a == b)
        {
            return false;
        }

        self.words = words_temp;
        self.starts = [-1; 256];
        for l in (0..self.words.len()).rev() {
            let index_char = self.words[l][0] as usize;
            self.starts[index_char] = l as i32;
        }
        true
    }

    /// Convenience wrapper of [`WordList::set`] for string input.
    pub fn set_str(&mut self, s: &str, lower_case: bool) -> bool {
        self.set(s.as_bytes(), lower_case)
    }

    /// Check whether `s` is in the list, honouring `^` prefixes.
    ///
    /// The reference compares NUL-terminated C strings, so a NUL in `s`
    /// truncates it: the effective key is the bytes before the first NUL.
    /// The exact-match scan then reduces to a slice equality (length plus
    /// `memcmp`), and the `^` scan to `starts_with` — byte for byte the
    /// reference's loop outcomes.
    #[must_use]
    pub fn in_list(&self, s: &[u8]) -> bool {
        if self.words.is_empty() {
            return false;
        }
        let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        if end == 0 {
            // The empty C string: no word starts with the NUL byte, so
            // only the (pathological) bare `^` element could match; the
            // reference's `^` loop requires at least one prefix byte.
            return false;
        }
        let key = &s[..end];
        let first = key[0];
        let mut j = self.starts[first as usize];
        if j >= 0 {
            while self.words[j as usize].first() == Some(&first) {
                if self.words[j as usize].as_slice() == key {
                    return true;
                }
                j += 1;
                if j as usize >= self.words.len() {
                    break;
                }
            }
        }
        // Prefix elements starting with '^'.
        let mut j = self.starts[b'^' as usize];
        if j >= 0 {
            while self.words[j as usize].first() == Some(&b'^') {
                let prefix = &self.words[j as usize][1..];
                if key.starts_with(prefix) {
                    return true;
                }
                j += 1;
                if j as usize >= self.words.len() {
                    break;
                }
            }
        }
        false
    }

    /// String convenience wrapper of [`WordList::in_list`].
    #[must_use]
    pub fn in_list_str(&self, s: &str) -> bool {
        self.in_list(s.as_bytes())
    }

    /// Like [`WordList::in_list`], but `s` may be a partial word: a keyword
    /// written as `def~ine` matches `def`, `defi`, `defin`, and `define`.
    /// `marker` separates the fixed prefix from the freely completed part.
    #[must_use]
    pub fn in_list_abbreviated(&self, s: &[u8], marker: u8) -> bool {
        if self.words.is_empty() || s.is_empty() {
            return false;
        }
        fn at(bytes: &[u8], i: usize) -> u8 {
            bytes.get(i).copied().unwrap_or(0)
        }
        let first = s[0];
        let mut j = self.starts[first as usize];
        if j >= 0 {
            while self.words[j as usize].first() == Some(&first) {
                let word = &self.words[j as usize];
                let mut is_subword = false;
                let mut start = 1usize;
                if at(word, 1) == marker {
                    is_subword = true;
                    start += 1;
                }
                if at(s, 1) == at(word, start) {
                    let mut a = start;
                    let mut b = 1usize;
                    while at(word, a) != 0 && at(word, a) == at(s, b) {
                        a += 1;
                        if at(word, a) == marker {
                            is_subword = true;
                            a += 1;
                        }
                        b += 1;
                    }
                    if (at(word, a) == 0 || is_subword) && at(s, b) == 0 {
                        return true;
                    }
                }
                j += 1;
                if j as usize >= self.words.len() {
                    break;
                }
            }
        }
        let mut j = self.starts[b'^' as usize];
        if j >= 0 {
            while self.words[j as usize].first() == Some(&b'^') {
                let prefix = &self.words[j as usize][1..];
                if s.starts_with(prefix) {
                    return true;
                }
                j += 1;
                if j as usize >= self.words.len() {
                    break;
                }
            }
        }
        false
    }

    /// String convenience wrapper of [`WordList::in_list_abbreviated`].
    #[must_use]
    pub fn in_list_abbreviated_str(&self, s: &str, marker: u8) -> bool {
        self.in_list_abbreviated(s.as_bytes(), marker)
    }

    /// Like [`WordList::in_list_abbreviated`], but the keyword is an abridged
    /// form: `after.~:` means the word must start with `after.` and end with
    /// `:`, so `after.field:` and `after.form.item:` are valid. Similarly
    /// `~.is.valid` matches by suffix only. No multiple markers.
    #[must_use]
    pub fn in_list_abridged(&self, s: &[u8], marker: u8) -> bool {
        if self.words.is_empty() || s.is_empty() {
            return false;
        }
        let first = s[0];
        let mut j = self.starts[first as usize];
        if j >= 0 {
            while self.words[j as usize].first() == Some(&first) {
                if self.abridged_match(&self.words[j as usize], s, marker) {
                    return true;
                }
                j += 1;
                if j as usize >= self.words.len() {
                    break;
                }
            }
        }

        let mut j = self.starts[marker as usize];
        if j >= 0 {
            // The reference reads the sentinel empty word at `words[len]`
            // (whose first byte, NUL, never equals `marker`) to stop, so the
            // bounds check belongs in the loop condition here: the
            // `continue` below must not be able to skip past the end.
            while (j as usize) < self.words.len() && self.words[j as usize].first() == Some(&marker)
            {
                let word = &self.words[j as usize];
                let a: &[u8] = &word[1..];
                if a.len() > s.len() {
                    j += 1;
                    continue;
                }
                let b = &s[s.len() - a.len()..];
                if a == b {
                    return true;
                }
                j += 1;
            }
        }

        false
    }

    /// Byte-by-byte walk of one abridged keyword against `s`, mirroring the
    /// reference pointer algorithm including the mid-word marker jump.
    #[allow(clippy::needless_range_loop)]
    fn abridged_match(&self, word: &[u8], s: &[u8], marker: u8) -> bool {
        let mut a = 0usize; // index into word
        let mut b = 0usize; // index into s
        while a < word.len() && b < s.len() && word[a] == s[b] {
            a += 1;
            if a < word.len() && word[a] == marker {
                a += 1;
                // Suffix after the marker must be no longer than the rest of s.
                let suffix_length_a = word.len() - a;
                let suffix_length_b = s.len() - b;
                if suffix_length_a >= suffix_length_b {
                    break;
                }
                b = s.len() - suffix_length_a - 1;
            }
            b += 1;
        }
        a >= word.len() && b >= s.len()
    }

    /// String convenience wrapper of [`WordList::in_list_abridged`].
    #[must_use]
    pub fn in_list_abridged_str(&self, s: &str, marker: u8) -> bool {
        self.in_list_abridged(s.as_bytes(), marker)
    }

    /// The word at index `n`.
    #[must_use]
    pub fn word_at(&self, n: usize) -> &[u8] {
        &self.words[n]
    }

    /// The word at index `n` as a string slice.
    #[must_use]
    pub fn word_at_str(&self, n: usize) -> &str {
        std::str::from_utf8(&self.words[n]).unwrap_or("")
    }
}

/// Split `list` into words, treating CR and LF (and space/tab unless
/// `only_line_ends`) as separators. Mirrors `ArrayFromWordList`.
fn array_from_word_list(list: &[u8], only_line_ends: bool) -> Vec<Vec<u8>> {
    let is_separator = |b: u8| -> bool {
        if b == b'\r' || b == b'\n' {
            true
        } else if only_line_ends {
            false
        } else {
            b == b' ' || b == b'\t'
        }
    };

    let mut words: Vec<Vec<u8>> = Vec::new();
    let mut previous: u8 = 0;
    for &curr in list {
        if !is_separator(curr) {
            if previous == 0 {
                words.push(Vec::new());
            }
            words.last_mut().expect("just pushed").push(curr);
        }
        // Separators are replaced by NUL in the reference backing store.
        previous = if is_separator(curr) { 0 } else { curr };
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_initially() {
        let wl = WordList::new(false);
        assert_eq!(wl.len(), 0);
        assert!(!wl.in_list_str("struct"));
    }

    #[test]
    fn in_list_basic() {
        let mut wl = WordList::new(false);
        wl.set_str("else struct", false);
        assert_eq!(wl.len(), 2);
        assert!(wl.in_list_str("struct"));
        assert!(!wl.in_list_str("class"));
    }

    #[test]
    fn string_view_in_list_with_prefixes() {
        let mut wl = WordList::new(false);
        wl.set_str("else struct i ^gtk", false);
        assert!(wl.in_list_str("struct"));
        assert!(!wl.in_list_str("class"));
        assert!(wl.in_list_str("i"));
        assert!(!wl.in_list_str("a"));
        assert!(wl.in_list_str("gtk_prefix"));
    }

    #[test]
    fn in_list_unicode_words() {
        // "cheese" in English, "käse" in German, "сыр" in Russian.
        let mut wl = WordList::new(false);
        wl.set("cheese k\u{e4}se \u{441}\u{44b}\u{440}".as_bytes(), false);
        assert_eq!(wl.len(), 3);
        assert!(wl.in_list_str("cheese"));
        assert!(wl.in_list_str("k\u{e4}se"));
        assert!(wl.in_list_str("\u{441}\u{44b}\u{440}"));
    }

    #[test]
    fn set_change_detection() {
        let mut wl = WordList::new(false);
        assert!(wl.set_str("else struct", false));
        assert!(!wl.set_str("else struct", false));
        assert!(!wl.set_str("struct else", false));
        assert!(wl.set_str("struct", false));
    }

    #[test]
    fn word_at() {
        let mut wl = WordList::new(false);
        wl.set_str("else struct", false);
        assert_eq!(wl.word_at_str(0), "else");
    }

    #[test]
    fn in_list_abbreviated_behaviour() {
        let mut wl = WordList::new(false);
        wl.set_str("else stru~ct w~hile \u{441}~\u{44b}\u{440}", false);
        assert!(wl.in_list_abbreviated_str("else", b'~'));
        assert!(wl.in_list_abbreviated_str("struct", b'~'));
        assert!(wl.in_list_abbreviated_str("stru", b'~'));
        assert!(wl.in_list_abbreviated_str("struc", b'~'));
        assert!(!wl.in_list_abbreviated_str("str", b'~'));
        assert!(wl.in_list_abbreviated_str("while", b'~'));
        assert!(wl.in_list_abbreviated_str("wh", b'~'));
        assert!(!wl.in_list_abbreviated_str("", b'~'));
        assert!(wl.in_list_abbreviated_str("\u{441}\u{44b}\u{440}", b'~'));
    }

    #[test]
    fn in_list_abridged_behaviour() {
        let mut wl = WordList::new(false);
        wl.set_str("list w.~.active bo~k a~z ~_frozen \u{441}~\u{440}", false);
        assert!(wl.in_list_abridged_str("list", b'~'));

        assert!(wl.in_list_abridged_str("w.front.active", b'~'));
        assert!(wl.in_list_abridged_str("w.x.active", b'~'));
        assert!(wl.in_list_abridged_str("w..active", b'~'));
        assert!(!wl.in_list_abridged_str("w.active", b'~'));
        assert!(!wl.in_list_abridged_str("w.x.closed", b'~'));

        assert!(wl.in_list_abridged_str("book", b'~'));
        assert!(wl.in_list_abridged_str("bok", b'~'));
        assert!(!wl.in_list_abridged_str("bk", b'~'));

        assert!(wl.in_list_abridged_str("a_frozen", b'~'));
        assert!(wl.in_list_abridged_str("_frozen", b'~'));
        assert!(!wl.in_list_abridged_str("frozen", b'~'));

        assert!(wl.in_list_abridged_str("abcz", b'~'));
        assert!(wl.in_list_abridged_str("abz", b'~'));
        assert!(wl.in_list_abridged_str("az", b'~'));

        assert!(wl.in_list_abridged_str("\u{441}\u{44b}\u{440}", b'~'));
    }

    #[test]
    fn only_line_ends_separators() {
        let mut wl = WordList::new(true);
        wl.set_str("alpha beta\ngamma delta", false);
        // With only_line_ends, space and tab are part of words.
        assert_eq!(wl.len(), 2);
        assert!(wl.in_list_str("alpha beta"));
        assert!(wl.in_list_str("gamma delta"));
    }
}
