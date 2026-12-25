//! Lexer state that changes rarely, stored per position.
//!
//! Port of Lexilla's `SparseState.h`: often per-line state such as whether a
//! particular type of section has been entered. A state continues until it is
//! changed.

/// Sparse sequence of `(position, value)` states, sorted by position.
///
/// The default value of `T` is used for positions before the first recorded
/// state.
use crate::alloc_compat::*;
#[derive(Debug, Clone)]
pub struct SparseState<T: PartialEq + Clone + Default> {
    position_first: isize,
    states: Vec<(isize, T)>,
}

impl<T: PartialEq + Clone + Default> SparseState<T> {
    /// Create a state sequence whose first meaningful position is
    /// `position_first` (often a line number).
    #[must_use]
    pub fn new(position_first: isize) -> Self {
        Self {
            position_first,
            states: Vec::new(),
        }
    }

    /// Number of recorded state changes.
    #[must_use]
    pub fn size(&self) -> usize {
        self.states.len()
    }

    /// The state in effect at `position`.
    #[must_use]
    pub fn value_at(&self, position: isize) -> T {
        if self.states.is_empty() || position < self.states[0].0 {
            return T::default();
        }
        // lower_bound semantics of the reference
        match self.states.partition_point(|(pos, _)| *pos <= position) {
            0 => T::default(),
            index => self.states[index - 1].1.clone(),
        }
    }

    /// Record `value` from `position` onwards, replacing any state change at
    /// or after `position`. Consecutive equal values are merged.
    pub fn set(&mut self, position: isize, value: T) {
        self.delete(position);
        if self.states.is_empty() || value != self.states[self.states.len() - 1].1.clone() {
            self.states.push((position, value));
        }
    }

    /// Delete all state changes at or after `position`. Returns whether any
    /// were deleted.
    pub fn delete(&mut self, position: isize) -> bool {
        let index = self.states.partition_point(|(pos, _)| *pos < position);
        if index < self.states.len() {
            self.states.truncate(index);
            true
        } else {
            false
        }
    }

    /// Called to restart lexing from a line: truncate state on or after this
    /// line, then return the state before this line.
    #[must_use]
    pub fn start_at(&mut self, position: isize) -> T {
        self.delete(position);
        self.value_at(position)
    }

    /// Merge `other` into this state, ignoring other's entries after
    /// `ignore_after`. Returns whether a significant change occurred.
    pub fn merge(&mut self, other: &SparseState<T>, ignore_after: isize) -> bool {
        // Changes beyond ignore_after are not significant.
        self.delete(ignore_after + 1);

        let low = self
            .states
            .partition_point(|(pos, _)| *pos < other.position_first);
        let mut different = true;
        if self.states.len() - low == other.states.len() {
            different = self.states[low..] != other.states[..];
        }

        let mut changed = false;
        if different {
            if low < self.states.len() {
                self.states.truncate(low);
                changed = true;
            }
            let mut start_other = 0usize;
            if !self.states.is_empty()
                && !other.states.is_empty()
                && self.states[self.states.len() - 1].1 == other.states[0].1
            {
                start_other += 1;
            }
            if start_other < other.states.len() {
                self.states.extend_from_slice(&other.states[start_other..]);
                changed = true;
            }
        }
        changed
    }
}

impl<T: PartialEq + Clone + Default> Default for SparseState<T> {
    fn default() -> Self {
        Self::new(-1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_empty_initially() {
        let ss = SparseState::<i32>::new(-1);
        assert_eq!(ss.size(), 0);
        assert_eq!(ss.value_at(0), 0);
    }

    #[test]
    fn simple_set_and_get() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 22);
        ss.set(1, 23);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(-1), 0);
        assert_eq!(ss.value_at(0), 22);
        assert_eq!(ss.value_at(1), 23);
        assert_eq!(ss.value_at(2), 23);
    }

    #[test]
    fn retrieve_between() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 10);
        ss.set(2, 12);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(-1), 0);
        assert_eq!(ss.value_at(0), 10);
        assert_eq!(ss.value_at(1), 10);
        assert_eq!(ss.value_at(2), 12);
    }

    #[test]
    fn retrieve_before() {
        let mut ss = SparseState::new(-1);
        ss.set(2, 12);
        assert_eq!(ss.size(), 1);
        assert_eq!(ss.value_at(-1), 0);
        assert_eq!(ss.value_at(0), 0);
        assert_eq!(ss.value_at(1), 0);
        assert_eq!(ss.value_at(2), 12);
    }

    #[test]
    fn delete_() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.delete(2);
        assert_eq!(ss.size(), 1);
        assert_eq!(ss.value_at(0), 30);
        assert_eq!(ss.value_at(1), 30);
        assert_eq!(ss.value_at(2), 30);
    }

    #[test]
    fn delete_between() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.delete(1);
        assert_eq!(ss.size(), 1);
        assert_eq!(ss.value_at(0), 30);
        assert_eq!(ss.value_at(1), 30);
        assert_eq!(ss.value_at(2), 30);
    }

    #[test]
    fn replace_last() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 31);
        ss.set(2, 32);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(0), 30);
        assert_eq!(ss.value_at(1), 30);
        assert_eq!(ss.value_at(2), 32);
        assert_eq!(ss.value_at(3), 32);
    }

    #[test]
    fn only_change_appended() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 31);
        ss.set(3, 31);
        assert_eq!(ss.size(), 2);
    }

    #[test]
    fn start_at() {
        let mut ss = SparseState::new(-1);
        let start_value = ss.start_at(1);
        assert_eq!(start_value, 0);
        ss.set(2, 10);
        ss.set(3, 30);
        assert_eq!(ss.size(), 2);

        let start_value2 = ss.start_at(3);
        assert_eq!(start_value2, 10);
        assert_eq!(ss.size(), 1);
    }

    #[test]
    fn merge_between() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);
        assert_eq!(ss.size(), 3);

        let mut ss_additions = SparseState::new(3);
        ss_additions.set(4, 34);
        assert_eq!(ss_additions.size(), 1);
        let merge_changed = ss.merge(&ss_additions, 5);
        assert!(!merge_changed);

        ss_additions.set(4, 44);
        assert_eq!(ss_additions.size(), 1);
        let merge_changed = ss.merge(&ss_additions, 5);
        assert!(merge_changed);
        assert_eq!(ss.size(), 3);
        assert_eq!(ss.value_at(4), 44);
    }

    #[test]
    fn merge_at_existing() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);
        assert_eq!(ss.size(), 3);

        let mut ss_additions = SparseState::new(4);
        ss_additions.set(4, 34);
        assert_eq!(ss_additions.size(), 1);
        let merge_changed = ss.merge(&ss_additions, 5);
        assert!(!merge_changed);

        ss_additions.set(4, 44);
        let merge_changed = ss.merge(&ss_additions, 5);
        assert!(merge_changed);
        assert_eq!(ss.size(), 3);
        assert_eq!(ss.value_at(4), 44);
    }

    #[test]
    fn merge_which_removes() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);
        assert_eq!(ss.size(), 3);

        let mut ss_additions = SparseState::new(2);
        ss_additions.set(2, 22);
        assert_eq!(ss_additions.size(), 1);
        assert_eq!(ss_additions.value_at(2), 22);
        let merge_changed = ss.merge(&ss_additions, 5);
        assert!(merge_changed);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(2), 22);
    }

    #[test]
    fn merge_ignore_some() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);

        let mut ss_additions = SparseState::new(2);
        ss_additions.set(2, 32);
        let merge_changed = ss.merge(&ss_additions, 3);
        assert!(!merge_changed);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(2), 32);
    }

    #[test]
    fn merge_ignore_some_start() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);

        let mut ss_additions = SparseState::new(2);
        ss_additions.set(2, 32);
        let merge_changed = ss.merge(&ss_additions, 2);
        assert!(!merge_changed);
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(2), 32);
    }

    #[test]
    fn merge_ignore_repeat() {
        let mut ss = SparseState::new(-1);
        ss.set(0, 30);
        ss.set(2, 32);
        ss.set(4, 34);

        let mut ss_additions = SparseState::new(5);
        ss_additions.set(5, 34);
        let merge_changed = ss.merge(&ss_additions, 6);
        assert!(!merge_changed);
        assert_eq!(ss.size(), 3);
        assert_eq!(ss.value_at(4), 34);
    }

    #[test]
    fn sparse_state_string() {
        let mut ss = SparseState::<String>::new(-1);
        assert_eq!(ss.size(), 0);
        assert_eq!(ss.value_at(0), "");
        ss.set(0, "22".to_string());
        ss.set(1, "23".to_string());
        assert_eq!(ss.size(), 2);
        assert_eq!(ss.value_at(-1), "");
        assert_eq!(ss.value_at(0), "22");
        assert_eq!(ss.value_at(1), "23");
        assert_eq!(ss.value_at(2), "23");

        ss.set(0, "30".to_string());
        ss.set(2, "32".to_string());
        ss.delete(1);
        assert_eq!(ss.size(), 1);
        assert_eq!(ss.value_at(0), "30");
        assert_eq!(ss.value_at(1), "30");
        assert_eq!(ss.value_at(2), "30");
    }
}
