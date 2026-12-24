//! The M2 acceptance test: the text-transformer conformance run over
//! real windows and real message traffic.
//!
//! Compiles nothing itself — `tools/conformance/build.cmd` (run by
//! Windows CI before `cargo test`) builds the original C plugins
//! into `<target>/conformance/plugins`. This test creates a real
//! Win32 main window, attaches the bridge with the M2 gateway
//! wiring (the SciCompat children route through the Scintilla
//! gateway), loads the transform plugin through the real Windows
//! loader, and proves the M2 acceptance line: the plugin edits the
//! live document through genuine `SendMessage` traffic and observes
//! `SCN_MODIFIED`/`SCN_CHARADDED`; the undo interleave (user types,
//! plugin edits, Ctrl+Z twice) returns to the reference state with
//! the engine and the widget-model in agreement.
//!
//! The plugin reports its own `beNotified` counters into a marker
//! file this test controls through the `BRIDGE_TRANSFORM_MARKER`
//! environment variable.
//!
//! The test skips when the tree is absent (developer machines
//! without MSVC; every platform but Windows): a skipped
//! conformance run is honest, a faked one is not.

#![cfg(windows)]
// The test creates real Win32 windows and writes the process
// environment for the loaded plugin DLL; those are the test's only
// unsafe surfaces.
#![allow(unsafe_code)]

use std::path::PathBuf;

use npp_plugin_bridge::abi::NppData;
use npp_plugin_bridge::abi::consts::ID_PLUGINS_CMD;
use npp_plugin_bridge::discovery;
use npp_plugin_bridge::host::PluginSet;
use npp_plugin_bridge::host::win::WinLoader;
use npp_plugin_bridge::interop::ApplyStyle;
use npp_plugin_bridge::interop::BridgeHost;
use npp_plugin_bridge::interop::DocKey;
use npp_plugin_bridge::interop::SelectionSnapshot;
use npp_plugin_bridge::interop::TextPatch;
use npp_plugin_bridge::interop::WidgetEdit;
use npp_plugin_bridge::interop::WidgetEditBatch;
use npp_plugin_bridge::interop::performed;
use npp_plugin_bridge::sci::Bridge;
use npp_plugin_bridge::sink::ViewId;
use npp_plugin_bridge::sink::win;

// The Win32 surface this test needs beyond the bridge's own sink.
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassExW(class: *const Wndclassexw) -> u16;
    fn UnregisterClassW(class_name: *const u16, instance: *mut core::ffi::c_void) -> i32;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: isize,
        menu: *mut core::ffi::c_void,
        instance: *mut core::ffi::c_void,
        param: *mut core::ffi::c_void,
    ) -> isize;
    fn DestroyWindow(window: isize) -> i32;
    fn DefWindowProcW(window: isize, message: u32, w_param: usize, l_param: isize) -> isize;
    fn SendMessageW(window: isize, message: u32, w_param: usize, l_param: isize) -> isize;
}

/// The `WNDCLASSEXW` mirror (Win64 layout).
#[repr(C)]
struct Wndclassexw {
    cb_size: u32,
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut core::ffi::c_void,
    h_icon: *mut core::ffi::c_void,
    h_cursor: *mut core::ffi::c_void,
    hbr_background: *mut core::ffi::c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
    h_icon_sm: *mut core::ffi::c_void,
}

const WS_OVERLAPPEDWINDOW: u32 = 0x00CF_0000;

// The test's window class, registered once per process.
const TEST_CLASS: [u16; 19] = {
    const NAME: &[u8] = b"NppBridgeTestMain";
    let mut units = [0u16; 19];
    let mut i = 0;
    while i < NAME.len() {
        units[i] = NAME[i] as u16;
        i += 1;
    }
    units
};

/// The test's main-window procedure: pure default handling.
unsafe extern "system" fn test_proc(
    window: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    // SAFETY: DefWindowProcW is valid for any message.
    unsafe { DefWindowProcW(window, message, w_param, l_param) }
}

/// Creates the test's main window (invisible; the bridge
/// subclasses it).
unsafe fn create_main_window() -> isize {
    // SAFETY: the class mirrors the Win64 structure; the name is a
    // NUL-terminated static array.
    let instance = win::test_instance();
    let class = Wndclassexw {
        cb_size: core::mem::size_of::<Wndclassexw>() as u32,
        style: 0,
        lpfn_wnd_proc: Some(test_proc),
        cb_cls_extra: 0,
        cb_wnd_extra: 0,
        h_instance: instance,
        h_icon: core::ptr::null_mut(),
        h_cursor: core::ptr::null_mut(),
        hbr_background: core::ptr::null_mut(),
        lpsz_menu_name: core::ptr::null(),
        lpsz_class_name: TEST_CLASS.as_ptr(),
        h_icon_sm: core::ptr::null_mut(),
    };
    unsafe { RegisterClassExW(&class) };
    // SAFETY: the class was registered on this thread; an invisible
    // overlapped window.
    unsafe {
        CreateWindowExW(
            0,
            TEST_CLASS.as_ptr(),
            core::ptr::null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            200,
            200,
            0,
            core::ptr::null_mut(),
            instance,
            core::ptr::null_mut(),
        )
    }
}

// ------------------------------------------------------------------
// The whole-buffer scripted host (the application's shape).
// ------------------------------------------------------------------

struct HostDoc {
    text: Vec<u8>,
    dirty: bool,
}

struct WidgetTxn {
    undo_edits: Vec<WidgetEdit>,
}

/// The application's editor model, whole-buffer style: patch
/// batches fold into the text and land as one whole-document
/// replacement; the widget's undo emits one whole-range edit.
struct WholeBufferHost {
    doc: HostDoc,
    key: DocKey,
    selection: SelectionSnapshot,
    undo_stack: Vec<WidgetTxn>,
}

impl WholeBufferHost {
    fn new(text: &[u8]) -> Self {
        WholeBufferHost {
            doc: HostDoc {
                text: text.to_vec(),
                dirty: false,
            },
            key: DocKey(1),
            selection: SelectionSnapshot::default(),
            undo_stack: Vec::new(),
        }
    }

    /// The user types one character at the caret.
    fn type_char(&mut self, code_point: u32, bytes: &[u8]) -> WidgetEditBatch {
        let caret = self.selection.caret;
        let end = caret + bytes.len();
        self.doc.text.splice(caret..caret, bytes.iter().copied());
        self.selection = SelectionSnapshot {
            caret: end,
            anchor: end,
        };
        self.doc.dirty = true;
        self.undo_stack.push(WidgetTxn {
            undo_edits: vec![WidgetEdit::new(caret, end, "")],
        });
        WidgetEditBatch {
            edits: vec![WidgetEdit::new(caret, caret, bytes)],
            performed: performed::USER,
            typed: Some(code_point),
        }
    }

    /// The user hits Ctrl+Z: the widget pops its stack and the app
    /// emits the transaction's undo edits (the edits replace their
    /// ranges in application order, exactly like the widget does).
    fn widget_undo(&mut self) -> Option<WidgetEditBatch> {
        let txn = self.undo_stack.pop()?;
        for edit in &txn.undo_edits {
            let end = edit.old_end.min(self.doc.text.len());
            let start = edit.start.min(end);
            self.doc.text.splice(start..end, edit.text.iter().copied());
        }
        Some(WidgetEditBatch {
            edits: txn.undo_edits,
            performed: performed::UNDO,
            typed: None,
        })
    }
}

impl BridgeHost for WholeBufferHost {
    fn active_document(&self, view: ViewId) -> Option<DocKey> {
        match view {
            ViewId::Main => Some(self.key),
            ViewId::Sub => None,
        }
    }

    fn document_text(&self, key: DocKey) -> Option<Vec<u8>> {
        (key == self.key).then(|| self.doc.text.clone())
    }

    fn is_dirty(&self, key: DocKey) -> bool {
        key == self.key && self.doc.dirty
    }

    fn apply_style(&self) -> ApplyStyle {
        ApplyStyle::WholeBuffer
    }

    fn apply_patches(&mut self, view: ViewId, patches: &[TextPatch]) -> bool {
        if view != ViewId::Main || patches.is_empty() {
            return false;
        }
        let original = self.doc.text.clone();
        let mut text = original.clone();
        for patch in patches {
            let patch = patch.clone();
            text.splice(patch.start..patch.end, patch.insert.iter().copied());
        }
        let undo_edits = vec![WidgetEdit::new(0, text.len(), original)];
        self.doc.text = text;
        self.doc.dirty = true;
        self.undo_stack.push(WidgetTxn { undo_edits });
        true
    }

    fn selection(&self, view: ViewId) -> SelectionSnapshot {
        match view {
            ViewId::Main => self.selection,
            ViewId::Sub => SelectionSnapshot::default(),
        }
    }

    fn set_selection(&mut self, view: ViewId, sel: SelectionSnapshot) -> bool {
        if view != ViewId::Main {
            return false;
        }
        self.selection = sel;
        true
    }

    fn scroll_caret(&mut self, _view: ViewId) {}
}

// ------------------------------------------------------------------
// The acceptance run.
// ------------------------------------------------------------------

/// The marker file the plugin appends to.
fn marker_path() -> PathBuf {
    std::env::temp_dir().join(format!("npp-bridge-transform-{}.txt", std::process::id()))
}

/// The conformance tree (see the M1 test for the lookup rules).
fn conformance_root() -> PathBuf {
    if let Ok(root) = std::env::var("BRIDGE_CONFORMANCE_TREE") {
        return PathBuf::from(root);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/conformance/plugins")
}

#[test]
fn transform_conformance_run() {
    let root = conformance_root();
    let transform = root.join("TransformBridge/TransformBridge.dll");
    if !transform.is_file() {
        eprintln!(
            "skipping the conformance run: no plugin tree at {}",
            root.display()
        );
        return;
    }
    let marker = marker_path();
    let _ = std::fs::remove_file(&marker);
    // SAFETY: no other thread reads or writes the environment here.
    unsafe { std::env::set_var("BRIDGE_TRANSFORM_MARKER", &marker) };

    // The real window, the bridge state at stable addresses, and
    // the M2 wiring.
    let main_window = unsafe { create_main_window() };
    assert!(main_window != 0, "the test main window exists");

    let mut host = WholeBufferHost::new(b"hello world");
    let mut core = Bridge::new();
    let mut plugins = PluginSet::new(NppData {
        npp_handle: core::ptr::null_mut(),
        scintilla_main_handle: core::ptr::null_mut(),
        scintilla_second_handle: core::ptr::null_mut(),
    });

    // The pointers must stay valid for the attach's lifetime; take
    // them from the locals (never moved again in this test).
    let core_ptr: *mut Bridge = &mut core;
    let host_ref: &mut dyn BridgeHost = &mut host;
    let host_ptr: *mut dyn BridgeHost = host_ref;
    let attached = win::attach_bridge(main_window, &mut plugins, core_ptr, Some(host_ptr))
        .expect("the sinks attach");
    plugins.set_npp_data(NppData {
        npp_handle: main_window as *mut core::ffi::c_void,
        scintilla_main_handle: attached.scintilla_main() as *mut core::ffi::c_void,
        scintilla_second_handle: attached.scintilla_second() as *mut core::ffi::c_void,
    });
    let sci_main = attached.scintilla_main();

    // Load the transformer.
    let candidates = discovery::scan_roots(std::slice::from_ref(&root));
    let candidate = candidates
        .iter()
        .find(|c| c.folder_name == "TransformBridge")
        .expect("the transform candidate scans");
    let mut loader = WinLoader::new();
    let info = plugins
        .load(&mut loader, candidate)
        .expect("the transform plugin loads");
    assert_eq!(info.command_count, 2);
    assert_eq!(info.first_cmd_id, ID_PLUGINS_CMD);
    plugins.notify_ready();

    // The caret starts at the end of "hello world" (the fresh
    // host's selection sits at 0; the widget's sits where the user
    // left it — here, the document end).
    host.selection = SelectionSnapshot {
        caret: 11,
        anchor: 11,
    };

    // 1. The user types "!" at the end of "hello world".
    let batch = host.type_char(0x21, b"!");
    core.observe_widget_edits(&mut plugins, ViewId::Main, &batch);
    assert_eq!(host.doc.text, b"hello world!".to_vec());

    // 2. The user selects "hello" (the widget's selection).
    host.selection = SelectionSnapshot {
        caret: 5,
        anchor: 0,
    };

    // 3. The plugin's upper-case command runs — through real
    //    SendMessage traffic: the selection queries mirror the
    //    widget's selection into the engine, the selected text
    //    round-trips through the plugin's buffer, and the target
    //    replace flows back as patches into the widget.
    plugins.run_command(ID_PLUGINS_CMD);

    assert_eq!(
        host.doc.text,
        b"HELLO world!".to_vec(),
        "the plugin's edit reached the live document"
    );
    assert_eq!(
        host.selection.caret, 0,
        "the engine's post-replace selection (collapsed to the target \
         start, like upstream's MoveForInsertDelete) reached the widget"
    );

    // The engine and the widget agree (a plugin query flushes the
    // mirror; the length answers over real traffic).
    let length = unsafe { SendMessageW(sci_main, 2006, 0, 0) };
    assert_eq!(length, 12, "SCI_GETLENGTH over the live mirror");

    // 4. The plugin's report: it observed the typing and its own
    //    edit — one CHARADDED ('!') and the modification events
    //    (the typed insert plus its replacement's delete + insert),
    //    and the document is modified.
    plugins.run_command(ID_PLUGINS_CMD + 1);
    let report = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        report.contains("counts 3 1 33 1\n"),
        "the plugin observed the traffic: {report:?}"
    );
    assert!(
        report.contains("text 12\n"),
        "the plugin read the live length: {report:?}"
    );

    // 5. Ctrl+Z: the widget undoes the plugin's transaction — the
    //    pairing ledger matches the whole-buffer shape and replays
    //    the engine's SCI_UNDO; both stacks stay coherent.
    let undo = host.widget_undo().expect("the plugin txn");
    core.observe_widget_edits(&mut plugins, ViewId::Main, &undo);
    assert_eq!(host.doc.text, b"hello world!".to_vec());

    // 6. Ctrl+Z again: the typed "!" comes back through the plain
    //    mirror path.
    let undo = host.widget_undo().expect("the typing txn");
    core.observe_widget_edits(&mut plugins, ViewId::Main, &undo);
    assert_eq!(host.doc.text, b"hello world".to_vec());
    let length = unsafe { SendMessageW(sci_main, 2006, 0, 0) };
    assert_eq!(length, 11, "the engine matches the widget after both undos");

    // 7. The final report: the undo steps delivered their
    //    modifications too — the engine's undo emits the upstream
    //    BEFORE event plus the modification event per step, so the
    //    two replayed undo steps deliver four, the typed delete one:
    //    eight in total with the earlier three (the default mask is
    //    upstream's EventMaskAll, 0x7FFFFF).
    plugins.run_command(ID_PLUGINS_CMD + 1);
    let report = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        report.contains("counts 8 1 33 1\n"),
        "the undo interleave was observed: {report:?}"
    );
    assert!(report.contains("text 11\n"), "the final length: {report:?}");

    // 8. Shutdown: the wave is delivered while the windows exist,
    //    then the sinks detach.
    plugins.shutdown();
    drop(attached);
    // SAFETY: the window was created by this test; the class was
    // registered on this thread.
    unsafe {
        DestroyWindow(main_window);
        UnregisterClassW(TEST_CLASS.as_ptr(), win::test_instance());
    }
    let _ = std::fs::remove_file(&marker);
}
