//! The host-application contract: DTOs plus the trait the application
//! implements for the bridge (design §4.3).
//!
//! Nothing in the bridge depends on GPUI or any application type:
//! the gateway and the notification pump are driven through
//! [`BridgeHost`], the live-editor-surface subset the milestones
//! implement one tranche at a time. M2 implements the view mirror
//! surface (§5.4): document binding, patches, selection, dirty
//! state, and caret scrolling. The document-management and UI
//! services (open/save/reload, status bar, chrome) join with the
//! milestones that need them (M4+); the design document's full trait
//! is the target shape, and the trait here grows additively toward
//! it, so the application adapter never churns.
//!
//! All methods run on the UI thread (§4.4). Byte offsets are engine
//! byte offsets — the engine document is UTF-8 and `Sci_Position`
//! values are byte offsets into exactly that document (§4.5), so no
//! translation layer exists between the plugin's positions and the
//! DTOs here.

use crate::sink::ViewId;

/// The application's opaque document key: generation-stamped by the
/// app so a reopened file never aliases a closed tab's key. The
/// bridge's BufferID registry (§5.5, M4) maps these one-to-one onto
/// `BufferId` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocKey(pub u64);

impl DocKey {
    /// A key that is not any app document (`active_document`'s "no
    /// document in this view" answer).
    pub const NONE: DocKey = DocKey(0);
}

/// One range replacement in engine byte space: the range
/// `start..end` is replaced by `insert` (empty `insert` is a pure
/// delete; `start == end` is a pure insert). Reverse sync converts
/// engine document modifications into these and pushes them through
/// [`BridgeHost::apply_patches`]; the app applies the batch as one
/// transaction so its own undo coalescing matches the engine's undo
/// steps (the undo rule, §5.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPatch {
    /// Byte offset of the range start.
    pub start: usize,
    /// Byte offset of the range end before the edit.
    pub end: usize,
    /// The replacement bytes.
    pub insert: Vec<u8>,
}

impl TextPatch {
    /// Builds a patch (field-order convenience).
    pub fn new(start: usize, end: usize, insert: impl Into<Vec<u8>>) -> Self {
        TextPatch {
            start,
            end,
            insert: insert.into(),
        }
    }
}

/// The widget's selection snapshot: main caret and anchor in engine
/// byte space. Mirrored on demand before plugin queries that read
/// selection state, and written back after plugin messages that move
/// it (§5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SelectionSnapshot {
    /// The caret position.
    pub caret: usize,
    /// The anchor (selection start).
    pub anchor: usize,
}

/// One widget-originated edit, in engine byte space: the range
/// `start..old_end` was replaced by `text` (so the new end is
/// `start + text.len()`). This is the app editor's incremental edit
/// event projected into the bridge's byte space.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetEdit {
    /// Byte offset where the replaced range starts.
    pub start: usize,
    /// Byte offset where the replaced range ended before the edit.
    pub old_end: usize,
    /// The inserted bytes.
    pub text: Vec<u8>,
}

impl WidgetEdit {
    /// Builds an edit (field-order convenience).
    pub fn new(start: usize, old_end: usize, text: impl Into<Vec<u8>>) -> Self {
        WidgetEdit {
            start,
            old_end,
            text: text.into(),
        }
    }

    /// The edit's new end offset.
    pub fn new_end(&self) -> usize {
        self.start + self.text.len()
    }
}

/// `SC_PERFORMED_*` attribution the app assigns to one widget edit
/// batch: typed input is user-performed, a widget-side undo batch is
/// undo-performed (the pump sets the matching bit on the synthesized
/// `SCN_MODIFIED`).
pub mod performed {
    /// `SC_PERFORMED_USER` (0x10): typed or command input.
    pub const USER: u32 = 0x10;
    /// `SC_PERFORMED_UNDO` (0x20): a widget undo produced the batch.
    pub const UNDO: u32 = 0x20;
    /// `SC_PERFORMED_REDO` (0x40): a widget redo produced the batch.
    pub const REDO: u32 = 0x40;
}

/// One widget edit batch: the edits of one user interaction plus the
/// attribution the app already computes for macro recording (the
/// same classifier feeds the pump, §5.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetEditBatch {
    /// The edits, in event order.
    pub edits: Vec<WidgetEdit>,
    /// `SC_PERFORMED_*` attribution (see [`performed`]).
    pub performed: u32,
    /// The typed character's code point when the batch is one typed
    /// character — the trigger for `SCN_CHARADDED`.
    pub typed: Option<u32>,
}

impl WidgetEditBatch {
    /// A user-performed batch of edits with no typed character.
    pub fn user(edits: Vec<WidgetEdit>) -> Self {
        WidgetEditBatch {
            edits,
            performed: performed::USER,
            typed: None,
        }
    }

    /// One typed character (the app's single-insertion classifier).
    pub fn typed(code_point: u32, bytes: impl Into<Vec<u8>>) -> Self {
        WidgetEditBatch {
            edits: vec![WidgetEdit::new(0, 0, bytes)],
            performed: performed::USER,
            typed: Some(code_point),
        }
    }
}

/// How `apply_patches` lands edits in the widget — the undo
/// pairing ledger must match the exact shape the app's widget
/// emits when the user undoes one bridge transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyStyle {
    /// The whole document is replaced as one transaction (the
    /// app's single-undoable-whole-buffer-replacement path); the
    /// widget's undo emits one whole-range edit.
    WholeBuffer,
    /// Each patch lands as its own sequential edit inside one
    /// transaction; the widget's undo emits the per-patch inverses
    /// in reverse order.
    PerPatch,
}

/// The live-editor-surface services the M2 gateway drives (design
/// §4.3, the §5.4 subset). Implemented by the application shell's
/// bridge adapter; every method runs on the UI thread.
pub trait BridgeHost {
    /// The active tab of `view` as the bridge's opaque document key.
    fn active_document(&self, view: ViewId) -> Option<DocKey>;

    /// The full seed text of `key`'s document (Phase A view binding:
    /// the engine document is seeded from the app document when the
    /// buffer switches; Phase B collapses this into the engine-native
    /// document).
    fn document_text(&self, key: DocKey) -> Option<Vec<u8>>;

    /// True when `key`'s tab is dirty (the app owns the savepoint;
    /// `SCI_GETMODIFY` answers from here).
    fn is_dirty(&self, key: DocKey) -> bool;

    /// How patch batches reach the widget (the undo pairing rule).
    fn apply_style(&self) -> ApplyStyle {
        ApplyStyle::WholeBuffer
    }

    /// Push engine-originated patches into the widget and refresh.
    /// The batch must land as one widget transaction so the widget's
    /// undo coalescing matches the engine's undo steps.
    fn apply_patches(&mut self, view: ViewId, patches: &[TextPatch]) -> bool;

    /// Snapshot selection/caret for mirror sync.
    fn selection(&self, view: ViewId) -> SelectionSnapshot;

    /// Apply a plugin-moved selection to the widget.
    fn set_selection(&mut self, view: ViewId, sel: SelectionSnapshot) -> bool;

    /// Bring the caret into view after plugin caret movement.
    fn scroll_caret(&mut self, view: ViewId);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widget_edit_end_offsets() {
        let edit = WidgetEdit::new(4, 9, b"abc");
        assert_eq!(edit.new_end(), 7);
        assert_eq!(edit.old_end, 9);
    }

    #[test]
    fn patch_shapes() {
        // Pure insert, pure delete, replacement.
        assert_eq!(
            TextPatch::new(2, 2, b"x"),
            TextPatch {
                start: 2,
                end: 2,
                insert: b"x".to_vec(),
            }
        );
        assert_eq!(TextPatch::new(2, 5, "").insert, Vec::<u8>::new());
    }

    #[test]
    fn batch_constructors() {
        let typed = WidgetEditBatch::typed(0x61, b"a");
        assert_eq!(typed.performed, performed::USER);
        assert_eq!(typed.typed, Some(0x61));
        assert_eq!(typed.edits.len(), 1);

        let user = WidgetEditBatch::user(vec![WidgetEdit::new(0, 1, b"b")]);
        assert_eq!(user.typed, None);
        assert_eq!(user.performed, performed::USER);
    }

    #[test]
    fn performed_bits_match_upstream() {
        assert_eq!(performed::USER, 0x10);
        assert_eq!(performed::UNDO, 0x20);
        assert_eq!(performed::REDO, 0x40);
    }
}
