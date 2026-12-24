//! Small list membership helpers.
//!
//! Port of Lexilla's `InList.cxx` for checking values against inline lists.

use crate::character_set::make_lower_case_byte;

/// Whether `value` equals one of the elements of `list`.
#[must_use]
pub fn in_list(value: &str, list: &[&str]) -> bool {
    list.contains(&value)
}

/// Whether `value` equals one of the elements of `list` (byte form).
#[must_use]
pub fn in_list_bytes(value: &[u8], list: &[&str]) -> bool {
    list.iter().any(|element| value == element.as_bytes())
}

/// Whether `value` equals one of the elements of `list`, ASCII case-insensitively.
#[must_use]
pub fn in_list_case_insensitive(value: &[u8], list: &[&str]) -> bool {
    list.iter().any(|element| {
        let b = element.as_bytes();
        if value.len() != b.len() {
            return false;
        }
        value
            .iter()
            .zip(b)
            .all(|(x, y)| make_lower_case_byte(*x) == make_lower_case_byte(*y))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic() {
        assert!(in_list("dog", &["cat", "dog", "frog"]));
        assert!(!in_list("fly", &["cat", "dog", "frog"]));
        assert!(in_list_case_insensitive(b"DOG", &["cat", "dog", "frog"]));
        assert!(!in_list_case_insensitive(b"fly", &["cat", "dog", "frog"]));
    }
}
