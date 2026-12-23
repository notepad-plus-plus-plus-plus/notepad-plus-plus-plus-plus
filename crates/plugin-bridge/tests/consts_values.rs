//! Interface-constant conformance: key generated values are pinned
//! against numbers verified independently from the reference headers.
//!
//! The generator is the provenance path; this test is the drift guard.
//! The numbers below were cross-checked against the reference snapshot
//! headers (`Notepad_plus_msgs.h`, `resource.h`, `dockingResource.h`,
//! `NppConstants.h`, Scintilla `Scintilla.h`).

#![cfg(target_pointer_width = "64")]

use npp_plugin_bridge::abi::consts::*;

#[test]
fn message_bases() {
    // WM_USER (0x0400) + 1000 and WM_USER + 3000.
    assert_eq!(NPPMSG, 2024);
    assert_eq!(RUNCOMMAND_USER, 4024);
    assert_eq!(NPPN_FIRST, 1000);
    assert_eq!(DMM_MSG, 0x5000);
    assert_eq!(DMN_FIRST, 1050);
}

#[test]
fn command_id_ranges() {
    // resource.h: 22000–22999 plugin menu, 23000–24999 dynamic.
    assert_eq!(ID_PLUGINS_CMD, 22000);
    assert_eq!(ID_PLUGINS_CMD_LIMIT, 22999);
    assert_eq!(ID_PLUGINS_CMD_DYNAMIC, 23000);
    assert_eq!(ID_PLUGINS_CMD_DYNAMIC_LIMIT, 24999);
}

#[test]
fn representative_nppm_messages() {
    // (NPPMSG + n) offsets verified against the header's defines.
    assert_eq!(NPPM_GETCURRENTSCINTILLA, NPPMSG + 4);
    assert_eq!(NPPM_DMMREGASDCKDLG, NPPMSG + 33);
    assert_eq!(NPPM_MSGTOPLUGIN, NPPMSG + 47);
    assert_eq!(NPPM_MENUCOMMAND, NPPMSG + 48);
    assert_eq!(NPPM_GETNPPVERSION, NPPMSG + 50);
    assert_eq!(NPPM_GETPOSFROMBUFFERID, NPPMSG + 57);
    assert_eq!(NPPM_GETCURRENTBUFFERID, NPPMSG + 60);
    assert_eq!(NPPM_GETPLUGINSCONFIGDIR, NPPMSG + 46);
    assert_eq!(NPPM_ALLOCATECMDID, NPPMSG + 81);
    assert_eq!(NPPM_ALLOCATEMARKER, NPPMSG + 82);
    assert_eq!(NPPM_ALLOCATEINDICATOR, NPPMSG + 113);
    assert_eq!(NPPM_ADDSCNMODIFIEDFLAGS, NPPMSG + 117);
    assert_eq!(NPPM_CREATELEXER, NPPMSG + 110);

    // RUNCOMMAND_USER family offsets.
    assert_eq!(NPPM_GETFULLCURRENTPATH, RUNCOMMAND_USER + 1);
    assert_eq!(NPPM_GETCURRENTDIRECTORY, RUNCOMMAND_USER + 2);
    assert_eq!(NPPM_GETFILENAME, RUNCOMMAND_USER + 3);
    assert_eq!(NPPM_GETCURRENTWORD, RUNCOMMAND_USER + 6);
    assert_eq!(NPPM_GETNPPDIRECTORY, RUNCOMMAND_USER + 7);
    assert_eq!(NPPM_GETCURRENTLINE, RUNCOMMAND_USER + 8);
    assert_eq!(NPPM_GETCURRENTCOLUMN, RUNCOMMAND_USER + 9);
}

#[test]
fn nppn_notification_codes() {
    assert_eq!(NPPN_READY, NPPN_FIRST + 1);
    assert_eq!(NPPN_TBMODIFICATION, NPPN_FIRST + 2);
    assert_eq!(NPPN_FILEBEFOREOPEN, NPPN_FIRST + 6);
    assert_eq!(NPPN_FILEBEFORECLOSE, NPPN_FIRST + 3);
    assert_eq!(NPPN_FILECLOSED, NPPN_FIRST + 5);
    assert_eq!(NPPN_BUFFERACTIVATED, NPPN_FIRST + 10);
    assert_eq!(NPPN_LANGCHANGED, NPPN_FIRST + 11);
    assert_eq!(NPPN_READONLYCHANGED, NPPN_FIRST + 16);
    assert_eq!(NPPN_SHUTDOWN, NPPN_FIRST + 9);
    assert_eq!(NPPN_BEFORESHUTDOWN, NPPN_FIRST + 19);
    assert_eq!(NPPN_GLOBALMODIFIED, NPPN_FIRST + 30);
}

#[test]
fn docking_codes() {
    assert_eq!(DMM_CLOSE, DMM_MSG + 1);
    assert_eq!(DMM_DOCK, DMM_MSG + 2);
    assert_eq!(DMM_FLOAT, DMM_MSG + 3);
    assert_eq!(DMM_MOVE, DMM_MSG + 6);
    assert_eq!(DMM_UPDATEDISPINFO, DMM_MSG + 7);

    assert_eq!(DMN_CLOSE, DMN_FIRST + 1);
    assert_eq!(DMN_DOCK, DMN_FIRST + 2);
    assert_eq!(DMN_FLOAT, DMN_FIRST + 3);
    assert_eq!(DMN_SWITCHIN, DMN_FIRST + 4);
    assert_eq!(DMN_SWITCHOFF, DMN_FIRST + 5);
    assert_eq!(DMN_FLOATDROPPED, DMN_FIRST + 6);

    // Container encodings and default-dock bits.
    assert_eq!(CONT_LEFT, 0);
    assert_eq!(CONT_RIGHT, 1);
    assert_eq!(CONT_TOP, 2);
    assert_eq!(CONT_BOTTOM, 3);
    assert_eq!(DOCKCONT_MAX, 4);
    assert_eq!(DWS_ICONTAB, 0x1);
    assert_eq!(DWS_ADDINFO, 0x4);
    assert_eq!(DWS_DF_CONT_LEFT, 0 << 28);
    assert_eq!(DWS_DF_CONT_TOP, 2 << 28);
    assert_eq!(DWS_DF_CONT_BOTTOM, 3 << 28);
    assert_eq!(DWS_DF_FLOATING, 0x8000_0000);
}

#[test]
fn lang_type_ids() {
    use lang_type::*;
    assert_eq!(L_TEXT, 0);
    assert_eq!(L_C, 2);
    assert_eq!(L_CPP, 3);
    assert_eq!(L_HTML, 8);
    assert_eq!(L_XML, 9);
    assert_eq!(L_PYTHON, 22);
    assert_eq!(L_JSON, 57);
    assert_eq!(L_JAVASCRIPT, 58);
    assert_eq!(L_RUST, 81);
    // L_EXTERNAL is the last enumerator.
    assert_eq!(L_EXTERNAL, 97);
}

#[test]
fn uni_mode_ids() {
    use uni_mode::*;
    assert_eq!(uni8Bit, 0);
    assert_eq!(uniUTF8, 1);
    assert_eq!(uni16BE, 2);
    assert_eq!(uni16LE, 3);
    assert_eq!(uniUTF8_NoBOM, 4);
    assert_eq!(uni7Bit, 5);
    assert_eq!(uni16BE_NoBOM, 6);
    assert_eq!(uni16LE_NoBOM, 7);
    assert_eq!(uniEnd, 8);
}

#[test]
fn eol_type_ids() {
    use eol_type::*;
    assert_eq!(windows, 0);
    assert_eq!(macos, 1);
    assert_eq!(unix, 2);
    assert_eq!(unknown, 3);
    assert_eq!(osdefault, windows);
}

#[test]
fn win_ver_ids() {
    use win_ver::*;
    assert_eq!(WV_UNKNOWN, 0);
    assert_eq!(WV_WIN7, 11);
    assert_eq!(WV_WIN10, 14);
    assert_eq!(WV_WIN11, 15);
}

#[test]
fn sc_notification_abi_codes() {
    assert_eq!(SCN_STYLENEEDED, 2000);
    assert_eq!(SCN_CHARADDED, 2001);
    assert_eq!(SCN_SAVEPOINTREACHED, 2002);
    assert_eq!(SCN_SAVEPOINTLEFT, 2003);
    assert_eq!(SCN_MODIFYATTEMPTRO, 2004);
    assert_eq!(SCN_UPDATEUI, 2007);
    assert_eq!(SCN_MODIFIED, 2008);
    assert_eq!(SCN_MACRORECORD, 2009);
    assert_eq!(SCN_MARGINCLICK, 2010);
    assert_eq!(SCN_ZOOM, 2018);
    assert_eq!(SCEN_SETFOCUS, 512);
    assert_eq!(SCEN_KILLFOCUS, 256);
    assert_eq!(SCEN_CHANGE, 768);
}

#[test]
fn sc_mod_and_update_flags() {
    assert_eq!(SC_MOD_INSERTTEXT, 0x1);
    assert_eq!(SC_MOD_DELETETEXT, 0x2);
    assert_eq!(SC_MOD_CHANGESTYLE, 0x4);
    assert_eq!(SC_MOD_CHANGEFOLD, 0x8);
    assert_eq!(SC_PERFORMED_USER, 0x10);
    assert_eq!(SC_PERFORMED_UNDO, 0x20);
    assert_eq!(SC_PERFORMED_REDO, 0x40);
    assert_eq!(SC_MOD_CHANGEMARKER, 0x200);
    assert_eq!(SC_MOD_CHANGEINDICATOR, 0x4000);
    assert_eq!(SC_MOD_INSERTCHECK, 0x100000);
    assert_eq!(SC_MODEVENTMASKALL, 0x7FFFFF);

    assert_eq!(SC_UPDATE_CONTENT, 0x1);
    assert_eq!(SC_UPDATE_SELECTION, 0x2);
    assert_eq!(SC_UPDATE_V_SCROLL, 0x4);
    assert_eq!(SC_UPDATE_H_SCROLL, 0x8);
}

#[test]
fn default_modified_flag_filter() {
    // The reference's default SCN_MODIFIED delivery filter for plugins:
    // insert, delete, undo, redo, and change-indicator bits.
    let default_mask = SC_MOD_INSERTTEXT
        | SC_MOD_DELETETEXT
        | SC_PERFORMED_UNDO
        | SC_PERFORMED_REDO
        | SC_MOD_CHANGEINDICATOR;
    assert_eq!(default_mask, 0x4063);
}
