//! The clipboard history ring behind the Edit → Clipboard History dialog.
//!
//! The reference's `ClipboardHistoryPanel` hooks the system clipboard
//! viewer chain (WM_DRAWCLIPBOARD), keeps every copied text newest-first,
//! and moves a repeated entry back to the top instead of storing it twice.
//! This crate polls the clipboard from the application loop on a fixed
//! interval (the same cross-platform compromise the open-file and workspace
//! watchers make), so copies made outside the editor land in the history
//! too.
//!
//! The ring holds text only: the reference also tracks binary formats its
//! editor can inject, while GPUI's clipboard surface exposes text, images,
//! and file lists, and only text is insertable into the editor.

/// How many entries the history keeps. The reference's list view grows
/// without a bound; the cap keeps a long working session's ring cheap and
/// is the only behavioural difference.
pub const CLIPBOARD_HISTORY_MAX: usize = 100;

/// The clipboard ring: newest first, never holding the same text twice.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardHistory {
    entries: Vec<String>,
}

impl ClipboardHistory {
    /// An empty history.
    pub fn new() -> Self {
        ClipboardHistory::default()
    }

    /// Records `text` the way the reference's `addToClipboadHistory` does:
    /// an entry that is already in the ring moves back to the top, and any
    /// other text is inserted at the top. Empty text is ignored, like the
    /// reference's empty conversions.
    ///
    /// Returns `true` when the ring changed.
    pub fn record(&mut self, text: &str) -> bool {
        if text.is_empty() {
            return false;
        }
        if let Some(index) = self.entries.iter().position(|entry| entry == text) {
            if index == 0 {
                // Already the newest entry: nothing changes, exactly like
                // the reference's early return.
                return false;
            }
            self.entries.remove(index);
            self.entries.insert(0, text.to_owned());
            return true;
        }
        self.entries.insert(0, text.to_owned());
        if self.entries.len() > CLIPBOARD_HISTORY_MAX {
            self.entries.truncate(CLIPBOARD_HISTORY_MAX);
        }
        true
    }

    /// Empties the ring (the reference panel's Clear History button).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// The entries, newest first.
    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// The entry at `index`, newest first.
    pub fn entry(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_entries_land_at_the_top() {
        let mut history = ClipboardHistory::new();
        assert!(history.record("first"));
        assert!(history.record("second"));
        assert_eq!(history.entries(), ["second", "first"]);
    }

    #[test]
    fn repeating_the_newest_entry_changes_nothing() {
        let mut history = ClipboardHistory::new();
        history.record("alpha");
        history.record("beta");
        assert!(!history.record("beta"), "the newest entry is a no-op");
        assert_eq!(history.entries(), ["beta", "alpha"]);
    }

    #[test]
    fn an_older_duplicate_moves_back_to_the_top() {
        let mut history = ClipboardHistory::new();
        history.record("one");
        history.record("two");
        history.record("three");
        assert_eq!(history.entries(), ["three", "two", "one"]);

        assert!(history.record("one"), "the oldest entry moves up");
        assert_eq!(history.entries(), ["one", "three", "two"]);
    }

    #[test]
    fn empty_text_is_never_recorded() {
        let mut history = ClipboardHistory::new();
        assert!(!history.record(""));
        assert!(history.entries().is_empty());
    }

    #[test]
    fn the_ring_bounded_at_its_cap_keeps_the_newest_entries() {
        let mut history = ClipboardHistory::new();
        for number in 0..(CLIPBOARD_HISTORY_MAX + 25) {
            history.record(&format!("entry {number}"));
        }
        assert_eq!(history.entries().len(), CLIPBOARD_HISTORY_MAX);
        assert_eq!(
            history.entry(0),
            Some(format!("entry {}", CLIPBOARD_HISTORY_MAX + 24).as_str())
        );
        // The oldest kept entry is the one the cap leaves.
        assert_eq!(
            history.entry(CLIPBOARD_HISTORY_MAX - 1),
            Some("entry 25".to_string().as_str())
        );
    }

    #[test]
    fn clear_empties_the_ring() {
        let mut history = ClipboardHistory::new();
        history.record("kept");
        history.clear();
        assert!(history.entries().is_empty());
        assert!(history.record("fresh"), "the ring still records");
    }
}
