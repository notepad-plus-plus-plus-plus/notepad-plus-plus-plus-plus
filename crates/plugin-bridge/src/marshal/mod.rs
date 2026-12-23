//! Pointer-free marshaling logic for the plugin message boundary.
//!
//! The unsafe Windows layer (later milestones) turns raw `wchar_t*`
//! parameters into safe slices and hands them here; this module owns
//! every rule that decides what gets copied and what gets returned, so
//! each rule is testable without Windows.
//!
//! The reference exposes two distinct string-output protocols, and the
//! bridge must reproduce both exactly:
//!
//! - **Capacity-checked copy** (the `NPPM_GETFULLCURRENTPATH` family,
//!   `NPPM_GETPLUGINSCONFIGDIR`, `NPPM_GETPLUGINHOMEPATH`, …): the
//!   plugin passes the buffer capacity in `wParam` (in `wchar_t` units,
//!   including the terminator) and the buffer in `lParam`. A zero
//!   capacity means "legacy trust: buffer assumed large enough" and
//!   the copy proceeds unchecked. A non-zero capacity smaller than
//!   `len + 1` fails with the message's documented failure value
//!   (`FALSE`/`0`) and writes nothing.
//! - **Query-then-copy** (`NPPM_GETLANGUAGENAME`,
//!   `NPPM_GETLANGUAGEDESC`): a null buffer returns the required length
//!   in `wchar_t` (excluding the terminator); a non-null buffer is
//!   filled and the length returned.
//!
//! All conversions between plugin-side UTF-16 and application-side
//! UTF-8 are lossless: an unpaired surrogate is an error that surfaces
//! as the message's documented failure value, never a lossy rewrite.

use crate::abi::MENU_ITEM_NAME_LEN;

pub mod text_range;

/// A conversion failure at the UTF-16 boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Utf16Error {
    /// The high surrogate is not followed by a low surrogate.
    DanglingHighSurrogate,
    /// The low surrogate does not follow a high surrogate.
    LoneLowSurrogate,
}

/// Encodes a string as UTF-16 units, losslessly.
///
/// Rust `str` is always valid Unicode, so encoding cannot fail; the
/// result is the exact unit sequence a plugin expects.
pub fn str_to_utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Decodes UTF-16 units into a string, rejecting unpaired surrogates.
///
/// Reference `wchar_t` strings can in principle contain lone
/// surrogates (e.g. crafted file names); the bridge refuses them rather
/// than silently replacing them, so the failure is observable at the
/// message boundary.
pub fn utf16_to_str(units: &[u16]) -> Result<String, Utf16Error> {
    let mut s = String::with_capacity(units.len());
    let mut iter = units.iter().copied();
    while let Some(u) = iter.next() {
        match u {
            0xD800..=0xDBFF => match iter.next() {
                Some(l @ 0xDC00..=0xDFFF) => {
                    // Lossless surrogate-pair assembly.
                    let cp = 0x10000 + ((u as u32 - 0xD800) << 10) + (l as u32 - 0xDC00);
                    s.push(char::from_u32(cp).expect("assembled surrogate pair is valid"));
                }
                Some(_) => return Err(Utf16Error::LoneLowSurrogate),
                None => return Err(Utf16Error::DanglingHighSurrogate),
            },
            0xDC00..=0xDFFF => return Err(Utf16Error::LoneLowSurrogate),
            _ => {
                // Non-surrogate units map 1:1.
                s.push(char::from_u32(u as u32).expect("BMP unit is valid"));
            }
        }
    }
    Ok(s)
}

/// Decodes a NUL-terminated UTF-16 buffer (an in-struct fixed array such
/// as `FuncItem::item_name`) into a string.
///
/// The terminator is consumed and not included. Trailing units after
/// the terminator are ignored, mirroring the reference's use of the
/// buffer as a C string. An absent terminator decodes the whole buffer.
pub fn utf16_z_to_str(units: &[u16]) -> Result<String, Utf16Error> {
    let len = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    utf16_to_str(&units[..len])
}

/// The outcome of a capacity-checked copy (protocol A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckedCopy {
    /// The units were copied; the value is the unit count excluding the
    /// terminator that was also written.
    Copied(usize),
    /// The capacity cannot hold the string plus terminator; nothing was
    /// written.
    TooSmall,
}

/// Copies UTF-16 units into a buffer under the reference's
/// capacity-checked protocol.
///
/// `capacity` is the `wParam` value in `wchar_t` units, terminator
/// included. Capacity zero means the legacy trust mode: the whole
/// buffer is used without a check (the reference copies without
/// bounding in that mode; the bridge still requires a real buffer, and
/// the unsafe layer passes its true length).
///
/// The terminator is always written on success. Returns the copied unit
/// count (excluding the terminator) on success.
pub fn copy_checked(buffer: &mut [u16], capacity: usize, units: &[u16]) -> CheckedCopy {
    let limit = if capacity == 0 {
        buffer.len()
    } else {
        capacity.min(buffer.len())
    };
    // The reference rejects `lstrlen(str) >= wParam`: the string must
    // fit with room for the terminator.
    if capacity != 0 && units.len() >= limit {
        return CheckedCopy::TooSmall;
    }
    if units.len() + 1 > limit {
        return CheckedCopy::TooSmall;
    }
    buffer[..units.len()].copy_from_slice(units);
    buffer[units.len()] = 0;
    CheckedCopy::Copied(units.len())
}

/// The outcome of a query-then-copy call (protocol B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryCopy {
    /// The buffer was null: the value is the required unit count
    /// (excluding the terminator).
    Required(usize),
    /// The copy completed; the value is the unit count copied.
    Copied(usize),
}

/// Handles the query-then-copy protocol: a null buffer reports the
/// required length; a non-null buffer receives the string, truncated
/// only when the buffer cannot hold it (the reference copies without a
/// capacity signal, so the buffer is trusted; the bridge still never
/// writes out of bounds).
pub fn copy_queried(buffer: Option<&mut [u16]>, units: &[u16]) -> QueryCopy {
    let Some(buffer) = buffer else {
        return QueryCopy::Required(units.len());
    };
    // Same trust as the reference, bounded by the real slice length:
    // copy what fits and always terminate when there is room.
    let n = units.len().min(buffer.len().saturating_sub(1));
    buffer[..n].copy_from_slice(&units[..n]);
    if n < buffer.len() {
        buffer[n] = 0;
    }
    QueryCopy::Copied(n)
}

/// Reads a plugin `FuncItem` name buffer into an owned string.
///
/// The name is a NUL-terminated `wchar_t` string inside the fixed
/// 64-unit array; units after the terminator are ignored. Returns the
/// conversion error if the name contains an unpaired surrogate.
pub fn func_item_name(item: &crate::abi::FuncItem) -> Result<String, Utf16Error> {
    utf16_z_to_str(&item.item_name[..MENU_ITEM_NAME_LEN])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_round_trip_ascii() {
        let units = str_to_utf16("notepad");
        assert_eq!(
            units,
            vec![
                b'n' as u16,
                b'o' as u16,
                b't' as u16,
                b'e' as u16,
                b'p' as u16,
                b'a' as u16,
                b'd' as u16
            ]
        );
        assert_eq!(utf16_to_str(&units).unwrap(), "notepad");
    }

    #[test]
    fn utf16_round_trip_bmp_and_astral() {
        for s in ["Grüße", "日本語テキスト", "🦀🚀", "a\u{10FFFF}b"] {
            assert_eq!(utf16_to_str(&str_to_utf16(s)).unwrap(), s);
        }
    }

    #[test]
    fn utf16_rejects_lone_surrogates() {
        assert_eq!(
            utf16_to_str(&[0xD800]),
            Err(Utf16Error::DanglingHighSurrogate)
        );
        assert_eq!(
            utf16_to_str(&[0xD800, 0x0041]),
            Err(Utf16Error::LoneLowSurrogate)
        );
        assert_eq!(utf16_to_str(&[0xDC00]), Err(Utf16Error::LoneLowSurrogate));
        assert_eq!(
            utf16_to_str(&[0x0041, 0xD800, 0x0042]),
            Err(Utf16Error::LoneLowSurrogate)
        );
    }

    #[test]
    fn utf16_z_stops_at_terminator() {
        let mut buf = [0u16; 8];
        buf[..3].copy_from_slice(&str_to_utf16("abc"));
        assert_eq!(utf16_z_to_str(&buf).unwrap(), "abc");
        // No terminator: the whole buffer decodes.
        let full = str_to_utf16("12345678");
        assert_eq!(utf16_z_to_str(&full).unwrap(), "12345678");
    }

    #[test]
    fn checked_copy_fits_exactly_with_terminator() {
        let mut buf = [0u16; 4];
        let units = str_to_utf16("abc");
        assert_eq!(copy_checked(&mut buf, 4, &units), CheckedCopy::Copied(3));
        assert_eq!(&buf[..3], units.as_slice());
        assert_eq!(buf[3], 0);
    }

    #[test]
    fn checked_copy_rejects_when_string_fills_capacity() {
        let mut buf = [0u16; 3];
        let units = str_to_utf16("abc");
        // lstrlen("abc") >= 3 -> failure, nothing written.
        assert_eq!(copy_checked(&mut buf, 3, &units), CheckedCopy::TooSmall);
        assert!(buf.iter().all(|&u| u == 0));
    }

    #[test]
    fn checked_copy_zero_capacity_uses_whole_buffer() {
        let mut buf = [0u16; 5];
        let units = str_to_utf16("abc");
        assert_eq!(copy_checked(&mut buf, 0, &units), CheckedCopy::Copied(3));
        assert_eq!(&buf[..3], units.as_slice());
        assert_eq!(buf[3], 0);
        // Legacy mode with a tight buffer still cannot write out of bounds.
        let units2 = str_to_utf16("abcde");
        assert_eq!(copy_checked(&mut buf, 0, &units2), CheckedCopy::TooSmall);
    }

    #[test]
    fn checked_copy_capacity_cannot_exceed_buffer() {
        let mut buf = [0u16; 2];
        let units = str_to_utf16("a");
        // Capacity larger than the real buffer: the bridge bounds by the slice.
        assert_eq!(copy_checked(&mut buf, 100, &units), CheckedCopy::Copied(1));
    }

    #[test]
    fn queried_null_buffer_reports_length() {
        let units = str_to_utf16("hello");
        assert_eq!(copy_queried(None, &units), QueryCopy::Required(5));
    }

    #[test]
    fn queried_buffer_copies_and_terminates() {
        let units = str_to_utf16("hello");
        let mut buf = [0u16; 8];
        assert_eq!(copy_queried(Some(&mut buf), &units), QueryCopy::Copied(5));
        assert_eq!(&buf[..5], units.as_slice());
        assert_eq!(buf[5], 0);
    }

    #[test]
    fn queried_tight_buffer_truncates_safely() {
        let units = str_to_utf16("hello");
        let mut buf = [0u16; 3];
        assert_eq!(copy_queried(Some(&mut buf), &units), QueryCopy::Copied(2));
        assert_eq!(utf16_to_str(&buf[..2]).unwrap(), "he");
        // Single-unit buffer: no room for text, terminator still written.
        let mut one = [7u16; 1];
        assert_eq!(copy_queried(Some(&mut one), &units), QueryCopy::Copied(0));
        assert_eq!(one, [0]);
    }

    #[test]
    fn func_item_name_reads_embedded_string() {
        let mut name = [0u16; MENU_ITEM_NAME_LEN];
        name[..7].copy_from_slice(&str_to_utf16("Convert"));
        let item = crate::abi::FuncItem {
            item_name: name,
            p_func: None,
            cmd_id: 0,
            init2_check: 0,
            p_sh_key: core::ptr::null(),
        };
        assert_eq!(func_item_name(&item).unwrap(), "Convert");
    }
}
