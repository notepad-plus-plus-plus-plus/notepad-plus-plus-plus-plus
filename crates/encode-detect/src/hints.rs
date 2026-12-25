//! Hints and policy: prior-informed detection for Modern mode.
//!
//! Compat mode answers reproduce the reference bit-for-bit and take no
//! hints — the compatibility contract. [`Detector::modern_with_hints`](crate::Detector::modern_with_hints)
//! arms the Modern stages with the caller's knowledge of the content:
//!
//! * **language weights** — today's machinery, reused: candidates of a
//!   language are re-ranked by a confidence multiplier
//!   ([`weigh_language`](Hints::weigh_language));
//! * **region priors** — a [`Region`] classification boosts the
//!   languages and encodings typical for that region with mild,
//!   first-party profile multipliers; [`tld`](Hints::tld) maps a
//!   two-letter ccTLD to a region through EncodeDetect's own TLD
//!   table;
//! * **allow / deny encoding sets** — the encoding filter the
//!   reference detector keeps internal and unreachable: denied
//!   encodings never run (their probers are skipped at construction),
//!   which also makes a filtered single-byte scan cheaper;
//! * **UTF-8 policy** — forbid the UTF-8 answer for legacy-content
//!   sniffing (chardetng parity: valid UTF-8 then falls through to
//!   the legacy statistical ranking);
//! * **ISO-2022-JP policy** — the email (allow) vs Web (deny)
//!   posture for the one escape encoding that matters in mail.
//!
//! Hints affect the Modern-mode ranking only; the compat pipeline is
//! untouched. Region language weights and explicit language weights
//! share the reference-exact weighing machinery (they survive
//! [`reset`](crate::Detector::reset) and activate the weighed
//! ranking); the encoding priors are Modern-mode multipliers on the
//! statistical ranking, and the filter masks encodings out of the
//! prober set before any byte is scored.
//!
//! Deny semantics are honest to the byte evidence: an allowed set
//! cannot promote an encoding the statistical core rejected, and a
//! denied encoding never answers — not even from a BOM (a denied
//! UTF-8 BOM falls through to the legacy ranking, which is the point
//! of legacy-content sniffing).
//!
//! # Example
//!
//! ```
//! # use encode_detect::{Detector, Encoding, Hints, Region};
//! // Russian web form post, .ru host: the Cyrillic prior and the
//! // windows-1251 filter make the answer certain.
//! let mut hints = Hints::new();
//! hints.tld(b"ru");                  // -> Region::Cis prior
//! hints.deny(&[Encoding::Utf8]);     // legacy-content sniffing
//! let bytes: &[u8] = b"\xF0\xEE\xF1\xF1\xEA\xE8\xE9 \xF2\xE5\xEA\xF1\xF2"; // "Russian text" (KOI8-R/1251 bytes)
//! let mut d = Detector::modern_with_hints(&hints);
//! d.feed(bytes);
//! d.finish();
//! assert_eq!(d.best().unwrap().encoding, Encoding::Windows1251);
//! ```

use crate::encoding::{Encoding, N_ENCODINGS};
use alloc::{string::String, string::ToString, vec::Vec};

/// A geographic region classification used as a detection prior.
///
/// Regions are EncodeDetect's first-party taxonomy, sized to the
/// engine's actual model coverage (50 encodings, 38 languages):
/// each region names the languages and charsets typical for it, with
/// mild profile multipliers applied to the Modern-mode ranking.
/// The classification itself is ordinary geography; see the TLD
/// table's provenance note in `THIRD-PARTY-NOTICES.md`.
///
/// [`from_tld`](Region::from_tld) maps two-letter ccTLDs; anything
/// else (generic TLDs, unknown or non-ASCII input) yields `None`.
///
/// ```
/// # use encode_detect::Region;
/// assert_eq!(Region::from_tld(b"ru"), Some(Region::Cis));
/// assert_eq!(Region::from_tld(b"tw"), Some(Region::TraditionalChinese));
/// // Generic TLDs carry no region prior:
/// assert_eq!(Region::from_tld(b"com"), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    /// United States and Canada (English-dominant).
    NorthAmerica,
    /// Spanish and Portuguese America.
    LatinAmerica,
    /// The Latin-script Western European countries (including Iberia
    /// and Malta).
    WesternEurope,
    /// Denmark, Sweden, Norway, Finland, Iceland.
    Nordic,
    /// Lithuania, Latvia, Estonia.
    Baltic,
    /// Poland, Czechia, Slovakia, Hungary, Romania, Moldova.
    CentralEurope,
    /// The former Soviet Union republics where Cyrillic legacy
    /// encodings dominate (Russian, Ukrainian, Belarusian).
    Cis,
    /// The Balkan peninsula: Bulgarian/Macedonian/Serbian (Cyrillic)
    /// and Croatian/Slovenian (Latin).
    Balkans,
    /// Greece and Cyprus.
    Greece,
    /// Türkiye.
    Turkey,
    /// Israel (Hebrew).
    Israel,
    /// The Arabic-script countries (Mashriq and Maghreb).
    ArabWorld,
    /// Mainland China and Singapore (GB-family charsets).
    SimplifiedChinese,
    /// Taiwan, Hong Kong, Macau (Big5/EUC-TW).
    TraditionalChinese,
    /// Japan.
    Japan,
    /// Korea (both states).
    Korea,
    /// Vietnam.
    Vietnam,
    /// Thailand.
    Thailand,
    /// Georgia (the country, TLD `ge`).
    Georgia,
    /// India and the Hindi belt.
    India,
}

impl Region {
    /// A short display name.
    pub fn name(&self) -> &'static str {
        match self {
            Region::NorthAmerica => "North America",
            Region::LatinAmerica => "Latin America",
            Region::WesternEurope => "Western Europe",
            Region::Nordic => "Nordic",
            Region::Baltic => "Baltic",
            Region::CentralEurope => "Central Europe",
            Region::Cis => "CIS",
            Region::Balkans => "Balkans",
            Region::Greece => "Greece",
            Region::Turkey => "Turkey",
            Region::Israel => "Israel",
            Region::ArabWorld => "Arab world",
            Region::SimplifiedChinese => "Simplified Chinese",
            Region::TraditionalChinese => "Traditional Chinese",
            Region::Japan => "Japan",
            Region::Korea => "Korea",
            Region::Vietnam => "Vietnam",
            Region::Thailand => "Thailand",
            Region::Georgia => "Georgia",
            Region::India => "India",
        }
    }

    /// Maps a two-letter country-code TLD to a region.
    ///
    /// The mapping covers the ccTLDs whose regions the engine's
    /// models can inform; unknown, generic (`com`, `org`, …) and
    /// non-ASCII TLDs return `None` (no prior — honest silence, the
    /// detector then behaves like an unhinted Modern detector).
    /// Punycode IDN labels are not decoded.
    pub fn from_tld(tld: &[u8]) -> Option<Region> {
        if tld.len() != 2 || !tld.iter().all(u8::is_ascii_lowercase) {
            return None;
        }
        let key: [u8; 2] = [tld[0], tld[1]];
        TLD_REGIONS
            .binary_search_by(|(k, _)| k.cmp(&key))
            .ok()
            .map(|i| TLD_REGIONS[i].1)
    }

    /// The region's prior profile: language weights (reusing the
    /// reference-exact weighing machinery) and encoding multipliers
    /// (Modern-mode ranking adjustments).
    ///
    /// All multipliers are mild by design — a prior must tilt a close
    /// ranking, not manufacture confidence. Every profile value is
    /// EncodeDetect's own, recorded as first-party data in
    /// `THIRD-PARTY-NOTICES.md`.
    fn profile(&self) -> RegionProfile {
        match self {
            Region::NorthAmerica => RegionProfile {
                languages: &[("en", 1.05)],
                encodings: &[],
            },
            Region::LatinAmerica => RegionProfile {
                languages: &[("es", 1.06), ("pt", 1.04)],
                encodings: &[],
            },
            Region::WesternEurope => RegionProfile {
                languages: &[
                    ("fr", 1.05),
                    ("de", 1.05),
                    ("it", 1.04),
                    ("es", 1.04),
                    ("ca", 1.03),
                    ("pt", 1.03),
                    ("en", 1.03),
                    ("ga", 1.03),
                    ("mt", 1.03),
                ],
                encodings: &[],
            },
            Region::Nordic => RegionProfile {
                languages: &[("da", 1.06), ("sv", 1.06), ("no", 1.06), ("fi", 1.05)],
                encodings: &[],
            },
            Region::Baltic => RegionProfile {
                languages: &[("lt", 1.06), ("lv", 1.06), ("et", 1.04)],
                encodings: &[(Encoding::Iso8859_13, 1.04), (Encoding::Windows1257, 1.04)],
            },
            Region::CentralEurope => RegionProfile {
                languages: &[
                    ("pl", 1.06),
                    ("cs", 1.06),
                    ("sk", 1.05),
                    ("hu", 1.05),
                    ("ro", 1.04),
                    ("hr", 1.04),
                    ("sl", 1.04),
                ],
                encodings: &[
                    (Encoding::Windows1250, 1.04),
                    (Encoding::Iso8859_2, 1.03),
                    (Encoding::MacCentraleurope, 1.02),
                    (Encoding::Ibm852, 1.02),
                ],
            },
            Region::Cis => RegionProfile {
                languages: &[("ru", 1.08), ("uk", 1.06), ("be", 1.05)],
                encodings: &[
                    (Encoding::Windows1251, 1.05),
                    (Encoding::Koi8R, 1.03),
                    (Encoding::Iso8859_5, 1.02),
                    (Encoding::Ibm866, 1.02),
                    (Encoding::MacCyrillic, 1.02),
                ],
            },
            Region::Balkans => RegionProfile {
                languages: &[
                    ("bg", 1.06),
                    ("sr", 1.06),
                    ("mk", 1.05),
                    ("hr", 1.03),
                    ("sl", 1.03),
                ],
                encodings: &[
                    (Encoding::Windows1251, 1.04),
                    (Encoding::Iso8859_5, 1.03),
                    (Encoding::Iso8859_2, 1.02),
                ],
            },
            Region::Greece => RegionProfile {
                languages: &[("el", 1.10)],
                encodings: &[
                    (Encoding::Iso8859_7, 1.05),
                    (Encoding::Windows1253, 1.04),
                    (Encoding::Cp737, 1.02),
                ],
            },
            Region::Turkey => RegionProfile {
                languages: &[("tr", 1.10)],
                encodings: &[(Encoding::Iso8859_9, 1.04)],
            },
            Region::Israel => RegionProfile {
                languages: &[("he", 1.10)],
                encodings: &[
                    (Encoding::Windows1255, 1.06),
                    (Encoding::Iso8859_8, 1.03),
                    (Encoding::Ibm862, 1.02),
                ],
            },
            Region::ArabWorld => RegionProfile {
                languages: &[("ar", 1.10)],
                encodings: &[(Encoding::Windows1256, 1.05), (Encoding::Iso8859_6, 1.03)],
            },
            Region::SimplifiedChinese => RegionProfile {
                languages: &[("zh", 1.08)],
                encodings: &[(Encoding::Gb18030, 1.06)],
            },
            Region::TraditionalChinese => RegionProfile {
                languages: &[("zh", 1.08)],
                encodings: &[(Encoding::Big5, 1.06), (Encoding::EucTw, 1.03)],
            },
            Region::Japan => RegionProfile {
                languages: &[("ja", 1.10)],
                encodings: &[(Encoding::ShiftJis, 1.05), (Encoding::EucJp, 1.03)],
            },
            Region::Korea => RegionProfile {
                languages: &[("ko", 1.10)],
                encodings: &[(Encoding::Uhc, 1.05), (Encoding::Johab, 1.02)],
            },
            Region::Vietnam => RegionProfile {
                languages: &[("vi", 1.10)],
                encodings: &[(Encoding::Windows1258, 1.04), (Encoding::Viscii, 1.03)],
            },
            Region::Thailand => RegionProfile {
                languages: &[("th", 1.10)],
                encodings: &[(Encoding::Tis620, 1.04), (Encoding::Iso8859_11, 1.03)],
            },
            Region::Georgia => RegionProfile {
                languages: &[("ka", 1.10)],
                encodings: &[
                    (Encoding::GeorgianAcademy, 1.05),
                    (Encoding::GeorgianPs, 1.04),
                ],
            },
            Region::India => RegionProfile {
                languages: &[("hi", 1.08)],
                encodings: &[],
            },
        }
    }
}

/// One region's prior: language weights and encoding multipliers.
struct RegionProfile {
    languages: &'static [(&'static str, f32)],
    encodings: &'static [(Encoding, f32)],
}

/// Two-letter ccTLD → region, sorted by the TLD bytes for binary
/// search. Membership follows the public IANA ccTLD identifiers
/// (ISO 3166-1 alpha-2 country codes); the classification into
/// regions is EncodeDetect's own (see the module documentation and
/// `THIRD-PARTY-NOTICES.md`).
static TLD_REGIONS: &[([u8; 2], Region)] = &[
    (*b"ae", Region::ArabWorld),
    (*b"al", Region::Balkans),
    (*b"am", Region::Cis),
    (*b"ar", Region::LatinAmerica),
    (*b"at", Region::WesternEurope),
    (*b"az", Region::Cis),
    (*b"ba", Region::Balkans),
    (*b"be", Region::WesternEurope),
    (*b"bg", Region::Balkans),
    (*b"bh", Region::ArabWorld),
    (*b"bo", Region::LatinAmerica),
    (*b"br", Region::LatinAmerica),
    (*b"by", Region::Cis),
    (*b"ca", Region::NorthAmerica),
    (*b"ch", Region::WesternEurope),
    (*b"cl", Region::LatinAmerica),
    (*b"cn", Region::SimplifiedChinese),
    (*b"co", Region::LatinAmerica),
    (*b"cr", Region::LatinAmerica),
    (*b"cu", Region::LatinAmerica),
    (*b"cy", Region::Greece),
    (*b"cz", Region::CentralEurope),
    (*b"de", Region::WesternEurope),
    (*b"dk", Region::Nordic),
    (*b"do", Region::LatinAmerica),
    (*b"dz", Region::ArabWorld),
    (*b"ec", Region::LatinAmerica),
    (*b"ee", Region::Baltic),
    (*b"eg", Region::ArabWorld),
    (*b"es", Region::WesternEurope),
    (*b"fi", Region::Nordic),
    (*b"fr", Region::WesternEurope),
    (*b"gb", Region::WesternEurope),
    (*b"ge", Region::Georgia),
    (*b"gr", Region::Greece),
    (*b"gt", Region::LatinAmerica),
    (*b"hk", Region::TraditionalChinese),
    (*b"hn", Region::LatinAmerica),
    (*b"hr", Region::Balkans),
    (*b"hu", Region::CentralEurope),
    (*b"ie", Region::WesternEurope),
    (*b"il", Region::Israel),
    (*b"in", Region::India),
    (*b"iq", Region::ArabWorld),
    (*b"is", Region::Nordic),
    (*b"it", Region::WesternEurope),
    (*b"jo", Region::ArabWorld),
    (*b"jp", Region::Japan),
    (*b"kg", Region::Cis),
    (*b"kp", Region::Korea),
    (*b"kr", Region::Korea),
    (*b"kw", Region::ArabWorld),
    (*b"kz", Region::Cis),
    (*b"lb", Region::ArabWorld),
    (*b"lt", Region::Baltic),
    (*b"lu", Region::WesternEurope),
    (*b"lv", Region::Baltic),
    (*b"ly", Region::ArabWorld),
    (*b"ma", Region::ArabWorld),
    (*b"md", Region::CentralEurope),
    (*b"me", Region::Balkans),
    (*b"mk", Region::Balkans),
    (*b"mo", Region::TraditionalChinese),
    (*b"mt", Region::WesternEurope),
    (*b"mx", Region::LatinAmerica),
    (*b"ni", Region::LatinAmerica),
    (*b"nl", Region::WesternEurope),
    (*b"no", Region::Nordic),
    (*b"om", Region::ArabWorld),
    (*b"pa", Region::LatinAmerica),
    (*b"pe", Region::LatinAmerica),
    (*b"pl", Region::CentralEurope),
    (*b"pr", Region::LatinAmerica),
    (*b"ps", Region::ArabWorld),
    (*b"pt", Region::WesternEurope),
    (*b"py", Region::LatinAmerica),
    (*b"qa", Region::ArabWorld),
    (*b"ro", Region::CentralEurope),
    (*b"rs", Region::Balkans),
    (*b"ru", Region::Cis),
    (*b"sa", Region::ArabWorld),
    (*b"sd", Region::ArabWorld),
    (*b"se", Region::Nordic),
    (*b"sg", Region::SimplifiedChinese),
    (*b"si", Region::Balkans),
    (*b"sk", Region::CentralEurope),
    (*b"sv", Region::LatinAmerica),
    (*b"sy", Region::ArabWorld),
    (*b"th", Region::Thailand),
    (*b"tj", Region::Cis),
    (*b"tm", Region::Cis),
    (*b"tn", Region::ArabWorld),
    (*b"tr", Region::Turkey),
    (*b"tw", Region::TraditionalChinese),
    (*b"ua", Region::Cis),
    (*b"uk", Region::WesternEurope),
    (*b"us", Region::NorthAmerica),
    (*b"uy", Region::LatinAmerica),
    (*b"uz", Region::Cis),
    (*b"ve", Region::LatinAmerica),
    (*b"vn", Region::Vietnam),
    (*b"ye", Region::ArabWorld),
];

/// Whether UTF-8 may be the answer.
///
/// `Deny` is the legacy-content sniffing posture (chardetng's
/// `Utf8Detection::Deny`): valid UTF-8 input then falls through to
/// the legacy statistical ranking instead of answering UTF-8 — the
/// right call when the caller knows the bytes are legacy-encoded and
/// the UTF-8 validation would short-circuit the hunt.
///
/// Deny suppresses every UTF-8 answer: the validation stage, the
/// statistical UTF-8 probers and the UTF-8 BOM shortcut alike. ASCII
/// (pure 7-bit input) stays allowed — ASCII is a subset of every
/// legacy charset, not evidence of UTF-8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Utf8Policy {
    /// UTF-8 may answer (default).
    #[default]
    Allow,
    /// Forbid the UTF-8 answer; sniff legacy charsets instead.
    Deny,
}

/// Whether the ISO-2022-JP escape machine may run.
///
/// The email vs Web posture: ISO-2022-JP appears in Japanese mail but
/// essentially never in Web content, so a Web-oriented caller denies
/// it (chardetng parity: its ISO-2022-JP opt-in, inverted to a deny
/// here because EncodeDetect's compat default runs all four escape
/// encodings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Iso2022JpPolicy {
    /// The ISO-2022-JP machine runs (default; compat parity).
    #[default]
    Allow,
    /// The ISO-2022-JP machine never runs.
    Deny,
}

/// Caller knowledge applied to a Modern-mode detection.
///
/// Build one with the setter chain, then hand it to
/// [`Detector::modern_with_hints`](crate::Detector::modern_with_hints):
///
/// ```
/// # use encode_detect::{Encoding, Hints, Region};
/// let mut hints = Hints::new();
/// hints.weigh_language("ru", 0.1)
///     .set_region(Region::Cis)
///     .tld(b"ru")
///     .deny(&[Encoding::Utf8]);
/// assert_eq!(hints.region(), Some(Region::Cis));
/// ```
///
/// Compat mode takes no hints; its only tuning remains the
/// reference-exact `weigh_language` / `set_default_weight` on the
/// detector itself.
#[derive(Debug, Clone, Default)]
pub struct Hints {
    pub(crate) language_weights: Vec<(String, f32)>,
    region: Option<Region>,
    allow: Option<Vec<Encoding>>,
    deny: Vec<Encoding>,
    utf8: Utf8Policy,
    iso2022_jp: Iso2022JpPolicy,
}

impl Hints {
    /// No hints: every encoding allowed, no weights, no region.
    pub fn new() -> Self {
        Hints::default()
    }

    /// Weighs a language: candidates in that language get their
    /// confidence multiplied by `weight` for ranking — the same
    /// reference-exact machinery as
    /// [`Detector::weigh_language`](crate::Detector::weigh_language),
    /// including the survives-reset semantics. Applied *after* any
    /// region profile weights, so an explicit call overrides the
    /// prior for that language.
    pub fn weigh_language(&mut self, language: &str, weight: f32) -> &mut Self {
        self.language_weights.push((language.to_string(), weight));
        self
    }

    /// Sets the region prior (see [`Region`]). A region's language
    /// and encoding profile multipliers then apply to the
    /// Modern-mode ranking; they are mild by design.
    pub fn set_region(&mut self, region: Region) -> &mut Self {
        self.region = Some(region);
        self
    }

    /// Clears a previously set region prior.
    pub fn clear_region(&mut self) -> &mut Self {
        self.region = None;
        self
    }

    /// The region prior in effect, if any.
    pub fn region(&self) -> Option<Region> {
        self.region
    }

    /// Convenience: classifies a two-letter TLD via
    /// [`Region::from_tld`] and sets the region prior when the TLD is
    /// known. Unknown, generic or non-ASCII TLDs leave the current
    /// region unchanged (use [`clear_region`](Self::clear_region) to
    /// remove it deliberately).
    pub fn tld(&mut self, tld: &[u8]) -> &mut Self {
        if let Some(region) = Region::from_tld(tld) {
            self.region = Some(region);
        }
        self
    }

    /// Restricts detection to the listed encodings: every other
    /// encoding's probers never run and never answer. An allow list
    /// cannot promote an encoding the statistical core rejects — it
    /// only removes the competition.
    pub fn allow(&mut self, encodings: &[Encoding]) -> &mut Self {
        self.allow = Some(encodings.to_vec());
        self
    }

    /// Denies the listed encodings: their probers never run and they
    /// never answer (not even via a BOM). Applied on top of any
    /// allow list.
    ///
    /// Denying [`Encoding::Utf8`] is the
    /// [`Utf8Policy::Deny`](Utf8Policy::Deny) posture; denying
    /// [`Encoding::Iso2022Jp`] is the
    /// [`Iso2022JpPolicy::Deny`](Iso2022JpPolicy::Deny) posture — the
    /// dedicated setters below are the same thing, spelled for the
    /// intent.
    pub fn deny(&mut self, encodings: &[Encoding]) -> &mut Self {
        self.deny.extend_from_slice(encodings);
        self
    }

    /// The UTF-8 policy (default [`Utf8Policy::Allow`](Utf8Policy::Allow)).
    pub fn utf8_policy(&mut self, policy: Utf8Policy) -> &mut Self {
        self.utf8 = policy;
        self
    }

    /// The ISO-2022-JP policy (default
    /// [`Iso2022JpPolicy::Allow`](Iso2022JpPolicy::Allow)).
    pub fn iso_2022_jp(&mut self, policy: Iso2022JpPolicy) -> &mut Self {
        self.iso2022_jp = policy;
        self
    }

    /// Resolves the hints into the engine's filter mask and prior
    /// tables. Internal.
    pub(crate) fn resolve(&self) -> ResolvedHints {
        // Base mask: all encodings allowed.
        let mut mask = [true; N_ENCODINGS];

        // Allow list: everything else off.
        if let Some(allowed) = &self.allow {
            if allowed.is_empty() {
                // An empty allow list denies everything; the honest
                // detector then reports nothing (documented).
                mask = [false; N_ENCODINGS];
            } else {
                mask = [false; N_ENCODINGS];
                for e in allowed {
                    mask[*e as usize] = true;
                }
            }
        }

        // Deny list and the two policies subtract.
        for e in &self.deny {
            mask[*e as usize] = false;
        }
        if self.utf8 == Utf8Policy::Deny {
            mask[Encoding::Utf8 as usize] = false;
        }
        if self.iso2022_jp == Iso2022JpPolicy::Deny {
            mask[Encoding::Iso2022Jp as usize] = false;
        }

        let (region_languages, encoding_weights) = match self.region {
            Some(r) => {
                let p = r.profile();
                (p.languages, p.encodings)
            }
            None => (
                &[][..] as &[(&'static str, f32)],
                &[][..] as &[(Encoding, f32)],
            ),
        };

        ResolvedHints {
            mask,
            region_language_weights: region_languages,
            region_encoding_weights: encoding_weights,
        }
    }
}

/// The engine-facing form of [`Hints`]: the prober filter mask, the
/// region's language weights (applied through the detector's
/// reference-exact weighing machinery) and the region's encoding
/// multipliers (Modern-ranking adjustments).
pub(crate) struct ResolvedHints {
    pub mask: [bool; N_ENCODINGS],
    pub region_language_weights: &'static [(&'static str, f32)],
    pub region_encoding_weights: &'static [(Encoding, f32)],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tld_table_is_sorted_and_duplicate_free() {
        // `from_tld` binary-searches the table; it must be sorted by
        // the TLD bytes with no duplicates.
        for w in TLD_REGIONS.windows(2) {
            assert!(w[0].0 < w[1].0, "table not sorted at {:?}", w[0].0);
        }
    }

    #[test]
    fn tld_membership_and_absences() {
        assert_eq!(Region::from_tld(b"ru"), Some(Region::Cis));
        assert_eq!(Region::from_tld(b"ua"), Some(Region::Cis));
        assert_eq!(Region::from_tld(b"tw"), Some(Region::TraditionalChinese));
        assert_eq!(Region::from_tld(b"cn"), Some(Region::SimplifiedChinese));
        assert_eq!(Region::from_tld(b"jp"), Some(Region::Japan));
        assert_eq!(Region::from_tld(b"ge"), Some(Region::Georgia));
        assert_eq!(Region::from_tld(b"in"), Some(Region::India));
        // Generic and unknown TLDs carry no prior.
        for tld in ["com", "org", "net", "io", "xx", "zz"] {
            assert_eq!(Region::from_tld(tld.as_bytes()), None, "{tld}");
        }
        // Non-ASCII / wrong-length input is not a TLD.
        assert_eq!(Region::from_tld(b"RU"), None); // uppercase
        assert_eq!(Region::from_tld(b"ru "), None);
        assert_eq!(Region::from_tld("рф".as_bytes()), None);
        assert_eq!(Region::from_tld(b"r"), None);
        assert_eq!(Region::from_tld(b"rus"), None);
    }

    #[test]
    fn every_profile_language_is_a_model_language_and_encodings_registered() {
        // The profile languages feed the weighing machinery, which
        // matches the language codes the engine's models report;
        // every referenced encoding must exist in the registry.
        for region in ALL_REGIONS {
            let p = region.profile();
            assert!(
                !p.languages.is_empty() || !p.encodings.is_empty(),
                "region {region:?} has an empty profile"
            );
            for (lang, w) in p.languages {
                assert!(
                    MODEL_LANGUAGES.contains(lang),
                    "region {region:?}: language {lang} has no engine model"
                );
                assert!((1.0..1.11).contains(w), "weight {w} not a mild boost");
            }
            for (e, w) in p.encodings {
                assert!((1.0..1.07).contains(w), "weight {w} not a mild boost");
                // The typed variant exists by construction; its name
                // must resolve (registry integrity).
                assert!(crate::Encoding::from_name(e.name()).is_some());
            }
        }
    }

    #[test]
    fn resolve_mask_default_allows_everything() {
        let h = Hints::new();
        assert!(h.resolve().mask.iter().all(|a| *a));
    }

    #[test]
    fn resolve_mask_allow_deny_and_policies() {
        let mut h = Hints::new();
        h.allow(&[Encoding::Windows1251, Encoding::Koi8R]);
        h.deny(&[Encoding::Koi8R]);
        h.utf8_policy(Utf8Policy::Deny);
        h.iso_2022_jp(Iso2022JpPolicy::Deny);
        let m = h.resolve().mask;
        assert!(m[Encoding::Windows1251 as usize]);
        // denied on top of allowed:
        assert!(!m[Encoding::Koi8R as usize]);
        // policy denials:
        assert!(!m[Encoding::Utf8 as usize]);
        assert!(!m[Encoding::Iso2022Jp as usize]);
        // untouched slots stay off (allow list):
        assert!(!m[Encoding::Iso8859_1 as usize]);
        // ASCII survives a UTF-8 deny (documented semantics):
        let mut h2 = Hints::new();
        h2.utf8_policy(Utf8Policy::Deny);
        let m2 = h2.resolve().mask;
        assert!(!m2[Encoding::Utf8 as usize]);
        assert!(m2[Encoding::Ascii as usize]);
    }

    #[test]
    fn empty_allow_list_denies_everything() {
        let mut h = Hints::new();
        h.allow(&[]);
        assert!(h.resolve().mask.iter().all(|a| !*a));
    }

    /// Every region, for exhaustive profile checks.
    const ALL_REGIONS: [Region; 20] = [
        Region::NorthAmerica,
        Region::LatinAmerica,
        Region::WesternEurope,
        Region::Nordic,
        Region::Baltic,
        Region::CentralEurope,
        Region::Cis,
        Region::Balkans,
        Region::Greece,
        Region::Turkey,
        Region::Israel,
        Region::ArabWorld,
        Region::SimplifiedChinese,
        Region::TraditionalChinese,
        Region::Japan,
        Region::Korea,
        Region::Vietnam,
        Region::Thailand,
        Region::Georgia,
        Region::India,
    ];

    /// The language codes the engine's models can report (SBCS model
    /// languages plus the CJK set); profile weights are only allowed
    /// to reference these.
    pub(crate) const MODEL_LANGUAGES: &[&str] = &[
        "ar", "be", "bg", "ca", "cs", "da", "de", "el", "en", "eo", "es", "et", "fi", "fr", "ga",
        "he", "hi", "hr", "hu", "it", "ja", "ka", "ko", "lt", "lv", "mk", "mt", "no", "pl", "pt",
        "ro", "ru", "sk", "sl", "sr", "sv", "th", "tr", "uk", "vi", "zh",
    ];
}
