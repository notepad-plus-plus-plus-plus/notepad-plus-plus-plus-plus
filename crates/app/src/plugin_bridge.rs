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
//! On non-Windows platforms the bridge attaches nothing: the plugin
//! ABI is Win32, so [`PluginBridge::create`] returns `None` and every
//! call site is a no-op. The bridge crate's portable logic stays
//! exercised by its own tests everywhere.

use std::path::PathBuf;

use gpui_kit::Window;

#[cfg(windows)]
use npp_plugin_bridge::abi::NppData;
use npp_plugin_bridge::discovery::PluginCandidate;
use npp_plugin_bridge::host::LoadError;
use npp_plugin_bridge::host::LoadedInfo;
use npp_plugin_bridge::host::PluginSet;
use npp_plugin_bridge::menu::PluginMenu;

/// The bridge state attached to the shell: the plugin set plus the
/// window-sink token. Constructed once after the main window exists;
/// the set must never move afterwards (the sinks hold its address).
pub struct PluginBridge {
    plugins: PluginSet,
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
    /// plugin set with empty handles, ready to be placed at its final
    /// address (the shell entity's field). The sinks attach afterwards
    /// with [`PluginBridge::attach_sinks`], once the set can no longer
    /// move — the sinks hold the set's address.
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
                attached: None,
            })
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    /// Attaches the window sinks to the main window: subclasses it,
    /// creates the two hidden editor windows, and fills the handles
    /// the plugins' `setInfo` will receive. Must be called after the
    /// bridge reached its final address. False when the handle is
    /// unavailable or the sinks could not attach (the failure is
    /// reported to stderr; the application keeps working without
    /// plugins).
    pub fn attach_sinks(&mut self, window: &mut Window) -> bool {
        #[cfg(windows)]
        {
            use raw_window_handle::HasWindowHandle;

            // The inherent `Window::window_handle` returns the GPUI
            // handle; the raw handle comes from the trait, spelled out
            // to avoid the name collision.
            let raw = match raw_window_handle::HasWindowHandle::window_handle(window) {
                Ok(raw) => raw,
                Err(_) => return false,
            };
            let raw_window_handle::RawWindowHandle::Win32(win32) = raw.as_raw() else {
                return false;
            };
            let main = win32.hwnd.get() as isize;

            let attached = match npp_plugin_bridge::sink::win::attach(main, &mut self.plugins) {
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
            self.attached = Some(attached);
            true
        }
        #[cfg(not(windows))]
        {
            let _ = window;
            false
        }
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

    /// The shutdown ordering: `NPPN_SHUTDOWN` to every plugin, then
    /// sink detach (the subclass comes off and the editor windows are
    /// destroyed), then module release. Idempotent; also the `Drop`
    /// behavior so a missed call cannot leave the subclass installed
    /// past the window's lifetime.
    pub fn shutdown(&mut self) {
        self.plugins.shutdown();
        #[cfg(windows)]
        if let Some(attached) = self.attached.take() {
            drop(attached);
        }
    }
}

impl Drop for PluginBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}
