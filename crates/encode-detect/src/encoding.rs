//! The typed encoding registry.
//!
//! [`Encoding`] is the typed currency of detection results: every
//! encoding EncodeDetect can report is one enum value, with the exact
//! compat name string the stringly-typed API returned
//! ([`name`](Encoding::name)), a WHATWG-preferred
//! [`canonical_name`](Encoding::canonical_name), the
//! [`family`](Encoding::family) it belongs to, and the
//! [`labels`](Encoding::labels) recognized by
//! [`for_label`](Encoding::for_label).
//!
//! # Label lookup
//!
//! `for_label` follows the WHATWG Encoding Standard's *get an
//! encoding* algorithm: leading and trailing ASCII whitespace is
//! removed and ASCII is lower-cased before matching. The label data
//! is the WHATWG label list for the encodings we share (factual
//! data; see `THIRD-PARTY-NOTICES.md`), extended with the public
//! charset-registry (IANA) and iconv aliases of the encodings the
//! WHATWG registry does not carry (EUC-TW, Johab, VISCII, the
//! Georgian charsets, the IBM code pages, CP737, HZ-GB-2312,
//! ISO-2022-CN/-KR).
//!
//! # Where this registry deliberately differs from WHATWG folds
//!
//! The WHATWG registry folds several labels into one encoding for
//! *conversion* purposes. EncodeDetect is a detector, and its result
//! set is finer-grained than the WHATWG folds, so `for_label` maps
//! those labels to the value the detector actually reports. Every
//! deviation is listed here and pinned by tests:
//!
//! * `ascii`/`us-ascii` → [`Encoding::Ascii`] (WHATWG folds them into
//!   windows-1252). The detector's ASCII answer means "pure 7-bit
//!   content", which is a fact worth keeping distinct.
//! * `iso-8859-1` family labels → [`Encoding::Iso8859_1`] (WHATWG
//!   folds them into windows-1252). The detector reports both values
//!   and keeps them distinct.
//! * `tis-620` → [`Encoding::Tis620`] and `iso-8859-11` →
//!   [`Encoding::Iso8859_11`] (WHATWG folds both into windows-874).
//! * `utf-16` → [`Encoding::Utf16`] (WHATWG resolves it to
//!   UTF-16LE). Our value is BOM-driven and endianness-agnostic,
//!   matching what the detector can conclude from a BOM alone.
//! * `hz-gb-2312`, `iso-2022-cn`, `iso-2022-kr` and their aliases →
//!   the real encodings (WHATWG maps them to the `replacement`
//!   encoding to ban them from the Web platform; a general-purpose
//!   detector must still recognize them).
//! * The WHATWG `GBK` labels (`gbk`, `gb2312`, `chinese`, ...) are
//!   **not** claimed by our [`Encoding::Gb18030`] value even though
//!   the detector's GB18030 result covers that repertoire — the
//!   label set of a value lists only unambiguous aliases.
//! * The WHATWG `ISO-8859-8-I` labels (`iso-8859-8-i`, `logical`)
//!   are not claimed: the detector expresses the logical/visual
//!   Hebrew distinction as [`Encoding::Iso8859_8`] (visual) versus
//!   [`Encoding::Windows1255`] (logical), and neither equals the
//!   WHATWG `ISO-8859-8-I` encoding.
//! * `windows-1254`/`cp1254` labels (the WHATWG home of the
//!   ISO-8859-9 family) are not claimed — the detector cannot
//!   report windows-1254, so claiming its labels would be dishonest.
//!
//! # Provenance
//!
//! Label and alias data is factual data gathered from the WHATWG
//! Encoding Standard label list, the IANA charset registry and
//! glibc's iconv alias table; the record is in
//! `THIRD-PARTY-NOTICES.md`. No third-party *code* is involved; the
//! registry is static data and first-party logic only.

use core::fmt;

/// The family an [`Encoding`] belongs to: how the encoding is
/// structured, which decides which prober machinery can report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// A Unicode transfer format: ASCII (the 7-bit subset), UTF-8,
    /// UTF-16 (BOM-driven) or UTF-32 (BOM-driven).
    Unicode,
    /// A multi-byte legacy encoding (CJK and friends).
    Mbcs,
    /// A single-byte legacy charset (one byte = one character).
    Sbcs,
    /// An ISO-2022-style escape encoding (7-bit with shift
    /// sequences).
    Escape,
}

/// A character encoding EncodeDetect can report.
///
/// Every value's [`name`](Encoding::name) is the exact
/// iconv-compatible string the stringly-typed API returned, quirks
/// included: UTF-16/UTF-32 without endianness, `UHC` for the EUC-KR
/// prober, `Johab` in mixed case, and `BIG5`/`SHIFT_JIS` in the
/// reference's spellings. Comparing `encoding.name()` with a legacy
/// string is the one-line migration path for pre-0.2 callers.
///
/// ```
/// use encode_detect::{Encoding, detect_encoding};
///
/// assert_eq!(detect_encoding(b"\xEF\xBB\xBFhello"), Some(Encoding::Utf8));
///
/// // The compat name is the legacy string; labels are the WHATWG
/// // alias set (case- and whitespace-insensitive lookup).
/// assert_eq!(Encoding::ShiftJis.name(), "SHIFT_JIS");
/// assert_eq!(Encoding::for_label(b"  x-sjis "), Some(Encoding::ShiftJis));
/// assert_eq!(Encoding::ShiftJis.canonical_name(), "Shift_JIS");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)] // variants mirror the standard's numbering (Iso8859_1 …)
pub enum Encoding {
    // --- Unicode family -------------------------------------------------
    /// Pure 7-bit ASCII content (iconv name `ASCII`).
    Ascii,
    /// UTF-8.
    Utf8,
    /// UTF-16 as detected from a BOM, endianness unspecified — the
    /// long-standing reporting behaviour of this detector family.
    Utf16,
    /// UTF-32 as detected from a BOM, endianness unspecified.
    Utf32,

    // --- Multi-byte family ----------------------------------------------
    /// Shift JIS (`SHIFT_JIS`).
    ShiftJis,
    /// EUC-JP.
    EucJp,
    /// GB18030.
    Gb18030,
    /// UHC — the EUC-KR family extension the Korean prober reports
    /// (WHATWG's `EUC-KR` encoding covers this repertoire).
    Uhc,
    /// Big5 (`BIG5`).
    Big5,
    /// EUC-TW.
    EucTw,
    /// Johab (the reference's mixed-case spelling).
    Johab,

    // --- Escape family --------------------------------------------------
    /// ISO-2022-JP.
    Iso2022Jp,
    /// ISO-2022-KR.
    Iso2022Kr,
    /// ISO-2022-CN.
    Iso2022Cn,
    /// HZ-GB-2312.
    HzGb2312,

    // --- Single-byte family --------------------------------------------
    /// ISO-8859-1 (also the ASCII + NBSP shortcut answer).
    Iso8859_1,
    /// ISO-8859-2.
    Iso8859_2,
    /// ISO-8859-3.
    Iso8859_3,
    /// ISO-8859-4.
    Iso8859_4,
    /// ISO-8859-5.
    Iso8859_5,
    /// ISO-8859-6.
    Iso8859_6,
    /// ISO-8859-7.
    Iso8859_7,
    /// ISO-8859-8 (visual Hebrew; logical Hebrew reports
    /// [`Windows1255`](Encoding::Windows1255)).
    Iso8859_8,
    /// ISO-8859-9.
    Iso8859_9,
    /// ISO-8859-10.
    Iso8859_10,
    /// ISO-8859-11 (Thai).
    Iso8859_11,
    /// ISO-8859-13.
    Iso8859_13,
    /// ISO-8859-14 (Celtic).
    Iso8859_14,
    /// ISO-8859-15.
    Iso8859_15,
    /// ISO-8859-16.
    Iso8859_16,
    /// KOI8-R.
    Koi8R,
    /// KOI8-U (Ukrainian).
    Koi8U,
    /// Windows-1250 (Central Europe).
    Windows1250,
    /// Windows-1251 (Cyrillic).
    Windows1251,
    /// Windows-1252 (Western).
    Windows1252,
    /// Windows-1253 (Greek).
    Windows1253,
    /// Windows-1255 (Hebrew, logical).
    Windows1255,
    /// Windows-1256 (Arabic).
    Windows1256,
    /// Windows-1257 (Baltic).
    Windows1257,
    /// Windows-1258 (Vietnamese).
    Windows1258,
    /// Windows-874 (Thai, the WHATWG canonical Thai name).
    Windows874,
    /// IBM852 (Central Europe DOS).
    Ibm852,
    /// IBM855 (Cyrillic DOS).
    Ibm855,
    /// IBM862 (Hebrew DOS).
    Ibm862,
    /// IBM865 (Nordic DOS).
    Ibm865,
    /// IBM866 (Cyrillic DOS).
    Ibm866,
    /// CP737 (Greek DOS).
    Cp737,
    /// Mac Central European (the iconv spelling).
    MacCentraleurope,
    /// Mac Cyrillic (WHATWG `x-mac-cyrillic`).
    MacCyrillic,
    /// Mac Roman (WHATWG `macintosh`).
    Macintosh,
    /// TIS-620 (Thai).
    Tis620,
    /// VISCII (Vietnamese).
    Viscii,
    /// Georgian Academy.
    GeorgianAcademy,
    /// Georgian PS.
    GeorgianPs,
}

/// The declared length of the registry table; the enum-variant order
/// test below pins it to the actual `Encoding` variant count.
const ENCODINGS_LEN: usize = 54;

/// Static per-value data; the table is indexed by the enum
/// discriminant, in declaration order (pinned by the
/// `table_covers_every_variant` test).
struct EncodingInfo {
    /// The compat name: the exact string the stringly-typed API
    /// returned for this encoding.
    name: &'static str,
    /// The WHATWG-preferred (or IANA preferred, for values outside
    /// the WHATWG registry) spelling.
    canonical_name: &'static str,
    family: Family,
    /// The labels [`for_label`](Encoding::for_label) resolves to this
    /// value.
    labels: &'static [&'static str],
}

/// The number of encodings in the registry (the `Encoding` variant
/// count). Internal consumers use it for filter masks sized to the
/// registry, indexed by the enum discriminant.
pub(crate) const N_ENCODINGS: usize = ENCODINGS_LEN;

const ENCODINGS: [EncodingInfo; ENCODINGS_LEN] = [
    // Unicode
    EncodingInfo {
        name: "ASCII",
        canonical_name: "US-ASCII",
        family: Family::Unicode,
        labels: &[
            "ansi_x3.4-1968",
            "ansi_x3.4-1986",
            "ascii",
            "cp367",
            "csascii",
            "ibm367",
            "iso-ir-6",
            "iso646-us",
            "us",
            "us-ascii",
            "646",
        ],
    },
    EncodingInfo {
        name: "UTF-8",
        canonical_name: "UTF-8",
        family: Family::Unicode,
        labels: &[
            "unicode-1-1-utf-8",
            "unicode11utf8",
            "unicode20utf8",
            "utf-8",
            "utf8",
            "x-unicode20utf8",
        ],
    },
    EncodingInfo {
        name: "UTF-16",
        canonical_name: "UTF-16",
        family: Family::Unicode,
        labels: &["utf-16"],
    },
    EncodingInfo {
        name: "UTF-32",
        canonical_name: "UTF-32",
        family: Family::Unicode,
        labels: &["utf-32"],
    },
    // Multi-byte
    EncodingInfo {
        name: "SHIFT_JIS",
        canonical_name: "Shift_JIS",
        family: Family::Mbcs,
        labels: &[
            "csshiftjis",
            "ms932",
            "ms_kanji",
            "shift-jis",
            "shift_jis",
            "sjis",
            "windows-31j",
            "x-sjis",
        ],
    },
    EncodingInfo {
        name: "EUC-JP",
        canonical_name: "EUC-JP",
        family: Family::Mbcs,
        labels: &["cseucpkdfmtjapanese", "euc-jp", "x-euc-jp"],
    },
    EncodingInfo {
        name: "GB18030",
        canonical_name: "gb18030",
        family: Family::Mbcs,
        labels: &["gb18030"],
    },
    EncodingInfo {
        name: "UHC",
        canonical_name: "EUC-KR",
        family: Family::Mbcs,
        labels: &[
            "cseuckr",
            "csksc56011987",
            "euc-kr",
            "iso-ir-149",
            "korean",
            "ks_c_5601-1987",
            "ks_c_5601-1989",
            "ksc5601",
            "ksc_5601",
            "uhc",
            "windows-949",
        ],
    },
    EncodingInfo {
        name: "BIG5",
        canonical_name: "Big5",
        family: Family::Mbcs,
        labels: &["big5", "big5-hkscs", "cn-big5", "csbig5", "x-x-big5"],
    },
    EncodingInfo {
        name: "EUC-TW",
        canonical_name: "EUC-TW",
        family: Family::Mbcs,
        labels: &["euc-tw", "euctw"],
    },
    EncodingInfo {
        name: "Johab",
        canonical_name: "Johab",
        family: Family::Mbcs,
        labels: &["cp1361", "johab"],
    },
    // Escape
    EncodingInfo {
        name: "ISO-2022-JP",
        canonical_name: "ISO-2022-JP",
        family: Family::Escape,
        labels: &["csiso2022jp", "iso-2022-jp"],
    },
    EncodingInfo {
        name: "ISO-2022-KR",
        canonical_name: "ISO-2022-KR",
        family: Family::Escape,
        labels: &["csiso2022kr", "iso-2022-kr"],
    },
    EncodingInfo {
        name: "ISO-2022-CN",
        canonical_name: "ISO-2022-CN",
        family: Family::Escape,
        labels: &["csiso2022cn", "iso-2022-cn"],
    },
    EncodingInfo {
        name: "HZ-GB-2312",
        canonical_name: "HZ-GB-2312",
        family: Family::Escape,
        labels: &["hz", "hz-gb-2312"],
    },
    // Single-byte
    EncodingInfo {
        name: "ISO-8859-1",
        canonical_name: "ISO-8859-1",
        family: Family::Sbcs,
        labels: &[
            "cp819",
            "csisolatin1",
            "ibm819",
            "iso-8859-1",
            "iso-ir-100",
            "iso8859-1",
            "iso88591",
            "iso_8859-1",
            "iso_8859-1:1987",
            "l1",
            "latin1",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-2",
        canonical_name: "ISO-8859-2",
        family: Family::Sbcs,
        labels: &[
            "csisolatin2",
            "iso-8859-2",
            "iso-ir-101",
            "iso8859-2",
            "iso88592",
            "iso_8859-2",
            "iso_8859-2:1987",
            "l2",
            "latin2",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-3",
        canonical_name: "ISO-8859-3",
        family: Family::Sbcs,
        labels: &[
            "csisolatin3",
            "iso-8859-3",
            "iso-ir-109",
            "iso8859-3",
            "iso88593",
            "iso_8859-3",
            "iso_8859-3:1988",
            "l3",
            "latin3",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-4",
        canonical_name: "ISO-8859-4",
        family: Family::Sbcs,
        labels: &[
            "csisolatin4",
            "iso-8859-4",
            "iso-ir-110",
            "iso8859-4",
            "iso88594",
            "iso_8859-4",
            "iso_8859-4:1988",
            "l4",
            "latin4",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-5",
        canonical_name: "ISO-8859-5",
        family: Family::Sbcs,
        labels: &[
            "csisolatincyrillic",
            "cyrillic",
            "iso-8859-5",
            "iso-ir-144",
            "iso8859-5",
            "iso88595",
            "iso_8859-5",
            "iso_8859-5:1988",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-6",
        canonical_name: "ISO-8859-6",
        family: Family::Sbcs,
        labels: &[
            "arabic",
            "asmo-708",
            "csiso88596e",
            "csiso88596i",
            "csisolatinarabic",
            "ecma-114",
            "iso-8859-6",
            "iso-8859-6-e",
            "iso-8859-6-i",
            "iso-ir-127",
            "iso8859-6",
            "iso88596",
            "iso_8859-6",
            "iso_8859-6:1987",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-7",
        canonical_name: "ISO-8859-7",
        family: Family::Sbcs,
        labels: &[
            "csisolatingreek",
            "ecma-118",
            "elot_928",
            "greek",
            "greek8",
            "iso-8859-7",
            "iso-ir-126",
            "iso8859-7",
            "iso88597",
            "iso_8859-7",
            "iso_8859-7:1987",
            "sun_eu_greek",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-8",
        canonical_name: "ISO-8859-8",
        family: Family::Sbcs,
        labels: &[
            "csiso88598e",
            "csisolatinhebrew",
            "hebrew",
            "iso-8859-8",
            "iso-8859-8-e",
            "iso-ir-138",
            "iso8859-8",
            "iso88598",
            "iso_8859-8",
            "iso_8859-8:1988",
            "visual",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-9",
        canonical_name: "ISO-8859-9",
        family: Family::Sbcs,
        labels: &[
            "csisolatin5",
            "iso-8859-9",
            "iso-ir-148",
            "iso8859-9",
            "iso88599",
            "iso_8859-9",
            "iso_8859-9:1989",
            "l5",
            "latin5",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-10",
        canonical_name: "ISO-8859-10",
        family: Family::Sbcs,
        labels: &[
            "csisolatin6",
            "iso-8859-10",
            "iso-ir-157",
            "iso8859-10",
            "iso885910",
            "l6",
            "latin6",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-11",
        canonical_name: "ISO-8859-11",
        family: Family::Sbcs,
        labels: &["iso-8859-11", "iso8859-11", "iso885911"],
    },
    EncodingInfo {
        name: "ISO-8859-13",
        canonical_name: "ISO-8859-13",
        family: Family::Sbcs,
        labels: &["iso-8859-13", "iso8859-13", "iso885913"],
    },
    EncodingInfo {
        name: "ISO-8859-14",
        canonical_name: "ISO-8859-14",
        family: Family::Sbcs,
        labels: &["iso-8859-14", "iso8859-14", "iso885914"],
    },
    EncodingInfo {
        name: "ISO-8859-15",
        canonical_name: "ISO-8859-15",
        family: Family::Sbcs,
        labels: &[
            "csisolatin9",
            "iso-8859-15",
            "iso8859-15",
            "iso885915",
            "iso_8859-15",
            "l9",
        ],
    },
    EncodingInfo {
        name: "ISO-8859-16",
        canonical_name: "ISO-8859-16",
        family: Family::Sbcs,
        labels: &["iso-8859-16"],
    },
    EncodingInfo {
        name: "KOI8-R",
        canonical_name: "KOI8-R",
        family: Family::Sbcs,
        labels: &["cskoi8r", "koi", "koi8", "koi8-r", "koi8_r"],
    },
    EncodingInfo {
        name: "KOI8-U",
        canonical_name: "KOI8-U",
        family: Family::Sbcs,
        labels: &["koi8-u", "koi8u", "koi8_u"],
    },
    EncodingInfo {
        name: "WINDOWS-1250",
        canonical_name: "windows-1250",
        family: Family::Sbcs,
        labels: &["cp1250", "windows-1250", "x-cp1250"],
    },
    EncodingInfo {
        name: "WINDOWS-1251",
        canonical_name: "windows-1251",
        family: Family::Sbcs,
        labels: &["cp1251", "windows-1251", "x-cp1251"],
    },
    EncodingInfo {
        name: "WINDOWS-1252",
        canonical_name: "windows-1252",
        family: Family::Sbcs,
        labels: &["cp1252", "windows-1252", "x-cp1252"],
    },
    EncodingInfo {
        name: "WINDOWS-1253",
        canonical_name: "windows-1253",
        family: Family::Sbcs,
        labels: &["cp1253", "windows-1253", "x-cp1253"],
    },
    EncodingInfo {
        name: "WINDOWS-1255",
        canonical_name: "windows-1255",
        family: Family::Sbcs,
        labels: &["cp1255", "windows-1255", "x-cp1255"],
    },
    EncodingInfo {
        name: "WINDOWS-1256",
        canonical_name: "windows-1256",
        family: Family::Sbcs,
        labels: &["cp1256", "windows-1256", "x-cp1256"],
    },
    EncodingInfo {
        name: "WINDOWS-1257",
        canonical_name: "windows-1257",
        family: Family::Sbcs,
        labels: &["cp1257", "windows-1257", "x-cp1257"],
    },
    EncodingInfo {
        name: "WINDOWS-1258",
        canonical_name: "windows-1258",
        family: Family::Sbcs,
        labels: &["cp1258", "windows-1258", "x-cp1258"],
    },
    EncodingInfo {
        name: "WINDOWS-874",
        canonical_name: "windows-874",
        family: Family::Sbcs,
        labels: &["cp874", "dos-874", "ibm874", "windows-874"],
    },
    EncodingInfo {
        name: "IBM852",
        canonical_name: "IBM852",
        family: Family::Sbcs,
        labels: &["852", "cp852", "ibm852"],
    },
    EncodingInfo {
        name: "IBM855",
        canonical_name: "IBM855",
        family: Family::Sbcs,
        labels: &["855", "cp855", "ibm855"],
    },
    EncodingInfo {
        name: "IBM862",
        canonical_name: "IBM862",
        family: Family::Sbcs,
        labels: &["862", "cp862", "ibm862"],
    },
    EncodingInfo {
        name: "IBM865",
        canonical_name: "IBM865",
        family: Family::Sbcs,
        labels: &["865", "cp865", "ibm865"],
    },
    EncodingInfo {
        name: "IBM866",
        canonical_name: "IBM866",
        family: Family::Sbcs,
        labels: &["866", "cp866", "csibm866", "ibm866"],
    },
    EncodingInfo {
        name: "CP737",
        canonical_name: "CP737",
        family: Family::Sbcs,
        labels: &["737", "cp737"],
    },
    EncodingInfo {
        name: "MAC-CENTRALEUROPE",
        canonical_name: "MAC-CENTRALEUROPE",
        family: Family::Sbcs,
        labels: &["mac-centraleurope"],
    },
    EncodingInfo {
        name: "MAC-CYRILLIC",
        canonical_name: "x-mac-cyrillic",
        family: Family::Sbcs,
        labels: &["mac-cyrillic", "x-mac-cyrillic", "x-mac-ukrainian"],
    },
    EncodingInfo {
        name: "MAC-ROMAN",
        canonical_name: "macintosh",
        family: Family::Sbcs,
        labels: &[
            "csmacintosh",
            "mac",
            "mac-roman",
            "macintosh",
            "macroman",
            "x-mac-roman",
        ],
    },
    EncodingInfo {
        name: "TIS-620",
        canonical_name: "TIS-620",
        family: Family::Sbcs,
        labels: &["tis-620"],
    },
    EncodingInfo {
        name: "VISCII",
        canonical_name: "VISCII",
        family: Family::Sbcs,
        labels: &["viscii", "viscii1.1-1"],
    },
    EncodingInfo {
        name: "GEORGIAN-ACADEMY",
        canonical_name: "GEORGIAN-ACADEMY",
        family: Family::Sbcs,
        labels: &["georgian-academy"],
    },
    EncodingInfo {
        name: "GEORGIAN-PS",
        canonical_name: "GEORGIAN-PS",
        family: Family::Sbcs,
        labels: &["georgian-ps"],
    },
];

/// Every [`Encoding`] value, in declaration order.
pub const ALL: &[Encoding] = &[
    Encoding::Ascii,
    Encoding::Utf8,
    Encoding::Utf16,
    Encoding::Utf32,
    Encoding::ShiftJis,
    Encoding::EucJp,
    Encoding::Gb18030,
    Encoding::Uhc,
    Encoding::Big5,
    Encoding::EucTw,
    Encoding::Johab,
    Encoding::Iso2022Jp,
    Encoding::Iso2022Kr,
    Encoding::Iso2022Cn,
    Encoding::HzGb2312,
    Encoding::Iso8859_1,
    Encoding::Iso8859_2,
    Encoding::Iso8859_3,
    Encoding::Iso8859_4,
    Encoding::Iso8859_5,
    Encoding::Iso8859_6,
    Encoding::Iso8859_7,
    Encoding::Iso8859_8,
    Encoding::Iso8859_9,
    Encoding::Iso8859_10,
    Encoding::Iso8859_11,
    Encoding::Iso8859_13,
    Encoding::Iso8859_14,
    Encoding::Iso8859_15,
    Encoding::Iso8859_16,
    Encoding::Koi8R,
    Encoding::Koi8U,
    Encoding::Windows1250,
    Encoding::Windows1251,
    Encoding::Windows1252,
    Encoding::Windows1253,
    Encoding::Windows1255,
    Encoding::Windows1256,
    Encoding::Windows1257,
    Encoding::Windows1258,
    Encoding::Windows874,
    Encoding::Ibm852,
    Encoding::Ibm855,
    Encoding::Ibm862,
    Encoding::Ibm865,
    Encoding::Ibm866,
    Encoding::Cp737,
    Encoding::MacCentraleurope,
    Encoding::MacCyrillic,
    Encoding::Macintosh,
    Encoding::Tis620,
    Encoding::Viscii,
    Encoding::GeorgianAcademy,
    Encoding::GeorgianPs,
];

impl Encoding {
    fn info(&self) -> &'static EncodingInfo {
        // The table is declaration-ordered; `table_covers_every_variant`
        // pins the invariant.
        &ENCODINGS[*self as usize]
    }

    /// The iconv-compatible name of this encoding: the exact string
    /// the stringly-typed API of this crate (and the uchardet
    /// reference) reports for it, quirks included.
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert_eq!(Encoding::Koi8R.name(), "KOI8-R");
    /// assert_eq!(Encoding::Uhc.name(), "UHC");
    /// ```
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.info().name
    }

    /// The WHATWG-preferred spelling where the encoding exists in the
    /// WHATWG registry, otherwise the IANA-preferred or the
    /// charset-registry spelling (e.g. `EUC-TW`, `Johab`, `VISCII`).
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert_eq!(Encoding::MacCyrillic.canonical_name(), "x-mac-cyrillic");
    /// assert_eq!(Encoding::Windows1252.canonical_name(), "windows-1252");
    /// ```
    #[must_use]
    pub fn canonical_name(&self) -> &'static str {
        self.info().canonical_name
    }

    /// The encoding's stable integer identifier: the position of the
    /// variant in [`ALL`](Self::ALL)'s declaration order — `0` (ASCII)
    /// through `53` (Georgian-PS) today.
    ///
    /// This is the published C ABI v2 `EncodingId` space
    /// (`textdetect2_id_*`): the mapping is append-only — future
    /// encodings extend the range, never renumber — and
    /// [`from_id`](Self::from_id) is its inverse.
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert_eq!(Encoding::Ascii.id(), 0);
    /// assert_eq!(Encoding::from_id(Encoding::Big5.id()), Some(Encoding::Big5));
    /// assert_eq!(Encoding::from_id(9999), None);
    /// ```
    #[must_use]
    pub fn id(&self) -> u32 {
        *self as u32
    }

    /// The encoding for an identifier from [`id`](Self::id) — `None`
    /// outside the registered range.
    #[must_use]
    pub fn from_id(id: u32) -> Option<Encoding> {
        ALL.get(id as usize).copied()
    }

    /// The family this encoding belongs to.
    ///
    /// ```
    /// # use encode_detect::{Encoding, Family};
    /// assert_eq!(Encoding::HzGb2312.family(), Family::Escape);
    /// assert_eq!(Encoding::Viscii.family(), Family::Sbcs);
    /// ```
    #[must_use]
    pub fn family(&self) -> Family {
        self.info().family
    }

    /// The labels (aliases) that resolve to this encoding through
    /// [`for_label`](Encoding::for_label): the WHATWG label list for
    /// encodings the WHATWG registry carries, extended with public
    /// charset-registry and iconv aliases for the rest. Every label
    /// is non-empty lower-case ASCII.
    #[must_use]
    pub fn labels(&self) -> &'static [&'static str] {
        self.info().labels
    }

    /// Whether ASCII bytes (`0x00`–`0x7F`) always stand for
    /// themselves in this encoding.
    ///
    /// False only for UTF-16 and UTF-32. (HZ-GB-2312 answers `true`:
    /// plain ASCII text round-trips, the `~` escape being the one
    /// construct that departs from raw ASCII.)
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert!(Encoding::Iso2022Jp.is_ascii_compatible());
    /// assert!(!Encoding::Utf16.is_ascii_compatible());
    /// ```
    #[must_use]
    pub fn is_ascii_compatible(&self) -> bool {
        !matches!(self, Encoding::Utf16 | Encoding::Utf32)
    }

    /// Resolves an encoding by its compat [`name`](Encoding::name)
    /// exactly — the inverse of `name()`. This is the bridge for
    /// legacy string-typed data; for alias and case-insensitive
    /// lookup use [`for_label`](Encoding::for_label).
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert_eq!(Encoding::from_name("BIG5"), Some(Encoding::Big5));
    /// assert_eq!(Encoding::from_name("big5"), None); // case-sensitive
    /// assert_eq!(Encoding::Big5.name(), "BIG5");     // round trip
    /// ```
    #[must_use]
    pub fn from_name(name: &str) -> Option<Encoding> {
        ALL.iter().copied().find(|e| e.name() == name)
    }

    /// Resolves an encoding by label, following the WHATWG *get an
    /// encoding* algorithm: leading and trailing ASCII whitespace is
    /// stripped and ASCII letters are lower-cased before matching.
    /// Returns `None` for unknown labels — the lookup is not total
    /// by design (see the module documentation for the deliberate
    /// deviations from WHATWG's folds).
    ///
    /// ```
    /// # use encode_detect::Encoding;
    /// assert_eq!(Encoding::for_label(b" UTF-8 "), Some(Encoding::Utf8));
    /// assert_eq!(Encoding::for_label(b"unicode11utf8"), Some(Encoding::Utf8));
    /// assert_eq!(Encoding::for_label(b"ms_kanji"), Some(Encoding::ShiftJis));
    /// assert_eq!(Encoding::for_label(b"gibberish"), None);
    /// ```
    #[must_use]
    pub fn for_label(label: &[u8]) -> Option<Encoding> {
        // Normalize per WHATWG: trim ASCII whitespace, lower-case
        // ASCII. Labels are short (< 32 bytes); a stack buffer keeps
        // the lookup allocation-free.
        const MAX_LABEL: usize = 32;
        let mut buf = [0u8; MAX_LABEL];
        let bytes = trim_ascii_whitespace(label);
        if bytes.is_empty() || bytes.len() > MAX_LABEL {
            return None;
        }
        for (i, &b) in bytes.iter().enumerate() {
            buf[i] = b.to_ascii_lowercase();
        }
        let normalized = &buf[..bytes.len()];
        LABELS
            .iter()
            .find(|(l, _)| l.as_bytes() == normalized)
            .map(|(_, e)| *e)
    }
}

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The flat label table: `(label, encoding)` pairs. Uniqueness and
/// round-trip consistency are pinned by tests; the lookup is a linear
/// scan because label resolution is a cold, configuration-time query
/// (the engine never calls it during detection) and a flat static
/// table keeps the engine `no_std`-ready without a hash map.
static LABELS: &[(&str, Encoding)] = &[
    // ---- ASCII ---------------------------------------------------------
    ("646", Encoding::Ascii),
    ("ansi_x3.4-1968", Encoding::Ascii),
    ("ansi_x3.4-1986", Encoding::Ascii),
    ("ascii", Encoding::Ascii),
    ("cp367", Encoding::Ascii),
    ("csascii", Encoding::Ascii),
    ("ibm367", Encoding::Ascii),
    ("iso-ir-6", Encoding::Ascii),
    ("iso646-us", Encoding::Ascii),
    ("us", Encoding::Ascii),
    ("us-ascii", Encoding::Ascii),
    // ---- UTF-8 ---------------------------------------------------------
    ("unicode-1-1-utf-8", Encoding::Utf8),
    ("unicode11utf8", Encoding::Utf8),
    ("unicode20utf8", Encoding::Utf8),
    ("utf-8", Encoding::Utf8),
    ("utf8", Encoding::Utf8),
    ("x-unicode20utf8", Encoding::Utf8),
    // ---- UTF-16 / UTF-32 -----------------------------------------------
    ("utf-16", Encoding::Utf16),
    ("utf-32", Encoding::Utf32),
    // ---- Shift_JIS -----------------------------------------------------
    ("csshiftjis", Encoding::ShiftJis),
    ("ms932", Encoding::ShiftJis),
    ("ms_kanji", Encoding::ShiftJis),
    ("shift-jis", Encoding::ShiftJis),
    ("shift_jis", Encoding::ShiftJis),
    ("sjis", Encoding::ShiftJis),
    ("windows-31j", Encoding::ShiftJis),
    ("x-sjis", Encoding::ShiftJis),
    // ---- EUC-JP --------------------------------------------------------
    ("cseucpkdfmtjapanese", Encoding::EucJp),
    ("euc-jp", Encoding::EucJp),
    ("x-euc-jp", Encoding::EucJp),
    // ---- GB18030 -------------------------------------------------------
    ("gb18030", Encoding::Gb18030),
    // ---- UHC / EUC-KR --------------------------------------------------
    ("cseuckr", Encoding::Uhc),
    ("csksc56011987", Encoding::Uhc),
    ("euc-kr", Encoding::Uhc),
    ("iso-ir-149", Encoding::Uhc),
    ("korean", Encoding::Uhc),
    ("ks_c_5601-1987", Encoding::Uhc),
    ("ks_c_5601-1989", Encoding::Uhc),
    ("ksc5601", Encoding::Uhc),
    ("ksc_5601", Encoding::Uhc),
    ("uhc", Encoding::Uhc),
    ("windows-949", Encoding::Uhc),
    // ---- Big5 ----------------------------------------------------------
    ("big5", Encoding::Big5),
    ("big5-hkscs", Encoding::Big5),
    ("cn-big5", Encoding::Big5),
    ("csbig5", Encoding::Big5),
    ("x-x-big5", Encoding::Big5),
    // ---- EUC-TW --------------------------------------------------------
    ("euc-tw", Encoding::EucTw),
    ("euctw", Encoding::EucTw),
    // ---- Johab ----------------------------------------------------------
    ("cp1361", Encoding::Johab),
    ("johab", Encoding::Johab),
    // ---- ISO-2022-JP / -KR / -CN, HZ-GB-2312 --------------------------
    ("csiso2022jp", Encoding::Iso2022Jp),
    ("iso-2022-jp", Encoding::Iso2022Jp),
    ("csiso2022kr", Encoding::Iso2022Kr),
    ("iso-2022-kr", Encoding::Iso2022Kr),
    ("csiso2022cn", Encoding::Iso2022Cn),
    ("iso-2022-cn", Encoding::Iso2022Cn),
    ("hz", Encoding::HzGb2312),
    ("hz-gb-2312", Encoding::HzGb2312),
    // ---- ISO-8859-1 ----------------------------------------------------
    ("cp819", Encoding::Iso8859_1),
    ("csisolatin1", Encoding::Iso8859_1),
    ("ibm819", Encoding::Iso8859_1),
    ("iso-8859-1", Encoding::Iso8859_1),
    ("iso-ir-100", Encoding::Iso8859_1),
    ("iso8859-1", Encoding::Iso8859_1),
    ("iso88591", Encoding::Iso8859_1),
    ("iso_8859-1", Encoding::Iso8859_1),
    ("iso_8859-1:1987", Encoding::Iso8859_1),
    ("l1", Encoding::Iso8859_1),
    ("latin1", Encoding::Iso8859_1),
    // ---- ISO-8859-2 ----------------------------------------------------
    ("csisolatin2", Encoding::Iso8859_2),
    ("iso-8859-2", Encoding::Iso8859_2),
    ("iso-ir-101", Encoding::Iso8859_2),
    ("iso8859-2", Encoding::Iso8859_2),
    ("iso88592", Encoding::Iso8859_2),
    ("iso_8859-2", Encoding::Iso8859_2),
    ("iso_8859-2:1987", Encoding::Iso8859_2),
    ("l2", Encoding::Iso8859_2),
    ("latin2", Encoding::Iso8859_2),
    // ---- ISO-8859-3 ----------------------------------------------------
    ("csisolatin3", Encoding::Iso8859_3),
    ("iso-8859-3", Encoding::Iso8859_3),
    ("iso-ir-109", Encoding::Iso8859_3),
    ("iso8859-3", Encoding::Iso8859_3),
    ("iso88593", Encoding::Iso8859_3),
    ("iso_8859-3", Encoding::Iso8859_3),
    ("iso_8859-3:1988", Encoding::Iso8859_3),
    ("l3", Encoding::Iso8859_3),
    ("latin3", Encoding::Iso8859_3),
    // ---- ISO-8859-4 ----------------------------------------------------
    ("csisolatin4", Encoding::Iso8859_4),
    ("iso-8859-4", Encoding::Iso8859_4),
    ("iso-ir-110", Encoding::Iso8859_4),
    ("iso8859-4", Encoding::Iso8859_4),
    ("iso88594", Encoding::Iso8859_4),
    ("iso_8859-4", Encoding::Iso8859_4),
    ("iso_8859-4:1988", Encoding::Iso8859_4),
    ("l4", Encoding::Iso8859_4),
    ("latin4", Encoding::Iso8859_4),
    // ---- ISO-8859-5 ----------------------------------------------------
    ("csisolatincyrillic", Encoding::Iso8859_5),
    ("cyrillic", Encoding::Iso8859_5),
    ("iso-8859-5", Encoding::Iso8859_5),
    ("iso-ir-144", Encoding::Iso8859_5),
    ("iso8859-5", Encoding::Iso8859_5),
    ("iso88595", Encoding::Iso8859_5),
    ("iso_8859-5", Encoding::Iso8859_5),
    ("iso_8859-5:1988", Encoding::Iso8859_5),
    // ---- ISO-8859-6 ----------------------------------------------------
    ("arabic", Encoding::Iso8859_6),
    ("asmo-708", Encoding::Iso8859_6),
    ("csiso88596e", Encoding::Iso8859_6),
    ("csiso88596i", Encoding::Iso8859_6),
    ("csisolatinarabic", Encoding::Iso8859_6),
    ("ecma-114", Encoding::Iso8859_6),
    ("iso-8859-6", Encoding::Iso8859_6),
    ("iso-8859-6-e", Encoding::Iso8859_6),
    ("iso-8859-6-i", Encoding::Iso8859_6),
    ("iso-ir-127", Encoding::Iso8859_6),
    ("iso8859-6", Encoding::Iso8859_6),
    ("iso88596", Encoding::Iso8859_6),
    ("iso_8859-6", Encoding::Iso8859_6),
    ("iso_8859-6:1987", Encoding::Iso8859_6),
    // ---- ISO-8859-7 ----------------------------------------------------
    ("csisolatingreek", Encoding::Iso8859_7),
    ("ecma-118", Encoding::Iso8859_7),
    ("elot_928", Encoding::Iso8859_7),
    ("greek", Encoding::Iso8859_7),
    ("greek8", Encoding::Iso8859_7),
    ("iso-8859-7", Encoding::Iso8859_7),
    ("iso-ir-126", Encoding::Iso8859_7),
    ("iso8859-7", Encoding::Iso8859_7),
    ("iso88597", Encoding::Iso8859_7),
    ("iso_8859-7", Encoding::Iso8859_7),
    ("iso_8859-7:1987", Encoding::Iso8859_7),
    ("sun_eu_greek", Encoding::Iso8859_7),
    // ---- ISO-8859-8 ----------------------------------------------------
    ("csiso88598e", Encoding::Iso8859_8),
    ("csisolatinhebrew", Encoding::Iso8859_8),
    ("hebrew", Encoding::Iso8859_8),
    ("iso-8859-8", Encoding::Iso8859_8),
    ("iso-8859-8-e", Encoding::Iso8859_8),
    ("iso-ir-138", Encoding::Iso8859_8),
    ("iso8859-8", Encoding::Iso8859_8),
    ("iso88598", Encoding::Iso8859_8),
    ("iso_8859-8", Encoding::Iso8859_8),
    ("iso_8859-8:1988", Encoding::Iso8859_8),
    ("visual", Encoding::Iso8859_8),
    // ---- ISO-8859-9 ----------------------------------------------------
    ("csisolatin5", Encoding::Iso8859_9),
    ("iso-8859-9", Encoding::Iso8859_9),
    ("iso-ir-148", Encoding::Iso8859_9),
    ("iso8859-9", Encoding::Iso8859_9),
    ("iso88599", Encoding::Iso8859_9),
    ("iso_8859-9", Encoding::Iso8859_9),
    ("iso_8859-9:1989", Encoding::Iso8859_9),
    ("l5", Encoding::Iso8859_9),
    ("latin5", Encoding::Iso8859_9),
    // ---- ISO-8859-10 ---------------------------------------------------
    ("csisolatin6", Encoding::Iso8859_10),
    ("iso-8859-10", Encoding::Iso8859_10),
    ("iso-ir-157", Encoding::Iso8859_10),
    ("iso8859-10", Encoding::Iso8859_10),
    ("iso885910", Encoding::Iso8859_10),
    ("l6", Encoding::Iso8859_10),
    ("latin6", Encoding::Iso8859_10),
    // ---- ISO-8859-11 ---------------------------------------------------
    ("iso-8859-11", Encoding::Iso8859_11),
    ("iso8859-11", Encoding::Iso8859_11),
    ("iso885911", Encoding::Iso8859_11),
    // ---- ISO-8859-13 ---------------------------------------------------
    ("iso-8859-13", Encoding::Iso8859_13),
    ("iso8859-13", Encoding::Iso8859_13),
    ("iso885913", Encoding::Iso8859_13),
    ("iso-8859-14", Encoding::Iso8859_14),
    ("iso8859-14", Encoding::Iso8859_14),
    ("iso885914", Encoding::Iso8859_14),
    // ---- ISO-8859-15 ---------------------------------------------------
    ("csisolatin9", Encoding::Iso8859_15),
    ("iso-8859-15", Encoding::Iso8859_15),
    ("iso8859-15", Encoding::Iso8859_15),
    ("iso885915", Encoding::Iso8859_15),
    ("iso_8859-15", Encoding::Iso8859_15),
    ("l9", Encoding::Iso8859_15),
    // ---- ISO-8859-16 ---------------------------------------------------
    ("iso-8859-16", Encoding::Iso8859_16),
    // ---- KOI8-R ----------------------------------------------------------
    ("cskoi8r", Encoding::Koi8R),
    ("koi", Encoding::Koi8R),
    ("koi8", Encoding::Koi8R),
    ("koi8-r", Encoding::Koi8R),
    ("koi8_r", Encoding::Koi8R),
    ("koi8-u", Encoding::Koi8U),
    ("koi8u", Encoding::Koi8U),
    ("koi8_u", Encoding::Koi8U),
    // ---- windows-125x ----------------------------------------------------
    ("cp1250", Encoding::Windows1250),
    ("windows-1250", Encoding::Windows1250),
    ("x-cp1250", Encoding::Windows1250),
    ("cp1251", Encoding::Windows1251),
    ("windows-1251", Encoding::Windows1251),
    ("x-cp1251", Encoding::Windows1251),
    ("cp1252", Encoding::Windows1252),
    ("windows-1252", Encoding::Windows1252),
    ("x-cp1252", Encoding::Windows1252),
    ("cp1253", Encoding::Windows1253),
    ("windows-1253", Encoding::Windows1253),
    ("x-cp1253", Encoding::Windows1253),
    ("cp1255", Encoding::Windows1255),
    ("windows-1255", Encoding::Windows1255),
    ("x-cp1255", Encoding::Windows1255),
    ("cp1256", Encoding::Windows1256),
    ("windows-1256", Encoding::Windows1256),
    ("x-cp1256", Encoding::Windows1256),
    ("cp1257", Encoding::Windows1257),
    ("windows-1257", Encoding::Windows1257),
    ("x-cp1257", Encoding::Windows1257),
    ("cp1258", Encoding::Windows1258),
    ("windows-1258", Encoding::Windows1258),
    ("x-cp1258", Encoding::Windows1258),
    // ---- IBM code pages --------------------------------------------------
    ("852", Encoding::Ibm852),
    ("cp852", Encoding::Ibm852),
    ("ibm852", Encoding::Ibm852),
    ("855", Encoding::Ibm855),
    ("cp855", Encoding::Ibm855),
    ("ibm855", Encoding::Ibm855),
    ("862", Encoding::Ibm862),
    ("cp862", Encoding::Ibm862),
    ("ibm862", Encoding::Ibm862),
    ("865", Encoding::Ibm865),
    ("cp865", Encoding::Ibm865),
    ("ibm865", Encoding::Ibm865),
    ("866", Encoding::Ibm866),
    ("cp866", Encoding::Ibm866),
    ("csibm866", Encoding::Ibm866),
    ("ibm866", Encoding::Ibm866),
    // ---- CP737 ------------------------------------------------------------
    ("737", Encoding::Cp737),
    ("cp737", Encoding::Cp737),
    // ---- Mac charsets ------------------------------------------------------
    ("mac-centraleurope", Encoding::MacCentraleurope),
    ("mac-cyrillic", Encoding::MacCyrillic),
    ("x-mac-cyrillic", Encoding::MacCyrillic),
    ("x-mac-ukrainian", Encoding::MacCyrillic),
    ("csmacintosh", Encoding::Macintosh),
    ("mac", Encoding::Macintosh),
    ("mac-roman", Encoding::Macintosh),
    ("macintosh", Encoding::Macintosh),
    ("macroman", Encoding::Macintosh),
    ("x-mac-roman", Encoding::Macintosh),
    // ---- TIS-620 / VISCII -------------------------------------------------
    ("tis-620", Encoding::Tis620),
    ("cp874", Encoding::Windows874),
    ("dos-874", Encoding::Windows874),
    ("ibm874", Encoding::Windows874),
    ("windows-874", Encoding::Windows874),
    ("viscii", Encoding::Viscii),
    ("viscii1.1-1", Encoding::Viscii),
    // ---- Georgian ------------------------------------------------------------
    ("georgian-academy", Encoding::GeorgianAcademy),
    ("georgian-ps", Encoding::GeorgianPs),
];

/// Strips ASCII whitespace (TAB, LF, FF, CR, SPACE) from both ends —
/// the WHATWG *get an encoding* trim set.
fn trim_ascii_whitespace(mut bytes: &[u8]) -> &[u8] {
    const WS: [u8; 5] = *b"\t\n\x0c\r ";
    while let Some((&first, rest)) = bytes.split_first() {
        if WS.contains(&first) {
            bytes = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = bytes.split_last() {
        if WS.contains(&last) {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    // The std prelude items these unit tests name (the library itself
    // is `no_std` without the `std` feature; the test profile links
    // `std` back in for exactly these paths).
    use std::{string::String, string::ToString, vec::Vec};

    #[test]
    fn table_covers_every_variant() {
        // Declaration order == table order == `ALL` order; each
        // variant's index selects its own row.
        assert_eq!(ALL.len(), 54);
        assert_eq!(ENCODINGS.len(), 54);
        for (i, e) in ALL.iter().enumerate() {
            assert_eq!(*e as usize, i, "variant {e:?} is out of table order");
            assert_eq!(e.info().name, ENCODINGS[i].name);
        }
    }

    #[test]
    fn ids_are_table_indices_and_round_trip() {
        // The ABI v2 identifier space: id == declaration index, and
        // from_id inverts it exactly, with nothing past the end.
        for (i, e) in ALL.iter().enumerate() {
            assert_eq!(e.id(), i as u32);
            assert_eq!(Encoding::from_id(i as u32), Some(*e));
        }
        assert_eq!(Encoding::from_id(ALL.len() as u32), None);
        assert_eq!(Encoding::from_id(u32::MAX), None);
    }

    #[test]
    fn compat_names_are_unique_and_round_trip() {
        let mut names: Vec<&str> = ALL.iter().map(|e| e.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 54, "compat names must be unique");
        for e in ALL {
            assert_eq!(Encoding::from_name(e.name()), Some(*e));
        }
        assert_eq!(Encoding::from_name("no such encoding"), None);
    }

    #[test]
    fn families_add_up() {
        let mut counts = [
            (Family::Unicode, 0),
            (Family::Mbcs, 0),
            (Family::Sbcs, 0),
            (Family::Escape, 0),
        ];
        for e in ALL {
            let slot = counts
                .iter_mut()
                .find(|(f, _)| *f == e.family())
                .expect("family in count table");
            slot.1 += 1;
        }
        assert_eq!(counts[0], (Family::Unicode, 4));
        assert_eq!(counts[1], (Family::Mbcs, 7));
        assert_eq!(counts[2], (Family::Sbcs, 39));
        assert_eq!(counts[3], (Family::Escape, 4));
    }

    #[test]
    fn ascii_compatibility() {
        for e in ALL {
            assert_eq!(
                e.is_ascii_compatible(),
                !matches!(e, Encoding::Utf16 | Encoding::Utf32),
                "{e}"
            );
        }
    }

    #[test]
    fn labels_are_wellformed_and_unique() {
        let mut seen: Vec<&str> = Vec::new();
        for (label, _) in LABELS {
            assert!(!label.is_empty());
            assert!(label.is_ascii(), "{label} must be ASCII");
            assert!(
                !label.contains(|c: char| c.is_uppercase()),
                "{label} must be lower-case"
            );
            seen.push(label);
        }
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(seen.len(), before, "duplicate labels in the table");
    }

    #[test]
    fn label_round_trip_finds_its_owner() {
        for (label, enc) in LABELS {
            assert_eq!(
                Encoding::for_label(label.as_bytes()),
                Some(*enc),
                "label {label}"
            );
        }
    }

    #[test]
    fn every_compatibility_name_is_its_own_label() {
        // The lower-cased compat name of every value must resolve
        // back to that value: legacy strings keep working through
        // for_label.
        for e in ALL {
            let lower: String = e.name().to_ascii_lowercase();
            assert_eq!(
                Encoding::for_label(lower.as_bytes()),
                Some(*e),
                "{}",
                e.name()
            );
        }
    }

    #[test]
    fn for_label_normalizes_like_whatwg() {
        assert_eq!(Encoding::for_label(b"UTF-8"), Some(Encoding::Utf8));
        assert_eq!(Encoding::for_label(b" utf-8\t"), Some(Encoding::Utf8));
        assert_eq!(
            Encoding::for_label(b"\r\n utf-16 \x0c"),
            Some(Encoding::Utf16)
        );
        assert_eq!(Encoding::for_label(b"sJiS"), Some(Encoding::ShiftJis));
        assert_eq!(Encoding::for_label(b"Unicode11utf8"), Some(Encoding::Utf8));
        // Whitespace inside the label is NOT stripped (WHATWG does not).
        assert_eq!(Encoding::for_label(b"utf 8"), None);
        // Empty and whitespace-only labels resolve to nothing.
        assert_eq!(Encoding::for_label(b""), None);
        assert_eq!(Encoding::for_label(b"   "), None);
        // Unknown labels resolve to nothing.
        assert_eq!(Encoding::for_label(b"gibberish"), None);
        assert_eq!(Encoding::for_label(b"latin0"), None);
    }

    #[test]
    fn for_label_whatwg_samples() {
        // Straight from the WHATWG label list for the encodings we
        // share (encodings.json), including the easy-to-misremember
        // spellings.
        assert_eq!(Encoding::for_label(b"unicode20utf8"), Some(Encoding::Utf8));
        assert_eq!(Encoding::for_label(b"ms_kanji"), Some(Encoding::ShiftJis));
        assert_eq!(
            Encoding::for_label(b"windows-31j"),
            Some(Encoding::ShiftJis)
        );
        assert_eq!(
            Encoding::for_label(b"cseucpkdfmtjapanese"),
            Some(Encoding::EucJp)
        );
        assert_eq!(Encoding::for_label(b"x-x-big5"), Some(Encoding::Big5));
        assert_eq!(Encoding::for_label(b"ksc_5601"), Some(Encoding::Uhc));
        assert_eq!(Encoding::for_label(b"windows-949"), Some(Encoding::Uhc));
        assert_eq!(Encoding::for_label(b"koi8_r"), Some(Encoding::Koi8R));
        assert_eq!(Encoding::for_label(b"csibm866"), Some(Encoding::Ibm866));
        assert_eq!(
            Encoding::for_label(b"iso_8859-2:1987"),
            Some(Encoding::Iso8859_2)
        );
        assert_eq!(
            Encoding::for_label(b"iso-8859-6-i"),
            Some(Encoding::Iso8859_6)
        );
        assert_eq!(
            Encoding::for_label(b"sun_eu_greek"),
            Some(Encoding::Iso8859_7)
        );
        assert_eq!(Encoding::for_label(b"visual"), Some(Encoding::Iso8859_8));
        assert_eq!(
            Encoding::for_label(b"x-mac-ukrainian"),
            Some(Encoding::MacCyrillic)
        );
        assert_eq!(
            Encoding::for_label(b"x-cp1257"),
            Some(Encoding::Windows1257)
        );
    }

    #[test]
    fn for_label_documented_deviations_from_whatwg_folds() {
        // WHATWG would resolve each of these into a folded encoding;
        // this registry keeps the detector's finer-grained values.
        assert_eq!(Encoding::for_label(b"ascii"), Some(Encoding::Ascii));
        assert_eq!(Encoding::for_label(b"us-ascii"), Some(Encoding::Ascii));
        assert_eq!(
            Encoding::for_label(b"iso-8859-1"),
            Some(Encoding::Iso8859_1)
        );
        assert_eq!(Encoding::for_label(b"latin1"), Some(Encoding::Iso8859_1));
        assert_eq!(Encoding::for_label(b"utf-16"), Some(Encoding::Utf16));
        assert_eq!(Encoding::for_label(b"tis-620"), Some(Encoding::Tis620));
        assert_eq!(
            Encoding::for_label(b"iso-8859-11"),
            Some(Encoding::Iso8859_11)
        );
        assert_eq!(Encoding::for_label(b"hz-gb-2312"), Some(Encoding::HzGb2312));
        assert_eq!(
            Encoding::for_label(b"iso-2022-cn"),
            Some(Encoding::Iso2022Cn)
        );
        assert_eq!(
            Encoding::for_label(b"iso-2022-kr"),
            Some(Encoding::Iso2022Kr)
        );
        // Labels of encodings we deliberately do NOT claim:
        // the WHATWG GBK fold (our Gb18030 covers the repertoire but
        // keeps only unambiguous labels), windows-1254 (not a
        // reportable value), and the WHATWG ISO-8859-8-I (logical
        // Hebrew is reported as WINDOWS-1255, which is not the same
        // encoding). The Phase-4 additions (macintosh, koi8-u,
        // windows-874, iso-8859-14) ARE claimed since 0.5.0.
        assert_eq!(Encoding::for_label(b"gbk"), None);
        assert_eq!(Encoding::for_label(b"gb2312"), None);
        assert_eq!(Encoding::for_label(b"windows-1254"), None);
        assert_eq!(Encoding::for_label(b"iso-8859-8-i"), None);
        assert_eq!(Encoding::for_label(b"logical"), None);
        assert_eq!(Encoding::for_label(b"replacement"), None);
        assert_eq!(Encoding::for_label(b"mac-roman"), Some(Encoding::Macintosh));
        assert_eq!(Encoding::for_label(b"macintosh"), Some(Encoding::Macintosh));
        assert_eq!(Encoding::for_label(b"koi8-u"), Some(Encoding::Koi8U));
        assert_eq!(
            Encoding::for_label(b"windows-874"),
            Some(Encoding::Windows874)
        );
        assert_eq!(
            Encoding::for_label(b"iso-8859-14"),
            Some(Encoding::Iso8859_14)
        );
    }

    #[test]
    fn from_name_is_case_sensitive_exact_match() {
        assert_eq!(Encoding::from_name("KOI8-R"), Some(Encoding::Koi8R));
        assert_eq!(Encoding::from_name("koi8-r"), None);
        assert_eq!(Encoding::from_name("Johab"), Some(Encoding::Johab));
        assert_eq!(Encoding::from_name("UHC"), Some(Encoding::Uhc));
        assert_eq!(
            Encoding::from_name("WINDOWS-1252"),
            Some(Encoding::Windows1252)
        );
    }

    #[test]
    fn display_is_the_compat_name() {
        assert_eq!(Encoding::Big5.to_string(), "BIG5");
        assert_eq!(Encoding::Utf8.to_string(), "UTF-8");
    }

    #[test]
    fn canonical_names_are_sane() {
        // Spot-check the WHATWG-preferred spellings.
        assert_eq!(Encoding::Utf8.canonical_name(), "UTF-8");
        assert_eq!(Encoding::Gb18030.canonical_name(), "gb18030");
        assert_eq!(Encoding::Big5.canonical_name(), "Big5");
        assert_eq!(Encoding::ShiftJis.canonical_name(), "Shift_JIS");
        assert_eq!(Encoding::Uhc.canonical_name(), "EUC-KR");
        assert_eq!(Encoding::Windows1252.canonical_name(), "windows-1252");
        assert_eq!(Encoding::Ibm866.canonical_name(), "IBM866");
        // Values outside the WHATWG registry keep their registry
        // spellings.
        assert_eq!(Encoding::EucTw.canonical_name(), "EUC-TW");
        assert_eq!(Encoding::Tis620.canonical_name(), "TIS-620");
        assert_eq!(Encoding::GeorgianPs.canonical_name(), "GEORGIAN-PS");
    }
}
