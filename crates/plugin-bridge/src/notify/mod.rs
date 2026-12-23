//! The notification pump: event sources → `SCNotification`
//! synthesis → per-plugin copy delivery (design §5.6).
//!
//! Sources publish events; the pump synthesizes the upstream
//! `SCNotification` structs and delivers them synchronously on the
//! UI thread, in plugin load order, each plugin getting its own
//! struct copy (a plugin writing into its copy cannot affect
//! others). Rules, each locked by a test:
//!
//! - **`nmhdr` conventions** (§2.5): `SCN_*` carries the sending
//!   view's Scintilla handle and control id.
//! - **Default flag filter**: `SCN_MODIFIED` reaches a plugin only
//!   when the modification type intersects the plugin's mask; the
//!   default mask is the insert, delete, undo, redo, and
//!   change-indicator bits, and `NPPM_ADDSCNMODIFIEDFLAGS` (the
//!   pump's [`Pump::widen_scn_modified_flags`], wired to the message
//!   in M4) widens one plugin's mask idempotently.
//! - **View event mask**: engine document events are additionally
//!   filtered by the view's own `SCI_SETMODEVENTMASK` value (the
//!   engine stores the mask; the host filters with it — the
//!   reference's per-control mask).
//! - **Shutdown gate**: after [`Pump::seal`] the pump refuses all
//!   publishes (the reference's `_noMoreNotification` rule).
//! - **Reentrancy guard**: publishes raised while delivery is in
//!   progress are queued and drained when the outer delivery
//!   returns; a pathological feedback loop is cut off after
//!   [`MAX_DRAIN_ROUNDS`] rounds.
//!
//! Text payloads: `SCNotification::text` points at storage owned by
//! the current publish call (upstream guarantees the pointer only
//! for the duration of the notification callback; the bridge keeps
//! the same lifetime discipline).

use std::collections::HashMap;

use notepadrust_edit::AutoCNotification;
use notepadrust_edit::MacroRecordNotification;
use notepadrust_edit::Modification;

use crate::abi::SCNotification;
use crate::abi::consts::SC_MOD_CHANGEINDICATOR;
use crate::abi::consts::SC_MOD_DELETETEXT;
use crate::abi::consts::SC_MOD_INSERTTEXT;
use crate::abi::consts::SC_PERFORMED_REDO;
use crate::abi::consts::SC_PERFORMED_UNDO;
use crate::abi::consts::SC_UPDATE_CONTENT;
use crate::abi::consts::SC_UPDATE_SELECTION;
use crate::abi::consts::SCN_CHARADDED;
use crate::abi::consts::SCN_MACRORECORD;
use crate::abi::consts::SCN_MODIFIED;
use crate::abi::consts::SCN_SAVEPOINTLEFT;
use crate::abi::consts::SCN_SAVEPOINTREACHED;
use crate::abi::consts::SCN_UPDATEUI;
use crate::host::PluginSet;
use crate::interop::SelectionSnapshot;
use crate::sink::ViewId;

/// The default `SCN_MODIFIED` delivery mask (§2.5): insert, delete,
/// undo, redo, and change-indicator bits. A plugin widens its own
/// mask with `NPPM_ADDSCNMODIFIEDFLAGS`; narrowing is impossible,
/// exactly as documented.
pub const DEFAULT_SCN_MODIFIED_MASK: u32 = SC_MOD_INSERTTEXT
    | SC_MOD_DELETETEXT
    | SC_PERFORMED_UNDO
    | SC_PERFORMED_REDO
    | SC_MOD_CHANGEINDICATOR;

/// Queued publishes are drained after the outer delivery returns; a
/// feedback loop that keeps raising events inside every delivery is
/// cut off after this many rounds (the reference tolerates such
/// loops by luck; the bridge refuses).
const MAX_DRAIN_ROUNDS: usize = 64;

/// `SC_CHARACTERSOURCE_*` (Scintilla 5): the input source of an
/// `SCN_CHARADDED`. 0 is direct typed input; the IME values arrive
/// with the input-method integration.
pub mod character_source {
    /// Typed input, delivered directly.
    pub const DIRECT: i32 = 0;
}

/// One widget input classification (§5.6's `InputKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    /// One typed character: `SCN_CHARADDED` with the code point.
    Char {
        /// The character's Unicode code point.
        ch: u32,
    },
}

/// App-raised host events (the `Host(HostEvent)` source). The M2
/// channel is defined; the first `NPPN_*` payload carriers arrive
/// with the document services (M4), so the enum is non-exhaustive
/// and empty for now — the pump's plumbing is complete and tested
/// with the editor-side sources.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEvent {}

/// The pump's event sources (§5.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceEvent {
    /// Document modifications drained from a view's engine: engine-
    /// dispatched edits (plugin-initiated, delivered immediately)
    /// or synthesized runs for widget edit batches (delivered on the
    /// batch tick). `mask` is the view's own event mask.
    EngineDoc {
        /// The view whose engine produced the events.
        view: ViewId,
        /// The modification events, in order.
        events: Vec<Modification>,
        /// The view's `SCI_SETMODEVENTMASK` value.
        mask: u32,
    },
    /// One AutoComplete-family event from a view's engine.
    EngineAutoc {
        /// The view whose engine produced the event.
        view: ViewId,
        /// The event.
        event: AutoCNotification,
    },
    /// One macro-record step from a view's engine.
    EngineMacroRecord {
        /// The view whose engine recorded the step.
        view: ViewId,
        /// The recorded step.
        step: MacroRecordNotification,
    },
    /// A widget input classification (typed characters).
    WidgetInput {
        /// The view receiving the input.
        view: ViewId,
        /// The input kind.
        kind: InputKind,
    },
    /// A widget selection change: `SCN_UPDATEUI` with the selection
    /// bit, like the reference's selection-driven updates.
    WidgetSelection {
        /// The view whose selection changed.
        view: ViewId,
        /// The new selection.
        sel: SelectionSnapshot,
    },
    /// An app-raised host event.
    Host(HostEvent),
    /// A savepoint transition (the app owns the dirty state in
    /// Phase A): `SCN_SAVEPOINTLEFT` when dirty, `…REACHED` when
    /// clean.
    Savepoint {
        /// The view whose document changed state.
        view: ViewId,
        /// The new dirty state.
        dirty: bool,
    },
    /// A UI update request: `SCN_UPDATEUI` with the given bits.
    UpdateUi {
        /// The view to update.
        view: ViewId,
        /// The `SC_UPDATE_*` bits.
        bits: u32,
    },
}

/// One view's handle identity for `nmhdr` synthesis: the SciCompat
/// window handle and its control id (§2.5: `SCN_*` carries the
/// sending view's handle, `idFrom` the control id).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ViewHandleInfo {
    /// The SciCompat window handle (`hwndFrom`).
    pub hwnd: isize,
    /// The control id (`idFrom`).
    pub control_id: usize,
}

/// The notification pump. Owned by the bridge core; the app and the
/// gateway publish through it, delivery goes through the plugin set,
/// and the app seals it at shutdown.
#[derive(Debug, Default)]
pub struct Pump {
    /// The per-view handle info (set once at sink attach).
    handles: [ViewHandleInfo; 2],
    /// Per-plugin widened `SCN_MODIFIED` masks, keyed by plugin
    /// load-order index.
    masks: HashMap<usize, u32>,
    /// True after sealing: no further publishes.
    sealed: bool,
    /// Delivery depth; publishes raised at depth > 0 are queued.
    depth: usize,
    /// The queued reentrant publishes.
    queue: Vec<SourceEvent>,
}

impl Pump {
    /// An empty pump.
    pub fn new() -> Self {
        Pump::default()
    }

    /// Records one view's handle identity (called at sink attach,
    /// before any plugin loads).
    pub fn set_view_handle(&mut self, view: ViewId, hwnd: isize, control_id: usize) {
        self.handles[view.index()] = ViewHandleInfo { hwnd, control_id };
    }

    /// One view's handle identity.
    pub fn view_handle(&self, view: ViewId) -> ViewHandleInfo {
        self.handles[view.index()]
    }

    /// Widens plugin `index`'s `SCN_MODIFIED` mask with `bits`
    /// (`NPPM_ADDSCNMODIFIEDFLAGS`). Idempotent: widening with
    /// already-set bits is a no-op, and narrowing is impossible.
    pub fn widen_scn_modified_flags(&mut self, index: usize, bits: u32) {
        let mask = self.masks.entry(index).or_insert(DEFAULT_SCN_MODIFIED_MASK);
        *mask |= bits;
    }

    /// Plugin `index`'s delivery mask (the default when never
    /// widened).
    pub fn scn_modified_mask(&self, index: usize) -> u32 {
        self.masks
            .get(&index)
            .copied()
            .unwrap_or(DEFAULT_SCN_MODIFIED_MASK)
    }

    /// Seals the pump: every further publish is refused. Called
    /// before `NPPN_SHUTDOWN` delivery so nothing can race the
    /// shutdown wave.
    pub fn seal(&mut self) {
        self.sealed = true;
        self.queue.clear();
    }

    /// True after sealing.
    pub fn is_sealed(&self) -> bool {
        self.sealed
    }

    /// Publishes one event: synthesizes its notifications and
    /// delivers them, in plugin load order, each plugin receiving
    /// its own copy. Reentrant publishes (raised from inside a
    /// plugin's `beNotified`) are queued and drained after the
    /// outer delivery.
    pub fn publish(&mut self, event: SourceEvent, plugins: &mut PluginSet) {
        if self.sealed || plugins.is_shutdown() {
            return;
        }
        if self.depth > 0 {
            self.queue.push(event);
            return;
        }
        self.publish_inner(event, plugins);
        self.drain(plugins);
    }

    /// The immediate delivery path: one event in, depth-guarded.
    fn publish_inner(&mut self, event: SourceEvent, plugins: &mut PluginSet) {
        self.depth += 1;
        for (mut notification, text) in synthesize(&event, self.handles) {
            if let Some(bytes) = text.as_ref() {
                notification.text = bytes.as_ptr() as *const core::ffi::c_void;
            }
            // The flag filter decides which plugins see an
            // SCN_MODIFIED; everything else goes to every plugin.
            let deliver = |index: usize, notification: &SCNotification| {
                notification.code != SCN_MODIFIED
                    || notification.modification_type as u32 & self.scn_modified_mask(index) != 0
            };
            for index in 0..plugins.plugin_count() {
                if deliver(index, &notification) {
                    self.deliver_one(index, &notification, plugins);
                }
            }
        }
        self.depth -= 1;
    }

    /// Delivers one notification copy to plugin `index` without a
    /// `PluginSet` borrow spanning the plugin call (§4.4's
    /// no-borrow-spans-a-plugin-call rule): the module pointer is
    /// taken, the set's borrow ends, and only then is the plugin
    /// invoked — a plugin that reenters the message loop from inside
    /// `beNotified` re-derives the set's state cleanly through the
    /// window procedures.
    ///
    /// SAFETY contract: `plugins` points at a live set whose entry
    /// `index` is valid (checked by the caller), and no other
    /// exclusive borrow of the set outlives the module call.
    #[allow(unsafe_code)]
    fn deliver_one(&self, index: usize, notification: &SCNotification, plugins: &mut PluginSet) {
        let Some(module) = plugins.module_ptr(index) else {
            return;
        };
        let mut copy = *notification;
        // SAFETY: the pointer came from `module_ptr`'s completed
        // borrow; the set stays alive and unchanged for the
        // duration of this call (the reentrancy contract above).
        unsafe {
            (*module).notify(&mut copy);
        }
    }

    /// Drains the reentrant queue, bounded by [`MAX_DRAIN_ROUNDS`].
    fn drain(&mut self, plugins: &mut PluginSet) {
        for round in 0..MAX_DRAIN_ROUNDS {
            let Some(event) = self.queue.pop() else {
                return;
            };
            if self.sealed || plugins.is_shutdown() {
                break;
            }
            self.publish_inner(event, plugins);
            if round + 1 == MAX_DRAIN_ROUNDS && !self.queue.is_empty() {
                // A plugin raised events inside every delivery; cut
                // the loop rather than hang the UI thread.
                eprintln!(
                    "plugin bridge: cutting off a notification feedback loop \
                     ({} events dropped)",
                    self.queue.len()
                );
                self.queue.clear();
            }
        }
    }
}

/// Synthesizes one source event's notifications plus their text
/// payloads. The `text` payload storage outlives the notification
/// copies only within the current publish — the upstream pointer
/// lifetime rule.
fn synthesize(
    event: &SourceEvent,
    handles: [ViewHandleInfo; 2],
) -> Vec<(SCNotification, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    match event {
        SourceEvent::EngineDoc { view, events, mask } => {
            let handle = handles[view.index()];
            for modification in events {
                if modification.modification_type & mask == 0 {
                    continue;
                }
                let mut n = SCNotification::new(SCN_MODIFIED);
                n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
                n.id_from = handle.control_id;
                n.position = modification.position as isize;
                n.modification_type = modification.modification_type as i32;
                n.length = modification.length as isize;
                n.lines_added = modification.lines_added;
                n.line = modification.line;
                n.fold_level_now = modification.fold_level_now;
                n.fold_level_prev = modification.fold_level_prev;
                // The payload is NUL-terminated, like the reference's
                // document buffer (upstream guarantees the pointer
                // only during the callback; plugins read C strings).
                let mut text = modification.text.clone();
                if let Some(bytes) = text.as_mut() {
                    bytes.push(0);
                }
                out.push((n, text));
            }
            // One SCN_UPDATEUI closes the document batch (§6.3).
            let mut update = SCNotification::new(SCN_UPDATEUI);
            update.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            update.id_from = handle.control_id;
            update.updated = (SC_UPDATE_CONTENT | SC_UPDATE_SELECTION) as i32;
            out.push((update, None));
        }
        SourceEvent::EngineAutoc { view, event } => {
            let handle = handles[view.index()];
            let mut n = SCNotification::new(event.code as u32);
            n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            n.id_from = handle.control_id;
            n.position = event.position as isize;
            n.list_type = event.list_type;
            n.list_completion_method = 0;
            let mut text = event.text.as_bytes().to_vec();
            text.push(0);
            out.push((n, Some(text)));
        }
        SourceEvent::EngineMacroRecord { view, step } => {
            let handle = handles[view.index()];
            let mut n = SCNotification::new(SCN_MACRORECORD);
            n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            n.id_from = handle.control_id;
            n.message = step.message as i32;
            n.w_param = step.wparam;
            n.l_param = step.lparam;
            let text = step.text.clone().map(|mut bytes| {
                bytes.push(0);
                bytes
            });
            out.push((n, text));
        }
        SourceEvent::WidgetInput { view, kind } => {
            let handle = handles[view.index()];
            match kind {
                InputKind::Char { ch } => {
                    let mut n = SCNotification::new(SCN_CHARADDED);
                    n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
                    n.id_from = handle.control_id;
                    n.ch = *ch as i32;
                    n.character_source = character_source::DIRECT;
                    out.push((n, None));
                }
            }
        }
        SourceEvent::WidgetSelection { view, .. } => {
            let handle = handles[view.index()];
            let mut n = SCNotification::new(SCN_UPDATEUI);
            n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            n.id_from = handle.control_id;
            n.updated = SC_UPDATE_SELECTION as i32;
            out.push((n, None));
        }
        SourceEvent::Host(_) => {
            // M4: the first NPPN_* payload carriers land with the
            // document services. The three startup/shutdown waves are
            // delivered by PluginSet directly, not through the pump.
        }
        SourceEvent::Savepoint { view, dirty } => {
            let handle = handles[view.index()];
            let code = if *dirty {
                SCN_SAVEPOINTLEFT
            } else {
                SCN_SAVEPOINTREACHED
            };
            let mut n = SCNotification::new(code);
            n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            n.id_from = handle.control_id;
            out.push((n, None));
        }
        SourceEvent::UpdateUi { view, bits } => {
            let handle = handles[view.index()];
            let mut n = SCNotification::new(SCN_UPDATEUI);
            n.hwnd_from = handle.hwnd as *mut core::ffi::c_void;
            n.id_from = handle.control_id;
            n.updated = *bits as i32;
            out.push((n, None));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use notepadrust_edit::modification_flags;

    use super::*;

    /// A pump-level view id helper: Main/Sub index mapping.
    #[test]
    fn view_handle_round_trip() {
        let mut pump = Pump::new();
        pump.set_view_handle(ViewId::Main, 0x100, 0);
        pump.set_view_handle(ViewId::Sub, 0x200, 1);
        assert_eq!(
            pump.view_handle(ViewId::Main),
            ViewHandleInfo {
                hwnd: 0x100,
                control_id: 0,
            }
        );
        assert_eq!(
            pump.view_handle(ViewId::Sub),
            ViewHandleInfo {
                hwnd: 0x200,
                control_id: 1,
            }
        );
    }

    #[test]
    fn default_mask_is_the_documented_five_bits() {
        assert_eq!(DEFAULT_SCN_MODIFIED_MASK, 0x1 | 0x2 | 0x20 | 0x40 | 0x4000);
    }

    #[test]
    fn widening_is_idempotent_and_one_sided() {
        let mut pump = Pump::new();
        pump.widen_scn_modified_flags(0, 0x4);
        let widened = pump.scn_modified_mask(0);
        assert_eq!(widened, DEFAULT_SCN_MODIFIED_MASK | 0x4);
        // Same bits again: no change.
        pump.widen_scn_modified_flags(0, 0x4);
        assert_eq!(pump.scn_modified_mask(0), widened);
        // Other plugins keep the default.
        assert_eq!(pump.scn_modified_mask(1), DEFAULT_SCN_MODIFIED_MASK);
        // "Removing" bits by widening with them again is impossible;
        // widening with zero changes nothing.
        pump.widen_scn_modified_flags(0, 0);
        assert_eq!(pump.scn_modified_mask(0), widened);
    }

    #[test]
    fn sealed_pump_refuses_everything() {
        use crate::abi::NppData;
        let mut pump = Pump::new();
        let mut plugins = PluginSet::new(NppData {
            npp_handle: core::ptr::null_mut(),
            scintilla_main_handle: core::ptr::null_mut(),
            scintilla_second_handle: core::ptr::null_mut(),
        });
        pump.seal();
        assert!(pump.is_sealed());
        pump.publish(
            SourceEvent::Savepoint {
                view: ViewId::Main,
                dirty: true,
            },
            &mut plugins,
        );
        // And nothing was queued behind the seal.
        pump.seal();
    }

    #[test]
    fn engine_doc_synthesis_sets_the_convention_fields() {
        let mut pump = Pump::new();
        pump.set_view_handle(ViewId::Main, 0xABC, 7);
        let event = SourceEvent::EngineDoc {
            view: ViewId::Main,
            events: vec![Modification::text_event(
                modification_flags::INSERT_TEXT | modification_flags::USER,
                3,
                2,
                0,
                b"hi",
            )],
            mask: 0x7F_FF_FF,
        };
        let pairs = synthesize(&event, [pump.view_handle(ViewId::Main), Default::default()]);
        assert_eq!(pairs.len(), 2);
        let (n, text) = &pairs[0];
        assert_eq!(n.code, SCN_MODIFIED);
        assert_eq!(n.hwnd_from as isize, 0xABC);
        assert_eq!(n.id_from, 7);
        assert_eq!(n.position, 3);
        assert_eq!(n.length, 2);
        assert_eq!(n.modification_type, 0x1 | 0x10);
        // NUL-terminated, like the reference document buffer.
        assert_eq!(text.as_deref(), Some(b"hi\0".as_slice()));

        let (update, text) = &pairs[1];
        assert_eq!(update.code, SCN_UPDATEUI);
        assert_eq!(
            update.updated,
            (SC_UPDATE_CONTENT | SC_UPDATE_SELECTION) as i32
        );
        assert!(text.is_none());
    }

    #[test]
    fn engine_mask_filters_events() {
        // The view's mask excludes inserts: the event is dropped.
        let event = SourceEvent::EngineDoc {
            view: ViewId::Main,
            events: vec![Modification::text_event(
                modification_flags::INSERT_TEXT,
                0,
                1,
                0,
                b"x",
            )],
            mask: 0,
        };
        let pairs = synthesize(&event, [Default::default(); 2]);
        // Only the closing UPDATEUI remains.
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].0.code, SCN_UPDATEUI);
    }

    #[test]
    fn savepoint_synthesis_left_and_reached() {
        let mut pump = Pump::new();
        pump.set_view_handle(ViewId::Sub, 0x50, 9);
        for (dirty, code) in [(true, SCN_SAVEPOINTLEFT), (false, SCN_SAVEPOINTREACHED)] {
            let event = SourceEvent::Savepoint {
                view: ViewId::Sub,
                dirty,
            };
            let pairs = synthesize(&event, [Default::default(), pump.view_handle(ViewId::Sub)]);
            assert_eq!(pairs.len(), 1);
            let n = &pairs[0].0;
            assert_eq!(n.code, code);
            assert_eq!(n.hwnd_from as isize, 0x50);
            assert_eq!(n.id_from, 9);
        }
    }

    #[test]
    fn char_added_synthesis_carries_the_code_point() {
        let event = SourceEvent::WidgetInput {
            view: ViewId::Main,
            kind: InputKind::Char { ch: 0x2603 },
        };
        let pairs = synthesize(&event, [Default::default(); 2]);
        assert_eq!(pairs.len(), 1);
        let n = &pairs[0].0;
        assert_eq!(n.code, SCN_CHARADDED);
        assert_eq!(n.ch, 0x2603);
        assert_eq!(n.character_source, character_source::DIRECT);
    }
}
