//! The plugin manager: the portable half of `host`.
//!
//! This module owns the load protocol and the loaded plugin set as pure
//! state-machine logic over an abstract module interface. The Windows
//! half (`host::win`, `#[cfg(windows)]`) turns a discovered candidate
//! into a loaded module with real `LoadLibraryEx`/`GetProcAddress`
//! calls; everything after that — the protocol order, the command id
//! assignment and write-back, the menu model, notification delivery,
//! the message relay, and shutdown — lives here and is testable on
//! every platform with a scripted module double.
//!
//! The load protocol, per the design document (§2.2), one candidate at
//! a time; any failure aborts only that plugin and is reported to the
//! application:
//!
//! 1. The loader applies the PE architecture gate, loads the library,
//!    and resolves the six exports. A missing `isUnicode` is the
//!    reference's "ANSI plugin" rejection; a missing `beNotified`,
//!    `messageProc`, or `getFuncsArray` is a load failure.
//! 2. `isUnicode()` must hold; ANSI plugins are rejected before
//!    `setInfo`.
//! 3. `setInfo(npp_data)` — skipped when the export is absent, as in
//!    the reference.
//! 4. `getName()` — the string is copied out immediately; a missing
//!    export or unreadable string falls back to the candidate's folder
//!    name (the submenu caption must exist).
//! 5. `getFuncsArray()` — a null array, a non-positive count, or an
//!    unreadable entry aborts the plugin.
//! 6. Callable entries receive `ID_PLUGINS_CMD + running_index`
//!    across all plugins; the value is written back into the plugin's
//!    array entry before the plugin can observe it.
//!
//! Delivery contract: `beNotified` receives a pointer to a mutable
//! notification struct, exactly as the reference delivers one shared
//! struct to each plugin in turn (a plugin may, in principle, modify
//! it for later plugins). The trait therefore takes `&mut
//! SCNotification`, which also keeps the Windows call well-defined.

use crate::abi::NppData;
use crate::abi::SCNotification;
use crate::abi::ShortcutKey;
use crate::abi::consts::{
    ID_PLUGINS_CMD, ID_PLUGINS_CMD_LIMIT, NPPN_READY, NPPN_SHUTDOWN, NPPN_TBMODIFICATION,
};
use crate::alloc::BridgeAllocators;
use crate::discovery::PluginCandidate;
use crate::menu::{self, FuncItemMirror, Model, PluginMenu};

#[cfg(windows)]
#[allow(unsafe_code)]
pub mod win;

/// The pointer-free view of one plugin `FuncItem` entry, as read by
/// the loader. The mirror kept in [`PluginSet`] is built from these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FuncItemData {
    /// The menu caption, decoded from the entry's name buffer.
    pub name: String,
    /// True when the entry carries a command function; false entries
    /// render as menu separators.
    pub callable: bool,
    /// True when the menu item starts checked (`_init2Check`).
    pub init_checked: bool,
    /// The entry's default shortcut, when requested.
    pub shortcut: Option<ShortcutKey>,
}

/// One loaded plugin module, behind the platform loader.
///
/// The methods are the six plugin exports in calling order; the
/// implementations own every raw-pointer concern, so the protocol in
/// this module stays pointer-free.
pub trait PluginModule {
    /// The `isUnicode` export result. A missing export reports false
    /// (the reference treats that plugin as ANSI).
    fn is_unicode(&mut self) -> bool;
    /// Calls `setInfo` with the three window handles; a no-op when the
    /// plugin does not export it.
    fn set_info(&mut self, data: &NppData);
    /// Copies the `getName` result out. `None` when the export is
    /// missing, returned null, or the string is not valid UTF-16; the
    /// caller falls back to the folder name.
    fn name(&mut self) -> Option<String>;
    /// Reads the `getFuncsArray` array. `None` when the array pointer
    /// is null, the count is not positive, the count exceeds the
    /// command-id space, or an entry name is not valid UTF-16.
    fn funcs(&mut self) -> Option<Vec<FuncItemData>>;
    /// Writes the host-assigned command id back into the plugin's
    /// array entry `index`. False when the index is out of range.
    fn set_cmd_id(&mut self, index: usize, cmd_id: i32) -> bool;
    /// Delivers one notification to `beNotified`.
    fn notify(&mut self, notification: &mut SCNotification);
    /// Relays one main-window message to `messageProc`, returning its
    /// result (the relay ignores results; the value is available for
    /// fidelity).
    fn message_proc(&mut self, message: u32, w_param: usize, l_param: isize) -> isize;
    /// Invokes the command function of array entry `index`. False when
    /// the entry has no function. The host only calls this for callable
    /// entries.
    fn invoke(&mut self, index: usize) -> bool;
}

/// Loads a discovered candidate into a module.
///
/// The loader owns everything up to and including export resolution:
/// the architecture gate, the library load, and the export lookups.
/// Everything after — the protocol calls — belongs to [`PluginSet`].
pub trait PluginLoader {
    /// Loads one candidate. `Err` aborts the plugin (the loader has
    /// already released the library in that case).
    fn load(&mut self, candidate: &PluginCandidate) -> Result<Box<dyn PluginModule>, LoadError>;
}

/// Why a candidate failed to load. The application reports the plugin
/// name alongside the error's message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadError {
    /// The PE machine type does not match the host process.
    WrongArchitecture { machine: u16 },
    /// The file is not a readable PE image.
    MalformedImage,
    /// The library could not be loaded (`LoadLibraryEx` failed, or the
    /// file could not be opened).
    LibraryFailed,
    /// `isUnicode` is missing (treated as an ANSI plugin) or returned
    /// false.
    AnsiPlugin,
    /// A required export (`beNotified`, `messageProc`, or
    /// `getFuncsArray`) is missing from the DLL.
    MissingExport(&'static str),
    /// The command array is unusable: null array, non-positive count,
    /// a count beyond the command-id space, an entry name that is not
    /// valid UTF-16, or a failed id write-back.
    InvalidCommands,
    /// The menu command-id space (22000–22999) cannot hold this
    /// plugin's commands on top of the already-loaded set.
    TooManyCommands,
}

impl core::fmt::Display for LoadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LoadError::WrongArchitecture { machine } => {
                write!(
                    f,
                    "the plugin is built for a different architecture (machine type 0x{machine:04x})"
                )
            }
            LoadError::MalformedImage => {
                write!(f, "the file is not a valid plugin library")
            }
            LoadError::LibraryFailed => {
                write!(f, "the plugin library could not be loaded")
            }
            LoadError::AnsiPlugin => {
                write!(f, "the plugin is not a Unicode plugin")
            }
            LoadError::MissingExport(name) => {
                write!(f, "the plugin does not export \"{name}\"")
            }
            LoadError::InvalidCommands => {
                write!(f, "the plugin's command array is missing or unreadable")
            }
            LoadError::TooManyCommands => {
                write!(f, "the plugin menu command-id space is exhausted")
            }
        }
    }
}

impl std::error::Error for LoadError {}

/// What the application needs to know about one successfully loaded
/// plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedInfo {
    /// The registry name ("Plugin.dll"): the key for plugin-to-plugin
    /// messaging and dock persistence.
    pub module_name: String,
    /// The display name used as the submenu caption.
    pub display_name: String,
    /// The first assigned command id, or zero when the plugin has no
    /// callable commands.
    pub first_cmd_id: u32,
    /// The number of callable commands (separators excluded).
    pub command_count: u32,
}

/// The outcome of [`PluginSet::run_command`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandResult {
    /// The command function was invoked.
    Ran,
    /// No loaded command has this id.
    Unknown,
}

/// The number of command ids the menu range holds (22000–22999).
const MENU_ID_CAPACITY: u32 = ID_PLUGINS_CMD_LIMIT - ID_PLUGINS_CMD + 1;

/// One loaded plugin: its identity, its mirror of the command array,
/// and the module itself.
pub struct PluginEntry {
    module_name: String,
    display_name: String,
    items: Vec<FuncItemMirror>,
    module: Box<dyn PluginModule>,
}

impl PluginEntry {
    /// The registry name ("Plugin.dll").
    pub fn module_name(&self) -> &str {
        &self.module_name
    }

    /// The display name (the submenu caption).
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    /// The plugin's menu items in array order (separators included).
    pub fn items(&self) -> &[FuncItemMirror] {
        &self.items
    }
}

/// The bridge's root object: every loaded plugin plus the shared id
/// allocators, the window handles, and the startup/shutdown gates.
///
/// Every method runs on the UI thread; the set is not `Send` (the
/// window handles and plugin modules are thread-affine).
pub struct PluginSet {
    plugins: Vec<PluginEntry>,
    next_cmd_id: u32,
    alloc: BridgeAllocators,
    npp_data: NppData,
    tbmod_sent: bool,
    ready_sent: bool,
    shutdown_sent: bool,
}

impl PluginSet {
    /// Creates an empty set bound to the three window handles that
    /// `setInfo` hands to every plugin.
    pub fn new(npp_data: NppData) -> Self {
        PluginSet {
            plugins: Vec::new(),
            next_cmd_id: ID_PLUGINS_CMD,
            alloc: BridgeAllocators::new(),
            npp_data,
            tbmod_sent: false,
            ready_sent: false,
            shutdown_sent: false,
        }
    }

    /// The window handles handed to every plugin's `setInfo`.
    pub fn npp_data(&self) -> &NppData {
        &self.npp_data
    }

    /// Sets the window handles before the first plugin loads — the
    /// attach step creates the editor child windows after the set
    /// exists, and `setInfo` needs their handles. Returns false once
    /// plugins are loaded (their `setInfo` already ran).
    pub fn set_npp_data(&mut self, npp_data: NppData) -> bool {
        if !self.plugins.is_empty() {
            return false;
        }
        self.npp_data = npp_data;
        true
    }

    /// The number of loaded plugins.
    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    /// True when no plugin is loaded.
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    /// The loaded plugins, in load order.
    pub fn entries(&self) -> &[PluginEntry] {
        &self.plugins
    }

    /// Runs the load protocol for one candidate and adds the plugin on
    /// success. Load order is the caller's scan order; a failure
    /// aborts only this candidate.
    pub fn load(
        &mut self,
        loader: &mut dyn PluginLoader,
        candidate: &PluginCandidate,
    ) -> Result<LoadedInfo, LoadError> {
        // The loader has released the library on every Err path.
        let mut module = loader.load(candidate)?;

        if !module.is_unicode() {
            return Err(LoadError::AnsiPlugin);
        }
        module.set_info(&self.npp_data);
        let display_name = module
            .name()
            .unwrap_or_else(|| candidate.folder_name.clone());
        let Some(funcs) = module.funcs() else {
            return Err(LoadError::InvalidCommands);
        };
        if funcs.is_empty() {
            // A positive count is part of the load contract; the
            // platform loaders already report it as `None`, this is
            // the defense-in-depth check.
            return Err(LoadError::InvalidCommands);
        }

        // Mirror the array in order (mirror index == array index).
        let mut items: Vec<FuncItemMirror> = funcs
            .iter()
            .map(|f| {
                if f.callable {
                    FuncItemMirror::command(f.name.clone(), 0, f.init_checked, f.shortcut)
                } else {
                    FuncItemMirror::separator()
                }
            })
            .collect();

        // Capacity check before any write-back: a plugin that cannot
        // fit must fail cleanly without consuming ids or mutating the
        // plugin's array.
        let callable = items.iter().filter(|i| !i.separator).count() as u32;
        let used = self.next_cmd_id - ID_PLUGINS_CMD;
        if callable > MENU_ID_CAPACITY - used {
            return Err(LoadError::TooManyCommands);
        }

        let next_before_assignment = self.next_cmd_id;
        menu::assign_ids(&mut items, &mut self.next_cmd_id);
        for (index, item) in items.iter().enumerate() {
            if !item.separator && !module.set_cmd_id(index, item.cmd_id as i32) {
                // The array changed under us: the plugin fails and the
                // ids it would have consumed return to the pool.
                self.next_cmd_id = next_before_assignment;
                return Err(LoadError::InvalidCommands);
            }
        }

        let first_cmd_id = items.iter().find(|i| !i.separator).map_or(0, |i| i.cmd_id);
        let info = LoadedInfo {
            module_name: format!("{}.dll", candidate.folder_name),
            display_name,
            first_cmd_id,
            command_count: callable,
        };
        self.plugins.push(PluginEntry {
            module_name: info.module_name.clone(),
            display_name: info.display_name.clone(),
            items,
            module,
        });
        Ok(info)
    }

    /// The "Plugins" menu model over the loaded set, for both the
    /// application's menu and the synthesized HMENU of
    /// `NPPM_GETMENUHANDLE`.
    pub fn menu_model(&self) -> Model {
        Model::new(
            self.plugins
                .iter()
                .map(|p| PluginMenu::new(p.display_name.clone(), p.items.clone()))
                .collect(),
        )
    }

    /// True when the command id belongs to a loaded menu command (the
    /// WM_COMMAND router's membership test for the menu range).
    pub fn is_menu_command(&self, cmd_id: u32) -> bool {
        self.plugins
            .iter()
            .flat_map(|p| p.items.iter())
            .any(|item| !item.separator && item.cmd_id == cmd_id)
    }

    /// Runs the command with this id (`WM_COMMAND` in the menu range).
    pub fn run_command(&mut self, cmd_id: u32) -> CommandResult {
        for entry in &mut self.plugins {
            for (index, item) in entry.items.iter().enumerate() {
                if !item.separator && item.cmd_id == cmd_id {
                    entry.module.invoke(index);
                    return CommandResult::Ran;
                }
            }
        }
        CommandResult::Unknown
    }

    /// Delivers one notification to every plugin in load order. The
    /// same struct goes to each plugin, like the reference.
    pub fn broadcast(&mut self, notification: &mut SCNotification) {
        for entry in &mut self.plugins {
            entry.module.notify(notification);
        }
    }

    /// Broadcasts `NPPN_TBMODIFICATION` (once, while the toolbar is
    /// being built, before `NPPN_READY`).
    pub fn notify_toolbar_modification(&mut self) {
        if self.tbmod_sent || self.ready_sent || self.shutdown_sent {
            return;
        }
        self.tbmod_sent = true;
        let mut notification = self.npp_event(NPPN_TBMODIFICATION);
        self.broadcast(&mut notification);
    }

    /// Broadcasts `NPPN_READY` (once, after the UI is up).
    pub fn notify_ready(&mut self) {
        if self.ready_sent || self.shutdown_sent {
            return;
        }
        self.ready_sent = true;
        let mut notification = self.npp_event(NPPN_READY);
        self.broadcast(&mut notification);
    }

    /// Broadcasts `NPPN_SHUTDOWN` (once) and releases every module.
    /// After shutdown the set is empty and all further events are
    /// no-ops. Call this before the main window is destroyed.
    pub fn shutdown(&mut self) {
        if self.shutdown_sent {
            return;
        }
        self.shutdown_sent = true;
        let mut notification = self.npp_event(NPPN_SHUTDOWN);
        for entry in &mut self.plugins {
            entry.module.notify(&mut notification);
        }
        // Dropping the modules releases the libraries (the Windows
        // module's Drop calls FreeLibrary).
        self.plugins.clear();
    }

    /// True after `NPPN_SHUTDOWN` was sent.
    pub fn is_shutdown(&self) -> bool {
        self.shutdown_sent
    }

    /// Relays one main-window message to every plugin's `messageProc`
    /// in load order. Return values are ignored, as in the reference
    /// relay.
    pub fn relay_message(&mut self, message: u32, w_param: usize, l_param: isize) {
        for entry in &mut self.plugins {
            entry.module.message_proc(message, w_param, l_param);
        }
    }

    /// The number of loaded plugins (the notification pump's
    /// delivery loop count).
    pub fn plugin_count(&self) -> usize {
        self.plugins.len()
    }

    /// Delivers one `SCN_*` notification to plugin `index` as its
    /// own struct copy — the pump's copy-per-plugin rule (§5.6): a
    /// plugin writing into its copy cannot affect any other. The
    /// copy is zero-initialized in the fields the notification does
    /// not use by construction (`SCNotification::new` + field sets).
    /// Out-of-range indexes are ignored (the set only shrinks at
    /// shutdown, when the pump is sealed).
    pub fn deliver_scn_copy(&mut self, index: usize, notification: &SCNotification) {
        if let Some(entry) = self.plugins.get_mut(index) {
            let mut copy = *notification;
            entry.module.notify(&mut copy);
        }
    }

    /// The module of plugin `index` as a raw pointer — the pump's
    /// no-borrow-spans-a-plugin-call delivery (§4.4): the set's
    /// borrow ends when this returns, so the plugin can be invoked
    /// while a reentrant message re-derives the set's state through
    /// the window procedures. `None` when `index` is out of range.
    ///
    /// SAFETY contract for callers: the pointer is valid while the
    /// set lives and the entry is not removed (entries are only
    /// removed at shutdown, when the pump is sealed and delivery
    /// has stopped).
    pub fn module_ptr(&mut self, index: usize) -> Option<*mut dyn PluginModule> {
        self.plugins
            .get_mut(index)
            .map(|entry| entry.module.as_mut() as *mut dyn PluginModule)
    }

    /// The plugin id allocators (`NPPM_ALLOCATECMDID`,
    /// `NPPM_ALLOCATEMARKER`, `NPPM_ALLOCATEINDICATOR`).
    pub fn allocators_mut(&mut self) -> &mut BridgeAllocators {
        &mut self.alloc
    }

    /// Builds the notification header for an application event: the
    /// main window as the sender, zero as the source id. The event
    /// matrix (which events carry which payload) is the notification
    /// pump's M2 work; the three startup/shutdown events carry no
    /// payload.
    fn npp_event(&self, code: u32) -> SCNotification {
        let mut notification = SCNotification::new(code);
        notification.hwnd_from = self.npp_data.npp_handle;
        notification.id_from = 0;
        notification
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_id_capacity_is_the_reference_range() {
        assert_eq!(MENU_ID_CAPACITY, 1000);
        assert_eq!(ID_PLUGINS_CMD, 22000);
        assert_eq!(ID_PLUGINS_CMD_LIMIT, 22999);
    }

    #[test]
    fn load_error_messages_name_the_cause() {
        let cases = [
            (LoadError::AnsiPlugin, "Unicode"),
            (LoadError::MalformedImage, "valid plugin library"),
            (LoadError::LibraryFailed, "could not be loaded"),
            (LoadError::MissingExport("beNotified"), "beNotified"),
            (LoadError::InvalidCommands, "command array"),
            (LoadError::TooManyCommands, "exhausted"),
            (LoadError::WrongArchitecture { machine: 0x014C }, "0x014c"),
        ];
        for (error, needle) in cases {
            let text = error.to_string();
            assert!(text.contains(needle), "message {text:?} lacks {needle:?}");
            assert!(!text.is_empty());
        }
    }
}
