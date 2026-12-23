//! ABI layout conformance: every `#[repr(C)]` mirror is pinned to the
//! x64 reference layout by hard-coded sizes and field offsets.
//!
//! The numbers come from the reference headers' field orders and the
//! x64 widths (pointer 8, `long`/`int` 4, C++ `bool` 1, `Sci_Position`
//! = `intptr_t` 8). A failing assertion here means the wire format
//! drifted — a plugin would misread the structure — so every failure is
//! a release blocker.
//!
//! These tests are x64-only: the bridge's compatibility target is x64,
//! and the offsets are meaningless under other pointer widths.

#![cfg(target_pointer_width = "64")]

use npp_plugin_bridge::abi::*;
use std::mem::{offset_of, size_of};

#[test]
fn npp_data_layout() {
    assert_eq!(size_of::<NppData>(), 24);
    assert_eq!(offset_of!(NppData, npp_handle), 0);
    assert_eq!(offset_of!(NppData, scintilla_main_handle), 8);
    assert_eq!(offset_of!(NppData, scintilla_second_handle), 16);
    assert_eq!(align_of::<NppData>(), 8);
}

#[test]
fn shortcut_key_layout() {
    assert_eq!(size_of::<ShortcutKey>(), 4);
    assert_eq!(offset_of!(ShortcutKey, is_ctrl), 0);
    assert_eq!(offset_of!(ShortcutKey, is_alt), 1);
    assert_eq!(offset_of!(ShortcutKey, is_shift), 2);
    assert_eq!(offset_of!(ShortcutKey, key), 3);
    assert_eq!(align_of::<ShortcutKey>(), 1);
}

#[test]
fn func_item_layout() {
    // 64 wchar_t (128) + fn ptr (8) + int (4) + bool (1) + pad (7) + ptr (8).
    assert_eq!(size_of::<FuncItem>(), 152);
    assert_eq!(offset_of!(FuncItem, item_name), 0);
    assert_eq!(offset_of!(FuncItem, p_func), 128);
    assert_eq!(offset_of!(FuncItem, cmd_id), 136);
    assert_eq!(offset_of!(FuncItem, init2_check), 140);
    assert_eq!(offset_of!(FuncItem, p_sh_key), 144);
    assert_eq!(align_of::<FuncItem>(), 8);
    assert_eq!(size_of::<<FuncItem as FuncItemNameField>::Name>(), 128);
}

/// Helper alias so the name buffer width is pinned too.
trait FuncItemNameField {
    type Name;
}

impl FuncItemNameField for FuncItem {
    type Name = [u16; MENU_ITEM_NAME_LEN];
}

#[test]
fn sc_notification_layout() {
    // Full reference layout including the trailing characterSource.
    assert_eq!(size_of::<SCNotification>(), 160);
    assert_eq!(align_of::<SCNotification>(), 8);

    // NMHDR-compatible prefix.
    assert_eq!(offset_of!(SCNotification, hwnd_from), 0);
    assert_eq!(offset_of!(SCNotification, id_from), 8);
    assert_eq!(offset_of!(SCNotification, code), 16);

    // Sci_Position fields are 8-byte aligned; the 4-byte NMHDR tail
    // (code) leaves 4 bytes of padding before `position`.
    assert_eq!(offset_of!(SCNotification, position), 24);
    assert_eq!(offset_of!(SCNotification, ch), 32);
    assert_eq!(offset_of!(SCNotification, modifiers), 36);
    assert_eq!(offset_of!(SCNotification, modification_type), 40);
    assert_eq!(offset_of!(SCNotification, text), 48);
    assert_eq!(offset_of!(SCNotification, length), 56);
    assert_eq!(offset_of!(SCNotification, lines_added), 64);
    // int message at 72, then 4 bytes padding before the 8-aligned
    // wParam at 80.
    assert_eq!(offset_of!(SCNotification, message), 72);
    assert_eq!(offset_of!(SCNotification, w_param), 80);
    assert_eq!(offset_of!(SCNotification, l_param), 88);
    assert_eq!(offset_of!(SCNotification, line), 96);
    assert_eq!(offset_of!(SCNotification, fold_level_now), 104);
    assert_eq!(offset_of!(SCNotification, fold_level_prev), 108);
    assert_eq!(offset_of!(SCNotification, margin), 112);
    assert_eq!(offset_of!(SCNotification, list_type), 116);
    assert_eq!(offset_of!(SCNotification, x), 120);
    assert_eq!(offset_of!(SCNotification, y), 124);
    assert_eq!(offset_of!(SCNotification, token), 128);
    assert_eq!(offset_of!(SCNotification, annotation_lines_added), 136);
    assert_eq!(offset_of!(SCNotification, updated), 144);
    assert_eq!(offset_of!(SCNotification, list_completion_method), 148);
    assert_eq!(offset_of!(SCNotification, character_source), 152);
}

#[test]
fn sc_notification_constructor_zeroes_and_sets_code() {
    let n = SCNotification::new(consts::SCN_MODIFIED);
    assert_eq!(n.code, consts::SCN_MODIFIED);
    assert!(n.hwnd_from.is_null());
    assert_eq!(n.id_from, 0);
    assert_eq!(n.position, 0);
    assert_eq!(n.modification_type, 0);
    assert!(n.text.is_null());
    assert_eq!(n.character_source, 0);
}

#[test]
fn communication_info_layout() {
    // long (4) + pad (4) + two pointers (16).
    assert_eq!(size_of::<CommunicationInfo>(), 24);
    assert_eq!(offset_of!(CommunicationInfo, internal_msg), 0);
    assert_eq!(offset_of!(CommunicationInfo, src_module_name), 8);
    assert_eq!(offset_of!(CommunicationInfo, info), 16);
}

#[test]
fn session_info_layout() {
    // ptr (8) + int (4) + pad (4) + ptr (8).
    assert_eq!(size_of::<SessionInfo>(), 24);
    assert_eq!(offset_of!(SessionInfo, session_file_path_name), 0);
    assert_eq!(offset_of!(SessionInfo, nb_file), 8);
    assert_eq!(offset_of!(SessionInfo, files), 16);
}

#[test]
fn toolbar_icons_layout() {
    assert_eq!(size_of::<ToolbarIcons>(), 16);
    assert_eq!(offset_of!(ToolbarIcons, toolbar_bmp), 0);
    assert_eq!(offset_of!(ToolbarIcons, toolbar_icon), 8);

    assert_eq!(size_of::<ToolbarIconsWithDarkMode>(), 24);
    assert_eq!(offset_of!(ToolbarIconsWithDarkMode, toolbar_bmp), 0);
    assert_eq!(offset_of!(ToolbarIconsWithDarkMode, toolbar_icon), 8);
    assert_eq!(
        offset_of!(ToolbarIconsWithDarkMode, toolbar_icon_dark_mode),
        16
    );
}

#[test]
fn rect_layout() {
    assert_eq!(size_of::<Rect>(), 16);
    assert_eq!(offset_of!(Rect, left), 0);
    assert_eq!(offset_of!(Rect, top), 4);
    assert_eq!(offset_of!(Rect, right), 8);
    assert_eq!(offset_of!(Rect, bottom), 12);
}

#[test]
fn docked_widget_data_layout() {
    assert_eq!(size_of::<DockedWidgetData>(), 72);
    assert_eq!(offset_of!(DockedWidgetData, h_client), 0);
    assert_eq!(offset_of!(DockedWidgetData, psz_name), 8);
    assert_eq!(offset_of!(DockedWidgetData, dlg_id), 16);
    assert_eq!(offset_of!(DockedWidgetData, u_mask), 20);
    assert_eq!(offset_of!(DockedWidgetData, h_icon_tab), 24);
    assert_eq!(offset_of!(DockedWidgetData, psz_add_info), 32);
    assert_eq!(offset_of!(DockedWidgetData, rc_float), 40);
    assert_eq!(offset_of!(DockedWidgetData, i_prev_cont), 56);
    // 4 bytes padding after iPrevCont before pszModuleName.
    assert_eq!(offset_of!(DockedWidgetData, psz_module_name), 64);
}
