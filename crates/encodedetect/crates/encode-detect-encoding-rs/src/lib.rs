//! The optional EncodeDetect ↔ encoding_rs bridge (Phase 8 of the
//! mastery roadmap).
//!
//! Detection stays ours; conversion stays theirs. This crate adds
//! no detection or conversion logic of its own: it maps the engine's
//! typed [`Encoding`] registry onto the encodings of the WHATWG
//! Encoding Standard as implemented by [`encoding_rs`] (reviewed and
//! pinned: `0.8.44`), and delegates all byte-to-text conversion to
//! `encoding_rs`'s WHATWG decoders.
//!
//! The bridge is a workspace member but **not** a default member:
//! default workspace builds link zero third-party code, and the
//! engine keeps its zero-runtime-dependency invariant untouched.
//! `encoding_rs` is linked only when this crate is built explicitly
//! (`cargo build -p encode-detect-encoding-rs`) or via
//! `cargo build --workspace`.
//!
//! # The mapping
//!
//! The shared subset — every encoding that the WHATWG standard
//! defines and the engine reports — converts to the corresponding
//! `encoding_rs` static; it is *total*: a detected encoding always
//! maps to `Some` when WHATWG has an encoding for that repertoire.
//! The engine's extra encodings (EUC-TW, Johab, the IBM DOS code
//! pages, VISCII, Georgian, the 7-bit and endianness-unspecified
//! Unicode reports, the legacy escape suites) map to `None` — WHATWG
//! defines no such encoding, so [`encoding_rs`] cannot convert them.
//!
//! Three repertoire notes, all dictated by the WHATWG label tables:
//!
//! * `ISO-8859-1` and `ISO-8859-11` are *labels* of `windows-1252`
//!   and `windows-874` in the standard, so the engine's
//!   [`Encoding::Iso8859_1`] and [`Encoding::Iso8859_11`] map onto
//!   those WHATWG encodings;
//! * `ISO-8859-9` is a label of `windows-1254`, and `TIS-620` of
//!   `windows-874`;
//! * ASCII is not a WHATWG encoding — it maps to `UTF-8`, a strict
//!   superset whose decoder is lossless and byte-identical on
//!   7-bit input.
//!
//! The full workflow — detect, bridge, decode, display:
//!
//! ```
//! # // sample: a windows-1251-encoded Russian sentence
//! # let bytes: &[u8] = &[
//! #     0xD2, 0xE8, 0xF5, 0xEE, 0x20, 0xE2, 0x20, 0xEB, 0xE5, 0xF1,
//! #     0xF3, 0x3B, 0x20, 0xF2, 0xEE, 0xEB, 0xFC, 0xEA, 0xEE, 0x20,
//! #     0xF1, 0xED, 0xE5, 0xE3, 0x20, 0xF5, 0xF0, 0xF3, 0xF1, 0xF2,
//! #     0xE8, 0xF2, 0x20, 0xEF, 0xEE, 0xE4, 0x20, 0xED, 0xEE, 0xE3,
//! #     0xE0, 0xEC, 0xE8, 0x2C, 0x20, 0xE8, 0x20, 0xE7, 0xE8, 0xEC,
//! #     0xED, 0xE5, 0xE5, 0x20, 0xF1, 0xEE, 0xEB, 0xED, 0xF6, 0xE5,
//! #     0x20, 0xEE, 0xF1, 0xE2, 0xE5, 0xF9, 0xE0, 0xE5, 0xF2, 0x20,
//! #     0xF1, 0xF2, 0xE0, 0xF0, 0xFB, 0xE5, 0x20, 0xF1, 0xEE, 0xF1,
//! #     0xED, 0xFB, 0x20, 0xED, 0xE0, 0x20, 0xEE, 0xEF, 0xF3, 0xF8,
//! #     0xEA, 0xE5, 0x2E,
//! # ];
//! use encode_detect_encoding_rs::{decode, EncodingRsExt};
//!
//! // 1. Detection is the engine's:
//! let detected = encode_detect::detect_encoding(bytes)
//!     .expect("the engine always answers");
//! assert_eq!(detected, encode_detect::Encoding::Windows1251);
//!
//! // 2. The bridge converts the answer to the WHATWG world:
//! let target = detected.to_encoding_rs()
//!     .expect("windows-1251 exists in the WHATWG standard");
//! assert_eq!(target.name(), "windows-1251");
//!
//! // 3. Conversion is encoding_rs's — the WHATWG `decode` semantics
//! //    (BOM sniffing wins, malformed input becomes U+FFFD and the
//! //    `had_errors` flag says so):
//! let (text, actual, had_errors) = decode(detected, bytes)
//!     .expect("windows-1251 is convertible");
//! assert!(!had_errors);
//! assert_eq!(actual.name(), "windows-1251");
//! assert_eq!(
//!     &*text,
//!     "Тихо в лесу; только снег хрустит под ногами, и зимнее \
//!      солнце освещает старые сосны на опушке."
//! );
//! ```
//!
//! # What this crate is not
//!
//! It is not a dependency of the engine, of the FFI crates, or of
//! the published C ABI — the bridge is Rust-only and opt-in. It
//! contains no `unsafe` code and no detection logic; the WHATWG
//! standard is the behavioural reference for the mapping, and no
//! `encoding_rs` code is copied into this repository.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

// Same substrate split as the engine (Phase 7): the library builds
// `no_std` over core + alloc when the `std` feature is off; the test
// profile links `std` back in so the in-crate tests keep their `std`
// paths either way.
extern crate alloc;

#[cfg(test)]
#[macro_use]
extern crate std;

use alloc::borrow::Cow;
pub use encode_detect::Encoding;

/// The extension trait: detected encodings carry their WHATWG
/// counterparts and decode through them.
///
/// Implemented for the engine's [`Encoding`] (and only for it). The
/// roadmap's sketch for this bridge was an
/// `impl From<Encoding> for &'static encoding_rs::Encoding` — not
/// expressible in Rust: `From` is a foreign trait and a trait-object
/// reference is not a local type, so coherence forbids that impl
/// from this crate. The same total conversion — `Some` for the shared
/// subset, explicit `None` for the engine's extras — ships as this
/// trait (method syntax) and as the free function
/// [`to_encoding_rs`].
///
/// ```
/// # use encode_detect_encoding_rs::EncodingRsExt;
/// use encode_detect::Encoding;
///
/// assert_eq!(
///     Encoding::EucJp.to_encoding_rs().map(|e| e.name()),
///     Some("EUC-JP")
/// );
/// // The engine's extras have no WHATWG encoding to convert to:
/// assert_eq!(Encoding::Johab.to_encoding_rs(), None);
/// ```
pub trait EncodingRsExt {
    /// The WHATWG encoding for this detection: `Some` for the shared
    /// subset, `None` for the engine's extras (see the
    /// [crate docs](crate) for the mapping rules).
    fn to_encoding_rs(&self) -> Option<&'static encoding_rs::Encoding>;

    /// Decode `bytes` **with** this detected encoding, delegating the
    /// conversion to `encoding_rs` — the WHATWG `decode` semantics:
    /// a byte-order mark overrides the detection, malformed input
    /// becomes U+FFFD, and the returned flag reports it.
    ///
    /// `None` exactly when [`to_encoding_rs`](EncodingRsExt::to_encoding_rs)
    /// is `None`: WHATWG defines no decoder for that encoding.
    fn decode_with<'a>(
        &self,
        bytes: &'a [u8],
    ) -> Option<(Cow<'a, str>, &'static encoding_rs::Encoding, bool)>;
}

impl EncodingRsExt for Encoding {
    fn to_encoding_rs(&self) -> Option<&'static encoding_rs::Encoding> {
        to_encoding_rs(*self)
    }

    fn decode_with<'a>(
        &self,
        bytes: &'a [u8],
    ) -> Option<(Cow<'a, str>, &'static encoding_rs::Encoding, bool)> {
        decode(*self, bytes)
    }
}

/// The total conversion: a detected [`Encoding`] to its `encoding_rs`
/// static — `Some` for the shared subset, explicit `None` for the
/// engine's extras.
///
/// The mapping is exhaustively pinned to the engine's registry: this
/// `match` names every variant and has no wildcard, so a future
/// registry extension is a compile error here — the bridge cannot
/// silently miss a new encoding.
///
/// ```
/// # use encode_detect_encoding_rs::to_encoding_rs;
/// use encode_detect::Encoding;
///
/// // The shared subset:
/// assert_eq!(
///     to_encoding_rs(Encoding::ShiftJis).map(|e| e.name()),
///     Some("Shift_JIS")
/// );
/// // WHATWG label-table decisions:
/// assert_eq!(
///     to_encoding_rs(Encoding::Iso8859_1).map(|e| e.name()),
///     Some("windows-1252")
/// );
/// assert_eq!(
///     to_encoding_rs(Encoding::Tis620).map(|e| e.name()),
///     Some("windows-874")
/// );
/// // The engine's extras:
/// assert_eq!(to_encoding_rs(Encoding::EucTw), None);
/// assert_eq!(to_encoding_rs(Encoding::Viscii), None);
/// ```
pub fn to_encoding_rs(encoding: Encoding) -> Option<&'static encoding_rs::Encoding> {
    use encoding_rs as rs;
    match encoding {
        // --- Unicode family ------------------------------------------------
        // ASCII is not a WHATWG encoding; UTF-8 is a strict superset
        // whose decoder is lossless and byte-identical on 7-bit input.
        Encoding::Ascii => Some(rs::UTF_8),
        Encoding::Utf8 => Some(rs::UTF_8),
        // Endianness-unspecified BOM reports: the endianness lives in
        // the BOM the detector saw, not in this answer — and WHATWG has
        // no UTF-32 encoding at all.
        Encoding::Utf16 => None,
        Encoding::Utf32 => None,

        // --- Multi-byte family ---------------------------------------------
        Encoding::ShiftJis => Some(rs::SHIFT_JIS),
        Encoding::EucJp => Some(rs::EUC_JP),
        Encoding::Gb18030 => Some(rs::GB18030),
        // UHC is the Korean prober's answer; the WHATWG EUC-KR encoding
        // covers that repertoire.
        Encoding::Uhc => Some(rs::EUC_KR),
        Encoding::Big5 => Some(rs::BIG5),
        Encoding::EucTw => None,
        Encoding::Johab => None,

        // --- Escape family --------------------------------------------------
        Encoding::Iso2022Jp => Some(rs::ISO_2022_JP),
        Encoding::Iso2022Kr => None,
        Encoding::Iso2022Cn => None,
        Encoding::HzGb2312 => None,

        // --- Single-byte family ---------------------------------------------
        // WHATWG label-table decisions: iso-8859-1 is a label of
        // windows-1252, iso-8859-9 of windows-1254, iso-8859-11 and
        // tis-620 of windows-874.
        Encoding::Iso8859_1 => Some(rs::WINDOWS_1252),
        Encoding::Iso8859_2 => Some(rs::ISO_8859_2),
        Encoding::Iso8859_3 => Some(rs::ISO_8859_3),
        Encoding::Iso8859_4 => Some(rs::ISO_8859_4),
        Encoding::Iso8859_5 => Some(rs::ISO_8859_5),
        Encoding::Iso8859_6 => Some(rs::ISO_8859_6),
        Encoding::Iso8859_7 => Some(rs::ISO_8859_7),
        Encoding::Iso8859_8 => Some(rs::ISO_8859_8),
        Encoding::Iso8859_9 => Some(rs::WINDOWS_1254),
        Encoding::Iso8859_10 => Some(rs::ISO_8859_10),
        Encoding::Iso8859_11 => Some(rs::WINDOWS_874),
        Encoding::Iso8859_13 => Some(rs::ISO_8859_13),
        Encoding::Iso8859_14 => Some(rs::ISO_8859_14),
        Encoding::Iso8859_15 => Some(rs::ISO_8859_15),
        Encoding::Iso8859_16 => Some(rs::ISO_8859_16),
        Encoding::Koi8R => Some(rs::KOI8_R),
        Encoding::Koi8U => Some(rs::KOI8_U),
        Encoding::Windows1250 => Some(rs::WINDOWS_1250),
        Encoding::Windows1251 => Some(rs::WINDOWS_1251),
        Encoding::Windows1252 => Some(rs::WINDOWS_1252),
        Encoding::Windows1253 => Some(rs::WINDOWS_1253),
        Encoding::Windows1255 => Some(rs::WINDOWS_1255),
        Encoding::Windows1256 => Some(rs::WINDOWS_1256),
        Encoding::Windows1257 => Some(rs::WINDOWS_1257),
        Encoding::Windows1258 => Some(rs::WINDOWS_1258),
        Encoding::Windows874 => Some(rs::WINDOWS_874),
        // The IBM DOS code pages are not in the standard (IBM866 is
        // the one exception WHATWG kept).
        Encoding::Ibm852 => None,
        Encoding::Ibm855 => None,
        Encoding::Ibm862 => None,
        Encoding::Ibm865 => None,
        Encoding::Ibm866 => Some(rs::IBM866),
        Encoding::Cp737 => None,
        Encoding::MacCentraleurope => None,
        Encoding::MacCyrillic => Some(rs::X_MAC_CYRILLIC),
        Encoding::Macintosh => Some(rs::MACINTOSH),
        Encoding::Tis620 => Some(rs::WINDOWS_874),
        Encoding::Viscii => None,
        Encoding::GeorgianAcademy => None,
        Encoding::GeorgianPs => None,
    }
}

/// The reverse direction: an `encoding_rs` encoding to the engine's
/// registry, when the engine has a variant for that repertoire.
///
/// Takes the `'static` reference — every `encoding_rs::Encoding` value
/// in practice is one of their statics (or a lookup that returns one),
/// and the crate's own methods are `&'static`-based for exactly that
/// reason.
///
/// Their statics come from label lookups, other detectors, or headers —
/// this maps them back so they can feed the engine's own APIs (hint
/// allow/deny lists, for example). The result is the registry's
/// canonical owner of the repertoire:
///
/// * `windows-1252` → [`Encoding::Windows1252`] (not the
///   `ISO-8859-1` alias of the same bytes);
/// * `windows-874` → [`Encoding::Windows874`] (not the
///   `ISO-8859-11`/`TIS-620` spellings);
/// * `windows-1254` → [`Encoding::Iso8859_9`] and `GBK` →
///   [`Encoding::Gb18030`]: the engine reports one variant for those
///   repertoires;
/// * `ISO-8859-8-I` → [`Encoding::Windows1255`]: logical Hebrew is
///   the engine's Windows-1255 answer.
///
/// `None` for encodings with no engine counterpart (UTF-16LE/BE — the
/// engine reports UTF-16 endianness-unspecified; `replacement`;
/// `x-user-defined`).
pub fn from_encoding_rs(encoding: &'static encoding_rs::Encoding) -> Option<Encoding> {
    // Their canonical WHATWG names, matched case-insensitively; the
    // spellings come from the standard's name column.
    const NAMES: &[(&str, Encoding)] = &[
        ("UTF-8", Encoding::Utf8),
        ("Shift_JIS", Encoding::ShiftJis),
        ("EUC-JP", Encoding::EucJp),
        ("gb18030", Encoding::Gb18030),
        ("GBK", Encoding::Gb18030),
        ("EUC-KR", Encoding::Uhc),
        ("Big5", Encoding::Big5),
        ("ISO-2022-JP", Encoding::Iso2022Jp),
        ("windows-1252", Encoding::Windows1252),
        ("windows-1254", Encoding::Iso8859_9),
        ("windows-874", Encoding::Windows874),
        ("ISO-8859-2", Encoding::Iso8859_2),
        ("ISO-8859-3", Encoding::Iso8859_3),
        ("ISO-8859-4", Encoding::Iso8859_4),
        ("ISO-8859-5", Encoding::Iso8859_5),
        ("ISO-8859-6", Encoding::Iso8859_6),
        ("ISO-8859-7", Encoding::Iso8859_7),
        ("ISO-8859-8", Encoding::Iso8859_8),
        ("ISO-8859-8-I", Encoding::Windows1255),
        ("ISO-8859-10", Encoding::Iso8859_10),
        ("ISO-8859-13", Encoding::Iso8859_13),
        ("ISO-8859-14", Encoding::Iso8859_14),
        ("ISO-8859-15", Encoding::Iso8859_15),
        ("ISO-8859-16", Encoding::Iso8859_16),
        ("KOI8-R", Encoding::Koi8R),
        ("KOI8-U", Encoding::Koi8U),
        ("windows-1250", Encoding::Windows1250),
        ("windows-1251", Encoding::Windows1251),
        ("windows-1253", Encoding::Windows1253),
        ("windows-1255", Encoding::Windows1255),
        ("windows-1256", Encoding::Windows1256),
        ("windows-1257", Encoding::Windows1257),
        ("windows-1258", Encoding::Windows1258),
        ("IBM866", Encoding::Ibm866),
        ("x-mac-cyrillic", Encoding::MacCyrillic),
        ("macintosh", Encoding::Macintosh),
    ];
    let name = encoding.name();
    NAMES
        .iter()
        .find(|(their, _)| name.eq_ignore_ascii_case(their))
        .map(|(_, ours)| *ours)
}

/// Decode `bytes` with the **detected** encoding — conversion
/// delegated entirely to `encoding_rs`, the WHATWG `decode` semantics:
/// a byte-order mark overrides the detection, malformed input becomes
/// U+FFFD, and the returned `had_errors` flag reports it.
///
/// `None` exactly when the encoding has no WHATWG counterpart (the
/// engine's extras).
///
/// ```
/// # use encode_detect_encoding_rs::decode;
/// use encode_detect::Encoding;
///
/// // "café" in windows-1252: 0xE9 = é
/// let (text, _, had_errors) =
///     decode(Encoding::Windows1252, b"caf\xE9").unwrap();
/// assert!(!had_errors);
/// assert_eq!(&*text, "café");
///
/// // The extras have no WHATWG decoder:
/// assert_eq!(decode(Encoding::Johab, b"caf\xE9"), None);
/// ```
pub fn decode(
    encoding: Encoding,
    bytes: &[u8],
) -> Option<(Cow<'_, str>, &'static encoding_rs::Encoding, bool)> {
    Some(to_encoding_rs(encoding)?.decode(bytes))
}

#[cfg(test)]
mod tests;
