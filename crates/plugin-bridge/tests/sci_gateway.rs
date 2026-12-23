//! M2 gateway conformance tests: the Scintilla gateway's live-state
//! mirror, the undo pairing rule, and the notification pump's
//! delivery semantics — all without Windows, over a scripted host
//! (the application's editor model), a scripted plugin module, and a
//! scripted plugin memory arena.
//!
//! These are the design document's §5.4/§5.6 rules locked by tests,
//! including the M2 acceptance: the three-way undo interleave (user
//! types, plugin edits, the user hits Ctrl+Z twice — the state
//! matches the reference).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use notepadrust_edit::Modification;
use notepadrust_edit::modification_flags;
use npp_plugin_bridge::abi::consts::{
    SC_MOD_INSERTTEXT, SC_PERFORMED_UNDO, SCN_CHARADDED, SCN_MODIFIED, SCN_SAVEPOINTLEFT,
    SCN_UPDATEUI,
};
use npp_plugin_bridge::abi::{NppData, SCNotification};
use npp_plugin_bridge::discovery::PluginCandidate;
use npp_plugin_bridge::host::{FuncItemData, PluginLoader, PluginModule, PluginSet};
use npp_plugin_bridge::interop::performed;
use npp_plugin_bridge::interop::{
    BridgeHost, DocKey, SelectionSnapshot, TextPatch, WidgetEdit, WidgetEditBatch,
};
use npp_plugin_bridge::notify::SourceEvent;
use npp_plugin_bridge::sci::{Bridge, CallMemory};
use npp_plugin_bridge::sink::ViewId;

// Engine message numbers used by the scripted plugin traffic.
const SCI_GETTEXT: u32 = 2182;
const SCI_SETSEL: u32 = 2160;
const SCI_REPLACESEL: u32 = 2170;
const SCI_GETSELTEXT: u32 = 2161;
const SCI_UNDO: u32 = 2176;
const SCI_GETMODIFY: u32 = 2159;
const SCI_GETTEXTRANGE: u32 = 2162;
const SCI_FINDTEXT: u32 = 2150;
const SCI_APPENDTEXT: u32 = 2282;

// ------------------------------------------------------------------
// The scripted plugin memory
// ------------------------------------------------------------------

/// An address-keyed byte arena standing in for the plugin's address
/// space: the gateway reads input and writes output through it.
struct ScriptedMemory {
    arena: HashMap<isize, Rc<RefCell<Vec<u8>>>>,
    next: isize,
}

impl ScriptedMemory {
    fn new() -> Self {
        ScriptedMemory {
            arena: HashMap::new(),
            next: 0x1_0000,
        }
    }

    /// Stores bytes and returns their address.
    fn store(&mut self, bytes: &[u8]) -> isize {
        let address = self.next;
        self.next += 0x100;
        self.arena
            .insert(address, Rc::new(RefCell::new(bytes.to_vec())));
        address
    }

    /// Stores a NUL-terminated string.
    fn store_z(&mut self, text: &[u8]) -> isize {
        let mut bytes = text.to_vec();
        bytes.push(0);
        self.store(&bytes)
    }

    /// Reads back what the gateway wrote at `address`.
    fn read_back(&self, address: isize) -> Vec<u8> {
        self.arena
            .get(&address)
            .expect("address exists")
            .borrow()
            .clone()
    }
}

impl CallMemory for ScriptedMemory {
    fn read_bytes(&self, ptr: isize, len: usize) -> Option<Vec<u8>> {
        let cell = self.arena.get(&ptr)?;
        let bytes = cell.borrow();
        bytes.get(..len).map(|slice| slice.to_vec())
    }

    fn read_z_bytes(&self, ptr: isize, max: usize) -> Option<Vec<u8>> {
        let cell = self.arena.get(&ptr)?;
        let bytes = cell.borrow();
        let end = bytes
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(bytes.len())
            .min(max);
        Some(bytes[..end].to_vec())
    }

    fn write_bytes(&mut self, ptr: isize, bytes: &[u8]) -> bool {
        // Find the allocation covering the target range (the
        // match-range write-back lands at an offset inside the
        // caller's struct).
        let hit = self
            .arena
            .iter()
            .find(|(base, cell)| {
                **base <= ptr
                    && ptr + (bytes.len() as isize) <= **base + (cell.borrow().len() as isize)
            })
            .map(|(base, _)| *base);
        let Some(base) = hit else {
            return false;
        };
        let cell = self.arena.get(&base).expect("just found");
        let mut buffer = cell.borrow_mut();
        let offset = (ptr - base) as usize;
        if buffer.len() < offset + bytes.len() {
            buffer.resize(offset + bytes.len(), 0);
        }
        buffer[offset..offset + bytes.len()].copy_from_slice(bytes);
        true
    }
}

// ------------------------------------------------------------------
// The scripted host (the application's editor model)
// ------------------------------------------------------------------

struct HostDoc {
    text: Vec<u8>,
    dirty: bool,
}

/// One widget transaction on the modeled undo stack: the edits the
/// transaction applied and the edits the app emits when the user
/// undoes it (the inverses, reversed).
struct WidgetTxn {
    undo_edits: Vec<WidgetEdit>,
}

/// The application's editor, modeled exactly as far as the bridge
/// contract reaches: per-view active document, text, selection, and
/// a transactional undo stack.
struct ScriptedHost {
    docs: Vec<HostDoc>,
    active: [Option<DocKey>; 2],
    selection: [SelectionSnapshot; 2],
    undo_stack: Vec<WidgetTxn>,
    /// Whether patch batches land as one whole-buffer replacement
    /// (the application's shape) or as per-patch edits.
    whole_buffer: bool,
    /// Every patch batch the bridge pushed, (view, patches).
    applied: Vec<(ViewId, Vec<TextPatch>)>,
    /// The number of scroll requests.
    scrolls: usize,
    /// Set-selection calls, in order.
    selections_set: Vec<(ViewId, SelectionSnapshot)>,
}

impl ScriptedHost {
    fn new() -> Self {
        ScriptedHost {
            docs: Vec::new(),
            active: [None, None],
            selection: [SelectionSnapshot::default(); 2],
            undo_stack: Vec::new(),
            whole_buffer: false,
            applied: Vec::new(),
            scrolls: 0,
            selections_set: Vec::new(),
        }
    }

    /// Creates a document and makes it the active tab of the view.
    fn open(&mut self, text: &[u8], view: ViewId) -> DocKey {
        let key = DocKey(self.docs.len() as u64 + 1);
        self.docs.push(HostDoc {
            text: text.to_vec(),
            dirty: false,
        });
        self.active[view.index()] = Some(key);
        key
    }

    /// The active document's text.
    fn text(&self, view: ViewId) -> Vec<u8> {
        self.active[view.index()]
            .and_then(|key| self.docs.get(key.0 as usize - 1))
            .map(|doc| doc.text.clone())
            .unwrap_or_default()
    }

    fn mark_dirty(&mut self, view: ViewId) -> bool {
        let Some(key) = self.active[view.index()] else {
            return false;
        };
        let doc = &mut self.docs[key.0 as usize - 1];
        let was = doc.dirty;
        doc.dirty = true;
        was != doc.dirty
    }

    /// The user types one character at the caret.
    fn type_char(&mut self, view: ViewId, code_point: u32, bytes: &[u8]) -> WidgetEditBatch {
        let caret = self.selection[view.index()].caret;
        let index = self.key_index(view);
        let edit = WidgetEdit::new(caret, caret, bytes);
        apply_edit_to(&mut self.docs[index].text, &edit);
        // Typing advances the caret (the widget's own behavior).
        let after = caret + bytes.len();
        self.selection[view.index()] = SelectionSnapshot {
            caret: after,
            anchor: after,
        };
        let txn = WidgetTxn {
            undo_edits: vec![WidgetEdit::new(caret, caret + bytes.len(), "")],
        };
        self.undo_stack.push(txn);
        self.mark_dirty(view);
        WidgetEditBatch {
            edits: vec![edit],
            performed: performed::USER,
            typed: Some(code_point),
        }
    }

    fn key_index(&self, view: ViewId) -> usize {
        self.active[view.index()].expect("document bound").0 as usize - 1
    }

    /// The user hits Ctrl+Z: the widget pops its undo stack and the
    /// app emits the transaction's undo edits as one batch.
    fn widget_undo(&mut self, view: ViewId) -> Option<WidgetEditBatch> {
        let txn = self.undo_stack.pop()?;
        let index = self.key_index(view);
        for edit in &txn.undo_edits {
            apply_edit_to(&mut self.docs[index].text, edit);
        }
        Some(WidgetEditBatch {
            edits: txn.undo_edits,
            performed: performed::UNDO,
            typed: None,
        })
    }

    /// The last patch batch the bridge applied (for assertions).
    fn last_patches(&self) -> Vec<TextPatch> {
        self.applied
            .last()
            .map(|(_, p)| p.clone())
            .unwrap_or_default()
    }
}

impl BridgeHost for ScriptedHost {
    fn active_document(&self, view: ViewId) -> Option<DocKey> {
        self.active[view.index()]
    }

    fn document_text(&self, key: DocKey) -> Option<Vec<u8>> {
        self.docs
            .get(key.0 as usize - 1)
            .map(|doc| doc.text.clone())
    }

    fn is_dirty(&self, key: DocKey) -> bool {
        self.docs
            .get(key.0 as usize - 1)
            .map(|doc| doc.dirty)
            .unwrap_or(false)
    }

    fn apply_style(&self) -> npp_plugin_bridge::interop::ApplyStyle {
        if self.whole_buffer {
            npp_plugin_bridge::interop::ApplyStyle::WholeBuffer
        } else {
            npp_plugin_bridge::interop::ApplyStyle::PerPatch
        }
    }

    fn apply_patches(&mut self, view: ViewId, patches: &[TextPatch]) -> bool {
        // One widget transaction: the patches are sequential in
        // evolving coordinates (the app's edit contract), so they
        // apply in order; the undo inverses are recorded from the
        // pre-edit text and replayed in reverse (the widget's undo
        // contract).
        let index = match self.active[view.index()] {
            Some(key) => key.0 as usize - 1,
            None => return false,
        };
        let original = self.docs[index].text.clone();
        if self.whole_buffer {
            // The application's shape: the patches are folded into the
            // text and the whole document is replaced as one
            // transaction; the widget's undo emits one whole-range
            // edit.
            let mut text = original.clone();
            for patch in patches {
                let patch = patch.clone();
                apply_patch_to(&mut text, &patch);
            }
            let undo_edits = vec![WidgetEdit::new(0, text.len(), original)];
            self.docs[index].text = text;
            self.undo_stack.push(WidgetTxn { undo_edits });
            self.applied.push((view, patches.to_vec()));
            self.mark_dirty(view);
            return true;
        }
        let mut removed: Vec<Vec<u8>> = Vec::with_capacity(patches.len());
        for patch in patches {
            removed.push(self.docs[index].text[patch.start..patch.end].to_vec());
            let patch = patch.clone();
            apply_patch_to(&mut self.docs[index].text, &patch);
        }
        let undo_edits = patches
            .iter()
            .zip(removed.iter())
            .rev()
            .map(|(patch, removed)| {
                WidgetEdit::new(
                    patch.start,
                    patch.start + patch.insert.len(),
                    removed.clone(),
                )
            })
            .collect();
        self.undo_stack.push(WidgetTxn { undo_edits });
        self.applied.push((view, patches.to_vec()));
        self.mark_dirty(view);
        true
    }

    fn selection(&self, view: ViewId) -> SelectionSnapshot {
        self.selection[view.index()]
    }

    fn set_selection(&mut self, view: ViewId, sel: SelectionSnapshot) -> bool {
        self.selection[view.index()] = sel;
        self.selections_set.push((view, sel));
        true
    }

    fn scroll_caret(&mut self, view: ViewId) {
        let _ = view;
        self.scrolls += 1;
    }
}

/// Applies one edit to a byte buffer.
fn apply_edit_to(text: &mut Vec<u8>, edit: &WidgetEdit) {
    let end = edit.old_end.min(text.len());
    let start = edit.start.min(end);
    text.splice(start..end, edit.text.iter().copied());
}

/// Applies one patch to a byte buffer.
fn apply_patch_to(text: &mut Vec<u8>, patch: &TextPatch) {
    text.splice(patch.start..patch.end, patch.insert.iter().copied());
}

// ------------------------------------------------------------------
// The scripted plugin
// ------------------------------------------------------------------

/// Everything the scripted plugin observed, shared with the test.
#[derive(Default)]
struct PluginObservations {
    /// Full notification records: (code, position, length,
    /// modification_type, text bytes).
    notified: Vec<(u32, isize, isize, i32, Vec<u8>)>,
}

/// A plugin module that records every notification copy it receives
/// (including the `text` payload, copied during the callback — the
/// upstream pointer lifetime).
#[derive(Clone)]
struct RecordingPlugin {
    log: Rc<RefCell<PluginObservations>>,
}

impl RecordingPlugin {
    fn new(log: &Rc<RefCell<PluginObservations>>) -> Self {
        RecordingPlugin {
            log: Rc::clone(log),
        }
    }
}

impl PluginModule for RecordingPlugin {
    fn is_unicode(&mut self) -> bool {
        true
    }

    fn set_info(&mut self, _data: &NppData) {}

    fn name(&mut self) -> Option<String> {
        Some("Recorder".to_string())
    }

    fn funcs(&mut self) -> Option<Vec<FuncItemData>> {
        Some(vec![FuncItemData {
            name: "Do nothing".to_string(),
            callable: true,
            init_checked: false,
            shortcut: None,
        }])
    }

    fn set_cmd_id(&mut self, _index: usize, _cmd_id: i32) -> bool {
        true
    }

    fn notify(&mut self, notification: &mut SCNotification) {
        // SAFETY: the pump guarantees the `text` pointer for the
        // duration of this callback (the publish-owned storage).
        let text = if notification.text.is_null() {
            Vec::new()
        } else {
            #[allow(unsafe_code)]
            unsafe {
                std::ffi::CStr::from_ptr(notification.text.cast())
                    .to_bytes()
                    .to_vec()
            }
        };
        self.log.borrow_mut().notified.push((
            notification.code,
            notification.position,
            notification.length,
            notification.modification_type,
            text,
        ));
    }

    fn message_proc(&mut self, _message: u32, _w_param: usize, _l_param: isize) -> isize {
        0
    }

    fn invoke(&mut self, _index: usize) -> bool {
        true
    }
}

/// A loader that hands out the recording plugin.
struct RecordingLoader {
    plugin: RecordingPlugin,
}

impl PluginLoader for RecordingLoader {
    fn load(
        &mut self,
        _candidate: &PluginCandidate,
    ) -> Result<Box<dyn PluginModule>, npp_plugin_bridge::host::LoadError> {
        Ok(Box::new(self.plugin.clone()))
    }
}

// ------------------------------------------------------------------
// The harness
// ------------------------------------------------------------------

struct Harness {
    bridge: Bridge,
    plugins: PluginSet,
    host: ScriptedHost,
    memory: ScriptedMemory,
    log: Rc<RefCell<PluginObservations>>,
}

impl Harness {
    fn new() -> Self {
        let log = Rc::new(RefCell::new(PluginObservations::default()));
        let plugin = RecordingPlugin::new(&log);
        let mut plugins = PluginSet::new(NppData {
            npp_handle: 0x11 as *mut core::ffi::c_void,
            scintilla_main_handle: 0x22 as *mut core::ffi::c_void,
            scintilla_second_handle: 0x33 as *mut core::ffi::c_void,
        });
        let mut loader = RecordingLoader { plugin };
        plugins
            .load(
                &mut loader,
                &PluginCandidate {
                    dll_path: PathBuf::from("/plugins/Recorder/Recorder.dll"),
                    folder_name: "Recorder".to_string(),
                },
            )
            .expect("loads");
        plugins.notify_ready();
        let mut bridge = Bridge::new();
        bridge.notify.set_view_handle(ViewId::Main, 0x22, 0);
        bridge.notify.set_view_handle(ViewId::Sub, 0x33, 1);
        Harness {
            bridge,
            plugins,
            host: ScriptedHost::new(),
            memory: ScriptedMemory::new(),
            log,
        }
    }

    /// Opens a document in the main view and binds the mirror.
    fn open(&mut self, text: &[u8]) {
        self.host.open(text, ViewId::Main);
        self.bridge.rebind(&mut self.host, ViewId::Main);
    }

    /// Sends one SCI message through the gateway's four steps.
    fn send(&mut self, msg: u32, w: usize, l: isize) -> isize {
        self.send_view(ViewId::Main, msg, w, l)
    }

    fn send_view(&mut self, view: ViewId, msg: u32, w: usize, l: isize) -> isize {
        let mut call = self
            .bridge
            .prepare(&mut self.host, view, msg, w, l, &self.memory);
        let result = self.bridge.dispatch(
            &mut self.host,
            &mut self.plugins,
            view,
            msg,
            w,
            l,
            &mut call,
        );
        let flushed = call.flush(result, &mut self.memory);
        assert!(flushed, "output write-back failed for message {msg}");
        self.bridge.after_dispatch(&mut self.plugins, view);
        result
    }

    /// Pushes a user-typed character.
    fn type_char(&mut self, code_point: u32, bytes: &[u8]) {
        let batch = self.host.type_char(ViewId::Main, code_point, bytes);
        self.push(batch);
    }

    /// Pushes one widget edit batch.
    fn push(&mut self, batch: WidgetEditBatch) {
        self.bridge
            .observe_widget_edits(&mut self.plugins, ViewId::Main, &batch);
    }

    /// The user hits Ctrl+Z in the widget.
    fn widget_undo(&mut self) {
        let batch = self.host.widget_undo(ViewId::Main).expect("txn to undo");
        self.push(batch);
    }

    /// The engine's text (the mirror).
    fn engine_text(&self) -> Vec<u8> {
        self.bridge.engine_text(ViewId::Main)
    }

    /// The notifications the plugin received, filtered to a code.
    fn notified(&self, code: u32) -> Vec<(isize, isize, i32, Vec<u8>)> {
        self.log
            .borrow()
            .notified
            .iter()
            .filter(|(c, ..)| *c == code)
            .map(|(_, position, length, modification_type, text)| {
                (*position, *length, *modification_type, text.clone())
            })
            .collect()
    }

    /// All notification codes in delivery order.
    fn codes(&self) -> Vec<u32> {
        self.log
            .borrow()
            .notified
            .iter()
            .map(|(c, ..)| *c)
            .collect()
    }
}

// ------------------------------------------------------------------
// Tests
// ------------------------------------------------------------------

#[test]
fn plugin_edits_reach_the_widget_and_it_observes_them() {
    let mut harness = Harness::new();
    harness.open(b"Hello");

    // The plugin selects "Hello" and replaces it.
    assert_eq!(harness.send(SCI_SETSEL, 0, 5), 0);
    let text_ptr = harness.memory.store_z(b"Goodbye");
    assert_eq!(harness.send(SCI_REPLACESEL, 0, text_ptr), 0);

    // The widget received the patches as one transaction: the
    // engine models a replacement as its delete + insert events
    // (upstream's own decomposition), applied sequentially.
    assert_eq!(
        harness.host.last_patches(),
        vec![TextPatch::new(0, 5, ""), TextPatch::new(0, 0, b"Goodbye")]
    );
    assert_eq!(harness.host.text(ViewId::Main), b"Goodbye".to_vec());
    // The engine mirror agrees.
    assert_eq!(harness.engine_text(), b"Goodbye".to_vec());
    // The plugin's selection change reached the host.
    assert_eq!(harness.host.selection(ViewId::Main).caret, 7);

    // The plugin observed its own edit: the replacement's delete
    // and insert modifications (upstream's own decomposition) and
    // the closing SCN_UPDATEUI.
    let modified = harness.notified(SCN_MODIFIED);
    assert_eq!(modified.len(), 2, "codes: {:?}", harness.codes());
    assert_eq!(modified[0].0, 0); // delete position
    assert_eq!(modified[0].1, 5); // delete length
    assert_eq!(modified[1].0, 0); // insert position
    assert_eq!(modified[1].1, 7); // insert length
    assert_eq!(modified[1].2 as u32, SC_MOD_INSERTTEXT | 0x10); // insert, user-performed
    assert_eq!(modified[1].3, b"Goodbye".to_vec());
    assert_eq!(harness.notified(SCN_UPDATEUI).len(), 1);
}

#[test]
fn typed_characters_publish_char_added_and_modified() {
    let mut harness = Harness::new();
    harness.open(b"ab");
    harness.host.selection[0] = SelectionSnapshot {
        caret: 2,
        anchor: 2,
    };

    harness.type_char(0x63, b"c");

    // The widget text and the queued mirror.
    assert_eq!(harness.host.text(ViewId::Main), b"abc".to_vec());
    assert!(harness.bridge.widget_ahead(ViewId::Main));

    // The plugin saw the typed character and the modification run.
    let chars = harness.notified(SCN_CHARADDED);
    assert_eq!(chars.len(), 1);
    let modified = harness.notified(SCN_MODIFIED);
    assert_eq!(modified.len(), 1);
    assert_eq!(modified[0].0, 2); // position
    assert_eq!(modified[0].1, 1); // length
    assert_eq!(modified[0].3, b"c".to_vec());
}

#[test]
fn the_three_way_undo_interleave() {
    let mut harness = Harness::new();
    harness.open(b"");
    harness.host.selection[0] = SelectionSnapshot {
        caret: 0,
        anchor: 0,
    };

    // 1. The user types "a" then "b" (two transactions, coalesced
    //    onto the widget's undo stack as two steps here).
    harness.type_char(0x61, b"a");
    harness.type_char(0x62, b"b");
    assert_eq!(harness.host.text(ViewId::Main), b"ab".to_vec());

    // 2. The plugin replaces the selection with "XY".
    harness.send(SCI_SETSEL, 0, 2);
    let text_ptr = harness.memory.store_z(b"XY");
    harness.send(SCI_REPLACESEL, 0, text_ptr);
    assert_eq!(harness.host.text(ViewId::Main), b"XY".to_vec());
    assert_eq!(harness.engine_text(), b"XY".to_vec());

    // 3. The user hits Ctrl+Z: the widget undoes the plugin's
    //    transaction; the bridge replays the engine's undo (the
    //    pairing ledger) and the engine lands where the widget is.
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"ab".to_vec());
    assert_eq!(harness.engine_text(), b"ab".to_vec());

    // 4. The user hits Ctrl+Z again: the widget undoes the typed
    //    "b"; the bridge mirrors the edit (lazily — the flush lands
    //    with the next plugin query, exactly the §5.4 model).
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"a".to_vec());
    // A plugin query observes the live text: the mirror has
    // caught up.
    assert_eq!(harness.send(SCI_GETTEXT, 0, 0), 1);
    assert_eq!(harness.engine_text(), b"a".to_vec());

    // The plugin observed the whole sequence: two CHARADDED, the
    // insert runs, its own edit, and the undo-flagged modifications
    // for both Ctrl+Z steps.
    assert_eq!(harness.notified(SCN_CHARADDED).len(), 2);
    let undos = harness
        .notified(SCN_MODIFIED)
        .iter()
        .filter(|(_, _, flags, _)| *flags as u32 & SC_PERFORMED_UNDO != 0)
        .count();
    // First Ctrl+Z: the engine's undo events (before + applied).
    // Second Ctrl+Z: the DTO-synthesized delete with the UNDO bit.
    assert!(undos >= 2, "undo-flagged notifications: {undos}");

    // 5. A plugin-initiated SCI_UNDO is a no-op now: the engine's
    //    only step was already replayed, and user edits are the
    //    widget's transactions (Phase A's undo rule).
    harness.send(SCI_UNDO, 0, 0);
    assert_eq!(harness.host.text(ViewId::Main), b"a".to_vec());
    assert_eq!(harness.engine_text(), b"a".to_vec());
}

#[test]
fn plugin_undo_is_translated_to_widget_patches() {
    let mut harness = Harness::new();
    harness.open(b"Hello");

    // The plugin appends "XY" (an undoable engine step).
    let text_ptr = harness.memory.store(b"XY");
    harness.send(SCI_APPENDTEXT, 2, text_ptr);
    assert_eq!(harness.host.text(ViewId::Main), b"HelloXY".to_vec());

    // The plugin undoes: the engine step is reversed, the widget
    // follows through a patch transaction.
    harness.send(SCI_UNDO, 0, 0);
    assert_eq!(harness.host.text(ViewId::Main), b"Hello".to_vec());
    assert_eq!(harness.engine_text(), b"Hello".to_vec());

    // The undo's modification reached the plugin with the UNDO bit.
    let undos = harness
        .notified(SCN_MODIFIED)
        .iter()
        .filter(|(_, _, flags, _)| *flags as u32 & SC_PERFORMED_UNDO != 0)
        .count();
    assert!(undos >= 1);

    // And the widget's undo stack has both transactions, so Ctrl+Z
    // steps back through them.
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"HelloXY".to_vec());
    assert_eq!(harness.engine_text(), b"HelloXY".to_vec());
}

#[test]
fn lazy_mirror_flush_before_plugin_queries() {
    let mut harness = Harness::new();
    harness.open(b"base");
    harness.host.selection[0] = SelectionSnapshot {
        caret: 4,
        anchor: 4,
    };

    // The user types; the engine has not seen the edit yet.
    harness.type_char(0x21, b"!");
    assert!(harness.bridge.widget_ahead(ViewId::Main));

    // A plugin query flushes the mirror first.
    assert_eq!(harness.send(SCI_GETTEXT, 0, 0), 5);
    assert!(!harness.bridge.widget_ahead(ViewId::Main));

    // The engine answers with the live text.
    let buffer = harness.memory.store(&[0u8; 6]);
    let copied = harness.send(SCI_GETTEXT, 6, buffer);
    assert_eq!(copied, 5);
    assert_eq!(harness.memory.read_back(buffer), b"base!\0".to_vec());
}

#[test]
fn selection_mirror_before_getseltext() {
    let mut harness = Harness::new();
    harness.open(b"Hello world");
    // The widget's selection (not yet in the engine).
    harness.host.selection[0] = SelectionSnapshot {
        caret: 11,
        anchor: 6,
    };

    let buffer = harness.memory.store(&[0u8; 8]);
    let copied = harness.send(SCI_GETSELTEXT, 0, buffer);
    assert_eq!(copied, 5);
    assert_eq!(harness.memory.read_back(buffer)[..6], b"world\0"[..]);
}

#[test]
fn gettext_length_query_vs_buffer() {
    let mut harness = Harness::new();
    harness.open(b"Hello");

    // The length query: zero wparam returns the length, no output.
    assert_eq!(harness.send(SCI_GETTEXT, 0, 0), 5);

    // The buffer copy: wparam is the capacity; the terminator is
    // included, the copied length returned.
    let buffer = harness.memory.store(&[0u8; 3]);
    assert_eq!(harness.send(SCI_GETTEXT, 3, buffer), 2);
    assert_eq!(harness.memory.read_back(buffer), b"He\0".to_vec());
}

#[test]
fn textrange_struct_io_round_trip() {
    let mut harness = Harness::new();
    harness.open(b"Hello, bridge");

    // Sci_TextRange { chrg: {3, 10}, lpstrText: buf }.
    let text_buffer = harness.memory.store(&[0u8; 8]);
    let mut tr = vec![0u8; 16];
    tr[0..4].copy_from_slice(&3i32.to_le_bytes());
    tr[4..8].copy_from_slice(&10i32.to_le_bytes());
    tr[8..16].copy_from_slice(&text_buffer.to_le_bytes());
    let tr_ptr = harness.memory.store(&tr);

    let copied = harness.send(SCI_GETTEXTRANGE, 0, tr_ptr);
    assert_eq!(copied, 7);
    assert_eq!(harness.memory.read_back(text_buffer), b"lo, bri\0".to_vec());
}

#[test]
fn findtext_struct_io_round_trip() {
    let mut harness = Harness::new();
    harness.open(b"the needle in the haystack");

    // Sci_TextToFind { chrg: {0, -1}, lpstrText: "needle", chrgText }.
    let pattern = harness.memory.store_z(b"needle");
    let mut ttf = vec![0u8; 24];
    ttf[0..4].copy_from_slice(&0i32.to_le_bytes());
    ttf[4..8].copy_from_slice(&(-1i32).to_le_bytes());
    ttf[8..16].copy_from_slice(&pattern.to_le_bytes());
    let ttf_ptr = harness.memory.store(&ttf);

    let result = harness.send(SCI_FINDTEXT, 0, ttf_ptr);
    assert_eq!(result, 4);
    let written = harness.memory.read_back(ttf_ptr);
    let chrg_text = i32::from_le_bytes(written[16..20].try_into().unwrap());
    let chrg_text_end = i32::from_le_bytes(written[20..24].try_into().unwrap());
    assert_eq!((chrg_text, chrg_text_end), (4, 10));

    // A miss writes nothing and returns -1.
    let missing = harness.memory.store_z(b"absent");
    let mut ttf = vec![0u8; 24];
    ttf[0..4].copy_from_slice(&0i32.to_le_bytes());
    ttf[4..8].copy_from_slice(&(-1i32).to_le_bytes());
    ttf[8..16].copy_from_slice(&missing.to_le_bytes());
    let ttf_ptr = harness.memory.store(&ttf);
    let before = harness.memory.read_back(ttf_ptr);
    assert_eq!(harness.send(SCI_FINDTEXT, 0, ttf_ptr), -1);
    assert_eq!(harness.memory.read_back(ttf_ptr), before);
}

#[test]
fn getmodify_answers_from_the_host() {
    let mut harness = Harness::new();
    harness.open(b"clean");
    assert_eq!(harness.send(SCI_GETMODIFY, 0, 0), 0);

    // The user types: the app's tab flips dirty (the host is the
    // authority), the engine's mirror says the same.
    harness.type_char(0x61, b"a");
    assert_eq!(harness.send(SCI_GETMODIFY, 0, 0), 1);
}

#[test]
fn savepoint_transitions_publish() {
    let mut harness = Harness::new();
    harness.open(b"text");
    harness.type_char(0x61, b"a");
    // The app reports the dirty flip.
    harness
        .bridge
        .observe_savepoint(&mut harness.plugins, ViewId::Main, true);
    let left = harness.notified(SCN_SAVEPOINTLEFT);
    assert_eq!(left.len(), 1);
}

#[test]
fn default_flag_filter_and_widening() {
    let mut harness = Harness::new();
    harness.open(b"text");

    // An out-of-filter event (change-style only) is not delivered
    // with the default mask.
    let event = SourceEvent::EngineDoc {
        view: ViewId::Main,
        events: vec![Modification::new(modification_flags::CHANGE_STYLE)],
        mask: 0x7F_FF_FF,
    };
    harness
        .bridge
        .notify
        .publish(event.clone(), &mut harness.plugins);
    assert_eq!(harness.notified(SCN_MODIFIED).len(), 0);

    // Widening the mask turns it on for that plugin.
    harness
        .bridge
        .notify
        .widen_scn_modified_flags(0, modification_flags::CHANGE_STYLE);
    harness.bridge.notify.publish(event, &mut harness.plugins);
    assert_eq!(harness.notified(SCN_MODIFIED).len(), 1);

    // In-filter events pass by default.
    let insert = SourceEvent::EngineDoc {
        view: ViewId::Main,
        events: vec![Modification::text_event(
            modification_flags::INSERT_TEXT,
            0,
            1,
            0,
            b"x",
        )],
        mask: 0x7F_FF_FF,
    };
    harness.bridge.notify.publish(insert, &mut harness.plugins);
    assert_eq!(harness.notified(SCN_MODIFIED).len(), 2);
}

#[test]
fn rebind_reseeds_the_mirror() {
    let mut harness = Harness::new();
    harness.open(b"first");
    assert_eq!(harness.engine_text(), b"first".to_vec());

    // A second tab becomes active; the mirror re-seeds.
    harness.host.open(b"second document", ViewId::Main);
    harness.bridge.rebind(&mut harness.host, ViewId::Main);
    assert_eq!(harness.engine_text(), b"second document".to_vec());

    // And the plugin query reads the new document.
    assert_eq!(harness.send(SCI_GETTEXT, 0, 0), 15);
}

#[test]
fn sealed_pump_stops_delivery() {
    let mut harness = Harness::new();
    harness.open(b"text");
    // `notify_ready` already reached the plugin through the set's
    // direct wave (not the pump); the seal must stop everything
    // after it.
    let before = harness.codes().len();
    harness.bridge.notify.seal();
    harness.type_char(0x61, b"a");
    assert_eq!(harness.codes().len(), before);
}

#[test]
fn engine_matches_widget_after_multi_patch_plugin_edit() {
    // A begin/end-undo-action group produces several patches in one
    // transaction: the widget and engine stay in lockstep.
    let mut harness = Harness::new();
    harness.open(b"one two three");

    harness.send(2078, 0, 0); // SCI_BEGINUNDOACTION
    // Replace "one" with "ONE", "two" with "TWO".
    harness.send(2190, 0, 0); // SCI_SETTARGETSTART
    harness.send(2192, 3, 0); // SCI_SETTARGETEND
    let replacement = harness.memory.store_z(b"ONE");
    harness.send(2194, usize::MAX, replacement); // SCI_REPLACETARGET
    harness.send(2190, 4, 0); // SCI_SETTARGETSTART
    harness.send(2192, 7, 0); // SCI_SETTARGETEND
    let replacement = harness.memory.store_z(b"TWO");
    harness.send(2194, usize::MAX, replacement);
    harness.send(2079, 0, 0); // SCI_ENDUNDOACTION

    assert_eq!(harness.host.text(ViewId::Main), b"ONE TWO three".to_vec());
    assert_eq!(harness.engine_text(), b"ONE TWO three".to_vec());

    // One SCI_UNDO unwinds the whole group; the widget follows.
    harness.send(SCI_UNDO, 0, 0);
    assert_eq!(harness.host.text(ViewId::Main), b"one two three".to_vec());
    assert_eq!(harness.engine_text(), b"one two three".to_vec());

    // And the user's Ctrl+Z steps back over the group transaction.
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"ONE TWO three".to_vec());
    assert_eq!(harness.engine_text(), b"ONE TWO three".to_vec());
}

#[test]
fn whole_buffer_host_undo_interleave() {
    // The application's application style: every patch batch lands
    // as one whole-document replacement, and the widget's undo emits
    // one whole-range edit. The pairing ledger must match that exact
    // shape and replay the engine's undo.
    let mut harness = Harness::new();
    harness.host.whole_buffer = true;
    harness.open(b"");
    harness.host.selection[0] = SelectionSnapshot {
        caret: 0,
        anchor: 0,
    };

    harness.type_char(0x61, b"a");
    harness.type_char(0x62, b"b");
    assert_eq!(harness.host.text(ViewId::Main), b"ab".to_vec());

    // The plugin replaces the selection with "XY".
    harness.send(SCI_SETSEL, 0, 2);
    let text_ptr = harness.memory.store_z(b"XY");
    harness.send(SCI_REPLACESEL, 0, text_ptr);
    assert_eq!(harness.host.text(ViewId::Main), b"XY".to_vec());
    assert_eq!(harness.engine_text(), b"XY".to_vec());

    // One Ctrl+Z: the widget's whole-range undo edit matches the
    // ledger's whole-buffer shape; the engine replays its undo.
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"ab".to_vec());
    assert_eq!(harness.engine_text(), b"ab".to_vec());

    // Two: the typed "b" comes back (the plain mirror path).
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"a".to_vec());
    assert_eq!(harness.send(SCI_GETTEXT, 0, 0), 1);
    assert_eq!(harness.engine_text(), b"a".to_vec());

    // A plugin SCI_UNDO afterwards is a no-op: its step was replayed.
    harness.send(SCI_UNDO, 0, 0);
    assert_eq!(harness.host.text(ViewId::Main), b"a".to_vec());
    assert_eq!(harness.engine_text(), b"a".to_vec());
}

#[test]
fn multi_step_transaction_undo_replays_every_engine_step() {
    // A target-range replace is two engine undo steps (the delete
    // and the insert) in one widget transaction: the ledger's
    // replay steps the engine until it reaches the target — both
    // steps, not just the last one.
    let mut harness = Harness::new();
    harness.host.whole_buffer = true;
    harness.open(b"one two three");

    // The plugin replaces [4..7) through the target range.
    harness.send(2190, 4, 0); // SCI_SETTARGETSTART
    harness.send(2192, 7, 0); // SCI_SETTARGETEND
    let replacement = harness.memory.store_z(b"TWO");
    harness.send(2194, usize::MAX, replacement); // SCI_REPLACETARGET
    assert_eq!(harness.host.text(ViewId::Main), b"one TWO three".to_vec());
    assert_eq!(harness.engine_text(), b"one TWO three".to_vec());

    // The widget undoes the transaction: the whole-buffer shape
    // matches and the engine replays both steps.
    harness.widget_undo();
    assert_eq!(harness.host.text(ViewId::Main), b"one two three".to_vec());
    assert_eq!(harness.engine_text(), b"one two three".to_vec());

    // And the engine's stack is coherent: a plugin SCI_UNDO does
    // nothing further (the steps were replayed by the pairing).
    harness.send(SCI_UNDO, 0, 0);
    assert_eq!(harness.host.text(ViewId::Main), b"one two three".to_vec());
    assert_eq!(harness.engine_text(), b"one two three".to_vec());
}
