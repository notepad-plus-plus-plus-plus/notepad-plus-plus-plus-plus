//! Load-protocol conformance tests for `host::PluginSet`, using a
//! scripted module double that implements `PluginModule` and records
//! every call into a shared log.
//!
//! These tests pin the protocol the design document (§2.2, §5.2)
//! specifies: call order, rejection gates, id assignment and
//! write-back, notification delivery, message relay, and shutdown —
//! all without Windows.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use npp_plugin_bridge::abi::consts::{NPPN_READY, NPPN_SHUTDOWN, NPPN_TBMODIFICATION};
use npp_plugin_bridge::abi::{NppData, SCNotification, ShortcutKey};
use npp_plugin_bridge::discovery::PluginCandidate;
use npp_plugin_bridge::host::{
    CommandResult, FuncItemData, LoadError, PluginLoader, PluginModule, PluginSet,
};

// ------------------------------------------------------------------
// The scripted module double
// ------------------------------------------------------------------

/// Everything the double observes, in one ordered log.
#[derive(Default)]
struct Recording {
    calls: Vec<String>,
    /// The `setInfo` payload as raw handle values.
    set_info_handles: Option<(usize, usize, usize)>,
    /// Notification codes seen, in delivery order.
    notified: Vec<u32>,
    /// Positions seen in the delivered notification (for the
    /// shared-struct mutation test).
    positions_seen: Vec<isize>,
    /// (message, w_param, l_param) tuples seen by `messageProc`.
    relayed: Vec<(u32, usize, isize)>,
    /// Array indices invoked, in order.
    invoked: Vec<usize>,
    /// (array index, cmd id) written back, in order.
    written: Vec<(usize, i32)>,
}

impl Recording {
    fn call(&mut self, what: &str) {
        self.calls.push(what.to_string());
    }
}

#[derive(Clone)]
struct FakeFunc {
    name: &'static str,
    callable: bool,
    init_checked: bool,
    shortcut: Option<ShortcutKey>,
}

fn func(name: &'static str) -> FakeFunc {
    FakeFunc {
        name,
        callable: true,
        init_checked: false,
        shortcut: None,
    }
}

fn sep() -> FakeFunc {
    FakeFunc {
        name: "-",
        callable: false,
        init_checked: false,
        shortcut: None,
    }
}

/// The plugin double records every protocol observation into a log
/// shared with the test; cloning the recipe (for the loader) shares
/// the log, exactly what the tests need.
#[derive(Clone)]
struct FakePlugin {
    tag: &'static str,
    log: Rc<RefCell<Recording>>,
    unicode: bool,
    name: Option<&'static str>,
    funcs: Vec<FakeFunc>,
    /// Every `set_cmd_id` call fails when set.
    writeback_fails: bool,
    /// Mutates `notification.position` during delivery.
    mutate_position: bool,
}

impl FakePlugin {
    fn new(tag: &'static str, log: &Rc<RefCell<Recording>>, funcs: Vec<FakeFunc>) -> Self {
        FakePlugin {
            tag,
            log: Rc::clone(log),
            unicode: true,
            name: Some(tag),
            funcs,
            writeback_fails: false,
            mutate_position: false,
        }
    }
}

impl PluginModule for FakePlugin {
    fn is_unicode(&mut self) -> bool {
        self.log.borrow_mut().call("is_unicode");
        self.unicode
    }

    fn set_info(&mut self, data: &NppData) {
        self.log.borrow_mut().call("set_info");
        self.log.borrow_mut().set_info_handles = Some((
            data.npp_handle as usize,
            data.scintilla_main_handle as usize,
            data.scintilla_second_handle as usize,
        ));
    }

    fn name(&mut self) -> Option<String> {
        self.log.borrow_mut().call("name");
        self.name.map(str::to_string)
    }

    fn funcs(&mut self) -> Option<Vec<FuncItemData>> {
        self.log.borrow_mut().call("funcs");
        Some(
            self.funcs
                .iter()
                .map(|f| FuncItemData {
                    name: f.name.to_string(),
                    callable: f.callable,
                    init_checked: f.init_checked,
                    shortcut: f.shortcut,
                })
                .collect(),
        )
    }

    fn set_cmd_id(&mut self, index: usize, cmd_id: i32) -> bool {
        self.log.borrow_mut().written.push((index, cmd_id));
        !self.writeback_fails
    }

    fn notify(&mut self, notification: &mut SCNotification) {
        let mut log = self.log.borrow_mut();
        log.notified.push(notification.code);
        log.positions_seen.push(notification.position);
        if self.mutate_position {
            notification.position = 4242;
        }
    }

    fn message_proc(&mut self, message: u32, w_param: usize, l_param: isize) -> isize {
        let mut log = self.log.borrow_mut();
        log.call(&format!("relay:{}", self.tag));
        log.relayed.push((message, w_param, l_param));
        0
    }

    fn invoke(&mut self, index: usize) -> bool {
        self.log.borrow_mut().invoked.push(index);
        true
    }
}

impl Drop for FakePlugin {
    fn drop(&mut self) {
        self.log.borrow_mut().call(&format!("drop:{}", self.tag));
    }
}

// ------------------------------------------------------------------
// The scripted loader
// ------------------------------------------------------------------

struct FakeLoader {
    /// Plugin recipes keyed by candidate folder name.
    specs: HashMap<String, FakePlugin>,
    /// Load failures injected per folder name.
    fail: HashMap<String, LoadError>,
}

impl FakeLoader {
    fn new() -> Self {
        FakeLoader {
            specs: HashMap::new(),
            fail: HashMap::new(),
        }
    }

    fn add(&mut self, folder: &str, plugin: FakePlugin) {
        self.specs.insert(folder.to_string(), plugin);
    }

    fn fail(&mut self, folder: &str, error: LoadError) {
        self.fail.insert(folder.to_string(), error);
    }
}

impl PluginLoader for FakeLoader {
    fn load(&mut self, candidate: &PluginCandidate) -> Result<Box<dyn PluginModule>, LoadError> {
        if let Some(error) = self.fail.get(&candidate.folder_name) {
            return Err(error.clone());
        }
        let recipe = self
            .specs
            .get(&candidate.folder_name)
            .expect("test spec registered")
            .clone();
        Ok(Box::new(recipe))
    }
}

// ------------------------------------------------------------------
// Helpers
// ------------------------------------------------------------------

fn npp_data() -> NppData {
    NppData {
        npp_handle: 0x11 as *mut core::ffi::c_void,
        scintilla_main_handle: 0x22 as *mut core::ffi::c_void,
        scintilla_second_handle: 0x33 as *mut core::ffi::c_void,
    }
}

fn candidate(folder: &str) -> PluginCandidate {
    PluginCandidate {
        dll_path: PathBuf::from(format!("/plugins/{folder}/{folder}.dll")),
        folder_name: folder.to_string(),
    }
}

fn shortcut(ctrl: bool, key: u8) -> ShortcutKey {
    ShortcutKey {
        is_ctrl: ctrl as u8,
        is_alt: 0,
        is_shift: 0,
        key,
    }
}

// ------------------------------------------------------------------
// Tests
// ------------------------------------------------------------------

#[test]
fn happy_path_protocol_order_and_id_writeback() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add(
        "Alpha",
        FakePlugin::new(
            "Alpha",
            &log,
            vec![
                func("About Alpha"),
                sep(),
                FakeFunc {
                    name: "Convert",
                    callable: true,
                    init_checked: true,
                    shortcut: Some(shortcut(true, b'K')),
                },
            ],
        ),
    );
    loader.add(
        "Beta",
        FakePlugin::new("Beta", &log, vec![func("Run Beta")]),
    );

    let mut set = PluginSet::new(npp_data());
    let alpha = set.load(&mut loader, &candidate("Alpha")).expect("loads");
    let beta = set.load(&mut loader, &candidate("Beta")).expect("loads");

    // Identity and id assignment across plugins.
    assert_eq!(alpha.module_name, "Alpha.dll");
    assert_eq!(alpha.display_name, "Alpha");
    assert_eq!(alpha.first_cmd_id, 22000);
    assert_eq!(alpha.command_count, 2);
    assert_eq!(beta.module_name, "Beta.dll");
    assert_eq!(beta.first_cmd_id, 22002);
    assert_eq!(beta.command_count, 1);
    assert_eq!(set.len(), 2);

    // Protocol order: is_unicode -> set_info -> name -> funcs.
    let calls = log.borrow().calls.clone();
    let positions = |needle: &str| {
        calls
            .iter()
            .position(|c| c == needle)
            .unwrap_or_else(|| panic!("{needle} not called"))
    };
    let is_unicode = positions("is_unicode");
    let set_info = positions("set_info");
    let name = positions("name");
    let funcs = positions("funcs");
    assert!(is_unicode < set_info);
    assert!(set_info < name);
    assert!(name < funcs);

    // setInfo received the exact handles.
    assert_eq!(
        log.borrow().set_info_handles,
        Some((0x11, 0x22, 0x33)),
        "every plugin must receive the three handles"
    );

    // Id write-back: separator consumes an array slot but no id.
    assert_eq!(
        log.borrow().written,
        vec![(0, 22000), (2, 22001), (0, 22002)]
    );

    // The menu model mirrors both plugins.
    let model = set.menu_model();
    let plugins: Vec<_> = model.plugins().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(plugins, ["Alpha", "Beta"]);
    let alpha_menu = &model.plugins()[0];
    assert_eq!(alpha_menu.items.len(), 3);
    assert_eq!(alpha_menu.items[0].name, "About Alpha");
    assert!(alpha_menu.items[1].separator);
    assert_eq!(alpha_menu.items[2].name, "Convert");
    assert!(alpha_menu.items[2].init_checked);
    assert_eq!(
        alpha_menu.items[2].shortcut.map(|s| s.parts()),
        Some((true, false, false, b'K'))
    );
}

#[test]
fn ansi_plugin_is_rejected_before_set_info() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    let mut ansi = FakePlugin::new("Ansi", &log, vec![func("X")]);
    ansi.unicode = false;
    loader.add("Ansi", ansi);
    loader.add("Good", FakePlugin::new("Good", &log, vec![func("Y")]));

    let mut set = PluginSet::new(npp_data());
    let error = set.load(&mut loader, &candidate("Ansi")).unwrap_err();
    assert_eq!(error, LoadError::AnsiPlugin);
    assert_eq!(set.len(), 0);

    // setInfo was never called on the rejected plugin, and the next
    // plugin starts from the untouched id base.
    assert!(!log.borrow().calls.iter().any(|c| c == "set_info"));
    let good = set.load(&mut loader, &candidate("Good")).expect("loads");
    assert_eq!(good.first_cmd_id, 22000);
}

#[test]
fn loader_failures_abort_only_that_plugin() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.fail("I386", LoadError::WrongArchitecture { machine: 0x014C });
    loader.fail("NotPe", LoadError::MalformedImage);
    loader.fail("NoLib", LoadError::LibraryFailed);
    loader.fail("NoExport", LoadError::MissingExport("beNotified"));
    loader.add("Good", FakePlugin::new("Good", &log, vec![func("Y")]));

    let mut set = PluginSet::new(npp_data());
    for folder in ["I386", "NotPe", "NoLib", "NoExport"] {
        let error = set.load(&mut loader, &candidate(folder)).unwrap_err();
        assert!(!error.to_string().is_empty(), "{folder} error must render");
    }
    assert_eq!(set.len(), 0);
    let good = set.load(&mut loader, &candidate("Good")).expect("loads");
    assert_eq!(good.first_cmd_id, 22000);
}

#[test]
fn unusable_command_arrays_are_rejected() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add("Empty", FakePlugin::new("Empty", &log, vec![]));

    let mut set = PluginSet::new(npp_data());
    let error = set.load(&mut loader, &candidate("Empty")).unwrap_err();
    assert_eq!(error, LoadError::InvalidCommands);
    assert_eq!(set.len(), 0);
}

#[test]
fn missing_name_falls_back_to_the_folder_name() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    let mut nameless = FakePlugin::new("Whatever", &log, vec![func("Only item")]);
    nameless.name = None;
    loader.add("Gamma", nameless);

    let mut set = PluginSet::new(npp_data());
    let info = set.load(&mut loader, &candidate("Gamma")).expect("loads");
    assert_eq!(info.display_name, "Gamma");
    assert_eq!(set.entries()[0].display_name(), "Gamma");
    assert_eq!(set.menu_model().plugins()[0].name, "Gamma");
}

#[test]
fn failed_writeback_fails_the_load_and_consumes_no_ids() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    let mut broken = FakePlugin::new("Broken", &log, vec![func("A"), func("B")]);
    broken.writeback_fails = true;
    loader.add("Broken", broken);
    loader.add("Next", FakePlugin::new("Next", &log, vec![func("C")]));

    let mut set = PluginSet::new(npp_data());
    let error = set.load(&mut loader, &candidate("Broken")).unwrap_err();
    assert_eq!(error, LoadError::InvalidCommands);
    // The failed plugin consumed no ids.
    let next = set.load(&mut loader, &candidate("Next")).expect("loads");
    assert_eq!(next.first_cmd_id, 22000);
}

#[test]
fn id_space_exhaustion_is_a_clean_rejection() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    // 1000 callable commands exactly fill the menu id range.
    loader.add(
        "Huge",
        FakePlugin::new("Huge", &log, (0..1000).map(|_| func("cmd")).collect()),
    );
    loader.add(
        "Late",
        FakePlugin::new("Late", &log, vec![func("one too many")]),
    );

    let mut set = PluginSet::new(npp_data());
    let huge = set
        .load(&mut loader, &candidate("Huge"))
        .expect("fills exactly");
    assert_eq!(huge.first_cmd_id, 22000);
    assert_eq!(huge.command_count, 1000);

    let error = set.load(&mut loader, &candidate("Late")).unwrap_err();
    assert_eq!(error, LoadError::TooManyCommands);
    assert_eq!(set.len(), 1);
    // The exact fit still routes every id.
    assert!(set.is_menu_command(22000));
    assert!(set.is_menu_command(22999));
    assert!(!set.is_menu_command(23000));
}

#[test]
fn commands_run_through_the_module() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add(
        "One",
        FakePlugin::new(
            "One",
            &log,
            vec![func("first"), sep(), func("second"), func("third")],
        ),
    );

    let mut set = PluginSet::new(npp_data());
    set.load(&mut loader, &candidate("One")).expect("loads");

    assert_eq!(set.run_command(22000), CommandResult::Ran);
    assert_eq!(set.run_command(22002), CommandResult::Ran);
    assert_eq!(set.run_command(22003), CommandResult::Unknown);
    assert_eq!(set.run_command(4242), CommandResult::Unknown);
    // The separator slot keeps its index alignment: item 0 is the
    // first command, the separator is slot 1, "second" is 22001
    // (slot 2), "third" is 22002 (slot 3).
    assert_eq!(log.borrow().invoked, vec![0, 3]);
    assert!(set.is_menu_command(22001));
}

#[test]
fn messages_relay_in_load_order() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add("Alpha", FakePlugin::new("Alpha", &log, vec![func("A")]));
    loader.add("Beta", FakePlugin::new("Beta", &log, vec![func("B")]));

    let mut set = PluginSet::new(npp_data());
    set.load(&mut loader, &candidate("Alpha")).expect("loads");
    set.load(&mut loader, &candidate("Beta")).expect("loads");

    set.relay_message(0x0111, 7, -9);
    let log_ref = log.borrow();
    // Both plugins saw the exact triple, in load order.
    assert_eq!(log_ref.relayed, vec![(0x0111, 7, -9), (0x0111, 7, -9)]);
    let relay_calls: Vec<_> = log_ref
        .calls
        .iter()
        .filter(|c| c.starts_with("relay:"))
        .cloned()
        .collect();
    assert_eq!(relay_calls, ["relay:Alpha", "relay:Beta"]);
}

#[test]
fn startup_events_then_shutdown_once() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add("Alpha", FakePlugin::new("Alpha", &log, vec![func("A")]));
    loader.add("Beta", FakePlugin::new("Beta", &log, vec![func("B")]));

    let mut set = PluginSet::new(npp_data());
    set.load(&mut loader, &candidate("Alpha")).expect("loads");
    set.load(&mut loader, &candidate("Beta")).expect("loads");

    set.notify_toolbar_modification();
    set.notify_toolbar_modification(); // idempotent
    set.notify_ready();
    set.notify_ready(); // idempotent
    // TBMODIFICATION after READY is not delivered.
    set.notify_toolbar_modification();

    {
        let log_ref = log.borrow();
        let tb: usize = log_ref
            .notified
            .iter()
            .filter(|&&code| code == NPPN_TBMODIFICATION)
            .count();
        let ready: usize = log_ref
            .notified
            .iter()
            .filter(|&&code| code == NPPN_READY)
            .count();
        assert_eq!(tb, 2, "one TBMODIFICATION per plugin");
        assert_eq!(ready, 2, "one READY per plugin");
        // Order: TBMODIFICATION before READY for each plugin.
        let first_tb = log_ref
            .notified
            .iter()
            .position(|&c| c == NPPN_TBMODIFICATION);
        let first_ready = log_ref.notified.iter().position(|&c| c == NPPN_READY);
        assert!(first_tb.unwrap() < first_ready.unwrap());
    }

    set.shutdown();
    set.shutdown(); // idempotent: no second SHUTDOWN wave

    let log_ref = log.borrow();
    let shutdown: usize = log_ref
        .notified
        .iter()
        .filter(|&&code| code == NPPN_SHUTDOWN)
        .count();
    assert_eq!(shutdown, 2, "one SHUTDOWN per plugin");
    // Modules are gone.
    let drops: Vec<_> = log_ref
        .calls
        .iter()
        .filter(|c| c.starts_with("drop:"))
        .cloned()
        .collect();
    assert_eq!(drops, ["drop:Alpha", "drop:Beta"]);
    drop(log_ref);

    assert!(set.is_shutdown());
    assert_eq!(set.len(), 0);
    // After shutdown nothing dispatches.
    assert_eq!(set.run_command(22000), CommandResult::Unknown);
    set.notify_ready();
    let ready_after = log
        .borrow()
        .notified
        .iter()
        .filter(|&&code| code == NPPN_READY)
        .count();
    assert_eq!(ready_after, 2, "no READY after shutdown");
}

#[test]
fn one_shared_notification_struct_reaches_every_plugin() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add("First", FakePlugin::new("First", &log, vec![func("A")]));
    let mut mutator = FakePlugin::new("Second", &log, vec![func("B")]);
    mutator.mutate_position = true;
    loader.add("Second", mutator);
    loader.add("Third", FakePlugin::new("Third", &log, vec![func("C")]));

    let mut set = PluginSet::new(npp_data());
    for folder in ["First", "Second", "Third"] {
        set.load(&mut loader, &candidate(folder)).expect("loads");
    }

    let mut notification = SCNotification::new(NPPN_READY);
    notification.position = 100;
    set.broadcast(&mut notification);

    // First sees the original position; Second mutates it; Third
    // observes the mutation — the reference's shared-struct delivery.
    assert_eq!(log.borrow().positions_seen, vec![100, 100, 4242]);
}

#[test]
fn allocators_are_reachable_for_dynamic_ids() {
    let log = Rc::new(RefCell::new(Recording::default()));
    let mut loader = FakeLoader::new();
    loader.add("One", FakePlugin::new("One", &log, vec![func("A")]));

    let mut set = PluginSet::new(npp_data());
    set.load(&mut loader, &candidate("One")).expect("loads");

    let ids = set
        .allocators_mut()
        .allocate_command_ids(4)
        .expect("dynamic ids");
    assert_eq!(ids, 23000);
    assert!(
        !set.is_menu_command(23000),
        "dynamic ids are not menu commands"
    );
}
