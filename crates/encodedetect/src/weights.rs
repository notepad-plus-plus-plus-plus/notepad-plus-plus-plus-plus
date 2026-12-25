//! The fixed language-weight store — the Phase-6 `no_std`-ready
//! internals instalment.
//!
//! The old `HashMap<String, f32>` is replaced by a flat store over the
//! engine's static language-name table: one `f32` slot per language the
//! detection pipeline can ever report (the 46 model languages plus the
//! CJK names `zh`/`ja`/`ko` that the SM and escape probers carry).
//! Lookup is a linear scan of 49 `&str` pointers — the weighing pass
//! runs once per finish over at most 64 candidates, so the scan is
//! noise; the win is no `std::collections` dependency and a bounded,
//! allocation-free steady state.
//!
//! Semantics preserved from the reference API:
//!
//! * `weigh_language` with a language the engine cannot report is
//!   stored as *inactive* — no candidate can ever match it — but it
//!   still activates the weighed ranking view, exactly like the
//!   reference inserting it into its hash table;
//! * only `weigh_language` (not `set_default_weight`) activates the
//!   weighed view;
//! * weights survive `reset`.
//!
//! The table's completeness is pinned by tests: every language the
//! engine emits over the whole labelled corpus (and every model
//! language by round-trip) must be present, so a future model whose
//! language misses from the table fails CI instead of silently
//! dropping its weights.

/// The static set of language names the detection pipeline can attach
/// to a candidate: the 46 model languages (38 reference + the eight
/// Phase-4 first-party models) plus the CJK names carried by the SM
/// and escape probers. Sorted for the binary-search-friendly look;
/// completeness is test-pinned.
pub(crate) const KNOWN_LANGUAGES: &[&str] = &[
    "ar", "az", "be", "bg", "ca", "cs", "cy", "da", "de", "el", "en", "eo", "es", "et", "eu", "fi",
    "fr", "ga", "gl", "he", "hi", "hr", "hu", "hy", "id", "it", "ja", "ka", "kk", "ko", "lt", "lv",
    "mk", "mn", "mt", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv", "th", "tr", "uk", "vi",
    "zh",
];

use alloc::{boxed::Box, vec};

/// A fixed-capacity weight store: one slot per known language
/// (`f32::NAN` = unset) plus the activation flag.
pub(crate) struct WeightStore {
    vals: Box<[f32]>,
    any: bool,
}

impl WeightStore {
    /// Creates the store with every weight unset.
    pub(crate) fn new() -> Self {
        WeightStore {
            vals: vec![f32::NAN; KNOWN_LANGUAGES.len()].into_boxed_slice(),
            any: false,
        }
    }

    fn index_of(lang: &str) -> Option<usize> {
        KNOWN_LANGUAGES.binary_search(&lang).ok()
    }

    /// Sets the weight for `lang`. Unknown languages activate the
    /// weighed view but can never match a candidate (the reference
    /// hash-table behaviour, where they sat unreachable).
    pub(crate) fn set(&mut self, lang: &str, weight: f32) {
        if let Some(i) = Self::index_of(lang) {
            self.vals[i] = weight;
        }
        self.any = true;
    }

    /// The weight for `lang`, when set.
    pub(crate) fn get(&self, lang: &str) -> Option<f32> {
        Self::index_of(lang).and_then(|i| {
            let w = self.vals[i];
            (!w.is_nan()).then_some(w)
        })
    }

    /// Whether any `weigh_language` call has been made (the weighed
    /// ranking view is active).
    pub(crate) fn is_active(&self) -> bool {
        self.any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_languages_is_sorted_for_binary_search() {
        let mut sorted = KNOWN_LANGUAGES.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted.as_slice(), KNOWN_LANGUAGES);
        // 46 model languages + the three CJK names.
        assert_eq!(KNOWN_LANGUAGES.len(), 49);
    }

    #[test]
    fn weight_store_set_get_roundtrip() {
        let mut w = WeightStore::new();
        assert!(!w.is_active());
        assert_eq!(w.get("ru"), None);
        w.set("ru", 2.0);
        assert!(w.is_active());
        assert_eq!(w.get("ru"), Some(2.0));
        w.set("ru", 0.5);
        assert_eq!(w.get("ru"), Some(0.5));
        // Unknown languages: activate but never match.
        w.set("xx", 3.0);
        assert_eq!(w.get("xx"), None);
        assert!(w.is_active());
    }

    #[test]
    fn every_model_language_roundtrips() {
        // The 46 model languages (the data tables' lang_name values):
        // a weight set for each must be retrievable — pins the table
        // against a future model arriving with an unknown name.
        let langs = [
            "ar", "az", "be", "bg", "ca", "cs", "cy", "da", "de", "el", "en", "eo", "es", "et",
            "eu", "fi", "fr", "ga", "gl", "he", "hi", "hr", "hu", "hy", "id", "it", "ka", "kk",
            "lt", "lv", "mk", "mn", "mt", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sr", "sv",
            "th", "tr", "uk", "vi",
        ];
        let mut w = WeightStore::new();
        for (i, lang) in langs.iter().enumerate() {
            w.set(lang, i as f32);
        }
        for (i, lang) in langs.iter().enumerate() {
            assert_eq!(w.get(lang), Some(i as f32), "language {lang}");
        }
    }
}
