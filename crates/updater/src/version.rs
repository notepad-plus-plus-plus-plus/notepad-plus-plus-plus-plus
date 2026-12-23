//! Semantic versions, update channels, and the build's version identity.
//!
//! The parser follows Semantic Versioning 2.0.0, including the
//! pre-release precedence rules of §11.4: numeric identifiers compare
//! numerically, alphanumeric identifiers compare in ASCII order, numeric
//! identifiers sort below alphanumeric ones, and a longer identifier list
//! wins when every shared identifier is equal. Build metadata parses but
//! never affects precedence.
//!
//! Hand-rolling this was deliberate: the update system needs the custom
//! channel and build-kind semantics on top of the comparison anyway, the
//! grammar is small and fully specified, and a dedicated crate would add
//! a dependency for no behavioural gain. The official specification
//! examples anchor the tests.

use std::cmp::Ordering;
use std::fmt;

/// A semantic version: `MAJOR.MINOR.PATCH` with optional pre-release
/// identifiers and ignored build metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    /// The major version, incremented for incompatible changes.
    pub major: u64,
    /// The minor version, incremented for backwards-compatible features.
    pub minor: u64,
    /// The patch version, incremented for backwards-compatible fixes.
    pub patch: u64,
    /// Dot-separated pre-release identifiers, empty for a release.
    pub pre_release: Vec<PreIdentifier>,
}

/// One pre-release identifier: numeric identifiers compare numerically,
/// everything else compares in ASCII order below numeric ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreIdentifier {
    /// An identifier made only of digits, without leading zeros.
    Numeric(u64),
    /// Any other identifier.
    Alpha(String),
}

/// The update channel a check considers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Channel {
    /// Only stable releases (no pre-release identifiers).
    #[default]
    Stable,
    /// Stable releases plus pre-releases.
    Beta,
}

/// What kind of build is running, stamped at compile time by CI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuildKind {
    /// Built by the release pipeline from a release commit.
    Official,
    /// Built locally or outside the release pipeline; never treated as
    /// an officially released version.
    Development,
}

/// The running build's identity: its version and kind.
///
/// The single authoritative version source is the workspace manifest,
/// read through `CARGO_PKG_VERSION` of this crate, which inherits the
/// workspace version like every crate in the workspace. The release
/// pipeline appends a pre-release suffix (for example `-dev.3`) through
/// `NOTEPAD_BUILD_PRERELEASE` when it stamps a development build, and
/// marks official artifacts with `NOTEPAD_OFFICIAL_BUILD=1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildIdentity {
    /// The full version, including any pre-release suffix.
    pub version: SemVer,
    /// Whether the release pipeline produced this build.
    pub kind: BuildKind,
}

impl SemVer {
    /// Parses a semantic version, rejecting anything the specification
    /// does not allow.
    pub fn parse(text: &str) -> Result<Self, VersionError> {
        let text = text.trim();
        let (core, pre_release) = match text.split_once('-') {
            Some((core, rest)) => (core, Some(rest)),
            None => (text, None),
        };
        let core = core.split_once('+').map_or(core, |(before, _meta)| before);
        let mut numbers = core.split('.');
        let major = parse_number(numbers.next(), "major")?;
        let minor = parse_number(numbers.next(), "minor")?;
        let patch = parse_number(numbers.next(), "patch")?;
        if numbers.next().is_some() {
            return Err(VersionError::Malformed);
        }
        let pre_release = pre_release.map_or(Ok(Vec::new()), parse_pre_release)?;
        Ok(SemVer {
            major,
            minor,
            patch,
            pre_release,
        })
    }

    /// Whether this is a stable release (no pre-release identifiers).
    pub fn is_release(&self) -> bool {
        self.pre_release.is_empty()
    }

    /// Whether this is a pre-release (at least one identifier).
    pub fn is_pre_release(&self) -> bool {
        !self.pre_release.is_empty()
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre_release.is_empty() {
            write!(f, "-")?;
            for (index, identifier) in self.pre_release.iter().enumerate() {
                if index > 0 {
                    write!(f, ".")?;
                }
                match identifier {
                    PreIdentifier::Numeric(number) => write!(f, "{number}")?,
                    PreIdentifier::Alpha(text) => write!(f, "{text}")?,
                }
            }
        }
        Ok(())
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        // Precedence per §11: compare major, minor, patch numerically,
        // then pre-release identifiers pairwise; a release outranks any
        // of its own pre-releases.
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| compare_pre_release(&self.pre_release, &other.pre_release))
    }
}

fn compare_pre_release(left: &[PreIdentifier], right: &[PreIdentifier]) -> Ordering {
    match (left.is_empty(), right.is_empty()) {
        (true, true) => return Ordering::Equal,
        // A version without a pre-release has higher precedence.
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (a, b) in left.iter().zip(right.iter()) {
        let order = match (a, b) {
            (PreIdentifier::Numeric(x), PreIdentifier::Numeric(y)) => x.cmp(y),
            (PreIdentifier::Numeric(_), PreIdentifier::Alpha(_)) => Ordering::Less,
            (PreIdentifier::Alpha(_), PreIdentifier::Numeric(_)) => Ordering::Greater,
            (PreIdentifier::Alpha(x), PreIdentifier::Alpha(y)) => x.cmp(y),
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    // All shared identifiers equal: the longer list wins.
    left.len().cmp(&right.len())
}

fn parse_number(part: Option<&str>, field: &'static str) -> Result<u64, VersionError> {
    let digits = part.ok_or(VersionError::MissingField(field))?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(VersionError::Malformed);
    }
    // Leading zeros are not allowed for the core numbers either.
    if digits.len() > 1 && digits.starts_with('0') {
        return Err(VersionError::Malformed);
    }
    digits.parse().map_err(|_| VersionError::Malformed)
}

fn parse_pre_release(text: &str) -> Result<Vec<PreIdentifier>, VersionError> {
    let mut identifiers = Vec::new();
    for part in text.split('.') {
        if part.is_empty() {
            return Err(VersionError::Malformed);
        }
        if !part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(VersionError::Malformed);
        }
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            // Numeric identifiers must not carry leading zeros.
            if part.len() > 1 && part.starts_with('0') {
                return Err(VersionError::Malformed);
            }
            identifiers.push(PreIdentifier::Numeric(
                part.parse().map_err(|_| VersionError::Malformed)?,
            ));
        } else {
            identifiers.push(PreIdentifier::Alpha(part.to_string()));
        }
    }
    Ok(identifiers)
}

impl Channel {
    /// Whether a candidate version is eligible on this channel for a
    /// given installed version: it must be strictly newer, and the
    /// stable channel additionally ignores pre-releases.
    pub fn accepts(&self, candidate: &SemVer, installed: &SemVer) -> bool {
        match self {
            Channel::Stable => candidate.is_release() && candidate > installed,
            Channel::Beta => candidate > installed,
        }
    }
}

impl BuildIdentity {
    /// The identity of this build, stamped at compile time.
    ///
    /// The release pipeline sets `NOTEPAD_BUILD_PRERELEASE` to a suffix
    /// like `-dev.3` for development builds whose base version has not
    /// been released yet, and marks official artifacts with
    /// `NOTEPAD_OFFICIAL_BUILD=1`; a local `cargo build` leaves both
    /// unset.
    pub fn current() -> Self {
        let base = env!("CARGO_PKG_VERSION");
        let suffix = option_env!("NOTEPAD_BUILD_PRERELEASE").unwrap_or("");
        let version = SemVer::parse(&format!("{base}{suffix}"))
            .unwrap_or_else(|error| panic!("invalid stamped version {base}{suffix}: {error:?}"));
        let kind = if option_env!("NOTEPAD_OFFICIAL_BUILD").unwrap_or("") == "1" {
            BuildKind::Official
        } else {
            BuildKind::Development
        };
        BuildIdentity { version, kind }
    }

    /// Whether scheduled (automatic) update checks are allowed for this
    /// build. A development build never checks on its own — it would
    /// race the developer's own work — but manual checks still work.
    pub fn allows_scheduled_checks(&self) -> bool {
        self.kind == BuildKind::Official
    }

    /// Whether this build should be described as released for the
    /// What's New presentation.
    pub fn is_released(&self) -> bool {
        self.kind == BuildKind::Official
    }
}

impl fmt::Display for BuildIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.version)
    }
}

/// Why a version string failed to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionError {
    /// A core number is missing.
    MissingField(&'static str),
    /// The text is not a semantic version at all.
    Malformed,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> SemVer {
        SemVer::parse(text).expect("valid version")
    }

    #[test]
    fn parses_core_versions() {
        let version = v("1.2.3");
        assert_eq!(
            version,
            SemVer {
                major: 1,
                minor: 2,
                patch: 3,
                pre_release: Vec::new()
            }
        );
        assert!(version.is_release());
    }

    #[test]
    fn parses_pre_release_identifiers() {
        let version = v("1.0.0-alpha.beta.1");
        assert_eq!(
            version.pre_release,
            vec![
                PreIdentifier::Alpha("alpha".to_string()),
                PreIdentifier::Alpha("beta".to_string()),
                PreIdentifier::Numeric(1),
            ]
        );
        assert!(version.is_pre_release());
    }

    #[test]
    fn round_trips_through_display() {
        for text in [
            "0.1.0",
            "1.2.3",
            "0.1.0-dev.9",
            "1.0.0-alpha.beta",
            "10.20.30-rc.11",
        ] {
            assert_eq!(v(text).to_string(), text);
        }
    }

    #[test]
    fn ignores_build_metadata_in_precedence() {
        assert_eq!(v("1.0.0+build.5"), v("1.0.0+build.999"));
    }

    /// The precedence chain from the SemVer 2.0.0 specification, §11.
    #[test]
    fn specification_precedence_chain() {
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for (index, text) in chain.iter().enumerate() {
            let earlier = v(text);
            assert_eq!(
                earlier.cmp(&earlier),
                Ordering::Equal,
                "{text} equals itself"
            );
            for later in chain.iter().skip(index + 1) {
                assert!(earlier < v(later), "{text} < {later}");
            }
        }
    }

    #[test]
    fn numeric_identifiers_compare_numerically() {
        assert!(v("0.1.0-dev.9") < v("0.1.0-dev.10"));
        assert!(v("0.1.0-dev.10") > v("0.1.0-dev.9"));
    }

    #[test]
    fn rejects_malformed_versions() {
        for text in [
            "",
            "1",
            "1.2",
            "1.2.x",
            "01.2.3",
            "1.2.3.4",
            "1.2.3-",
            "1.2.3-.",
            "1.2.3-01",
            "1.2.3-al pha",
            "v1.2.3",
            "1.2.3-α",
        ] {
            assert!(
                SemVer::parse(text).is_err(),
                "{text} must not parse as a semantic version"
            );
        }
    }

    #[test]
    fn stable_channel_only_accepts_newer_releases() {
        let installed = v("1.0.0");
        let stable = Channel::Stable;
        assert!(stable.accepts(&v("1.0.1"), &installed));
        assert!(stable.accepts(&v("1.1.0"), &installed));
        assert!(!stable.accepts(&v("1.0.0"), &installed), "same version");
        assert!(!stable.accepts(&v("0.9.0"), &installed), "downgrade");
        assert!(
            !stable.accepts(&v("1.1.0-beta.1"), &installed),
            "pre-release on stable"
        );
    }

    #[test]
    fn beta_channel_accepts_newer_pre_releases() {
        let installed = v("1.0.0");
        let beta = Channel::Beta;
        assert!(beta.accepts(&v("1.1.0-beta.1"), &installed));
        assert!(beta.accepts(&v("1.1.0"), &installed));
        assert!(!beta.accepts(&v("1.1.0-alpha"), &v("1.1.0-beta.1")));
        assert!(!beta.accepts(&v("1.0.0"), &installed));
    }

    /// Switching from Beta to Stable must not downgrade an installed
    /// beta: the stable channel simply finds nothing newer when the
    /// installed version is already ahead of every stable release.
    #[test]
    fn beta_to_stable_never_downgrades() {
        let installed = v("1.2.0-beta.1");
        assert!(!Channel::Stable.accepts(&v("1.1.0"), &installed));
        // Only a stable release strictly newer than the installed beta
        // counts.
        assert!(Channel::Stable.accepts(&v("1.2.0"), &installed));
        assert!(!Channel::Stable.accepts(&v("1.2.0-beta.2"), &installed));
    }

    #[test]
    fn dev_builds_sort_below_their_release() {
        assert!(v("0.1.0-dev.9") < v("0.1.0"));
        assert!(v("0.1.0-dev.9") < v("0.1.0-dev.10"));
    }

    #[test]
    fn current_build_identity_parses() {
        let identity = BuildIdentity::current();
        // This test build carries no stamps, so the identity is the
        // plain workspace version and a development build.
        assert_eq!(identity.kind, BuildKind::Development);
        assert_eq!(
            identity.version,
            SemVer::parse(env!("CARGO_PKG_VERSION")).expect("workspace version parses")
        );
        assert!(!identity.allows_scheduled_checks());
    }
}
