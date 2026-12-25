//! A basic string to string map for lexer properties.
//!
//! Port of Lexilla's `PropSetSimple.cxx`. Values are kept as raw bytes, as
//! the C++ interface carries `const char *` strings that are not guaranteed
//! to be valid UTF-8.

use crate::alloc_compat::*;
use std::collections::BTreeMap;

/// Ordered property map with C `atoi` compatible integer parsing.
#[derive(Debug, Default, Clone)]
pub struct PropSet {
    props: BTreeMap<String, Vec<u8>>,
}

impl PropSet {
    /// Create an empty property set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set `key` to `value`, returning whether the stored value changed.
    pub fn set(&mut self, key: &str, value: &[u8]) -> bool {
        match self.props.get_mut(key) {
            Some(existing) => {
                if existing == value {
                    false
                } else {
                    *existing = value.to_vec();
                    true
                }
            }
            None => {
                self.props.insert(key.to_string(), value.to_vec());
                true
            }
        }
    }

    /// Get the value of `key`, or an empty slice when unset (`Get`).
    #[must_use]
    pub fn get(&self, key: &str) -> &[u8] {
        self.props.get(key).map_or(&[][..], Vec::as_slice)
    }

    /// Get the value of `key` parsed as an integer, or `default_value` when
    /// unset or unparsable (`GetInt`). Uses C `atoi` semantics.
    #[must_use]
    pub fn get_int(&self, key: &str, default_value: i32) -> i32 {
        let value = self.get(key);
        if value.is_empty() {
            return default_value;
        }
        atoi(value)
    }
}

/// C `atoi` compatible parsing (leading white space, optional sign, digit run).
///
/// Values too large for `i32` saturate, which only differs from the reference
/// for inputs beyond the range the interface can meaningfully express.
#[must_use]
pub fn atoi(s: &[u8]) -> i32 {
    let mut i = 0usize;
    // C isspace: ' ', \t, \n, \v, \f, \r
    while i < s.len() && matches!(s[i], b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r') {
        i += 1;
    }
    let mut negative = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        negative = s[i] == b'-';
        i += 1;
    }
    let mut value: i64 = 0;
    let mut any = false;
    while i < s.len() && s[i].is_ascii_digit() {
        any = true;
        value = value * 10 + i64::from(s[i] - b'0');
        if value > i64::from(u32::MAX) {
            value = i64::from(u32::MAX);
        }
        i += 1;
    }
    if !any {
        return 0;
    }
    let signed = if negative { -value } else { value };
    signed.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_initially() {
        let pss = PropSet::new();
        assert!(pss.get("lexer.tex.comment.process").is_empty());
    }

    #[test]
    fn set_and_get() {
        let mut pss = PropSet::new();
        pss.set("lexer.tex.comment.process", b"1");
        assert_eq!(pss.get("lexer.tex.comment.process"), b"1");
    }

    #[test]
    fn get_int() {
        let mut pss = PropSet::new();
        assert_eq!(pss.get_int("lexer.tex.comment.process", 0), 0);
        assert_eq!(pss.get_int("lexer.tex.comment.process", 3), 3);
        pss.set("lexer.tex.comment.process", b"1");
        assert_eq!(pss.get_int("lexer.tex.comment.process", 0), 1);
    }

    #[test]
    fn set_change_detection() {
        let mut pss = PropSet::new();
        assert!(pss.set("k", b"v"));
        assert!(!pss.set("k", b"v"));
        assert!(pss.set("k", b"w"));
    }

    #[test]
    fn atoi_semantics() {
        assert_eq!(atoi(b""), 0);
        assert_eq!(atoi(b"abc"), 0);
        assert_eq!(atoi(b"12abc"), 12);
        assert_eq!(atoi(b"  -12"), -12);
        assert_eq!(atoi(b"+3"), 3);
        assert_eq!(atoi(b"0"), 0);
        assert_eq!(atoi(b"007"), 7);
        assert_eq!(atoi(b"-0"), 0);
        assert_eq!(atoi(b" \t\n42x"), 42);
    }
}
