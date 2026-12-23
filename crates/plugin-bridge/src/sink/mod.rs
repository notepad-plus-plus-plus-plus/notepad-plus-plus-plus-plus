//! Window-sink bookkeeping: the map from real window handles to the
//! bridge objects behind them.
//!
//! The design (§5.3) keeps every raw HWND interpretation in one
//! place: the main window is subclassed once, the two editor views and
//! later guest editors and dock containers are real child windows,
//! and each window procedure is a thin shim that looks up its target
//! here and calls into the portable core. This module is that map —
//! pure bookkeeping, keyed by the handle's integer width, so the
//! Windows procedures can use it directly and the logic is testable
//! everywhere.
//!
//! Handle values are `isize` (the width of `HWND` on x64). The
//! registry never manufactures handles: the Windows layer owns real
//! window creation and destruction, and registers here as windows
//! come and go. A handle that maps twice is a programming bug the
//! registry surfaces as `false` instead of silently overwriting.

use std::collections::HashMap;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win;

/// Which editor view a window backs. Notepad++ hands plugins exactly
/// two editor handles ("main" and "second"); the bridge mirrors that
/// fixed pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ViewId {
    /// View 0: the primary editor.
    Main,
    /// View 1: the split pane.
    Sub,
}

impl ViewId {
    /// The view's array index (0/1) — the sci gateway and the pump
    /// index their per-view state with it.
    pub fn index(self) -> usize {
        match self {
            ViewId::Main => 0,
            ViewId::Sub => 1,
        }
    }

    /// The view for an array index (the inverse of [`ViewId::index`]).
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(ViewId::Main),
            1 => Some(ViewId::Sub),
            _ => None,
        }
    }
}

/// A guest editor handle minted by `NPPM_CREATESCINTILLAHANDLE`
/// (M6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GuestId(pub u32);

/// A dock container window that emits `DMN_*` notifications (M5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContainerId(pub u32);

/// What a registered window is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    /// One of the two editor views the plugins were told about.
    View(ViewId),
    /// A plugin-created guest editor.
    GuestEditor(GuestId),
    /// A dock panel container.
    DockContainer(ContainerId),
}

/// The HWND-to-target map. All access happens on the UI thread.
#[derive(Debug, Default)]
pub struct SinkRegistry {
    map: HashMap<isize, Target>,
}

impl SinkRegistry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        SinkRegistry {
            map: HashMap::new(),
        }
    }

    /// Maps `handle` to `target`. Returns false (and maps nothing)
    /// when the handle is already registered — a bug in the caller's
    /// window bookkeeping, surfaced rather than overwritten.
    pub fn register(&mut self, handle: isize, target: Target) -> bool {
        if self.map.contains_key(&handle) {
            return false;
        }
        self.map.insert(handle, target);
        true
    }

    /// Removes `handle`'s mapping; true when one existed.
    pub fn unregister(&mut self, handle: isize) -> bool {
        self.map.remove(&handle).is_some()
    }

    /// The target behind `handle`, if any.
    pub fn target(&self, handle: isize) -> Option<Target> {
        self.map.get(&handle).copied()
    }

    /// The handle registered for `target`, if any (the reverse lookup
    /// the gateway needs to answer handle queries).
    pub fn handle_of(&self, target: Target) -> Option<isize> {
        self.map
            .iter()
            .find(|(_, t)| **t == target)
            .map(|(handle, _)| *handle)
    }

    /// The number of registered windows.
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// True when no window is registered.
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_lookup_unregister() {
        let mut registry = SinkRegistry::new();
        assert!(registry.is_empty());

        assert!(registry.register(0x100, Target::View(ViewId::Main)));
        assert!(registry.register(0x200, Target::View(ViewId::Sub)));
        assert_eq!(registry.target(0x100), Some(Target::View(ViewId::Main)));
        assert_eq!(registry.target(0x200), Some(Target::View(ViewId::Sub)));
        assert_eq!(registry.target(0x300), None);
        assert_eq!(registry.len(), 2);

        assert!(registry.unregister(0x100));
        assert!(!registry.unregister(0x100));
        assert_eq!(registry.target(0x100), None);
        assert_eq!(registry.len(), 1);
    }

    #[test]
    fn duplicate_handles_are_refused() {
        let mut registry = SinkRegistry::new();
        assert!(registry.register(0x50, Target::View(ViewId::Main)));
        // A second registration of the same handle is a bug: refused,
        // and the original mapping is untouched.
        assert!(!registry.register(0x50, Target::View(ViewId::Sub)));
        assert_eq!(registry.target(0x50), Some(Target::View(ViewId::Main)));
    }

    #[test]
    fn reverse_lookup_finds_the_handle() {
        let mut registry = SinkRegistry::new();
        assert!(registry.register(0x100, Target::View(ViewId::Main)));
        assert!(registry.register(0x400, Target::GuestEditor(GuestId(7))));

        assert_eq!(registry.handle_of(Target::View(ViewId::Main)), Some(0x100));
        assert_eq!(
            registry.handle_of(Target::GuestEditor(GuestId(7))),
            Some(0x400)
        );
        assert_eq!(
            registry.handle_of(Target::DockContainer(ContainerId(1))),
            None
        );
    }

    #[test]
    fn zero_is_a_valid_key() {
        // HWND NULL never reaches the registry in practice, but the
        // map must not treat 0 specially either way.
        let mut registry = SinkRegistry::new();
        assert!(registry.register(0, Target::DockContainer(ContainerId(0))));
        assert_eq!(
            registry.target(0),
            Some(Target::DockContainer(ContainerId(0)))
        );
    }
}
