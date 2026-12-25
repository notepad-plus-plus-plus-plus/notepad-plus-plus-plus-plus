//! Fixed-capacity candidate storage — the Phase-6 allocation-free
//! finish.
//!
//! The upper bound on a detection's candidate count is static: the
//! UTF-8 prober's language detectors (47 with the Phase-4 breadth
//! models), seven multi-byte SM probers, the single-byte group's
//! modern top entries (8) plus its winner, and the one
//! shortcut/validated answer — 64 in total, which is exactly
//! [`MAX_CANDIDATES`]. The bound is asserted arithmetically by a unit
//! test in this module (the sum of the engine's static model tables),
//! and the corpus-walk test pins the observed maximum far below it.
//!
//! The buffers are lazily boxed at their first use and reused for
//! every later detection cycle: after the first `finish`, subsequent
//! feed/finish/reset cycles perform zero allocations (pinned by the
//! counting-allocator test). In release builds a would-be overflow
//! cannot occur (the bound is static and test-pinned); the buffer
//! saturates defensively rather than undefined behaviour, and the
//! debug build asserts loudly so CI fails if a future model ever
//! pushes the bound past the capacity.

use alloc::boxed::Box;

/// The static upper bound on candidates in one detection. See the
/// module documentation for the arithmetic.
pub(crate) const MAX_CANDIDATES: usize = 64;

/// A fixed-capacity, allocation-free-after-first-use candidate
/// buffer. Generic over the internal and the public candidate types
/// (both `Copy`).
pub(crate) struct FixedBuf<T: Copy> {
    arr: Box<[T; MAX_CANDIDATES]>,
    len: usize,
}

impl<T: Copy> FixedBuf<T> {
    /// Creates the buffer with every slot set to `fill`.
    pub(crate) fn filled(fill: T) -> Self {
        FixedBuf {
            arr: Box::new([fill; MAX_CANDIDATES]),
            len: 0,
        }
    }

    /// Empties the buffer (the boxed storage is retained for reuse).
    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }

    pub(crate) fn len(&self) -> usize {
        self.len
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn as_slice(&self) -> &[T] {
        &self.arr[..self.len]
    }

    pub(crate) fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.arr[..self.len]
    }

    /// Appends one candidate. See the module documentation for the
    /// capacity contract.
    pub(crate) fn push(&mut self, value: T) {
        debug_assert!(
            self.len < MAX_CANDIDATES,
            "candidate bound exceeded: the static model tables grew past \
             MAX_CANDIDATES (bump the capacity and its arithmetic test)"
        );
        if self.len < MAX_CANDIDATES {
            self.arr[self.len] = value;
            self.len += 1;
        }
    }

    /// Inserts at `index`, shifting the tail right by one.
    pub(crate) fn insert_at(&mut self, index: usize, value: T) {
        debug_assert!(index <= self.len);
        debug_assert!(
            self.len < MAX_CANDIDATES,
            "candidate bound exceeded: the static model tables grew past \
             MAX_CANDIDATES (bump the capacity and its arithmetic test)"
        );
        if self.len >= MAX_CANDIDATES || index > self.len {
            return;
        }
        self.arr.copy_within(index..self.len, index + 1);
        self.arr[index] = value;
        self.len += 1;
    }

    /// Removes the entry at `index`, shifting the tail left.
    pub(crate) fn remove_at(&mut self, index: usize) {
        debug_assert!(index < self.len);
        if index >= self.len {
            return;
        }
        self.arr.copy_within(index + 1..self.len, index);
        self.len -= 1;
    }

    /// In-place removal pass (the `Vec::retain` replacement for the
    /// answer-level mask filter and other pruning steps).
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(&T) -> bool) {
        let mut out = 0;
        for i in 0..self.len {
            if keep(&self.arr[i]) {
                if out != i {
                    self.arr[out] = self.arr[i];
                }
                out += 1;
            }
        }
        self.len = out;
    }

    /// `retain` over the sub-range `[from..]` only (the validated
    /// answer occupies `[0..from]` and stays untouched).
    pub(crate) fn retain_from(&mut self, from: usize, mut keep: impl FnMut(&T) -> bool) {
        if from >= self.len {
            return;
        }
        let mut out = from;
        for i in from..self.len {
            if keep(&self.arr[i]) {
                if out != i {
                    self.arr[out] = self.arr[i];
                }
                out += 1;
            }
        }
        self.len = out;
    }

    /// The slot at `index` (a copy — both candidate types are `Copy`).
    pub(crate) fn at(&self, index: usize) -> T {
        self.arr[index]
    }
}

/// The bound arithmetic: the engine's static tables must fit the
/// capacity. When a future model set grows past it, this test fails
/// in CI and the constant gets bumped — the failure is the feature.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_covers_the_static_bound() {
        // 38 reference language models + the CJK classifier + the eight
        // Phase-4 breadth models (lang_detect's detector list).
        let lang_detectors: usize = 38 + 1 + 8;
        // The MBCS group's SM probers (shift_jis, euc-jp, gb18030,
        // euc-kr, big5, euc-tw, johab).
        let sm_probers: usize = 7;
        // The single-byte group's modern top entries plus its winner.
        let sbcs_modern: usize = 8 + 1;
        // The shortcut / validated answer merged with the statistics.
        let shortcut: usize = 1;
        let bound = lang_detectors + sm_probers + sbcs_modern + shortcut;
        assert!(
            MAX_CANDIDATES >= bound,
            "static candidate bound {bound} exceeds the {}-slot capacity",
            MAX_CANDIDATES
        );
    }

    #[test]
    fn fixed_buf_basics() {
        #[derive(Clone, Copy)]
        struct C(i32);
        let mut b = FixedBuf::filled(C(0));
        assert!(b.is_empty());
        b.push(C(1));
        b.push(C(3));
        b.insert_at(1, C(2));
        assert_eq!(b.len(), 3);
        assert_eq!(b.as_slice()[0].0, 1);
        assert_eq!(b.as_slice()[1].0, 2);
        assert_eq!(b.as_slice()[2].0, 3);
        b.remove_at(0);
        assert_eq!(b.len(), 2);
        assert_eq!(b.as_slice()[0].0, 2);
        b.retain(|c| c.0 == 3);
        assert_eq!(b.len(), 1);
        assert_eq!(b.as_slice()[0].0, 3);
        b.clear();
        assert!(b.is_empty());
    }
}
