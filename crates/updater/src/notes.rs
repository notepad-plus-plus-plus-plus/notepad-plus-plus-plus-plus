//! Structured, independently signed release notes.
//!
//! Every release publishes `release-notes.json` beside its package,
//! with a detached Ed25519 signature in `release-notes.sig`. The
//! signature covers the exact bytes, and the notes are verified on
//! their own before anything treats them as trusted content — an
//! attacker who replaced both package and notes on the release would
//! still fail the signature.
//!
//! The schema tolerates missing optional fields and unknown category
//! names, so a newer or hand-edited notes file renders (with fallbacks)
//! instead of crashing the dialog. Note text is rendered as plain text
//! by the application; no markup inside notes is ever interpreted.

use serde::{Deserialize, Serialize};

use crate::version::SemVer;

/// The notes schema this build understands.
pub const SUPPORTED_SCHEMA: u32 = 1;

/// The parsed, validated release notes of one release.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReleaseNotes {
    /// The schema version, `1` today.
    pub schema: u32,
    /// The release's version.
    pub version: String,
    /// The publication date, `YYYY-MM-DD`.
    pub date: String,
    /// The display title, for example "Notepad 1.2.0".
    pub title: String,
    /// A one-paragraph summary.
    pub summary: String,
    /// The categorized entries.
    pub categories: Vec<NoteCategory>,
    /// Breaking changes that need user attention.
    pub breaking_changes: Vec<String>,
    /// Upgrade instructions.
    pub upgrade_notes: Vec<String>,
    /// The full release on GitHub.
    pub release_url: String,
}

/// One category of entries.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteCategory {
    /// The category identifier, for example `features` or `fixes`.
    pub name: String,
    /// The category's entries.
    pub entries: Vec<NoteEntry>,
}

/// One entry inside a category.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteEntry {
    /// The entry's headline.
    pub title: String,
    /// The entry's detail.
    pub description: String,
    /// An optional link.
    pub link: Option<String>,
}

impl Default for ReleaseNotes {
    fn default() -> Self {
        ReleaseNotes {
            schema: SUPPORTED_SCHEMA,
            version: String::new(),
            date: String::new(),
            title: String::new(),
            summary: String::new(),
            categories: Vec::new(),
            breaking_changes: Vec::new(),
            upgrade_notes: Vec::new(),
            release_url: String::new(),
        }
    }
}

/// The display order of the standard categories, with their stable
/// identifiers.
pub const CATEGORY_FEATURES: &str = "features";
pub const CATEGORY_IMPROVEMENTS: &str = "improvements";
pub const CATEGORY_PERFORMANCE: &str = "performance";
pub const CATEGORY_FIXES: &str = "fixes";
pub const CATEGORY_BREAKING: &str = "breaking";
pub const CATEGORY_UPGRADE: &str = "upgrade";

/// Every category identifier, in display order. Unknown identifiers
/// group into the trailing "Other" bucket instead of disappearing.
pub const CATEGORY_ORDER: &[&str] = &[
    CATEGORY_FEATURES,
    CATEGORY_IMPROVEMENTS,
    CATEGORY_PERFORMANCE,
    CATEGORY_FIXES,
    CATEGORY_BREAKING,
    CATEGORY_UPGRADE,
];

impl ReleaseNotes {
    /// Parses release notes, tolerating missing optional fields but
    /// rejecting a schema this build does not understand.
    pub fn parse(bytes: &[u8]) -> Result<Self, NotesError> {
        let notes: ReleaseNotes = serde_json::from_slice(bytes)
            .map_err(|error| NotesError::Malformed(error.to_string()))?;
        if notes.schema != SUPPORTED_SCHEMA {
            return Err(NotesError::UnsupportedSchema(notes.schema));
        }
        if SemVer::parse(&notes.version).is_err() {
            return Err(NotesError::Malformed(format!(
                "the version \"{}\" is not a semantic version",
                notes.version
            )));
        }
        Ok(notes)
    }

    /// The parsed version; parsing guarantees it is valid.
    pub fn parsed_version(&self) -> SemVer {
        SemVer::parse(&self.version).expect("validated version parses")
    }

    /// The notes' categories, unknown names folded into one trailing
    /// "other" group, in display order, with every empty group
    /// dropped.
    ///
    /// The dedicated `breaking_changes` and `upgrade_notes` fields are
    /// folded into their well-known groups, so one call yields every
    /// group the dialog displays.
    pub fn grouped(&self) -> Vec<(&'static str, Vec<NoteEntry>)> {
        let mut buckets: Vec<Vec<NoteEntry>> = CATEGORY_ORDER.iter().map(|_| Vec::new()).collect();
        let mut other: Vec<NoteEntry> = Vec::new();
        for category in &self.categories {
            let name = category.name.to_ascii_lowercase();
            match CATEGORY_ORDER
                .iter()
                .position(|known| *known == name.as_str())
            {
                Some(index) => buckets[index].extend(category.entries.iter().cloned()),
                None => other.extend(category.entries.iter().cloned()),
            }
        }
        // The dedicated fields feed their groups as title-only entries.
        let breaking_slot = CATEGORY_ORDER
            .iter()
            .position(|known| *known == CATEGORY_BREAKING)
            .expect("breaking identifier is listed");
        for change in &self.breaking_changes {
            buckets[breaking_slot].push(NoteEntry {
                title: change.clone(),
                description: String::new(),
                link: None,
            });
        }
        let upgrade_slot = CATEGORY_ORDER
            .iter()
            .position(|known| *known == CATEGORY_UPGRADE)
            .expect("upgrade identifier is listed");
        for note in &self.upgrade_notes {
            buckets[upgrade_slot].push(NoteEntry {
                title: note.clone(),
                description: String::new(),
                link: None,
            });
        }
        let mut ordered: Vec<(&'static str, Vec<NoteEntry>)> = Vec::new();
        for (index, identifier) in CATEGORY_ORDER.iter().enumerate() {
            if !buckets[index].is_empty() {
                ordered.push((identifier, std::mem::take(&mut buckets[index])));
            }
        }
        if !other.is_empty() {
            ordered.push(("other", other));
        }
        ordered
    }

    /// The number of entries in a category, for the dialog's counts.
    pub fn category_count(&self, identifier: &str) -> usize {
        if identifier == CATEGORY_BREAKING {
            return self.breaking_changes.len();
        }
        if identifier == CATEGORY_UPGRADE {
            return self.upgrade_notes.len();
        }
        if identifier == "other" {
            return self
                .categories
                .iter()
                .filter(|category| !CATEGORY_ORDER.contains(&category.name.as_str()))
                .map(|category| category.entries.len())
                .sum();
        }
        self.categories
            .iter()
            .filter(|category| category.name.eq_ignore_ascii_case(identifier))
            .map(|category| category.entries.len())
            .sum()
    }
}

/// Why release notes are not usable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesError {
    /// The JSON does not match the schema.
    Malformed(String),
    /// The `schema` field names an unknown version.
    UnsupportedSchema(u32),
}

impl std::fmt::Display for NotesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotesError::Malformed(problem) => {
                write!(f, "the release notes are malformed: {problem}")
            }
            NotesError::UnsupportedSchema(version) => write!(
                f,
                "the release notes use schema {version}, which this build does not support"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_notes() -> String {
        r#"{
            "schema": 1,
            "version": "1.2.0",
            "date": "2026-12-23",
            "title": "Notepad 1.2.0",
            "summary": "Split view and a new sidebar.",
            "categories": [
                { "name": "features", "entries": [
                    { "title": "Split view", "description": "Clone the document beside the editor.", "link": "https://github.com/notepadrust/notepadrust/releases/tag/v1.2.0" },
                    { "title": "Sidebar", "description": "Explorer, Documents, Bookmarks." }
                ]},
                { "name": "fixes", "entries": [
                    { "title": "Encoding detection", "description": "UTF-16 files with a BOM keep their encoding." }
                ]}
            ],
            "breaking_changes": ["Session files drop the legacy layout."],
            "upgrade_notes": ["Sessions save automatically on update."],
            "release_url": "https://github.com/notepadrust/notepadrust/releases/tag/v1.2.0"
        }"#
        .to_string()
    }

    #[test]
    fn parses_full_notes() {
        let notes = ReleaseNotes::parse(sample_notes().as_bytes()).expect("parses");
        assert_eq!(notes.parsed_version().to_string(), "1.2.0");
        assert_eq!(notes.category_count(CATEGORY_FEATURES), 2);
        assert_eq!(notes.category_count(CATEGORY_FIXES), 1);
        assert_eq!(notes.category_count(CATEGORY_BREAKING), 1);
        assert_eq!(notes.category_count(CATEGORY_UPGRADE), 1);
    }

    /// Missing optional fields and an unknown category must render,
    /// never crash: the dialog shows what it got.
    #[test]
    fn tolerates_missing_fields_and_unknown_categories() {
        let sparse = r#"{ "schema": 1, "version": "0.2.0" }"#;
        let notes = ReleaseNotes::parse(sparse.as_bytes()).expect("sparse notes parse");
        assert_eq!(notes.title, "");
        assert!(notes.grouped().is_empty());

        let unknown = sample_notes().replace(
            "{ \"name\": \"fixes\", \"entries\": [",
            "{ \"name\": \"localization\", \"entries\": [",
        );
        let notes = ReleaseNotes::parse(unknown.as_bytes()).expect("parses");
        let grouped = notes.grouped();
        let (identifier, entries) = grouped.last().expect("unknown category kept");
        assert_eq!(*identifier, "other");
        assert_eq!(entries.len(), 1);
        assert_eq!(notes.category_count("other"), 1);
        // The well-known "fixes" category is simply absent.
        assert_eq!(notes.category_count(CATEGORY_FIXES), 0);
    }

    #[test]
    fn groups_categories_in_display_order() {
        let notes = ReleaseNotes::parse(sample_notes().as_bytes()).expect("parses");
        let grouped = notes.grouped();
        let order: Vec<&str> = grouped.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            order,
            vec![
                CATEGORY_FEATURES,
                CATEGORY_FIXES,
                CATEGORY_BREAKING,
                CATEGORY_UPGRADE
            ]
        );
        let (features, entries) = &grouped[0];
        assert_eq!(*features, CATEGORY_FEATURES);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].link.is_some());
        assert!(entries[1].link.is_none());
        // The dedicated fields fold in as title-only entries.
        assert_eq!(
            grouped[2].1[0].title,
            "Session files drop the legacy layout."
        );
    }

    #[test]
    fn merges_repeated_categories() {
        let repeated = sample_notes().replace("{ \"name\": \"fixes\"", "{ \"name\": \"features\"");
        let notes = ReleaseNotes::parse(repeated.as_bytes()).expect("parses");
        assert_eq!(notes.category_count(CATEGORY_FEATURES), 3);
    }

    #[test]
    fn rejects_newer_schema_and_bad_version() {
        let newer = sample_notes().replace("\"schema\": 1", "\"schema\": 2");
        assert_eq!(
            ReleaseNotes::parse(newer.as_bytes()),
            Err(NotesError::UnsupportedSchema(2))
        );
        let bad_version = sample_notes().replace("\"1.2.0\"", "one");
        assert!(matches!(
            ReleaseNotes::parse(bad_version.as_bytes()),
            Err(NotesError::Malformed(_))
        ));
    }

    #[test]
    fn round_trips() {
        let notes = ReleaseNotes::parse(sample_notes().as_bytes()).expect("parses");
        let serialized = serde_json::to_string(&notes).expect("serializes");
        let round = ReleaseNotes::parse(serialized.as_bytes()).expect("round-trips");
        assert_eq!(round, notes);
    }
}
