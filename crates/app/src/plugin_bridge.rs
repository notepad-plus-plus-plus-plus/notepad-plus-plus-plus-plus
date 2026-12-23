//! The application side of the Notepad++ plugin bridge.
//!
//! This module is the app's adapter over the `npp-plugin-bridge`
//! crate (the design document's application-side steps): it attaches
//! the window sinks to the main window, scans the plugin tree
//! off-thread, loads the candidates on the UI thread, projects the
//! loaded plugins into the application's Plugins menu, and owns the
//! shutdown ordering (`NPPN_SHUTDOWN`, then sink detach, then module
//! release, all before the window goes away).
//!
//! M2 adds the live editor surface (design §5.4's application half):
//! the bridge core (the Scintilla gateway and the notification pump)
//! plus the host adapter. The adapter follows the design's §4.4
//! discipline — the window procedures have no GPUI context, so the
//! host serves every query from a snapshot the shell refreshes
//! whenever a context exists, and every mutation is queued for the
//! shell's drain (after a plugin command returns, and on render).
//! The engine is the authority at drain time: the queued widget
//! edits are flushed into it first, then its text lands in the
//! widget as one whole-buffer transaction (the same
//! single-undoable-replacement path the split view uses, so the
//! undo pairing ledger's whole-buffer shape matches exactly).
//!
//! On non-Windows platforms the bridge attaches nothing: the plugin
//! ABI is Win32, so [`PluginBridge::create`] returns `None` and every
//! call site is a no-op. The bridge crate's portable logic stays
//! exercised by its own tests everywhere.

use std::path::PathBuf;

use gpui_kit::Window;
use gpui_kit::component::input::Rope;

use npp_plugin_bridge::discovery::PluginCandidate;
use npp_plugin_bridge::host::LoadError;
use npp_plugin_bridge::host::LoadedInfo;
use npp_plugin_bridge::host::PluginSet;
use npp_plugin_bridge::interop::ApplyStyle;
use npp_plugin_bridge::interop::BridgeHost;
use npp_plugin_bridge::interop::DocKey;
use npp_plugin_bridge::interop::SelectionSnapshot;
use npp_plugin_bridge::interop::TextPatch;
use npp_plugin_bridge::menu::PluginMenu;
use npp_plugin_bridge::sci::Bridge;
use npp_plugin_bridge::sink::ViewId;

#[cfg(windows)]
use npp_plugin_bridge::abi::NppData;

/// The host adapter's snapshot of the active document: refreshed by
/// the shell whenever a GPUI context exists (every editor change
/// notification), served to the gateway's queries inside the window
/// procedures where no context exists.
#[derive(Default)]
struct DocumentSnapshot {
    /// The active tab's document key (the editor entity's id, stable
    /// for the tab's lifetime). `None` while no document is bound.
    key: Option<DocKey>,
    /// The active tab's text (the rope is a cheap persistent clone).
    rope: Option<Rope>,
    /// The active tab's selection.
    selection: SelectionSnapshot,
    /// The active tab's dirty state.
    dirty: bool,
}

/// One queued host operation (mutations wait for the shell's drain,
/// which runs with a window and context).
pub enum HostOp {
    /// One patch batch to apply as a whole-buffer transaction. The
    /// patch bytes live in the engine (the drain's authority); the
    /// operation itself carries no payload.
    Patch,
    /// A plugin-moved selection.
    SetSelection(SelectionSnapshot),
    /// Bring the caret into view.
    ScrollCaret,
}

/// The application's [`BridgeHost`]: queries are served from the
/// snapshot, mutations are queued for the drain. Owned by
/// [`PluginBridge`], which lives in the shell entity — a stable
/// address, the same rule the plugin set follows.
struct HostAdapter {
    snapshot: DocumentSnapshot,
    pending: Vec<HostOp>,
}

impl HostAdapter {
    // Constructed on the Windows `create` path; the lint allow keeps
    // the non-Windows build (which constructs nothing) quiet.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn new() -> Self {
        HostAdapter {
            snapshot: DocumentSnapshot::default(),
            pending: Vec::new(),
        }
    }

    /// Refreshes the snapshot from the active tab (called by the
    /// shell with a live context).
    fn refresh(
        &mut self,
        key: Option<DocKey>,
        rope: Option<Rope>,
        selection: SelectionSnapshot,
        dirty: bool,
    ) {
        self.snapshot = DocumentSnapshot {
            key,
            rope,
            selection,
            dirty,
        };
    }

    /// Takes the queued operations (the shell's drain).
    fn take_pending(&mut self) -> Vec<HostOp> {
        std::mem::take(&mut self.pending)
    }
}

impl BridgeHost for HostAdapter {
    fn active_document(&self, view: ViewId) -> Option<DocKey> {
        // View 0 is the active tab; the split pane's own document
        // binding is a later tranche (the design's sub view).
        match view {
            ViewId::Main => self.snapshot.key,
            ViewId::Sub => None,
        }
    }

    fn document_text(&self, key: DocKey) -> Option<Vec<u8>> {
        if self.snapshot.key != Some(key) {
            return None;
        }
        self.snapshot
            .rope
            .as_ref()
            .map(|rope| rope.to_string().into_bytes())
    }

    fn is_dirty(&self, key: DocKey) -> bool {
        self.snapshot.key == Some(key) && self.snapshot.dirty
    }

    fn apply_style(&self) -> ApplyStyle {
        // The shell's drain applies the engine's text through the
        // single-undoable whole-buffer replacement.
        ApplyStyle::WholeBuffer
    }

    fn apply_patches(&mut self, view: ViewId, patches: &[TextPatch]) -> bool {
        if view != ViewId::Main || self.snapshot.key.is_none() || patches.is_empty() {
            return false;
        }
        self.pending.push(HostOp::Patch);
        true
    }

    fn selection(&self, view: ViewId) -> SelectionSnapshot {
        match view {
            ViewId::Main => self.snapshot.selection,
            ViewId::Sub => SelectionSnapshot::default(),
        }
    }

    fn set_selection(&mut self, view: ViewId, sel: SelectionSnapshot) -> bool {
        if view != ViewId::Main || self.snapshot.key.is_none() {
            return false;
        }
        self.pending.push(HostOp::SetSelection(sel));
        true
    }

    fn scroll_caret(&mut self, view: ViewId) {
        if view == ViewId::Main {
            self.pending.push(HostOp::ScrollCaret);
        }
    }
}

/// The bridge state attached to the shell: the plugin set, the
/// bridge core, the host adapter, and the window-sink token.
/// Constructed once after the main window exists; the set, the core,
/// and the adapter must never move afterwards (the sinks hold their
/// addresses).
pub struct PluginBridge {
    plugins: PluginSet,
    /// The sci gateway and the notification pump.
    pub core: Bridge,
    /// The host adapter (the snapshot and the queued mutations).
    host: HostAdapter,
    /// The sink token; taken by [`PluginBridge::shutdown`].
    #[cfg(windows)]
    attached: Option<npp_plugin_bridge::sink::win::Attached>,
}

/// One candidate's load outcome, for reporting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadReport {
    /// The plugin's folder name (the user-facing identity for M1
    /// failure reporting; the removal-offer dialog is a later tranche).
    pub folder: String,
    /// The outcome.
    pub result: Result<LoadedInfo, LoadError>,
}

impl PluginBridge {
    /// Creates the bridge state without touching the window: the
    /// plugin set with empty handles, the bridge core, and the host
    /// adapter — ready to be placed at their final addresses (the
    /// shell entity's field). The sinks attach afterwards with
    /// [`PluginBridge::attach_sinks`], once the state can no longer
    /// move — the sinks hold its address.
    ///
    /// Returns `None` on platforms without the plugin ABI.
    #[must_use]
    pub fn create() -> Option<Self> {
        #[cfg(windows)]
        {
            Some(PluginBridge {
                plugins: PluginSet::new(NppData {
                    npp_handle: core::ptr::null_mut(),
                    scintilla_main_handle: core::ptr::null_mut(),
                    scintilla_second_handle: core::ptr::null_mut(),
                }),
                core: Bridge::new(),
                host: HostAdapter::new(),
                attached: None,
            })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Attaches the window sinks to the main window: subclasses it,
    /// creates the two hidden editor windows, fills the handles the
    /// plugins' `setInfo` will receive, and records the view handles
    /// the notification headers carry. Must be called after the
    /// bridge reached its final address; `host` is this bridge's
    /// host adapter (the sink state re-derives it per message).
    /// False when the handle is unavailable or the sinks could not
    /// attach (the failure is reported to stderr; the application
    /// keeps working without plugins).
    pub fn attach_sinks(&mut self, window: &mut Window) -> bool {
        #[cfg(windows)]
        {
            // The inherent `Window::window_handle` returns the GPUI
            // handle; the raw handle comes from the trait, spelled out
            // (fully qualified) to avoid the name collision.
            let raw = match raw_window_handle::HasWindowHandle::window_handle(window) {
                Ok(raw) => raw,
                Err(_) => return false,
            };
            let raw_window_handle::RawWindowHandle::Win32(win32) = raw.as_raw() else {
                return false;
            };
            let main = win32.hwnd.get();

            // The gateway wiring: the core and this bridge's host
            // adapter (both at their final addresses inside this
            // struct, which lives in the shell entity).
            let core = core::ptr::addr_of_mut!(self.core);
            let host: &mut dyn BridgeHost = &mut self.host;
            let host_ptr = host as *mut dyn BridgeHost;
            let attached = match npp_plugin_bridge::sink::win::attach_bridge(
                main,
                &mut self.plugins,
                core,
                Some(host_ptr),
            ) {
                Ok(attached) => attached,
                Err(error) => {
                    eprintln!("plugin bridge: could not attach to the main window: {error}");
                    return false;
                }
            };
            self.plugins.set_npp_data(NppData {
                npp_handle: main as *mut core::ffi::c_void,
                scintilla_main_handle: attached.scintilla_main() as *mut core::ffi::c_void,
                scintilla_second_handle: attached.scintilla_second() as *mut core::ffi::c_void,
            });
            // The pump's synthesized notifications carry the real
            // SciCompat windows (§2.5's nmhdr convention).
            self.core
                .notify
                .set_view_handle(ViewId::Main, attached.scintilla_main(), 0);
            self.core
                .notify
                .set_view_handle(ViewId::Sub, attached.scintilla_second(), 1);
            self.attached = Some(attached);
            true
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            false
        }
    }

    /// Refreshes the host adapter's snapshot (the shell calls this
    /// with a live context; see the module docs).
    pub fn refresh_host_snapshot(
        &mut self,
        key: Option<DocKey>,
        rope: Option<Rope>,
        selection: SelectionSnapshot,
        dirty: bool,
    ) {
        self.host.refresh(key, rope, selection, dirty);
    }

    /// The queued host operations (the shell's drain).
    pub fn take_host_ops(&mut self) -> Vec<HostOp> {
        self.host.take_pending()
    }

    /// The plugin scan roots. M1 scans the installation tree's
    /// `plugins` directory (next to the executable); the user-tree
    /// root joins when the settings section for it lands.
    pub fn scan_roots() -> Vec<PathBuf> {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("plugins")))
            .into_iter()
            .collect()
    }

    /// Loads the scanned candidates on the UI thread (`LoadLibrary`
    /// and the protocol calls are UI-thread work; the scan itself ran
    /// off-thread). Each failure aborts only its own plugin.
    pub fn load_candidates(&mut self, candidates: &[PluginCandidate]) -> Vec<LoadReport> {
        #[cfg(windows)]
        {
            let mut loader = npp_plugin_bridge::host::win::WinLoader::new();
            candidates
                .iter()
                .map(|candidate| {
                    let result = self.plugins.load(&mut loader, candidate);
                    if let Err(error) = &result {
                        eprintln!(
                            "plugin bridge: {} could not be loaded: {error}",
                            candidate.folder_name
                        );
                    }
                    LoadReport {
                        folder: candidate.folder_name.clone(),
                        result,
                    }
                })
                .collect()
        }
        #[cfg(not(windows))]
        {
            let _ = candidates;
            Vec::new()
        }
    }

    /// The Plugins menu model for the application menu bar.
    pub fn menu(&self) -> Vec<PluginMenu> {
        self.plugins.menu_model().plugins().to_vec()
    }

    /// Broadcasts `NPPN_TBMODIFICATION` (toolbar construction time).
    pub fn notify_toolbar_modification(&mut self) {
        self.plugins.notify_toolbar_modification();
    }

    /// Broadcasts `NPPN_READY` once the UI is up.
    pub fn notify_ready(&mut self) {
        self.plugins.notify_ready();
    }

    /// Runs a plugin menu command (the `WM_COMMAND` path).
    pub fn run_command(&mut self, cmd_id: u32) {
        self.plugins.run_command(cmd_id);
    }

    /// The shutdown ordering: the pump is sealed (no further
    /// notifications race the shutdown wave), then `NPPN_SHUTDOWN`
    /// goes to every plugin, then sink detach (the subclass comes
    /// off and the editor windows are destroyed), then module
    /// release. Idempotent; also the `Drop` behavior so a missed
    /// call cannot leave the subclass installed past the window's
    /// lifetime.
    pub fn shutdown(&mut self) {
        self.core.notify.seal();
        self.plugins.shutdown();
        #[cfg(windows)]
        if let Some(attached) = self.attached.take() {
            drop(attached);
        }
    }

    // -- The shell's drain helpers (context-carrying) ----------------

    /// Flushes the pending widget edits into the engine and returns
    /// the engine's text (the drain's authority-first step).
    pub fn engine_text_after_flush(&mut self, view: ViewId) -> Vec<u8> {
        self.core.flush_pending(view);
        self.core.engine_text(view)
    }

    /// Pushes one widget edit batch into the gateway (the shell's
    /// edit-event hook).
    pub fn observe_widget_edits(
        &mut self,
        view: ViewId,
        batch: &npp_plugin_bridge::interop::WidgetEditBatch,
    ) {
        self.core
            .observe_widget_edits(&mut self.plugins, view, batch);
    }

    /// Pushes a savepoint transition (the app owns the dirty state).
    pub fn observe_savepoint(&mut self, view: ViewId, dirty: bool) {
        self.core.observe_savepoint(&mut self.plugins, view, dirty);
    }

    /// Re-binds the view to the host adapter's active document (the
    /// shell calls this when the active tab changes).
    pub fn rebind(&mut self, view: ViewId) {
        self.core.rebind(&mut self.host, view);
    }
}

impl Drop for PluginBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}
