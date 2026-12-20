//! IPv4/IPv6 address and CSS color conversion tools.
//!
//! These mirror the conversions the reference's official IPv4/IPv6 converter
//! and the colour tooling offer: dotted-decimal IPv4 to and from its hex and
//! decimal number forms, IPv6 between compressed, fully expanded, and plain
//! 128-bit hex forms, and CSS colors between `#rrggbb`, `rgb(...)`, and
//! `hsl(...)` notations.
//!
//! # Address parsing
//!
//! IPv4 accepts exactly four decimal octets in `0..=255` separated by dots;
//! IPv6 follows RFC 4291 with one `::` compression marker, 1-4 hex digits
//! per group, and an optional embedded IPv4 tail (`::ffff:192.168.0.1`).
//! Input may carry surrounding whitespace; anything else is rejected with a
//! [`ToolError`] the caller can show — nothing is silently rewritten.
//!
//! # Output forms
//!
//! * IPv4 hex: `0x` + eight uppercase hex digits (`0x7F000001`).
//! * IPv4 decimal: one `u32` in decimal (`2130706433`).
//! * IPv6 expanded: eight groups of four lowercase hex digits separated by
//!   colons, no compression.
//! * IPv6 compressed: RFC 5952 — lowercase, leading zeros removed, the
//!   longest run (of two or more groups) of zero groups replaced by `::`,
//!   leftmost on ties.
//! * IPv6 hex: `0x` + thirty-two uppercase hex digits.
//! * Colors: `rgb(r, g, b)` with decimal components, `#rrggbb` lowercase,
//!   and `hsl(h, s%, l%)` with the hue rounded to whole degrees and the
//!   saturation/lightness rounded to whole percents.

use crate::tools::ToolError;

/// Converts a dotted-decimal IPv4 address into `0xXXXXXXXX`.
///
/// The input may carry surrounding whitespace; embedded text is rejected.
pub fn ipv4_to_hex(text: &str) -> Result<String, ToolError> {
    ipv4_to_u32(text).map(|value| format!("0x{value:08X}"))
}

/// Converts a decimal number (`0..=4294967295`) into a dotted-decimal IPv4
/// address.
pub fn dec_to_ipv4(text: &str) -> Result<String, ToolError> {
    let raw = text.trim();
    let value: u32 = raw
        .parse()
        .map_err(|_| ToolError::InvalidIpv4(raw.to_owned()))?;
    Ok(format_ipv4(value))
}

/// Converts a dotted-decimal IPv4 address into its decimal number form.
pub fn ipv4_to_dec(text: &str) -> Result<String, ToolError> {
    ipv4_to_u32(text).map(|value| value.to_string())
}

/// Converts a hex form (`0x…`, case-insensitive, up to eight digits) into a
/// dotted-decimal IPv4 address.
pub fn hex_to_ipv4(text: &str) -> Result<String, ToolError> {
    ipv4_from_hex_text(text, ToolError::InvalidIpv4).map(format_ipv4)
}

/// Converts an IPv6 address into its fully expanded form: eight groups of
/// four lowercase hex digits.
pub fn ipv6_expand(text: &str) -> Result<String, ToolError> {
    ipv6_to_u128(text).map(format_ipv6_expanded)
}

/// Converts an IPv6 address into its RFC 5952 compressed form.
pub fn ipv6_compress(text: &str) -> Result<String, ToolError> {
    ipv6_to_u128(text).map(format_ipv6_compressed)
}

/// Converts an IPv6 address into `0x` + thirty-two uppercase hex digits.
pub fn ipv6_to_hex(text: &str) -> Result<String, ToolError> {
    ipv6_to_u128(text).map(|value| format!("0x{value:032X}"))
}

/// Converts a 128-bit hex form (`0x…`, case-insensitive) into the RFC 5952
/// compressed IPv6 form.
pub fn hex_to_ipv6(text: &str) -> Result<String, ToolError> {
    ipv6_from_hex_text(text).map(format_ipv6_compressed)
}

/// Converts a CSS hex color (`#rrggbb`, `#rgb`, with or without `#`) into
/// `rgb(r, g, b)`.
pub fn hex_color_to_rgb(text: &str) -> Result<String, ToolError> {
    let (r, g, b) = parse_hex_color(text)?;
    Ok(format!("rgb({r}, {g}, {b})"))
}

/// Converts an `rgb(r, g, b)` color into lowercase `#rrggbb`.
pub fn rgb_color_to_hex(text: &str) -> Result<String, ToolError> {
    let (r, g, b) = parse_rgb_color(text)?;
    Ok(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Converts an `rgb(r, g, b)` or `#rrggbb` color into `hsl(h, s%, l%)`.
pub fn rgb_color_to_hsl(text: &str) -> Result<String, ToolError> {
    let (r, g, b) = parse_rgb_input(text)?;
    let (h, s, l) = rgb_to_hsl(r, g, b);
    Ok(format!("hsl({h}, {s}%, {l}%)"))
}

/// Converts an `hsl(h, s%, l%)` color into lowercase `#rrggbb`.
pub fn hsl_color_to_rgb(text: &str) -> Result<String, ToolError> {
    let (h, s, l) = parse_hsl_color(text)?;
    let (r, g, b) = hsl_to_rgb(h, s, l);
    Ok(format!("#{r:02x}{g:02x}{b:02x}"))
}

/// Parses a dotted-decimal IPv4 address into its `u32` value.
fn ipv4_to_u32(text: &str) -> Result<u32, ToolError> {
    let raw = text.trim();
    let mut value: u32 = 0;
    let mut parts = 0u32;
    for part in raw.split('.') {
        let octet: u32 = part
            .parse()
            .map_err(|_| ToolError::InvalidIpv4(raw.to_owned()))?;
        if octet > 255 || (part.len() > 1 && part.starts_with('0')) {
            return Err(ToolError::InvalidIpv4(raw.to_owned()));
        }
        value = value
            .checked_mul(256)
            .and_then(|shifted| shifted.checked_add(octet))
            .ok_or_else(|| ToolError::InvalidIpv4(raw.to_owned()))?;
        parts += 1;
    }
    if parts != 4 {
        return Err(ToolError::InvalidIpv4(raw.to_owned()));
    }
    Ok(value)
}

/// Formats a `u32` as a dotted-decimal IPv4 address.
fn format_ipv4(value: u32) -> String {
    format!(
        "{}.{}.{}.{}",
        value >> 24,
        (value >> 16) & 0xFF,
        (value >> 8) & 0xFF,
        value & 0xFF
    )
}

/// Parses `0x…` or bare hex into a `u32`, rejecting anything longer.
fn ipv4_from_hex_text(text: &str, wrap: fn(String) -> ToolError) -> Result<u32, ToolError> {
    let raw = text.trim();
    let digits = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .unwrap_or(raw);
    if digits.is_empty() || digits.len() > 8 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(wrap(raw.to_owned()));
    }
    u32::from_str_radix(digits, 16).map_err(|_| wrap(raw.to_owned()))
}

/// Parses an IPv6 address (RFC 4291, with `::` and an optional embedded
/// IPv4 tail) into its `u128` value.
fn ipv6_to_u128(text: &str) -> Result<u128, ToolError> {
    let raw = text.trim();
    if raw.contains(":::") || raw.matches("::").count() > 1 {
        return Err(ToolError::InvalidIpv6(raw.to_owned()));
    }

    // Split at `::`, expanding the compressed side to the groups that fit.
    let (head_text, tail_text) = match raw.split_once("::") {
        Some((head, tail)) => (head, Some(tail)),
        None => (raw, None),
    };

    let parse_groups = |section: &str, invalid: &str| -> Result<Vec<u16>, ToolError> {
        let mut groups = Vec::new();
        let trimmed = section.trim();
        if trimmed.is_empty() {
            return Ok(groups);
        }
        let pieces: Vec<&str> = trimmed.split(':').collect();
        for (index, piece) in pieces.iter().enumerate() {
            // An embedded IPv4 tail occupies the last two groups.
            if piece.contains('.') {
                if index != pieces.len() - 1 {
                    return Err(ToolError::InvalidIpv6(invalid.to_owned()));
                }
                let value =
                    ipv4_to_u32(piece).map_err(|_| ToolError::InvalidIpv6(invalid.to_owned()))?;
                groups.push((value >> 16) as u16);
                groups.push(value as u16);
                continue;
            }
            if piece.is_empty() || piece.len() > 4 || !piece.chars().all(|c| c.is_ascii_hexdigit())
            {
                return Err(ToolError::InvalidIpv6(invalid.to_owned()));
            }
            groups.push(
                u16::from_str_radix(piece, 16)
                    .map_err(|_| ToolError::InvalidIpv6(invalid.to_owned()))?,
            );
        }
        Ok(groups)
    };

    let head = parse_groups(head_text, raw)?;
    let tail = match tail_text {
        Some(section) => parse_groups(section, raw)?,
        None => Vec::new(),
    };

    let groups = match tail_text {
        // With `::`, the total group count must stay within eight; the
        // compression marker covers at least one group.
        Some(_) => {
            if head.len() + tail.len() >= 8 {
                return Err(ToolError::InvalidIpv6(raw.to_owned()));
            }
            let missing = 8 - head.len() - tail.len();
            let mut groups = head;
            let head_len = groups.len();
            groups.resize(head_len + missing, 0);
            groups.extend(tail);
            groups
        }
        None => {
            if head.len() != 8 {
                return Err(ToolError::InvalidIpv6(raw.to_owned()));
            }
            head
        }
    };

    let mut value: u128 = 0;
    for group in groups {
        value = (value << 16) | u128::from(group);
    }
    Ok(value)
}

/// Parses a bare 128-bit hex form into a `u128`.
fn ipv6_from_hex_text(text: &str) -> Result<u128, ToolError> {
    let raw = text.trim();
    let digits = raw
        .strip_prefix("0x")
        .or_else(|| raw.strip_prefix("0X"))
        .unwrap_or(raw);
    if digits.is_empty() || digits.len() > 32 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(ToolError::InvalidIpv6(raw.to_owned()));
    }
    u128::from_str_radix(digits, 16).map_err(|_| ToolError::InvalidIpv6(raw.to_owned()))
}

/// Formats the eight groups of an IPv6 address in full form.
fn format_ipv6_expanded(value: u128) -> String {
    let groups = ipv6_groups(value);
    groups
        .iter()
        .map(|group| format!("{group:04x}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Formats an IPv6 address per RFC 5952: lowercase, no leading zeros, the
/// longest run of at least two zero groups replaced by the leftmost `::`.
fn format_ipv6_compressed(value: u128) -> String {
    let groups = ipv6_groups(value);

    // Find the longest run of zero groups (length >= 2), leftmost on ties.
    let mut best_start: Option<usize> = None;
    let mut best_len = 0usize;
    let mut index = 0usize;
    while index < groups.len() {
        if groups[index] == 0 {
            let start = index;
            while index < groups.len() && groups[index] == 0 {
                index += 1;
            }
            let len = index - start;
            if len > best_len {
                best_start = Some(start);
                best_len = len;
            }
        } else {
            index += 1;
        }
    }

    if best_len < 2 {
        return groups
            .iter()
            .map(|group| format!("{group:x}"))
            .collect::<Vec<_>>()
            .join(":");
    }
    let start = best_start.expect("a run of at least two zeros was found");
    let end = start + best_len;
    let head = groups[..start]
        .iter()
        .map(|group| format!("{group:x}"))
        .collect::<Vec<_>>()
        .join(":");
    let tail = groups[end..]
        .iter()
        .map(|group| format!("{group:x}"))
        .collect::<Vec<_>>()
        .join(":");
    format!("{head}::{tail}")
}

/// Splits an IPv6 `u128` into its eight 16-bit groups, most significant
/// first.
fn ipv6_groups(value: u128) -> [u16; 8] {
    let mut groups = [0u16; 8];
    for (index, group) in groups.iter_mut().enumerate() {
        *group = (value >> (16 * (7 - index))) as u16;
    }
    groups
}

/// Parses a hex color (`#rgb`, `#rrggbb`, with or without the hash) into
/// 8-bit components.
fn parse_hex_color(text: &str) -> Result<(u8, u8, u8), ToolError> {
    let raw = text.trim();
    let digits = raw.strip_prefix('#').unwrap_or(raw);
    let invalid = || ToolError::InvalidColor(raw.to_owned());
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    match digits.len() {
        3 => {
            let r = u8::from_str_radix(&digits[0..1].repeat(2), 16).map_err(|_| invalid())?;
            let g = u8::from_str_radix(&digits[1..2].repeat(2), 16).map_err(|_| invalid())?;
            let b = u8::from_str_radix(&digits[2..3].repeat(2), 16).map_err(|_| invalid())?;
            Ok((r, g, b))
        }
        6 => {
            let r = u8::from_str_radix(&digits[0..2], 16).map_err(|_| invalid())?;
            let g = u8::from_str_radix(&digits[2..4], 16).map_err(|_| invalid())?;
            let b = u8::from_str_radix(&digits[4..6], 16).map_err(|_| invalid())?;
            Ok((r, g, b))
        }
        _ => Err(invalid()),
    }
}

/// Parses `rgb(r, g, b)` — or a bare comma-separated triple — into 8-bit
/// components.
fn parse_rgb_color(text: &str) -> Result<(u8, u8, u8), ToolError> {
    let raw = text.trim();
    let inner = raw
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(raw);
    let components: Vec<&str> = inner.split(',').map(str::trim).collect();
    if components.len() != 3 {
        return Err(ToolError::InvalidColor(raw.to_owned()));
    }
    let mut channels = [0u8; 3];
    for (index, component) in components.iter().enumerate() {
        let value: u16 = component
            .parse()
            .map_err(|_| ToolError::InvalidColor(raw.to_owned()))?;
        if value > 255 {
            return Err(ToolError::InvalidColor(raw.to_owned()));
        }
        channels[index] = value as u8;
    }
    Ok((channels[0], channels[1], channels[2]))
}

/// Accepts either color notation as RGB input.
fn parse_rgb_input(text: &str) -> Result<(u8, u8, u8), ToolError> {
    let raw = text.trim();
    if raw.starts_with('#') || (raw.len() == 6 && raw.chars().all(|c| c.is_ascii_hexdigit())) {
        parse_hex_color(raw)
    } else {
        parse_rgb_color(raw)
    }
}

/// Parses `hsl(h, s%, l%)` into degrees and percent values.
fn parse_hsl_color(text: &str) -> Result<(i64, f64, f64), ToolError> {
    let raw = text.trim();
    let inner = raw
        .strip_prefix("hsl(")
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or_else(|| ToolError::InvalidColor(raw.to_owned()))?;
    let components: Vec<&str> = inner.split(',').map(str::trim).collect();
    if components.len() != 3 {
        return Err(ToolError::InvalidColor(raw.to_owned()));
    }
    let invalid = || ToolError::InvalidColor(raw.to_owned());
    let hue_text = components[0].trim_end_matches("deg").trim();
    let hue: i64 = hue_text.parse().map_err(|_| invalid())?;
    let parse_percent = |component: &str| -> Result<f64, ToolError> {
        let value_text = component.trim_end_matches('%');
        let value: f64 = value_text.parse().map_err(|_| invalid())?;
        if !component.ends_with('%') || !(0.0..=100.0).contains(&value) {
            return Err(invalid());
        }
        Ok(value)
    };
    let saturation = parse_percent(components[1])?;
    let lightness = parse_percent(components[2])?;
    if !(-360..=360).contains(&hue) {
        return Err(invalid());
    }
    Ok((hue, saturation, lightness))
}

/// Converts 8-bit RGB components into rounded `(hue, saturation %,
/// lightness %)` per the standard HSL definition.
fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (i64, i64, i64) {
    let rf = f64::from(r) / 255.0;
    let gf = f64::from(g) / 255.0;
    let bf = f64::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let lightness = (max + min) / 2.0;
    let delta = max - min;

    let (hue, saturation) = if delta == 0.0 {
        (0.0, 0.0)
    } else {
        let saturation = if lightness > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        let hue = if max == rf {
            ((gf - bf) / delta).rem_euclid(6.0)
        } else if max == gf {
            (bf - rf) / delta + 2.0
        } else {
            (rf - gf) / delta + 4.0
        };
        (hue * 60.0, saturation)
    };

    (
        hue.round() as i64,
        (saturation * 100.0).round() as i64,
        (lightness * 100.0).round() as i64,
    )
}

/// Converts `(hue degrees, saturation %, lightness %)` into 8-bit RGB
/// components per the standard HSL definition.
fn hsl_to_rgb(hue: i64, saturation: f64, lightness: f64) -> (u8, u8, u8) {
    let s = saturation / 100.0;
    let l = lightness / 100.0;
    if s == 0.0 {
        let gray = (l * 255.0).round() as u8;
        return (gray, gray, gray);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let h = (hue.rem_euclid(360)) as f64 / 360.0;
    let channel = |offset: f64| -> u8 {
        let t = (h + offset).rem_euclid(1.0);
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value * 255.0).round() as u8
    };
    (channel(1.0 / 3.0), channel(0.0), channel(-1.0 / 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipv4_and_hex_round_trip() {
        assert_eq!(ipv4_to_hex("127.0.0.1").unwrap(), "0x7F000001");
        assert_eq!(hex_to_ipv4("0x7F000001").unwrap(), "127.0.0.1");
        assert_eq!(hex_to_ipv4("0x7f000001").unwrap(), "127.0.0.1");
        assert_eq!(hex_to_ipv4("7F000001").unwrap(), "127.0.0.1");
        assert_eq!(hex_to_ipv4("0x0").unwrap(), "0.0.0.0");
        assert_eq!(ipv4_to_hex(" 192.168.0.1 ").unwrap(), "0xC0A80001");
        assert_eq!(hex_to_ipv4("0xFFFFFFFF").unwrap(), "255.255.255.255");
        assert_eq!(ipv4_to_dec("127.0.0.1").unwrap(), "2130706433");
        assert_eq!(dec_to_ipv4("2130706433").unwrap(), "127.0.0.1");
        assert_eq!(dec_to_ipv4("0").unwrap(), "0.0.0.0");
    }

    #[test]
    fn invalid_ipv4_is_rejected() {
        assert!(ipv4_to_hex("256.0.0.1").is_err());
        assert!(ipv4_to_hex("1.2.3").is_err());
        assert!(ipv4_to_hex("01.2.3.4").is_err()); // leading zeros
        assert!(ipv4_to_hex("1.2.3.4.5").is_err());
        assert!(ipv4_to_hex("nope").is_err());
        assert!(dec_to_ipv4("4294967296").is_err());
        assert!(dec_to_ipv4("-1").is_err());
        assert!(hex_to_ipv4("0x123456789").is_err());
        assert!(hex_to_ipv4("0xZZ").is_err());
    }

    #[test]
    fn ipv6_expansion_covers_compression_and_v4_tail() {
        assert_eq!(
            ipv6_expand("2001:db8::1").unwrap(),
            "2001:0db8:0000:0000:0000:0000:0000:0001"
        );
        assert_eq!(
            ipv6_expand("::1").unwrap(),
            "0000:0000:0000:0000:0000:0000:0000:0001"
        );
        assert_eq!(
            ipv6_expand("::").unwrap(),
            "0000:0000:0000:0000:0000:0000:0000:0000"
        );
        assert_eq!(
            ipv6_expand("::ffff:192.168.0.1").unwrap(),
            "0000:0000:0000:0000:0000:ffff:c0a8:0001"
        );
        assert_eq!(
            ipv6_expand("2001:DB8::ABCD").unwrap(),
            "2001:0db8:0000:0000:0000:0000:0000:abcd"
        );
        assert!(ipv6_expand("fe80::1%eth0").is_err());
    }

    #[test]
    fn ipv6_compression_follows_rfc_5952() {
        assert_eq!(ipv6_compress("2001:db8::1").unwrap(), "2001:db8::1");
        assert_eq!(
            ipv6_compress("2001:0db8:0000:0000:0000:0000:0000:0001").unwrap(),
            "2001:db8::1"
        );
        assert_eq!(ipv6_compress("::1").unwrap(), "::1");
        assert_eq!(ipv6_compress("::").unwrap(), "::");
        // Longest run wins; the leftmost run wins ties.
        assert_eq!(ipv6_compress("0:0:0:1:0:0:0:1").unwrap(), "::1:0:0:0:1");
        // A single zero group is never compressed.
        assert_eq!(
            ipv6_compress("2001:db8:0:1:1:1:1:1").unwrap(),
            "2001:db8:0:1:1:1:1:1"
        );
        assert_eq!(
            ipv6_compress("0000:0000:0000:0000:0000:ffff:c0a8:0001").unwrap(),
            "::ffff:c0a8:1"
        );
    }

    #[test]
    fn ipv6_hex_round_trip() {
        assert_eq!(
            ipv6_to_hex("2001:db8::1").unwrap(),
            "0x20010DB8000000000000000000000001"
        );
        assert_eq!(
            hex_to_ipv6("0x20010DB8000000000000000000000001").unwrap(),
            "2001:db8::1"
        );
        assert_eq!(
            hex_to_ipv6("0x00000000000000000000000000000000").unwrap(),
            "::"
        );
    }

    #[test]
    fn invalid_ipv6_is_rejected() {
        assert!(ipv6_expand("1::2::3").is_err());
        assert!(ipv6_expand("12345::").is_err());
        assert!(ipv6_expand("1:2:3:4:5:6:7:8:9").is_err());
        assert!(ipv6_expand("gggg::1").is_err());
        assert!(ipv6_expand("1:2:3:4:5:6:7").is_err());
        assert!(ipv6_expand("").is_err());
    }

    #[test]
    fn color_conversions_round_trip() {
        assert_eq!(hex_color_to_rgb("#AABBCC").unwrap(), "rgb(170, 187, 204)");
        assert_eq!(hex_color_to_rgb("aabbcc").unwrap(), "rgb(170, 187, 204)");
        assert_eq!(hex_color_to_rgb("#abc").unwrap(), "rgb(170, 187, 204)");
        assert_eq!(rgb_color_to_hex("rgb(170, 187, 204)").unwrap(), "#aabbcc");
        assert_eq!(rgb_color_to_hex("170,187,204").unwrap(), "#aabbcc");
        assert_eq!(rgb_color_to_hex("rgb(0, 0, 255)").unwrap(), "#0000ff");
        assert_eq!(hex_color_to_rgb("#0000ff").unwrap(), "rgb(0, 0, 255)");
    }

    #[test]
    fn hsl_conversions_match_the_standard_definition() {
        // Pure red.
        assert_eq!(
            rgb_color_to_hsl("rgb(255, 0, 0)").unwrap(),
            "hsl(0, 100%, 50%)"
        );
        assert_eq!(hsl_color_to_rgb("hsl(0, 100%, 50%)").unwrap(), "#ff0000");
        // White and black.
        assert_eq!(rgb_color_to_hsl("#ffffff").unwrap(), "hsl(0, 0%, 100%)");
        assert_eq!(rgb_color_to_hsl("#000000").unwrap(), "hsl(0, 0%, 0%)");
        // A mid tone; the exact values follow from the standard formula.
        let (r, g, b) = hsl_to_rgb(210, 25.0, 73.0);
        let (h, s, l) = rgb_to_hsl(r, g, b);
        assert_eq!((h, s, l), (210, 25, 73));
        assert!(hsl_color_to_rgb("hsl(210deg, 25%, 73%)").is_ok());
    }

    #[test]
    fn invalid_colors_are_rejected() {
        assert!(hex_color_to_rgb("#12345").is_err());
        assert!(hex_color_to_rgb("#gggggg").is_err());
        assert!(rgb_color_to_hex("rgb(256, 0, 0)").is_err());
        assert!(rgb_color_to_hex("rgb(1, 2)").is_err());
        assert!(hsl_color_to_rgb("hsl(400, 0%, 0%)").is_err());
        assert!(hsl_color_to_rgb("hsl(0, 101%, 0%)").is_err());
        assert!(hsl_color_to_rgb("rgb(0, 0, 0)").is_err());
    }
}
