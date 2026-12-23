//! The plugin-visible ABI: `#[repr(C)]` structure mirrors.
//!
//! Every struct a plugin can observe through the interface is mirrored
//! here with the exact field order, widths, and alignment of the x64
//! reference compiler. The mirrors are locked by layout tests
//! (`tests/abi_layout.rs`) that hard-code the sizes and field offsets
//! taken from the reference headers, so an accidental layout change
//! cannot slip in silently.
//!
//! Pointer fields are declared as their width-matched Rust primitives
//! (`*mut c_void`, `*const c_void`, function pointers) so the layout
//! holds on every platform with 8-byte pointers; the Windows-only
//! modules in later milestones reinterpret them into `HWND`, `HICON`,
//! and friends, which are the same width.
//!
//! Provenance: field orders and widths are unprotectable interface
//! facts read from the reference headers; all Rust here is original.

use core::ffi::c_void;

/// The size of a plugin menu-item name buffer, in `wchar_t` units
/// (reference `menuItemSize`).
pub const MENU_ITEM_NAME_LEN: usize = 64;

/// The handshake payload passed to the plugin's `setInfo` export.
///
/// x64 layout: 24 bytes, three pointer-width handles in fixed order.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NppData {
    /// The application main window handle.
    pub npp_handle: *mut c_void,
    /// View 0's editor control handle.
    pub scintilla_main_handle: *mut c_void,
    /// View 1's editor control handle.
    pub scintilla_second_handle: *mut c_void,
}

/// A default shortcut request inside a `FuncItem`.
///
/// x64 layout: 4 bytes — three C++ `bool` fields (1 byte each) followed
/// by the virtual-key code byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortcutKey {
    /// Ctrl held.
    pub is_ctrl: u8,
    /// Alt held.
    pub is_alt: u8,
    /// Shift held.
    pub is_shift: u8,
    /// Virtual-key code (`VK_*`).
    pub key: u8,
}

impl ShortcutKey {
    /// Parses the mirror into the boolean triad plus key. C++ `bool` on
    /// the wire is any non-zero byte meaning true.
    pub fn parts(&self) -> (bool, bool, bool, u8) {
        (
            self.is_ctrl != 0,
            self.is_alt != 0,
            self.is_shift != 0,
            self.key,
        )
    }
}

/// The plugin command array entry returned by `getFuncsArray`.
///
/// x64 layout: 152 bytes — the 64-`wchar_t` name buffer, the command
/// function pointer, the host-assigned command id, the initial check
/// flag, padding, and the optional shortcut pointer. An entry whose
/// function pointer is null renders as a menu separator.
#[repr(C)]
pub struct FuncItem {
    /// The menu caption, NUL-terminated within 64 `wchar_t`.
    pub item_name: [u16; MENU_ITEM_NAME_LEN],
    /// The command callback; null means "separator".
    pub p_func: Option<extern "C" fn()>,
    /// The command id, written by the host before first use.
    pub cmd_id: i32,
    /// Non-zero starts the menu item checked.
    pub init2_check: u8,
    /// Optional default shortcut; null when unset.
    pub p_sh_key: *const ShortcutKey,
}

/// The notification structure delivered to `beNotified`.
///
/// x64 layout: 160 bytes, the full reference field order including the
/// trailing `characterSource` field. The host allocates the struct, so
/// the mirror must be the reference size: plugins may copy the whole
/// struct or read any field, and a short allocation would let a plugin
/// read or write past the end. Fields beyond the ones a notification
/// uses are zeroed before delivery.
///
/// `nmhdr` is inlined (not a separate field at an offset) exactly as
/// the reference declares it, so the wire offsets line up.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SCNotification {
    // -- NMHDR-compatible prefix -------------------------------------
    /// Sender: the main window for `NPPN_*`, the view's editor handle
    /// for `SCN_*`.
    pub hwnd_from: *mut c_void,
    /// For `NPPN_*` document events: the BufferID. Otherwise the
    /// control id or a payload pointer per the documented exception
    /// list.
    pub id_from: usize,
    /// The notification code (`NPPN_*`, `SCN_*`, or `DMN_*`).
    pub code: u32,
    // -- Document positions ------------------------------------------
    /// Byte position the notification refers to.
    pub position: isize,
    /// Character code (`SCN_CHARADDED`, `SCN_KEY`, autocompletion).
    pub ch: i32,
    /// Keyboard/mouse modifiers (`SCMOD_*`).
    pub modifiers: i32,
    /// `SC_MOD_*` flags (`SCN_MODIFIED`).
    pub modification_type: i32,
    /// Text payload pointer (`SCN_MODIFIED` and others).
    pub text: *const c_void,
    /// Length of the modification.
    pub length: isize,
    /// Lines added or removed.
    pub lines_added: isize,
    /// Recorded message (`SCN_MACRORECORD`).
    pub message: i32,
    /// Recorded `wParam` (`SCN_MACRORECORD`).
    pub w_param: usize,
    /// Recorded `lParam` (`SCN_MACRORECORD`).
    pub l_param: isize,
    /// Line the notification refers to.
    pub line: isize,
    /// Fold level after the change (`SCN_MODIFIED`).
    pub fold_level_now: i32,
    /// Fold level before the change (`SCN_MODIFIED`).
    pub fold_level_prev: i32,
    /// Margin number (`SCN_MARGINCLICK` family).
    pub margin: i32,
    /// List type (`SCN_USERLISTSELECTION` family).
    pub list_type: i32,
    /// X coordinate (`SCN_DWELL*`).
    pub x: i32,
    /// Y coordinate (`SCN_DWELL*`).
    pub y: i32,
    /// Container token (`SC_MOD_CONTAINER`).
    pub token: i32,
    /// Annotation lines added (`SC_MOD_CHANGEANNOTATION`).
    pub annotation_lines_added: isize,
    /// `SC_UPDATE_*` bits (`SCN_UPDATEUI`).
    pub updated: i32,
    /// Completion method (`SCN_AUTOC*` family).
    pub list_completion_method: i32,
    /// Input source (`SCN_CHARADDED`, Scintilla 5 addition).
    pub character_source: i32,
}

impl SCNotification {
    /// A zeroed notification with the given code — the starting point
    /// for synthesis. Every field not explicitly set stays zero, which
    /// is exactly the reference's "unused fields are zero" rule.
    pub fn new(code: u32) -> Self {
        let mut this: Self = zeroed();
        this.code = code;
        this
    }
}

impl Default for SCNotification {
    fn default() -> Self {
        zeroed()
    }
}

/// Zeroed `SCNotification` without `unsafe` (all fields are integers
/// and pointers; `0` bit pattern via ` ptr null` literals per field).
fn zeroed() -> SCNotification {
    SCNotification {
        hwnd_from: core::ptr::null_mut(),
        id_from: 0,
        code: 0,
        position: 0,
        ch: 0,
        modifiers: 0,
        modification_type: 0,
        text: core::ptr::null(),
        length: 0,
        lines_added: 0,
        message: 0,
        w_param: 0,
        l_param: 0,
        line: 0,
        fold_level_now: 0,
        fold_level_prev: 0,
        margin: 0,
        list_type: 0,
        x: 0,
        y: 0,
        token: 0,
        annotation_lines_added: 0,
        updated: 0,
        list_completion_method: 0,
        character_source: 0,
    }
}

/// The payload of `NPPM_MSGTOPLUGIN`: plugin-to-plugin messaging.
///
/// x64 layout: 24 bytes — the `long` command id, padding, the source
/// module name pointer, and the plugin-defined payload pointer.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CommunicationInfo {
    /// The command id agreed between the two plugins.
    pub internal_msg: i32,
    /// The complete module name (with `.dll`) of the sender.
    pub src_module_name: *const u16,
    /// The plugin-defined payload.
    pub info: *mut c_void,
}

/// The payload of `NPPM_SAVESESSION` / `NPPM_LOADSESSION`.
///
/// x64 layout: 24 bytes — session file path, file count, and the file
/// name array pointer. (`int` is followed by pointer alignment padding.)
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct SessionInfo {
    /// Full session file path name.
    pub session_file_path_name: *mut u16,
    /// Number of entries in `files`.
    pub nb_file: i32,
    /// Array of full-path file names.
    pub files: *mut *mut u16,
}

/// The payload of `NPPM_ADDTOOLBARICON_DEPRECATED`.
///
/// x64 layout: 16 bytes — two GDI handles.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ToolbarIcons {
    /// The bitmap-format toolbar icon.
    pub toolbar_bmp: *mut c_void,
    /// The icon-format toolbar icon.
    pub toolbar_icon: *mut c_void,
}

/// The payload of `NPPM_ADDTOOLBARICON_FORDARKMODE`.
///
/// x64 layout: 24 bytes — three GDI handles, the third used when dark
/// mode is enabled.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ToolbarIconsWithDarkMode {
    /// The bitmap-format toolbar icon.
    pub toolbar_bmp: *mut c_void,
    /// The icon-format toolbar icon.
    pub toolbar_icon: *mut c_void,
    /// The dark-mode icon.
    pub toolbar_icon_dark_mode: *mut c_void,
}

/// A Win32 `RECT` as used by the floating-window rectangle in
/// [`DockedWidgetData`].
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Right edge.
    pub right: i32,
    /// Bottom edge.
    pub bottom: i32,
}

/// The payload of `NPPM_DMMREGASDCKDLG`: docking registration.
///
/// x64 layout: 72 bytes, the exact reference field order. `psz_name`,
/// `psz_add_info`, and `psz_module_name` are plugin-owned strings read
/// (and copied where documented) at message time; `h_client` is the
/// plugin's dialog window, re-parented by the host but never destroyed
/// by it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DockedWidgetData {
    /// The plugin's dialog window handle (required).
    pub h_client: *mut c_void,
    /// The panel title shown in the dock tab (required).
    pub psz_name: *const u16,
    /// The `FuncItem` index that toggles this panel.
    pub dlg_id: i32,
    /// `DWS_*` mask bits.
    pub u_mask: u32,
    /// Optional tab icon handle.
    pub h_icon_tab: *mut c_void,
    /// Optional extra tab text.
    pub psz_add_info: *const u16,
    /// Internal: last floating rectangle.
    pub rc_float: Rect,
    /// Internal: previous container, used for float toggling.
    pub i_prev_cont: i32,
    /// REQUIRED: the plugin's own DLL file name, the persistence key.
    pub psz_module_name: *const u16,
}
