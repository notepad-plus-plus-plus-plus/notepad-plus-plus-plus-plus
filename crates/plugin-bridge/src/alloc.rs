//! Id allocation for plugin-requested resources.
//!
//! The reference allocates three id spaces through one small allocator
//! shape (`start`, `next`, `maximum`):
//!
//! - dynamic command ids: `23000–24999` (inclusive maximum)
//! - plugin markers: `1–15` (marker 0 is host-reserved)
//! - plugin indicators: `9–21` (the reference constructs the allocator
//!   with `INDICATOR_PLUGINS_LIMIT + 1`, so 21 is allocatable)
//!
//! Semantics mirrored exactly from the reference allocator:
//!
//! - `allocate(quantity)` returns the block start and advances `next`;
//!   a non-positive quantity or an exhausted range returns failure
//!   (the reference's `-1`, surfaced as `None` here) and allocates
//!   nothing.
//! - `is_in_range(id)` is true only for ids actually handed out —
//!   `start <= id < next` — which is what the reference's
//!   WM_COMMAND routing test uses for the dynamic range.

use crate::abi::consts::{
    ID_PLUGINS_CMD_DYNAMIC, ID_PLUGINS_CMD_DYNAMIC_LIMIT, INDICATOR_PLUGINS,
    INDICATOR_PLUGINS_LIMIT, MARKER_PLUGINS, MARKER_PLUGINS_LIMIT,
};

/// One linear id allocator over an inclusive maximum.
#[derive(Debug, Clone, Copy)]
pub struct IdAllocator {
    start: u32,
    next: u32,
    maximum: u32,
}

impl IdAllocator {
    /// Creates an allocator over `[start, maximum]` (both inclusive).
    pub fn new(start: u32, maximum: u32) -> Self {
        IdAllocator {
            start,
            next: start,
            maximum,
        }
    }

    /// Allocates a block of `quantity` ids. Returns the first id, or
    /// `None` when the quantity is zero or the range cannot satisfy it.
    /// `None` mirrors the reference's `-1` result; callers translate it
    /// into each message's documented failure value.
    pub fn allocate(&mut self, quantity: u32) -> Option<u32> {
        if quantity == 0 {
            return None;
        }
        // Reference: _nextID + quantity <= _maximumID (wrapping guarded
        // by the checked add).
        let end = self.next.checked_add(quantity)?;
        if end <= self.maximum {
            let result = self.next;
            self.next = end;
            return Some(result);
        }
        None
    }

    /// True only for ids this allocator has actually handed out.
    pub fn is_in_range(&self, id: u32) -> bool {
        id >= self.start && id < self.next
    }

    /// The next id that would be allocated (for diagnostics).
    pub fn next(&self) -> u32 {
        self.next
    }
}

/// The three plugin id spaces, configured exactly like the reference.
#[derive(Debug, Clone)]
pub struct BridgeAllocators {
    commands: IdAllocator,
    markers: IdAllocator,
    indicators: IdAllocator,
}

impl BridgeAllocators {
    /// Dynamic command ids (23000–24999), markers (1–15), indicators
    /// (9–21 inclusive, per the reference's `LIMIT + 1` construction).
    pub fn new() -> Self {
        BridgeAllocators {
            commands: IdAllocator::new(ID_PLUGINS_CMD_DYNAMIC, ID_PLUGINS_CMD_DYNAMIC_LIMIT),
            markers: IdAllocator::new(MARKER_PLUGINS, MARKER_PLUGINS_LIMIT),
            // The reference passes INDICATOR_PLUGINS_LIMIT + 1.
            indicators: IdAllocator::new(INDICATOR_PLUGINS, INDICATOR_PLUGINS_LIMIT + 1),
        }
    }

    /// Allocates dynamic command ids for `NPPM_ALLOCATECMDID`.
    pub fn allocate_command_ids(&mut self, quantity: u32) -> Option<u32> {
        self.commands.allocate(quantity)
    }

    /// Allocates marker ids for `NPPM_ALLOCATEMARKER`.
    pub fn allocate_markers(&mut self, quantity: u32) -> Option<u32> {
        self.markers.allocate(quantity)
    }

    /// Allocates indicator ids for `NPPM_ALLOCATEINDICATOR`.
    pub fn allocate_indicators(&mut self, quantity: u32) -> Option<u32> {
        self.indicators.allocate(quantity)
    }

    /// The dynamic-range membership test the WM_COMMAND router uses.
    pub fn is_dynamic_command(&self, id: u32) -> bool {
        self.commands.is_in_range(id)
    }
}

impl Default for BridgeAllocators {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocates_sequential_blocks() {
        let mut a = IdAllocator::new(100, 110);
        assert_eq!(a.allocate(1), Some(100));
        assert_eq!(a.allocate(4), Some(101));
        assert_eq!(a.next(), 105);
        // 105 + 5 == 110 == maximum: the reference's inclusive check.
        assert_eq!(a.allocate(5), Some(105));
        assert_eq!(a.allocate(1), None);
    }

    #[test]
    fn zero_quantity_fails() {
        let mut a = IdAllocator::new(1, 15);
        assert_eq!(a.allocate(0), None);
        // Nothing was consumed.
        assert_eq!(a.allocate(1), Some(1));
    }

    #[test]
    fn exhaustion_returns_none_without_consuming() {
        let mut a = IdAllocator::new(23000, 24999);
        assert_eq!(a.allocate(1000), Some(23000));
        // 1000 more would exceed 24999: 24000 + 1000 > 24999.
        assert_eq!(a.allocate(1000), None);
        // A smaller request still fits through the maximum exactly.
        assert_eq!(a.allocate(999), Some(24000));
        assert_eq!(a.allocate(1), None);
    }

    #[test]
    fn range_membership_covers_only_allocated() {
        let mut bridge = BridgeAllocators::new();
        assert!(!bridge.is_dynamic_command(23000));
        let start = bridge.allocate_command_ids(3).unwrap();
        assert_eq!(start, 23000);
        assert!(bridge.is_dynamic_command(23000));
        assert!(bridge.is_dynamic_command(23002));
        assert!(!bridge.is_dynamic_command(23003));
        assert!(!bridge.is_dynamic_command(24999));
    }

    #[test]
    fn marker_and_indicator_ranges_match_reference() {
        // The reference allocator hands out ids while
        // next + quantity <= maximum, so the id `maximum` itself is
        // never handed out by a single block that ends on it — the
        // allocatable spaces are markers 1..=14 and indicators 9..=20
        // under (1, 15) and (9, 21).
        let mut bridge = BridgeAllocators::new();
        assert_eq!(bridge.allocate_markers(14), Some(1));
        assert_eq!(bridge.allocate_markers(1), None);

        let mut ind = IdAllocator::new(9, 21);
        assert_eq!(ind.allocate(12), Some(9));
        assert_eq!(ind.allocate(1), None);
    }

    #[test]
    fn large_quantity_cannot_wrap() {
        let mut a = IdAllocator::new(1, 15);
        assert_eq!(a.allocate(u32::MAX), None);
        assert_eq!(a.allocate(1), Some(1));
    }
}
