//! Plugin ABI surface: structure mirrors and interface constants.
//!
//! - [`structs`] mirrors every `#[repr(C)]` structure a plugin can
//!   observe, with layouts locked by `tests/abi_layout.rs`.
//! - [`consts`] carries the generated message/notification constants
//!   (`NPPM_*`, `NPPN_*`, `SCN_*`, docking codes, `LangType`, `UniMode`,
//!   `EolType`, …), regenerated only by `tools/gen_constants.py`.

pub mod consts;
pub mod structs;

pub use structs::{
    CommunicationInfo, DockedWidgetData, FuncItem, MENU_ITEM_NAME_LEN, NppData, Rect,
    SCNotification, SessionInfo, ShortcutKey, ToolbarIcons, ToolbarIconsWithDarkMode,
};
