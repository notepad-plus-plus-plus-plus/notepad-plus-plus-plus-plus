//! Sets of characters and ASCII character classification.
//!
//! Port of Lexilla's `CharacterSet.h`/`CharacterSet.cxx`: the membership table
//! covers 128 ASCII values, with a configurable "value after" result for
//! non-ASCII characters.

/// Base presets for building a [`CharacterSet`].
///
/// Mirrors `CharacterSetArray::setBase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetBase {
    /// Empty set.
    None = 0,
    /// `a`-`z`.
    Lower = 1,
    /// `A`-`Z`.
    Upper = 2,
    /// `0`-`9`.
    Digits = 4,
    /// Lower and upper case letters.
    Alpha = 3,
    /// Letters and digits.
    AlphaNum = 7,
}

/// A set of the 128 ASCII characters.
///
/// Membership queries for values outside 0..128 return `value_after`, which
/// lexers set to `true` when any non-ASCII byte belongs to the set (for
/// example UTF-8 identifier continuation bytes).
#[derive(Debug, Clone)]
pub struct CharacterSet {
    bits: [u8; 16],
    value_after: bool,
}

impl Default for CharacterSet {
    fn default() -> Self {
        Self::new(SetBase::None, "", false)
    }
}

impl CharacterSet {
    /// Build a set from a base preset plus an initial string of characters.
    ///
    /// A `const fn` so lexers can define their character sets as statics like
    /// the C++ globals.
    #[must_use]
    pub const fn new(base: SetBase, initial_set: &str, value_after: bool) -> Self {
        let mut cs = Self {
            bits: [0; 16],
            value_after,
        };
        cs.add_string(initial_set);
        if (base as i32 & SetBase::Lower as i32) != 0 {
            cs.add_string("abcdefghijklmnopqrstuvwxyz");
        }
        if (base as i32 & SetBase::Upper as i32) != 0 {
            cs.add_string("ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        }
        if (base as i32 & SetBase::Digits as i32) != 0 {
            cs.add_string("0123456789");
        }
        cs
    }

    /// Build a set from a string of characters, without a base preset.
    #[must_use]
    pub const fn from_str(initial_set: &str) -> Self {
        Self::new(SetBase::None, initial_set, false)
    }

    /// Add one character value (0..255).
    pub const fn add(&mut self, val: i32) {
        debug_assert!(val >= 0 && val <= 255);
        if val >= 0 && val <= 255 {
            self.bits[(val >> 3) as usize] |= 1 << (val & 7);
        }
    }

    /// Add all characters of a string.
    pub const fn add_string(&mut self, set_to_add: &str) {
        let bytes = set_to_add.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            self.add(bytes[i] as i32);
            i += 1;
        }
    }

    /// Membership test for a numeric value. Values 0..128 use the table;
    /// larger values return `value_after`; negative values are false.
    #[must_use]
    pub fn contains(&self, val: i32) -> bool {
        if val < 0 {
            return false;
        }
        if val >= 128 {
            return self.value_after;
        }
        (self.bits[(val >> 3) as usize] & (1 << (val & 7))) != 0
    }

    /// Membership test for a byte value.
    #[must_use]
    pub fn contains_byte(&self, ch: u8) -> bool {
        self.contains(i32::from(ch))
    }
}

/// Tab character.
pub const CHAR_TAB: i32 = 0x09;
/// Carriage return.
pub const CHAR_CARRIAGE_RETURN: i32 = 0x0D;
/// Last ASCII character (DEL).
pub const CHAR_LAST_ASCII: i32 = 0x7F;

/// ASCII space, tab, newline, vertical tab, form feed or carriage return.
#[must_use]
pub fn is_a_space(ch: i32) -> bool {
    (ch == i32::from(b' ')) || ((CHAR_TAB..=CHAR_CARRIAGE_RETURN).contains(&ch))
}

/// Space or tab.
#[must_use]
pub fn is_a_space_or_tab(ch: i32) -> bool {
    (ch == i32::from(b' ')) || (ch == i32::from(b'\t'))
}

/// ASCII digit.
#[must_use]
pub fn is_a_digit(ch: i32) -> bool {
    (ch >= i32::from(b'0')) && (ch <= i32::from(b'9'))
}

/// Hexadecimal digit.
#[must_use]
pub fn is_a_hex_digit(ch: i32) -> bool {
    ((ch >= i32::from(b'0')) && (ch <= i32::from(b'9')))
        || ((ch >= i32::from(b'A')) && (ch <= i32::from(b'F')))
        || ((ch >= i32::from(b'a')) && (ch <= i32::from(b'f')))
}

/// Octal digit.
#[must_use]
pub fn is_an_octal_digit(ch: i32) -> bool {
    ch >= i32::from(b'0') && ch <= i32::from(b'7')
}

/// Digit valid in the given base (2..=36).
#[must_use]
pub fn is_a_digit_in_base(ch: i32, base: i32) -> bool {
    const DIGITS: i32 = 10;
    if base <= DIGITS {
        return (ch >= i32::from(b'0')) && (ch < i32::from(b'0') + base);
    }
    ((ch >= i32::from(b'0')) && (ch <= i32::from(b'9')))
        || ((ch >= i32::from(b'A')) && (ch < i32::from(b'A') + base - DIGITS))
        || ((ch >= i32::from(b'a')) && (ch < i32::from(b'a') + base - DIGITS))
}

/// Valid ASCII code point (0..127).
#[must_use]
pub fn is_ascii_char(ch: i32) -> bool {
    (0..=CHAR_LAST_ASCII).contains(&ch)
}

/// Lower case ASCII letter.
#[must_use]
pub fn is_lower_case(ch: i32) -> bool {
    (ch >= i32::from(b'a')) && (ch <= i32::from(b'z'))
}

/// Upper case ASCII letter.
#[must_use]
pub fn is_upper_case(ch: i32) -> bool {
    (ch >= i32::from(b'A')) && (ch <= i32::from(b'Z'))
}

/// Upper or lower case ASCII letter.
#[must_use]
pub fn is_upper_or_lower_case(ch: i32) -> bool {
    is_upper_case(ch) || is_lower_case(ch)
}

/// ASCII letter or digit.
#[must_use]
pub fn is_alpha_numeric(ch: i32) -> bool {
    ((ch >= i32::from(b'0')) && (ch <= i32::from(b'9')))
        || ((ch >= i32::from(b'a')) && (ch <= i32::from(b'z')))
        || ((ch >= i32::from(b'A')) && (ch <= i32::from(b'Z')))
}

/// C0 control character or DEL.
#[must_use]
pub fn is_control(ch: i32) -> bool {
    ((ch >= 0) && (ch < i32::from(b' '))) || (ch == CHAR_LAST_ASCII)
}

/// ASCII punctuation (graphic, non alphanumeric, non space).
#[must_use]
pub fn is_punctuation(ch: i32) -> bool {
    (ch > i32::from(b' ') && ch < i32::from(b'0'))
        || (ch > i32::from(b'9') && ch < i32::from(b'A'))
        || (ch > i32::from(b'Z') && ch < i32::from(b'a'))
        || (ch > i32::from(b'z') && ch < CHAR_LAST_ASCII)
}

/// ASCII space (as `isspacechar` in the reference).
#[must_use]
pub fn isspacechar(ch: i32) -> bool {
    is_a_space(ch)
}

/// Word character: alphanumeric, `.` or `_`.
#[must_use]
pub fn iswordchar(ch: i32) -> bool {
    is_alpha_numeric(ch) || (ch == i32::from(b'.')) || (ch == i32::from(b'_'))
}

/// Word start character: alphanumeric or `_`.
#[must_use]
pub fn iswordstart(ch: i32) -> bool {
    is_alpha_numeric(ch) || (ch == i32::from(b'_'))
}

/// Operator character. Excludes `"` `#` `$` `'` `@` `\` `_` `` ` ``.
#[must_use]
pub fn isoperator(ch: i32) -> bool {
    if is_alpha_numeric(ch) {
        return false;
    }
    matches!(
        ch,
        c if c == i32::from(b'%')
            || c == i32::from(b'^')
            || c == i32::from(b'&')
            || c == i32::from(b'*')
            || c == i32::from(b'(')
            || c == i32::from(b')')
            || c == i32::from(b'-')
            || c == i32::from(b'+')
            || c == i32::from(b'=')
            || c == i32::from(b'|')
            || c == i32::from(b'{')
            || c == i32::from(b'}')
            || c == i32::from(b'[')
            || c == i32::from(b']')
            || c == i32::from(b':')
            || c == i32::from(b';')
            || c == i32::from(b'<')
            || c == i32::from(b'>')
            || c == i32::from(b',')
            || c == i32::from(b'/')
            || c == i32::from(b'?')
            || c == i32::from(b'!')
            || c == i32::from(b'.')
            || c == i32::from(b'~')
    )
}

/// Graphic character: printable excluding space and control characters.
#[must_use]
pub fn is_a_graphic(ch: i32) -> bool {
    ch > i32::from(b' ') && ch <= i32::from(b'~')
}

/// ASCII-only upper casing (leaves other values unchanged).
#[must_use]
pub fn make_upper_case(ch: i32) -> i32 {
    if ch < i32::from(b'a') || ch > i32::from(b'z') {
        return ch;
    }
    ch - i32::from(b'a') + i32::from(b'A')
}

/// ASCII-only lower casing (leaves other values unchanged).
#[must_use]
pub fn make_lower_case(ch: i32) -> i32 {
    if ch < i32::from(b'A') || ch > i32::from(b'Z') {
        return ch;
    }
    ch - i32::from(b'A') + i32::from(b'a')
}

/// ASCII-only lower casing on bytes.
#[must_use]
pub fn make_lower_case_byte(ch: u8) -> u8 {
    let lowered = make_lower_case(i32::from(ch));
    lowered as u8
}

/// Port of the C++ `AnyOf` variadic equality test:
/// `AnyOf!(value, a, b, c)` is `value == a || value == b || value == c`.
#[macro_export]
macro_rules! AnyOf {
    ($value:expr, $($candidate:expr),+ $(,)?) => {
        [$($candidate),+].contains(&$value)
    };
}

/// Case insensitive comparison of two strings, byte by byte over ASCII.
#[must_use]
pub fn equal_case_insensitive_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b)
        .all(|(x, y)| make_lower_case_byte(*x) == make_lower_case_byte(*y))
}

pub fn equal_case_insensitive(a: &str, b: &str) -> bool {
    let mut ai = a.bytes();
    let mut bi = b.bytes();
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return true,
            (None, Some(_)) => return false,
            (Some(_), None) => return false,
            (Some(x), Some(y)) => {
                if make_lower_case_byte(x) != make_lower_case_byte(y) {
                    return false;
                }
            }
        }
    }
}

/// Case insensitive comparison, returning an `std::cmp::Ordering` compatible
/// value (`-1`, `0`, `1` semantics like `CompareCaseInsensitive`).
#[must_use]
pub fn compare_case_insensitive(a: &str, b: &str) -> i32 {
    let mut ai = a.bytes();
    let mut bi = b.bytes();
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return 0,
            (None, Some(_)) => return -1,
            (Some(_), None) => return 1,
            (Some(x), Some(y)) => {
                let lx = make_lower_case_byte(x);
                let ly = make_lower_case_byte(y);
                if lx != ly {
                    return if lx < ly { -1 } else { 1 };
                }
            }
        }
    }
}

/// Case insensitive comparison of at most `len` bytes (`CompareNCaseInsensitive`).
#[must_use]
pub fn compare_n_case_insensitive(a: &str, b: &str, len: usize) -> i32 {
    let ax = a.as_bytes();
    let bx = b.as_bytes();
    for i in 0..len {
        let x = ax.get(i).copied();
        let y = bx.get(i).copied();
        let lx = x.map_or(0, make_lower_case_byte);
        let ly = y.map_or(0, make_lower_case_byte);
        if lx != ly {
            return if lx < ly { -1 } else { 1 };
        }
        if x.is_none() {
            return 0;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_initially() {
        let cs = CharacterSet::default();
        for i in 0..0x80 {
            assert!(!cs.contains(i));
        }
    }

    #[test]
    fn initial_set() {
        let cs = CharacterSet::new(SetBase::Digits, "", false);
        for i in 0..0x80 {
            assert_eq!(
                cs.contains(i),
                (i >= i32::from(b'0') && i <= i32::from(b'9'))
            );
        }
    }

    #[test]
    fn add_single_char() {
        let mut cs = CharacterSet::default();
        cs.add(i32::from(b'a'));
        for i in 0..0x80 {
            assert_eq!(cs.contains(i), i == i32::from(b'a'));
        }
    }

    #[test]
    fn after() {
        let cs = CharacterSet::default();
        assert!(!cs.contains(0x100));
        let cs2 = CharacterSet::new(SetBase::None, "", true);
        assert!(cs2.contains(0x100));
    }

    #[test]
    fn classification_functions() {
        assert!(is_a_space(i32::from(b' ')));
        assert!(!is_a_space(i32::from(b'a')));
        assert!(is_a_space_or_tab(i32::from(b' ')));
        assert!(!is_a_space_or_tab(i32::from(b'a')));

        assert!(!is_a_digit(i32::from(b' ')));
        assert!(!is_a_digit(i32::from(b'a')));
        assert!(is_a_digit(i32::from(b'7')));
        assert!(is_a_digit_in_base(i32::from(b'7'), 16));
        assert!(is_a_digit_in_base(i32::from(b'A'), 16));
        assert!(is_a_digit_in_base(i32::from(b'a'), 16));
        assert!(!is_a_digit_in_base(i32::from(b'8'), 8));

        assert!(is_ascii_char(i32::from(b' ')));
        assert!(is_ascii_char(i32::from(b'a')));
        assert!(!is_ascii_char(-1));
        assert!(!is_ascii_char(128));

        assert!(is_lower_case(i32::from(b'a')));
        assert!(!is_lower_case(i32::from(b'A')));
        assert!(!is_upper_case(i32::from(b'a')));
        assert!(is_upper_case(i32::from(b'A')));
        assert!(is_upper_or_lower_case(i32::from(b'a')));
        assert!(is_upper_or_lower_case(i32::from(b'A')));
        assert!(!is_upper_or_lower_case(i32::from(b'9')));
        assert!(is_alpha_numeric(i32::from(b'9')));
        assert!(is_alpha_numeric(i32::from(b'a')));
        assert!(is_alpha_numeric(i32::from(b'A')));
        assert!(!is_alpha_numeric(i32::from(b' ')));
        assert!(!is_alpha_numeric(i32::from(b'+')));
    }

    #[test]
    fn operator_and_word_functions() {
        assert!(isspacechar(i32::from(b' ')));
        assert!(!isspacechar(i32::from(b'a')));

        assert!(!iswordchar(i32::from(b' ')));
        assert!(iswordchar(i32::from(b'a')));
        assert!(iswordchar(i32::from(b'A')));
        assert!(iswordchar(i32::from(b'.')));
        assert!(iswordchar(i32::from(b'_')));

        assert!(!iswordstart(i32::from(b' ')));
        assert!(iswordstart(i32::from(b'a')));
        assert!(iswordstart(i32::from(b'A')));
        assert!(iswordstart(i32::from(b'_')));

        assert!(!isoperator(i32::from(b'a')));
        assert!(isoperator(i32::from(b'+')));
        // Excluded punctuation from the reference comment.
        assert!(!isoperator(i32::from(b'"')));
        assert!(!isoperator(i32::from(b'#')));
        assert!(!isoperator(i32::from(b'$')));
        assert!(!isoperator(i32::from(b'\'')));
        assert!(!isoperator(i32::from(b'@')));
        assert!(!isoperator(i32::from(b'\\')));
        assert!(!isoperator(i32::from(b'_')));
        assert!(!isoperator(i32::from(b'`')));
    }

    #[test]
    fn case_conversion() {
        assert_eq!(make_upper_case(i32::from(b' ')), i32::from(b' '));
        assert_eq!(make_upper_case(i32::from(b'A')), i32::from(b'A'));
        assert_eq!(make_upper_case(i32::from(b'a')), i32::from(b'A'));
        assert_eq!(make_lower_case(i32::from(b' ')), i32::from(b' '));
        assert_eq!(make_lower_case(i32::from(b'A')), i32::from(b'a'));
        assert_eq!(make_lower_case(i32::from(b'a')), i32::from(b'a'));
    }

    #[test]
    fn case_insensitive_compare() {
        assert_eq!(compare_case_insensitive(" ", " "), 0);
        assert_eq!(compare_case_insensitive("A", "A"), 0);
        assert_eq!(compare_case_insensitive("a", "A"), 0);
        assert_ne!(compare_case_insensitive("b", "A"), 0);
        assert_ne!(compare_case_insensitive("aa", "A"), 0);

        assert_eq!(compare_n_case_insensitive(" ", " ", 1), 0);
        assert_ne!(compare_n_case_insensitive("b", "A", 1), 0);
        assert_eq!(compare_n_case_insensitive("aa", "A", 1), 0);

        assert!(equal_case_insensitive(" ", " "));
        assert!(equal_case_insensitive("A", "A"));
        assert!(equal_case_insensitive("a", "A"));
        assert!(!equal_case_insensitive("b", "A"));
        assert!(!equal_case_insensitive("aa", "A"));
        assert!(!equal_case_insensitive("a", "AA"));
    }

    #[test]
    fn ctype_parity_over_ascii() {
        // Mirror of testCharacterSet MatchCType: the helpers must agree with
        // the C ctype functions over 0..127.
        for ch in 0..128i32 {
            let expected_lower = make_lower_case(ch);
            let expected_upper = make_upper_case(ch);
            assert_eq!(expected_lower, make_lower_case(expected_upper));
            // Space classification agrees with C isspace semantics over ASCII.
            assert_eq!(is_a_space(ch), (9..=13).contains(&ch) || ch == 32);
            assert_eq!(is_a_space_or_tab(ch), ch == 9 || ch == 32);
            assert_eq!(is_a_digit(ch), (b'0' as i32..=b'9' as i32).contains(&ch));
            assert_eq!(
                is_a_hex_digit(ch),
                (b'0' as i32..=b'9' as i32).contains(&ch)
                    || (b'a' as i32..=b'f' as i32).contains(&ch)
                    || (b'A' as i32..=b'F' as i32).contains(&ch)
            );
            assert_eq!(is_lower_case(ch), (b'a' as i32..=b'z' as i32).contains(&ch));
            assert_eq!(is_upper_case(ch), (b'A' as i32..=b'Z' as i32).contains(&ch));
            assert_eq!(
                is_alpha_numeric(ch),
                (b'0' as i32..=b'9' as i32).contains(&ch)
                    || (b'a' as i32..=b'z' as i32).contains(&ch)
                    || (b'A' as i32..=b'Z' as i32).contains(&ch)
            );
            assert_eq!(
                is_a_graphic(ch),
                ch > i32::from(b' ') && ch <= i32::from(b'~')
            );
            assert_eq!(is_control(ch), ch < i32::from(b' ') || ch == 0x7f);
        }
    }
}
