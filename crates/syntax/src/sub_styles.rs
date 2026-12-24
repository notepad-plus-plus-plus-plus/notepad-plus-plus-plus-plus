//! Substyles for a lexer.
//!
//! Port of Lexilla's `SubStyles.h`: lexers can allocate ranges of secondary
//! styles (conventionally starting at 0x80) and bind identifiers to them, so
//! hosts can colour user-defined keyword classes.

use crate::alloc_compat::*;
use std::collections::BTreeMap;

/// Words mapped to one allocated substyle range.
#[derive(Debug, Clone)]
pub struct WordClassifier {
    base_style: i32,
    first_style: i32,
    len_styles: i32,
    // Byte keys, like the reference's `std::map<std::string, ...>` of
    // C strings: lookups never allocate or validate UTF-8.
    word_to_style: BTreeMap<Vec<u8>, i32>,
}

impl WordClassifier {
    /// Create a classifier for `base_style`.
    #[must_use]
    pub fn new(base_style: i32) -> Self {
        Self {
            base_style,
            first_style: 0,
            len_styles: 0,
            word_to_style: BTreeMap::new(),
        }
    }

    /// Bind a style range starting at `first_style` with `len_styles` slots,
    /// clearing previous word bindings (`Allocate`).
    pub fn allocate(&mut self, first_style: i32, len_styles: i32) {
        self.first_style = first_style;
        self.len_styles = len_styles;
        self.word_to_style.clear();
    }

    /// The base style this classifier belongs to.
    #[must_use]
    pub fn base(&self) -> i32 {
        self.base_style
    }

    /// First allocated style, 0 before allocation (`Start`).
    #[must_use]
    pub fn start(&self) -> i32 {
        self.first_style
    }

    /// Last allocated style (`Last`).
    #[must_use]
    pub fn last(&self) -> i32 {
        self.first_style + self.len_styles - 1
    }

    /// Number of allocated styles (`Length`).
    #[must_use]
    pub fn length(&self) -> i32 {
        self.len_styles
    }

    /// Clear the allocation (`Clear`).
    pub fn clear(&mut self) {
        self.first_style = 0;
        self.len_styles = 0;
        self.word_to_style.clear();
    }

    /// Style bound to word `s`, or -1 (`ValueFor`).
    #[must_use]
    pub fn value_for(&self, s: &[u8]) -> i32 {
        self.word_to_style.get(s).copied().unwrap_or(-1)
    }

    /// Whether `style` is inside the allocated range (`IncludesStyle`).
    #[must_use]
    pub fn includes_style(&self, style: i32) -> bool {
        (style >= self.first_style) && (style < (self.first_style + self.len_styles))
    }

    /// Remove all words bound to `style` (`RemoveStyle`).
    pub fn remove_style(&mut self, style: i32) {
        self.word_to_style.retain(|_, value| *value != style);
    }

    /// Bind space-separated `identifiers` to `style`, optionally lower
    /// casing them (`SetIdentifiers`).
    pub fn set_identifiers(&mut self, style: i32, identifiers: &str, lower_case: bool) {
        self.remove_style(style);
        for word in identifiers.split([' ', '\t', '\r', '\n']) {
            if word.is_empty() {
                continue;
            }
            let mut word = word.to_string();
            if lower_case {
                word = word
                    .chars()
                    .map(|ch| {
                        let lower = crate::character_set::make_lower_case(ch as i32);
                        char::from_u32(lower as u32).unwrap_or(ch)
                    })
                    .collect();
            }
            self.word_to_style.insert(word.into_bytes(), style);
        }
    }
}

/// The common configuration: 64 sub-styles allocated from 128 to 191
/// (`SubStylesFirst`).
pub const SUB_STYLES_FIRST: i32 = 0x80;
/// Number of sub-style slots available by default (`SubStylesAvailable`).
pub const SUB_STYLES_AVAILABLE: i32 = 0x40;

/// Allocation and word binding of substyles for a set of base styles.
pub struct SubStyles {
    base_styles: Vec<i32>,
    style_first: i32,
    styles_available: i32,
    secondary_distance: i32,
    allocated: i32,
    classifiers: Vec<WordClassifier>,
}

impl SubStyles {
    /// Create substyle management for `base_styles` (byte values as in the
    /// reference `char*` list, e.g. `&[SCE_C_IDENTIFIER, SCE_C_COMMENTDOCKEYWORD]`).
    #[must_use]
    pub fn new(
        base_styles: &[i32],
        style_first: i32,
        styles_available: i32,
        secondary_distance: i32,
    ) -> Self {
        Self {
            base_styles: base_styles.to_vec(),
            style_first,
            styles_available,
            secondary_distance,
            allocated: 0,
            classifiers: base_styles
                .iter()
                .map(|base| WordClassifier::new(*base))
                .collect(),
        }
    }

    fn block_from_base_style(&self, base_style: i32) -> i32 {
        for (b, base) in self.base_styles.iter().enumerate() {
            if base_style == *base {
                return b as i32;
            }
        }
        -1
    }

    fn block_from_style(&self, style: i32) -> i32 {
        for (b, wc) in self.classifiers.iter().enumerate() {
            if wc.includes_style(style) {
                return b as i32;
            }
        }
        -1
    }

    /// Allocate `number_styles` substyles for `style_base`, returning the
    /// first allocated style or -1 (`Allocate`).
    #[must_use]
    pub fn allocate(&mut self, style_base: i32, number_styles: i32) -> i32 {
        let block = self.block_from_base_style(style_base);
        if block >= 0 {
            if self.allocated + number_styles > self.styles_available {
                return -1;
            }
            let start_block = self.style_first + self.allocated;
            self.allocated += number_styles;
            self.classifiers[block as usize].allocate(start_block, number_styles);
            return start_block;
        }
        -1
    }

    /// First allocated style for `style_base`, -1 when unallocated (`Start`).
    #[must_use]
    pub fn start(&self, style_base: i32) -> i32 {
        let block = self.block_from_base_style(style_base);
        if block >= 0 {
            self.classifiers[block as usize].start()
        } else {
            -1
        }
    }

    /// Allocated length for `style_base` (`Length`).
    #[must_use]
    pub fn length(&self, style_base: i32) -> i32 {
        let block = self.block_from_base_style(style_base);
        if block >= 0 {
            self.classifiers[block as usize].length()
        } else {
            0
        }
    }

    /// The base style of a substyle; other styles return themselves
    /// (`BaseStyle`).
    #[must_use]
    pub fn base_style(&self, sub_style: i32) -> i32 {
        let block = self.block_from_style(sub_style);
        if block >= 0 {
            self.classifiers[block as usize].base()
        } else {
            sub_style
        }
    }

    /// Distance to the secondary (inactive) style range
    /// (`DistanceToSecondaryStyles`).
    #[must_use]
    pub fn distance_to_secondary_styles(&self) -> i32 {
        self.secondary_distance
    }

    /// Lowest allocated style across classifiers (`FirstAllocated`).
    #[must_use]
    pub fn first_allocated(&self) -> i32 {
        let mut start = 257;
        for wc in &self.classifiers {
            if wc.length() > 0 && start > wc.start() {
                start = wc.start();
            }
        }
        if start < 256 { start } else { -1 }
    }

    /// Highest allocated style across classifiers (`LastAllocated`).
    #[must_use]
    pub fn last_allocated(&self) -> i32 {
        let mut last = -1;
        for wc in &self.classifiers {
            if wc.length() > 0 && last < wc.last() {
                last = wc.last();
            }
        }
        last
    }

    /// Bind `identifiers` to `style`, optionally lower-casing them
    /// (`SetIdentifiers`).
    pub fn set_identifiers(&mut self, style: i32, identifiers: &str, lower_case: bool) {
        let block = self.block_from_style(style);
        if block >= 0 {
            self.classifiers[block as usize].set_identifiers(style, identifiers, lower_case);
        }
    }

    /// Release all allocations (`Free`).
    pub fn free(&mut self) {
        self.allocated = 0;
        for wc in &mut self.classifiers {
            wc.clear();
        }
    }

    /// The classifier for `base_style` (`Classifier`; block 0 when unknown,
    /// matching the reference's index clamp).
    #[must_use]
    pub fn classifier(&self, base_style: i32) -> &WordClassifier {
        let block = self.block_from_base_style(base_style);
        &self.classifiers[block.max(0) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_classifier() {
        const BASE: i32 = 1;
        const KEY: i32 = 10;
        const TYPE: i32 = 11;
        const OTHER: i32 = 40;

        let mut wc = WordClassifier::new(BASE);

        assert_eq!(wc.base(), BASE);
        wc.allocate(KEY, 2);
        assert_eq!(wc.start(), KEY);
        assert_eq!(wc.last(), TYPE);
        assert_eq!(wc.length(), 2);
        assert!(wc.includes_style(KEY));
        assert!(wc.includes_style(TYPE));
        assert!(!wc.includes_style(OTHER));

        wc.clear();
        assert_eq!(wc.base(), BASE);
        assert_eq!(wc.start(), 0);
        assert_eq!(wc.last(), -1);
        assert_eq!(wc.length(), 0);

        wc.allocate(KEY, 2);
        wc.set_identifiers(KEY, "else if then", false);
        wc.set_identifiers(TYPE, "double float int long", false);
        assert_eq!(wc.value_for(b"if"), KEY);
        assert_eq!(wc.value_for(b"double"), TYPE);
        assert!(wc.value_for(b"fish") < 0);
        wc.remove_style(TYPE);
        assert!(wc.value_for(b"double") < 0);
    }

    #[test]
    fn sub_styles_all() {
        let bases = [2, 5];
        const BASE: i32 = 2;
        const BASE2: i32 = 5;
        const STYLE_FIRST: i32 = 0x80;
        const STYLES_AVAILABLE: i32 = 0x40;
        const DISTANCE_TO_SECONDARY: i32 = 0x40;

        let mut sub_styles =
            SubStyles::new(&bases, STYLE_FIRST, STYLES_AVAILABLE, DISTANCE_TO_SECONDARY);

        assert_eq!(
            sub_styles.distance_to_secondary_styles(),
            DISTANCE_TO_SECONDARY
        );
        // Before allocation
        assert_eq!(sub_styles.start(BASE), 0);

        let start_sub_styles = sub_styles.allocate(BASE, 3);
        assert_eq!(start_sub_styles, STYLE_FIRST);
        assert_eq!(sub_styles.start(BASE), STYLE_FIRST);
        assert_eq!(sub_styles.length(BASE), 3);
        assert_eq!(sub_styles.base_style(128), 2);

        // Not a substyle so returns argument.
        assert_eq!(sub_styles.base_style(96), 96);

        assert_eq!(sub_styles.first_allocated(), STYLE_FIRST);
        assert_eq!(sub_styles.last_allocated(), STYLE_FIRST + 3 - 1);
        sub_styles.set_identifiers(STYLE_FIRST, "int long size_t", false);
        let wc = sub_styles.classifier(BASE);
        assert_eq!(wc.value_for(b"int"), STYLE_FIRST);
        assert!(wc.value_for(b"double") < 0);

        // Add second set of substyles which shouldn't affect first
        let start_second_set = sub_styles.allocate(BASE2, 2);
        let expected_styles_second = STYLE_FIRST + 3;
        assert_eq!(start_second_set, expected_styles_second);
        assert_eq!(sub_styles.start(BASE), STYLE_FIRST);
        assert_eq!(sub_styles.start(BASE2), expected_styles_second);
        assert_eq!(sub_styles.last_allocated(), STYLE_FIRST + 5 - 1);

        // Clear and check that earlier call no longer works
        sub_styles.free();
        assert_eq!(sub_styles.start(BASE), 0);
    }
}
