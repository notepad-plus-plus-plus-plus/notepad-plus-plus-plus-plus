//! The Scintilla gateway: `SendMessage` → `Editor::dispatch`
//! translation with the live-state sync of Phase A (design §5.4).
//!
//! The plugin's editor messages must operate on the *live, visible*
//! text, which in Phase A lives in the application's editor widget.
//! Each [`ScintillaView`] therefore owns an engine mirror of one
//! view's widget document plus the sync state:
//!
//! - **Forward** (widget → engine): the app pushes widget edit
//!   batches through [`Bridge::observe_widget_edits`]; the edits are
//!   synthesized into notifications immediately (the batch is the
//!   design's idle tick) and queued; the queue is flushed into the
//!   engine lazily, right before the next plugin message, as
//!   no-undo mirror steps (the widget owns those transactions).
//! - **Reverse** (engine → widget): after a plugin message mutates
//!   the engine document, the drained modifications become
//!   [`TextPatch`]es pushed through `BridgeHost::apply_patches` as
//!   one transaction, and the notification pump delivers the
//!   coalesced `SCN_MODIFIED` — the plugin sees its own edit, and so
//!   does the user.
//! - **The undo rule**: widget-originated edits never create engine
//!   undo steps; plugin-originated steps pair one-to-one with the
//!   widget transactions the patches create (the pairing ledger).
//!   A widget undo of a paired transaction is matched exactly and
//!   replayed as the engine's `SCI_UNDO`/`SCI_REDO` — the two stacks
//!   stay coherent, and the reference's interleave semantics (user
//!   types, plugin edits, Ctrl+Z twice) hold.
//!
//! Positions are engine byte offsets end to end (§4.5): the engine
//! document is UTF-8 and `Sci_Position` values need no translation.
//!
//! The [`prepare`]/[`dispatch`]/[`flush_outputs`]/[`after_dispatch`]
//! split is the design's safety property: plugin memory is read
//! before the engine is touched and written back after the engine
//! borrow ends — no plugin pointer is dereferenced while engine or
//! host state is being mutated (§5.4's dispatch mechanics).

use notepadrust_edit::Editor;
use notepadrust_edit::Message;
use notepadrust_edit::MessageIO;
use notepadrust_edit::Modification;
use notepadrust_edit::modification_flags;

use crate::abi::consts::SC_MOD_BEFOREDELETE;
use crate::abi::consts::SC_MOD_BEFOREINSERT;
use crate::abi::consts::SC_PERFORMED_UNDO;
use crate::host::PluginSet;
use crate::interop::ApplyStyle;
use crate::interop::BridgeHost;
use crate::interop::DocKey;
use crate::interop::SelectionSnapshot;
use crate::interop::TextPatch;
use crate::interop::WidgetEdit;
use crate::interop::WidgetEditBatch;
use crate::marshal::text_range;
use crate::notify::InputKind;
use crate::notify::Pump;
use crate::notify::SourceEvent;
use crate::sink::ViewId;

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win;

// Engine message numbers used by the interception points (the
// numbers are the engine enum's locked discriminants; spelled as
// constants so the match sites stay readable).
const SCI_SET_UNDO_COLLECTION: u32 = 2012;
const SCI_SET_SAVE_POINT: u32 = 2014;
const SCI_GET_MODIFY: u32 = 2159;
const SCI_SET_SEL: u32 = 2160;
const SCI_EMPTY_UNDO_BUFFER: u32 = 2175;
const SCI_UNDO: u32 = 2176;
const SCI_REDO: u32 = 2011;
const SCI_START_RECORD: u32 = 3001;
const SCI_STOP_RECORD: u32 = 3000;
const SCI_SET_MOD_EVENT_MASK: u32 = 2359;
const SCI_CAN_UNDO: u32 = 2174;
const SCI_CAN_REDO: u32 = 2016;

/// The undo-pairing replay's step bound: one transaction can span at
/// most this many engine undo steps before the replay gives up (a
/// pathological group; the engine's own stack bounds it well below
/// this in practice).
const MAX_UNDO_STEPS: usize = 16;

/// The upper bound for one NUL-terminated input read (64 MiB): the
/// reference reads until the terminator without a bound; the bridge
/// refuses absurd requests rather than allocate unbounded memory.
const MAX_Z_INPUT: usize = 64 * 1024 * 1024;

/// The engine's default event mask (upstream `EventMaskAll`).
const DEFAULT_EVENT_MASK: u32 = 0x7F_FF_FF;

/// The plugin memory adapter: reads and writes the byte buffers
/// behind message parameters. The Windows layer implements this over
/// the in-process plugin address space; tests implement it over an
/// arena.
pub trait CallMemory {
    /// Reads exactly `len` bytes at `ptr`; `None` when unreadable.
    fn read_bytes(&self, ptr: isize, len: usize) -> Option<Vec<u8>>;
    /// Reads the NUL-terminated byte string at `ptr`, capped at
    /// `max` bytes; `None` when unreadable.
    fn read_z_bytes(&self, ptr: isize, max: usize) -> Option<Vec<u8>>;
    /// Writes `bytes` at `ptr`; false when unwritable.
    fn write_bytes(&mut self, ptr: isize, bytes: &[u8]) -> bool;
}

/// How one message's plugin memory flows through the gateway
/// (the M2 families: text, target, selection queries, autoc lists,
/// word characters; M3 extends the table with search/marker IO).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IoShape {
    /// No plugin memory in either direction.
    None,
    /// NUL-terminated input bytes at `lparam`.
    TextInZ,
    /// `wparam`-sized input bytes at `lparam`.
    TextInSized,
    /// `wparam == usize::MAX` selects the NUL-terminated convention,
    /// otherwise `wparam` sizes the input (`SCI_REPLACETARGET`'s
    /// documented dual convention).
    TextInSizedOrZ,
    /// Output text into the buffer at `lparam`, capacity decided per
    /// message by [`OutCap`].
    TextOut(OutCap),
    /// `Sci_TextRange` struct at `lparam`.
    TextRange { full: bool },
    /// `Sci_TextToFind` struct at `lparam` (`wparam` = flags).
    TextToFind { full: bool },
}

/// How the output capacity for one text-out message is decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutCap {
    /// `wparam` is the buffer capacity (`SCI_GETTEXT`).
    Wparam,
    /// The selected text's length + terminator (`SCI_GETSELTEXT`).
    Selection,
    /// Line `wparam`'s length + terminator (`SCI_GETLINE`).
    Line,
    /// The caret line's length + terminator (`SCI_GETCURLINE`); the
    /// write-back count is precomputed (the engine returns the caret
    /// column, not the copied length).
    CurrentLine,
    /// The target range's length + terminator (`SCI_GETTARGETTEXT`).
    Target,
    /// The document length + terminator (character-set queries).
    Document,
}

/// The classification table. Keyed on the engine's message enum so
/// the table cannot drift from the engine's IO conventions.
fn io_shape(message: Message) -> IoShape {
    use Message as M;
    match message {
        // ---- text in ------------------------------------------------
        M::SetText | M::InsertText | M::ReplaceSel | M::ReplaceTargetRE => IoShape::TextInZ,
        M::ReplaceTarget | M::ReplaceTargetMinimal => IoShape::TextInSizedOrZ,
        M::AddText | M::AppendText | M::ChangeInsertion | M::SearchInTarget => IoShape::TextInSized,
        M::AutoCShow | M::UserListShow | M::AutoCSelect => IoShape::TextInZ,
        M::SetWordChars | M::SetWhitespaceChars | M::SetPunctuationChars => IoShape::TextInZ,
        // ---- text out -----------------------------------------------
        M::GetText => IoShape::TextOut(OutCap::Wparam),
        M::GetSelText => IoShape::TextOut(OutCap::Selection),
        M::GetLine => IoShape::TextOut(OutCap::Line),
        M::GetCurLine => IoShape::TextOut(OutCap::CurrentLine),
        M::GetTargetText => IoShape::TextOut(OutCap::Target),
        M::GetWordChars | M::GetWhitespaceChars | M::GetPunctuationChars => {
            IoShape::TextOut(OutCap::Document)
        }
        // ---- struct IO ----------------------------------------------
        M::GetTextRange => IoShape::TextRange { full: false },
        M::GetTextRangeFull => IoShape::TextRange { full: true },
        M::FindText => IoShape::TextToFind { full: false },
        M::FindTextFull => IoShape::TextToFind { full: true },
        // Everything else is a value message: pure wparam/lparam.
        _ => IoShape::None,
    }
}

/// True when the message reads selection or caret state — the
/// selection mirror runs before these (§5.4: mirrored on demand from
/// `BridgeHost::selection` right before any plugin query that reads
/// them).
fn reads_selection(message: Message) -> bool {
    use Message as M;
    matches!(
        message,
        M::GetCurrentPos
            | M::GetAnchor
            | M::GetSelectionStart
            | M::GetSelectionEnd
            | M::GetSelText
            | M::GetCurLine
            | M::ReplaceSel
            | M::ReplaceRectangular
            | M::SelectionDuplicate
    )
}

/// True when the message moves the caret or selection visibly — the
/// reverse selection push plus `scroll_caret` runs after these.
fn moves_selection(message: Message) -> bool {
    use Message as M;
    matches!(
        message,
        M::SetCurrentPos
            | M::SetAnchor
            | M::SetSel
            | M::SetSelectionStart
            | M::SetSelectionEnd
            | M::GotoPos
            | M::GotoLine
            | M::SelectAll
            | M::ReplaceSel
            | M::Undo
            | M::Redo
            | M::InsertText
            | M::DeleteRange
            | M::SetText
            | M::ClearAll
            | M::ReplaceTarget
            | M::ReplaceTargetRE
            | M::ReplaceTargetMinimal
    )
}

/// One prepared message: the input bytes read from plugin memory
/// before dispatch, the output buffer sized for the message, and the
/// write-back plan resolved after dispatch.
pub struct PreparedCall {
    message: u32,
    input: Vec<u8>,
    output: Vec<u8>,
    writeback: Option<WriteBack>,
    /// The precomputed copied-length for messages whose return value
    /// is not the copied length (`SCI_GETCURLINE`).
    precomputed_copied: Option<usize>,
}

/// Where the engine's output bytes go after dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteBack {
    /// Output text (+ terminator) to the buffer at `lparam`.
    TextToLParam { ptr: isize },
    /// Output text (+ terminator) to the `lpstrText` inside the
    /// caller's `Sci_TextRange` struct.
    TextToStructBuffer { ptr: isize },
    /// The match range bytes into the `chrgText` field of the
    /// caller's `Sci_TextToFind` struct.
    MatchToStruct { ptr: isize, size: usize },
}

impl PreparedCall {
    /// The message being prepared.
    pub fn message(&self) -> u32 {
        self.message
    }

    /// The input bytes gathered for the engine (diagnostics and
    /// tests).
    pub fn input(&self) -> &[u8] {
        &self.input
    }

    /// Writes the engine's output back into plugin memory. Runs
    /// after [`Bridge::dispatch`], never during: no plugin pointer
    /// is touched while engine or host state is borrowed (§5.4).
    pub fn flush(&mut self, result: isize, memory: &mut dyn CallMemory) -> bool {
        let Some(plan) = self.writeback else {
            return true;
        };
        match plan {
            WriteBack::TextToLParam { ptr } | WriteBack::TextToStructBuffer { ptr } => {
                // The engine NUL-terminates its output; the copied
                // count is the return value (GetText, GetLine,
                // GetSelText, GetTextRange families) or the
                // precomputed length (GetCurLine).
                let copied = self.precomputed_copied.unwrap_or(result.max(0) as usize);
                if self.output.len() < copied + 1 {
                    return false;
                }
                memory.write_bytes(ptr, &self.output[..copied + 1])
            }
            WriteBack::MatchToStruct { ptr, size } => {
                if result < 0 {
                    // No match: nothing is written, like upstream.
                    return true;
                }
                if self.output.len() < size {
                    return false;
                }
                memory.write_bytes(ptr, &self.output[..size])
            }
        }
    }
}

/// One pairing-ledger entry: a widget transaction the engine's undo
/// history stands behind. When the user undoes this transaction, the
/// bridge replays the engine-side counterpart instead of mirroring.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LedgerEntry {
    /// What the engine must do when the widget undoes this
    /// transaction: `SCI_UNDO` for forward steps (and redos),
    /// `SCI_REDO` for undo-produced transactions.
    engine_action: u32,
    /// The exact edit batch the app emits when the widget undoes
    /// this transaction (the inverse of the applied patches, in
    /// reverse order).
    undo_edits: Vec<WidgetEdit>,
}

/// The per-view mirror state.
struct ScintillaView {
    engine: Editor,
    /// The document this engine mirrors (`None` until the first
    /// bind).
    buffer: Option<DocKey>,
    /// Widget edits not yet flushed into the engine. Positions in
    /// this queue are per-batch evolving coordinates (the app's
    /// `InputEditsEvent` contract: each edit's positions are
    /// relative to the document after the preceding edits), and the
    /// engine state evolves identically as they apply.
    pending: Vec<WidgetEdit>,
    /// True while the engine is mid-mirror (undo collection off).
    mirroring: bool,
    /// The pairing ledger (§ "the undo rule").
    ledger: Vec<LedgerEntry>,
    /// The view's `SCI_SETMODEVENTMASK` value.
    event_mask: u32,
    /// The engine's recording flag, tracked by interception.
    recording: bool,
}

impl ScintillaView {
    fn new() -> Self {
        ScintillaView {
            engine: Editor::new(),
            buffer: None,
            pending: Vec::new(),
            mirroring: false,
            ledger: Vec::new(),
            event_mask: DEFAULT_EVENT_MASK,
            recording: false,
        }
    }

    /// The tracked undo-collection state (the engine's document is
    /// the authority; this is the cached read used by the mirror
    /// guards).
    fn undo_collection_on(&self) -> bool {
        self.engine.document().is_collecting_undo()
    }

    /// Runs `f` with undo collection and recording suppressed (the
    /// mirror discipline: widget-originated edits are no-undo steps
    /// and never macro steps). Both toggles go through the engine's
    /// message interface; the toggle messages themselves are not
    /// macro-recordable, so the recording guard is clean.
    fn with_mirror_guards(&mut self, f: impl FnOnce(&mut Editor)) {
        let had_undo = self.undo_collection_on();
        let had_recording = self.recording;
        self.mirroring = true;
        let toggle = |engine: &mut Editor, msg: u32, on: bool| {
            let mut io = MessageIO::new(&[], &mut []);
            engine.dispatch(msg, on as usize, 0, &mut io);
        };
        if had_undo {
            toggle(&mut self.engine, SCI_SET_UNDO_COLLECTION, false);
        }
        if had_recording {
            toggle(&mut self.engine, SCI_STOP_RECORD, false);
        }
        f(&mut self.engine);
        if had_undo {
            toggle(&mut self.engine, SCI_SET_UNDO_COLLECTION, true);
        }
        if had_recording {
            toggle(&mut self.engine, SCI_START_RECORD, true);
        }
        self.mirroring = false;
    }

    /// Applies one widget edit to the engine as a mirror step.
    /// Delete-then-insert, both guarded. The insert's input carries
    /// a sentinel NUL so text that itself ends with a real NUL byte
    /// survives the engine's NUL-terminated-input convention
    /// (exactly one trailing NUL is stripped).
    fn apply_mirror_edit(engine: &mut Editor, edit: &WidgetEdit) {
        if edit.old_end > edit.start {
            let mut io = MessageIO::new(&[], &mut []);
            engine.dispatch(
                2645,
                edit.start,
                (edit.old_end - edit.start) as isize,
                &mut io,
            );
        }
        if !edit.text.is_empty() {
            let mut input = Vec::with_capacity(edit.text.len() + 1);
            input.extend_from_slice(&edit.text);
            input.push(0);
            let mut io = MessageIO::new(&input, &mut []);
            // SCI_INSERTTEXT(position, text)
            engine.dispatch(2003, edit.start, 0, &mut io);
        }
    }

    /// Flushes every pending widget edit into the engine; the
    /// engine's modification events are drained and discarded (the
    /// batch was already synthesized into notifications when the app
    /// pushed it — the design's no-notification-generation mirror).
    fn flush_pending(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let pending = std::mem::take(&mut self.pending);
        self.with_mirror_guards(|engine| {
            for edit in &pending {
                Self::apply_mirror_edit(engine, edit);
            }
        });
        // Discard the mirror's events: already published.
        let _ = self.engine.take_notifications();
    }

    /// Seeds the engine with `text` for a new buffer binding. The
    /// seed is not a modification (upstream: a new buffer's first
    /// content is not one) and not an undo step.
    fn seed(&mut self, text: &[u8]) {
        self.with_mirror_guards(|engine| {
            let mut input = Vec::with_capacity(text.len() + 1);
            input.extend_from_slice(text);
            input.push(0);
            let mut io = MessageIO::new(&input, &mut []);
            // SCI_SETTEXT(text)
            engine.dispatch(2181, 0, 0, &mut io);
        });
        let _ = self.engine.take_notifications();
        self.ledger.clear();
        self.pending.clear();
    }
}

/// The bridge core: the two view mirrors plus the notification pump.
/// Owned by the application at a stable address (the Windows sink
/// state re-derives a pointer to it on every message).
pub struct Bridge {
    /// The per-view Scintilla gateways.
    views: [ScintillaView; 2],
    /// The notification pump (§5.6).
    pub notify: Pump,
}

impl Default for Bridge {
    fn default() -> Self {
        Self::new()
    }
}

impl Bridge {
    /// An empty bridge (no documents bound).
    pub fn new() -> Self {
        Bridge {
            views: [ScintillaView::new(), ScintillaView::new()],
            notify: Pump::new(),
        }
    }

    /// The mirror's current document text (diagnostics and the
    /// conformance suite; plugins read through messages).
    pub fn engine_text(&self, view: ViewId) -> Vec<u8> {
        self.views[view.index()]
            .engine
            .document()
            .slice_copy(0..self.views[view.index()].engine.document().len())
            .unwrap_or_default()
    }

    /// True when the view has widget edits not yet in the engine
    /// (`widget_ahead`, §5.4).
    pub fn widget_ahead(&self, view: ViewId) -> bool {
        !self.views[view.index()].pending.is_empty()
    }

    /// The document the view's engine currently mirrors.
    pub fn bound_document(&self, view: ViewId) -> Option<DocKey> {
        self.views[view.index()].buffer
    }

    // ------------------------------------------------------------------
    // The app push side (UI thread).
    // ------------------------------------------------------------------

    /// Pushes one widget edit batch: synthesizes the notifications
    /// immediately (the batch boundary is the design's idle tick),
    /// queues the edits for the lazy engine flush, and matches the
    /// undo pairing ledger first — a batch that is the exact inverse
    /// of a tracked widget transaction replays the engine's
    /// counterpart (`SCI_UNDO`/`SCI_REDO`) instead of mirroring.
    pub fn observe_widget_edits(
        &mut self,
        plugins: &mut PluginSet,
        view: ViewId,
        batch: &WidgetEditBatch,
    ) {
        let v = &mut self.views[view.index()];

        // 1. The undo pairing match: is this batch the widget's undo
        //    of a bridge-tracked transaction? The widget is already
        //    at the target state, so the engine's replay runs without
        //    the patch path (the engine state follows its own undo
        //    history, which lands exactly where the widget already
        //    is).
        if !batch.edits.is_empty() {
            let matches_top = v
                .ledger
                .last()
                .is_some_and(|entry| entry.undo_edits == batch.edits);
            if matches_top {
                let entry = v.ledger.pop().expect("checked");
                // The replay's target text: the engine's current
                // text with the widget's undo edits applied — where
                // the widget already is. A transaction may span
                // several engine undo steps (a target-range replace
                // is one delete step plus one insert step), so the
                // replay steps until it reaches the target, bounded
                // by the engine's own stack.
                let mut target = view_text(v);
                for edit in &entry.undo_edits {
                    let end = edit.old_end.min(target.len());
                    let start = edit.start.min(end);
                    target.splice(start..end, edit.text.iter().copied());
                }
                let can_step = if entry.engine_action == SCI_UNDO {
                    SCI_CAN_UNDO
                } else {
                    SCI_CAN_REDO
                };
                let mut events = Vec::new();
                for _ in 0..MAX_UNDO_STEPS {
                    if view_text(v) == target {
                        break;
                    }
                    let mut io = MessageIO::new(&[], &mut []);
                    let can = v.engine.dispatch(can_step, 0, 0, &mut io) != 0;
                    if !can {
                        break;
                    }
                    let mut io = MessageIO::new(&[], &mut []);
                    v.engine.dispatch(entry.engine_action, 0, 0, &mut io);
                    events.extend(v.engine.take_notifications());
                }
                // The replay's events are real engine notifications
                // (SC_PERFORMED_UNDO/REDO flagged): publish them.
                if !events.is_empty() {
                    let mask = v.event_mask;
                    self.notify
                        .publish(SourceEvent::EngineDoc { view, events, mask }, plugins);
                }
                return;
            }
        }

        // 2. Queue the edits for the lazy flush.
        v.pending.extend(batch.edits.iter().cloned());

        // 3. Synthesize the batch's notifications from the DTOs
        //    (the engine has not seen the edits yet; the lazy flush
        //    discards its events so nothing is double-published).
        let mut events = Vec::new();
        for run in coalesce_runs(&batch.edits) {
            let flags = run.kind | batch.performed;
            let mut modification = Modification::new(flags);
            modification.position = run.position;
            modification.length = run.length;
            modification.lines_added = run.lines_added;
            modification.text = run.text;
            events.push(modification);
        }
        if !events.is_empty() {
            let mask = v.event_mask;
            self.notify
                .publish(SourceEvent::EngineDoc { view, events, mask }, plugins);
        }
        if let Some(ch) = batch.typed {
            self.notify.publish(
                SourceEvent::WidgetInput {
                    view,
                    kind: InputKind::Char { ch },
                },
                plugins,
            );
        }
    }

    /// Flushes the view's pending widget edits into the engine now
    /// (the lazy mirror's flush, exposed for the application's
    /// sync-to-widget drain: the engine is the authority, so the
    /// drain flushes first, then pushes the engine's text).
    pub fn flush_pending(&mut self, view: ViewId) {
        self.views[view.index()].flush_pending();
    }

    /// Re-binds a view to the host's active document (the app calls
    /// this when the active tab of the view changes). The engine is
    /// seeded with the document's full text; the seed is neither a
    /// modification nor an undo step, and the pairing ledger
    /// resets (the widget's undo stack also resets on the switch).
    pub fn rebind(&mut self, host: &mut dyn BridgeHost, view: ViewId) {
        let key = host.active_document(view);
        let v = &mut self.views[view.index()];
        match key {
            Some(key) => {
                let text = host.document_text(key).unwrap_or_default();
                v.seed(&text);
                v.buffer = Some(key);
            }
            None => {
                // No document: an empty, unbound mirror.
                v.seed(b"");
                v.buffer = None;
            }
        }
    }

    /// Pushes a savepoint transition (the app owns the dirty state).
    pub fn observe_savepoint(&mut self, plugins: &mut PluginSet, view: ViewId, dirty: bool) {
        self.notify
            .publish(SourceEvent::Savepoint { view, dirty }, plugins);
    }

    /// Pushes a UI update request.
    pub fn observe_update_ui(&mut self, plugins: &mut PluginSet, view: ViewId, bits: u32) {
        self.notify
            .publish(SourceEvent::UpdateUi { view, bits }, plugins);
    }

    /// Pushes a widget selection change.
    pub fn observe_selection(
        &mut self,
        plugins: &mut PluginSet,
        view: ViewId,
        _sel: SelectionSnapshot,
    ) {
        self.notify
            .publish(SourceEvent::WidgetSelection { view, sel: _sel }, plugins);
    }

    // ------------------------------------------------------------------
    // The plugin message side (UI thread, the §5.4 dispatch steps).
    // ------------------------------------------------------------------

    /// Step 1: sync the mirror forward (bind the active document,
    /// flush pending widget edits, mirror the selection for
    /// selection-reading messages), then read the message's input
    /// bytes from plugin memory and size its output. No plugin
    /// pointer is touched after this step returns until
    /// [`PreparedCall::flush`].
    pub fn prepare(
        &mut self,
        host: &mut dyn BridgeHost,
        view: ViewId,
        message: u32,
        w_param: usize,
        l_param: isize,
        memory: &dyn CallMemory,
    ) -> PreparedCall {
        let v = &mut self.views[view.index()];
        // Forward sync: document bind, then pending edits.
        if v.buffer.is_none()
            && let Some(key) = host.active_document(view)
        {
            let text = host.document_text(key).unwrap_or_default();
            v.seed(&text);
            v.buffer = Some(key);
        }
        v.flush_pending();
        let parsed = Message::from_code(message);

        // The selection mirror runs before selection-reading
        // messages (and after the edit flush so positions are valid).
        if let Some(message) = parsed
            && reads_selection(message)
        {
            let sel = host.selection(view);
            let mut io = MessageIO::new(&[], &mut []);
            // SCI_SETSEL(anchor, caret) — not macro-recordable,
            // no undo step, no modification events.
            v.engine
                .dispatch(SCI_SET_SEL, sel.anchor, sel.caret as isize, &mut io);
        }

        let mut call = PreparedCall {
            message,
            input: Vec::new(),
            output: Vec::new(),
            writeback: None,
            precomputed_copied: None,
        };
        let shape = parsed.map(io_shape).unwrap_or(IoShape::None);
        match shape {
            IoShape::None => {}
            IoShape::TextInZ => {
                if l_param != 0 {
                    call.input = memory
                        .read_z_bytes(l_param, MAX_Z_INPUT)
                        .unwrap_or_default();
                }
            }
            IoShape::TextInSized => {
                if l_param != 0 && w_param != 0 {
                    call.input = memory.read_bytes(l_param, w_param).unwrap_or_default();
                }
            }
            IoShape::TextInSizedOrZ => {
                if l_param != 0 {
                    call.input = if w_param == usize::MAX {
                        memory
                            .read_z_bytes(l_param, MAX_Z_INPUT)
                            .unwrap_or_default()
                    } else {
                        memory.read_bytes(l_param, w_param).unwrap_or_default()
                    };
                }
            }
            IoShape::TextOut(cap) => {
                let (capacity, writeback, precomputed) = size_output(v, cap, w_param, l_param);
                call.output = vec![0; capacity.max(1)];
                call.writeback = writeback;
                call.precomputed_copied = precomputed;
            }
            IoShape::TextRange { full } => {
                let struct_size = if full {
                    text_range::TEXT_RANGE_FULL_STRUCT_SIZE
                } else {
                    text_range::TEXT_RANGE_STRUCT_SIZE
                };
                let bytes = memory.read_bytes(l_param, struct_size).unwrap_or_default();
                let parts = if full {
                    text_range::parse_text_range_full(&bytes)
                } else {
                    text_range::parse_text_range(&bytes)
                };
                if let Some(parts) = parts {
                    call.input = text_range::build_range_input(full, parts.start, parts.end);
                    let len = v.engine.document().len();
                    let end = if parts.end < 0 {
                        len
                    } else {
                        (parts.end as usize).min(len)
                    };
                    let span = end.saturating_sub(parts.start);
                    call.output = vec![0; span + 1];
                    call.writeback = Some(WriteBack::TextToStructBuffer {
                        ptr: parts.text_ptr,
                    });
                }
            }
            IoShape::TextToFind { full } => {
                let struct_size = if full {
                    text_range::TEXT_TO_FIND_FULL_STRUCT_SIZE
                } else {
                    text_range::TEXT_TO_FIND_STRUCT_SIZE
                };
                let bytes = memory.read_bytes(l_param, struct_size).unwrap_or_default();
                let parts = if full {
                    text_range::parse_text_to_find_full(&bytes)
                } else {
                    text_range::parse_text_to_find(&bytes)
                };
                if let Some(parts) = parts {
                    let pattern = memory
                        .read_z_bytes(parts.text_ptr, MAX_Z_INPUT)
                        .unwrap_or_default();
                    call.input =
                        text_range::build_find_input(full, parts.start, parts.end, &pattern);
                    let match_size = parts.match_size;
                    call.output = vec![0; match_size];
                    call.writeback = Some(WriteBack::MatchToStruct {
                        ptr: l_param + parts.match_offset as isize,
                        size: match_size,
                    });
                }
            }
        }
        call
    }

    /// Step 2: dispatch the message into the engine, drain its
    /// document events into widget patches, and publish the
    /// notifications. The plugin's output buffers are not touched
    /// here — [`PreparedCall::flush`] runs after this returns.
    ///
    /// Eight parameters: the message's own `wParam`/`lParam` pair
    /// is the ABI shape every Scintilla message carries, and the
    /// gateway's dispatch needs the host, plugin set, and prepared
    /// call on top of the view routing.
    #[allow(clippy::too_many_arguments)]
    pub fn dispatch(
        &mut self,
        host: &mut dyn BridgeHost,
        plugins: &mut PluginSet,
        view: ViewId,
        message: u32,
        w_param: usize,
        l_param: isize,
        call: &mut PreparedCall,
    ) -> isize {
        let v = &mut self.views[view.index()];

        // The host owns dirtiness in Phase A: SCI_GETMODIFY answers
        // from the app's tab state, not the engine's mirror.
        if message == SCI_GET_MODIFY {
            return match v.buffer {
                Some(key) => host.is_dirty(key) as isize,
                None => 0,
            };
        }

        // The engine consumes the input bytes; the output buffer
        // receives text for the retrieval messages.
        let mut io = MessageIO::new(&call.input, &mut call.output);
        let result = v.engine.dispatch(message, w_param, l_param, &mut io);

        // Track the interception state.
        match message {
            SCI_START_RECORD => v.recording = true,
            SCI_STOP_RECORD => v.recording = false,
            SCI_SET_MOD_EVENT_MASK => v.event_mask = w_param as u32,
            SCI_EMPTY_UNDO_BUFFER => v.ledger.clear(),
            SCI_SET_SAVE_POINT => {
                // The engine's savepoint moved; the app's dirty state
                // is untouched (documented Phase A divergence: the
                // app owns the savepoint and the bridge notifies
                // through observe_savepoint).
            }
            _ => {}
        }

        // Drain the engine's document events: patches out, then
        // notifications.
        let events = v.engine.take_notifications();
        if !events.is_empty() {
            let patches = events
                .iter()
                .filter_map(modification_to_patch)
                .collect::<Vec<_>>();
            let is_undo = events
                .iter()
                .any(|e| e.modification_type & SC_PERFORMED_UNDO != 0);
            if !patches.is_empty() && host.apply_patches(view, &patches) {
                // Record the pairing: the widget transaction this
                // batch creates stands behind the engine's undo
                // step(s). Undo-produced transactions pair with
                // SCI_REDO; forward steps (and redos) with
                // SCI_UNDO. The undo-edit shape follows the host's
                // application style — whatever the widget emits when
                // the user undoes the transaction.
                let undo_edits = match host.apply_style() {
                    ApplyStyle::PerPatch => undo_edits_from_events(&events),
                    ApplyStyle::WholeBuffer => {
                        let doc_len = v.engine.document().len();
                        let new_text = v.engine.document().slice_copy(0..doc_len);
                        whole_buffer_undo_edit(&events, new_text.as_deref().unwrap_or(&[]))
                    }
                };
                v.ledger.push(LedgerEntry {
                    engine_action: if is_undo { SCI_REDO } else { SCI_UNDO },
                    undo_edits,
                });
            }
            let mask = v.event_mask;
            self.notify
                .publish(SourceEvent::EngineDoc { view, events, mask }, plugins);
        }

        // The selection reverse mirror: plugin-moved selections
        // reach the widget.
        if let Some(parsed) = Message::from_code(message)
            && moves_selection(parsed)
        {
            let sel = SelectionSnapshot {
                caret: v.engine.current_position(),
                anchor: v.engine.anchor(),
            };
            host.set_selection(view, sel);
            host.scroll_caret(view);
        }
        result
    }

    /// Step 4: the post-dispatch drains — the AutoComplete and macro
    /// record queues are published through the pump.
    pub fn after_dispatch(&mut self, plugins: &mut PluginSet, view: ViewId) {
        let v = &mut self.views[view.index()];
        let autoc = v.engine.take_autoc_notifications();
        for event in autoc {
            self.notify
                .publish(SourceEvent::EngineAutoc { view, event }, plugins);
        }
        let records = v.engine.take_macro_records();
        for step in records {
            self.notify
                .publish(SourceEvent::EngineMacroRecord { view, step }, plugins);
        }
    }
}

/// One view's engine text (the ledger replay's target computation).
fn view_text(v: &ScintillaView) -> Vec<u8> {
    let len = v.engine.document().len();
    v.engine.document().slice_copy(0..len).unwrap_or_default()
}

/// Resolves one text-out message's capacity and write-back plan
/// against the current engine state.
fn size_output(
    v: &ScintillaView,
    cap: OutCap,
    w_param: usize,
    l_param: isize,
) -> (usize, Option<WriteBack>, Option<usize>) {
    let doc_len = v.engine.document().len();
    match cap {
        OutCap::Wparam => {
            // SCI_GETTEXT(len, buf): zero wparam is the length
            // query — no output, the engine answers from the
            // doc length.
            if w_param == 0 {
                (0, None, None)
            } else {
                (
                    w_param,
                    Some(WriteBack::TextToLParam { ptr: l_param }),
                    None,
                )
            }
        }
        OutCap::Selection => {
            let len = v.engine.selected_bytes().len();
            (
                len + 1,
                Some(WriteBack::TextToLParam { ptr: l_param }),
                None,
            )
        }
        OutCap::Line => {
            let len = v.engine.document().line_length(w_param).unwrap_or(0);
            (
                len + 1,
                Some(WriteBack::TextToLParam { ptr: l_param }),
                None,
            )
        }
        OutCap::CurrentLine => {
            let caret = v.engine.current_position();
            let line = v.engine.document().line_from_position(caret);
            let len = v.engine.document().line_length(line).unwrap_or(0);
            (
                len + 1,
                Some(WriteBack::TextToLParam { ptr: l_param }),
                Some(len),
            )
        }
        OutCap::Target | OutCap::Document => (
            doc_len + 1,
            Some(WriteBack::TextToLParam { ptr: l_param }),
            None,
        ),
    }
}

/// One coalesced run of consecutive widget operations of the same
/// class (insert or delete) at contiguous positions — the "one
/// notification per run" rule.
struct Run {
    /// `SC_MOD_INSERTTEXT` or `SC_MOD_DELETETEXT`.
    kind: u32,
    /// The run's byte position.
    position: usize,
    /// The run's length in bytes (removed or inserted).
    length: usize,
    /// The inserted bytes (insert runs); deletes carry no text from
    /// the DTO.
    text: Option<Vec<u8>>,
    /// Line-terminator delta for insert runs.
    lines_added: isize,
}

/// One atomic operation inside a widget edit: the delete part or
/// the insert part (a replacement edit expands to both).
#[derive(Debug, Clone, PartialEq, Eq)]
enum AtomicOp {
    /// Removed `len` bytes at `pos`.
    Delete { pos: usize, len: usize },
    /// Inserted `bytes` at `pos`.
    Insert { pos: usize, bytes: Vec<u8> },
}

/// Expands one widget edit into its atomic operations: the delete
/// part first, then the insert part, both in the edit's own
/// coordinate frame (deleting `start..old_end` and inserting at
/// `start` commute in that frame).
fn expand_edit(edit: &WidgetEdit) -> Vec<AtomicOp> {
    let mut ops = Vec::new();
    if edit.old_end > edit.start {
        ops.push(AtomicOp::Delete {
            pos: edit.start,
            len: edit.old_end - edit.start,
        });
    }
    if !edit.text.is_empty() {
        ops.push(AtomicOp::Insert {
            pos: edit.start,
            bytes: edit.text.clone(),
        });
    }
    ops
}

/// Coalesces widget edits into runs (the "one notification per
/// insert/delete run" rule, §5.6): consecutive inserts at
/// contiguous positions merge (typed characters), consecutive
/// deletes that join into one removed range merge. Replacements and
/// non-contiguous operations stay their own runs. Positions are in
/// the batch's evolving coordinates, exactly the frame the app's
/// edit events use.
fn coalesce_runs(edits: &[WidgetEdit]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let push = |kind: u32,
                position: usize,
                length: usize,
                text: Option<Vec<u8>>,
                lines: isize,
                runs: &mut Vec<Run>| {
        let mergeable = runs.last().is_some_and(|last| {
            if kind == modification_flags::INSERT_TEXT {
                last.kind == kind && last.position + last.length == position
            } else {
                // A delete joins the previous one when it removes the
                // range immediately before it (a backspace run).
                last.kind == kind && last.position == position + length
            }
        });
        if mergeable {
            let last = runs.last_mut().expect("checked");
            if kind == modification_flags::INSERT_TEXT {
                last.length += length;
                if let (Some(last_text), Some(text)) = (&mut last.text, text) {
                    last_text.extend_from_slice(&text);
                }
                last.lines_added += lines;
            } else {
                last.position = position;
                last.length += length;
                last.lines_added += lines;
            }
        } else {
            runs.push(Run {
                kind,
                position,
                length,
                text,
                lines_added: lines,
            });
        }
    };
    for edit in edits {
        for op in expand_edit(edit) {
            match op {
                AtomicOp::Delete { pos, len } => push(
                    modification_flags::DELETE_TEXT,
                    pos,
                    len,
                    None,
                    0,
                    &mut runs,
                ),
                AtomicOp::Insert { pos, bytes } => push(
                    modification_flags::INSERT_TEXT,
                    pos,
                    bytes.len(),
                    Some(bytes),
                    0,
                    &mut runs,
                ),
            }
        }
    }
    // The insert runs' line deltas: the notification's `linesAdded`
    // counts the terminators the insert adds (a delete's removed
    // bytes are unknown from the DTO; its delta stays 0).
    for run in &mut runs {
        if run.kind == modification_flags::INSERT_TEXT {
            run.lines_added = run
                .text
                .as_deref()
                .map(byte_count_of_line_breaks)
                .unwrap_or(0);
        }
    }
    runs
}

/// Counts line breaks (CR, LF, or a CRLF pair) in `bytes` — the
/// upstream `linesAdded` accounting for inserted text.
fn byte_count_of_line_breaks(bytes: &[u8]) -> isize {
    let mut breaks = 0isize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                breaks += 1;
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    i += 1;
                }
            }
            b'\n' => breaks += 1,
            _ => {}
        }
        i += 1;
    }
    breaks
}

/// Converts one engine modification into its widget patch. Only
/// applied insert/delete events become patches; the BEFORE_* events
/// carry no applied change.
fn modification_to_patch(modification: &Modification) -> Option<TextPatch> {
    let insertion = modification.modification_type & modification_flags::INSERT_TEXT != 0;
    let deletion = modification.modification_type & modification_flags::DELETE_TEXT != 0;
    if !insertion && !deletion {
        return None;
    }
    if modification.modification_type & (SC_MOD_BEFOREINSERT | SC_MOD_BEFOREDELETE) != 0 {
        return None;
    }
    if insertion {
        Some(TextPatch::new(
            modification.position,
            modification.position,
            modification.text.clone().unwrap_or_default(),
        ))
    } else {
        Some(TextPatch::new(
            modification.position,
            modification.position + modification.length,
            Vec::new(),
        ))
    }
}

/// The edits the app's widget emits when the user undoes one
/// whole-buffer bridge transaction: one whole-range edit restoring
/// the pre-transaction text, reconstructed by applying the event
/// inverses in reverse to the engine's post-dispatch text.
fn whole_buffer_undo_edit(events: &[Modification], new_text: &[u8]) -> Vec<WidgetEdit> {
    let mut old = new_text.to_vec();
    for event in events.iter().rev() {
        if event.modification_type & (SC_MOD_BEFOREINSERT | SC_MOD_BEFOREDELETE) != 0 {
            continue;
        }
        let insertion = event.modification_type & modification_flags::INSERT_TEXT != 0;
        let deletion = event.modification_type & modification_flags::DELETE_TEXT != 0;
        if insertion {
            let end = (event.position + event.length).min(old.len());
            let start = event.position.min(end);
            old.splice(start..end, std::iter::empty());
        } else if deletion {
            let start = event.position.min(old.len());
            old.splice(start..start, event.text.clone().unwrap_or_default());
        }
    }
    vec![WidgetEdit::new(0, new_text.len(), old)]
}

/// The edits the app's widget emits when the user undoes one bridge
/// transaction: the inverse of each applied operation, in reverse
/// order (the widget undoes the transaction's last edit first). An
/// insert's undo removes exactly its bytes; a delete's undo
/// restores the removed bytes — which the engine's modification
/// events carry — so both inverses are exact.
fn undo_edits_from_events(events: &[Modification]) -> Vec<WidgetEdit> {
    let mut edits = Vec::with_capacity(events.len());
    for event in events.iter().rev() {
        if event.modification_type & (SC_MOD_BEFOREINSERT | SC_MOD_BEFOREDELETE) != 0 {
            continue;
        }
        let insertion = event.modification_type & modification_flags::INSERT_TEXT != 0;
        let deletion = event.modification_type & modification_flags::DELETE_TEXT != 0;
        if insertion {
            edits.push(WidgetEdit::new(
                event.position,
                event.position + event.length,
                "",
            ));
        } else if deletion {
            edits.push(WidgetEdit::new(
                event.position,
                event.position,
                event.text.clone().unwrap_or_default(),
            ));
        }
    }
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_messages_have_no_io() {
        use Message as M;
        for message in [M::GetLength, M::GetCurrentPos, M::BeginUndoAction, M::Undo] {
            assert_eq!(io_shape(message), IoShape::None, "{message:?}");
        }
    }

    #[test]
    fn text_family_classification_is_locked() {
        use Message as M;
        assert_eq!(io_shape(M::SetText), IoShape::TextInZ);
        assert_eq!(io_shape(M::InsertText), IoShape::TextInZ);
        assert_eq!(io_shape(M::ReplaceSel), IoShape::TextInZ);
        assert_eq!(io_shape(M::ReplaceTargetRE), IoShape::TextInZ);
        assert_eq!(io_shape(M::ReplaceTarget), IoShape::TextInSizedOrZ);
        assert_eq!(io_shape(M::AddText), IoShape::TextInSized);
        assert_eq!(io_shape(M::AppendText), IoShape::TextInSized);
        assert_eq!(io_shape(M::SearchInTarget), IoShape::TextInSized);
        assert_eq!(io_shape(M::GetText), IoShape::TextOut(OutCap::Wparam));
        assert_eq!(io_shape(M::GetSelText), IoShape::TextOut(OutCap::Selection));
        assert_eq!(io_shape(M::GetLine), IoShape::TextOut(OutCap::Line));
        assert_eq!(
            io_shape(M::GetCurLine),
            IoShape::TextOut(OutCap::CurrentLine)
        );
        assert_eq!(
            io_shape(M::GetTextRange),
            IoShape::TextRange { full: false }
        );
        assert_eq!(
            io_shape(M::GetTextRangeFull),
            IoShape::TextRange { full: true }
        );
        assert_eq!(io_shape(M::FindText), IoShape::TextToFind { full: false });
        assert_eq!(
            io_shape(M::FindTextFull),
            IoShape::TextToFind { full: true }
        );
    }

    #[test]
    fn selection_reader_and_mover_lists() {
        use Message as M;
        assert!(reads_selection(M::GetCurrentPos));
        assert!(reads_selection(M::GetSelText));
        assert!(!reads_selection(M::GetLength));
        assert!(moves_selection(M::GotoPos));
        assert!(moves_selection(M::SetSel));
        assert!(!moves_selection(M::GetLength));
    }

    #[test]
    fn insert_runs_coalesce_and_deletes_merge() {
        // Two adjacent typed inserts coalesce into one run.
        let edits = vec![WidgetEdit::new(0, 0, b"a"), WidgetEdit::new(1, 1, b"b")];
        let runs = coalesce_runs(&edits);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text.as_deref(), Some(b"ab".as_slice()));
        assert_eq!(runs[0].position, 0);
        assert_eq!(runs[0].length, 2);
        assert_eq!(runs[0].kind, modification_flags::INSERT_TEXT);

        // Non-adjacent inserts stay separate.
        let edits = vec![WidgetEdit::new(0, 0, b"a"), WidgetEdit::new(5, 5, b"b")];
        assert_eq!(coalesce_runs(&edits).len(), 2);

        // A replacement expands into a delete run then an insert run.
        let edits = vec![WidgetEdit::new(2, 4, b"xy")];
        let runs = coalesce_runs(&edits);
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].kind, modification_flags::DELETE_TEXT);
        assert_eq!(runs[0].position, 2);
        assert_eq!(runs[0].length, 2);
        assert_eq!(runs[1].kind, modification_flags::INSERT_TEXT);
        assert_eq!(runs[1].position, 2);

        // Two backspace-style deletes merge into one run.
        let edits = vec![WidgetEdit::new(3, 4, b""), WidgetEdit::new(2, 3, b"")];
        let runs = coalesce_runs(&edits);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].position, 2);
        assert_eq!(runs[0].length, 2);
    }

    #[test]
    fn line_break_counting() {
        assert_eq!(byte_count_of_line_breaks(b"ab"), 0);
        assert_eq!(byte_count_of_line_breaks(b"a\nb"), 1);
        assert_eq!(byte_count_of_line_breaks(b"a\r\nb"), 1);
        assert_eq!(byte_count_of_line_breaks(b"a\ra\n"), 2);
    }

    #[test]
    fn modifications_convert_to_patches() {
        // An applied insert becomes an insert patch.
        let insert = Modification::text_event(
            modification_flags::INSERT_TEXT | modification_flags::USER,
            4,
            2,
            0,
            b"hi",
        );
        assert_eq!(
            modification_to_patch(&insert),
            Some(TextPatch::new(4, 4, b"hi"))
        );

        // An applied delete becomes a replace-with-empty patch.
        let delete = Modification::text_event(modification_flags::DELETE_TEXT, 4, 3, 0, b"xyz");
        assert_eq!(
            modification_to_patch(&delete),
            Some(TextPatch::new(4, 7, ""))
        );

        // BEFORE_* events are not applied changes.
        let before = Modification::text_event(
            modification_flags::BEFORE_INSERT | modification_flags::UNDO,
            4,
            2,
            0,
            b"hi",
        );
        assert_eq!(modification_to_patch(&before), None);

        // Non-text changes are not patches.
        let style = Modification::new(modification_flags::CHANGE_STYLE);
        assert_eq!(modification_to_patch(&style), None);
    }
}
