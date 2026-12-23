//! The M1 acceptance test: the real DLL conformance run.
//!
//! Compiles nothing itself — `tools/conformance/build.cmd` (run by
//! Windows CI before `cargo test`) builds the original C plugins
//! into `<target>/conformance/plugins`. This test scans that tree,
//! loads the candidates through the real Windows loader, and proves
//! the M1 acceptance line: the hello plugin loads, its menu items
//! appear and run, and the `isUnicode` / PE-architecture rejections
//! hold.
//!
//! The plugin reports observable facts (the recorded window handles,
//! the command id written back into its own array, the notification
//! codes) into a marker file this test controls through the
//! `BRIDGE_HELLO_MARKER` environment variable.
//!
//! The test skips when the tree is absent (developer machines without
//! MSVC; every platform but Windows): a skipped conformance run is
//! honest, a faked one is not.

#![cfg(windows)]
// The marker protocol writes the process environment for the loaded
// plugin DLLs to read; those writes are the test's only unsafe code.
#![allow(unsafe_code)]

use std::path::PathBuf;

use npp_plugin_bridge::abi::NppData;
use npp_plugin_bridge::abi::consts::NPPN_READY;
use npp_plugin_bridge::abi::consts::NPPN_SHUTDOWN;
use npp_plugin_bridge::discovery;
use npp_plugin_bridge::host::LoadError;
use npp_plugin_bridge::host::PluginSet;
use npp_plugin_bridge::host::win::WinLoader;
use npp_plugin_bridge::pe::machine;

/// The marker file the plugins append to.
fn marker_path() -> PathBuf {
    std::env::temp_dir().join(format!("npp-bridge-hello-{}.txt", std::process::id()))
}

/// The conformance tree: the env override, else the default location
/// under the workspace target directory.
fn conformance_root() -> PathBuf {
    if let Ok(root) = std::env::var("BRIDGE_CONFORMANCE_TREE") {
        return PathBuf::from(root);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/conformance/plugins")
}

/// The three handles handed to `setInfo`: distinct non-null sentinels
/// whose hex form the hello plugin writes back.
const MAIN: usize = 0x1122_3344_5566_7788;
const SCI_MAIN: usize = 0x8877_6655_4433_2211;
const SCI_SECOND: usize = 0x00AA_BBCC_DDEE_FF11;

#[test]
fn hello_conformance_run() {
    let root = conformance_root();
    if !root.is_dir() {
        // No compiled conformance plugins here: skip honestly.
        eprintln!(
            "skipping the conformance run: no plugin tree at {}",
            root.display()
        );
        return;
    }
    let marker = marker_path();
    let _ = std::fs::remove_file(&marker);
    // The conformance plugins read this variable from the process
    // environment; the test binary is single-threaded at this point.
    // SAFETY: no other thread reads or writes the environment here.
    unsafe { std::env::set_var("BRIDGE_HELLO_MARKER", &marker) };

    // The tree carries five plugins: three real (the Unicode hello
    // plugin, the ANSI rejection plugin, and the M2 transform
    // plugin this test leaves to its own conformance run) and two
    // synthetic
    // candidates this test writes (a wrong-architecture PE and a
    // non-PE file), proving the load gates at the DLL level.
    let wrong_arch = root.join("I386Bridge/I386Bridge.dll");
    std::fs::create_dir_all(wrong_arch.parent().expect("parent")).expect("mkdir");
    std::fs::write(&wrong_arch, minimal_pe(machine::I386)).expect("write stub");
    let malformed = root.join("NotPeBridge/NotPeBridge.dll");
    std::fs::create_dir_all(malformed.parent().expect("parent")).expect("mkdir");
    std::fs::write(&malformed, b"this is not a DLL at all").expect("write stub");

    let candidates = discovery::scan_roots(&[root]);
    let names: Vec<&str> = candidates.iter().map(|c| c.folder_name.as_str()).collect();
    assert_eq!(
        names,
        [
            "AnsiBridge",
            "HelloBridge",
            "I386Bridge",
            "NotPeBridge",
            "TransformBridge"
        ],
        "the scan finds the conformance tree in name order"
    );

    let npp_data = NppData {
        npp_handle: MAIN as *mut core::ffi::c_void,
        scintilla_main_handle: SCI_MAIN as *mut core::ffi::c_void,
        scintilla_second_handle: SCI_SECOND as *mut core::ffi::c_void,
    };
    let mut set = PluginSet::new(npp_data);
    let mut loader = WinLoader::new();

    // The synthetic candidates are refused by the loader's gates
    // before any library load: wrong architecture, malformed image.
    let i386 = candidates
        .iter()
        .find(|c| c.folder_name == "I386Bridge")
        .expect("candidate");
    assert_eq!(
        set.load(&mut loader, i386).unwrap_err(),
        LoadError::WrongArchitecture {
            machine: machine::I386
        }
    );
    let not_pe = candidates
        .iter()
        .find(|c| c.folder_name == "NotPeBridge")
        .expect("candidate");
    assert_eq!(
        set.load(&mut loader, not_pe).unwrap_err(),
        LoadError::MalformedImage
    );

    // The ANSI plugin is rejected after load, before setInfo.
    let ansi = candidates
        .iter()
        .find(|c| c.folder_name == "AnsiBridge")
        .expect("candidate");
    assert_eq!(
        set.load(&mut loader, ansi).unwrap_err(),
        LoadError::AnsiPlugin
    );
    let marker_text = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        marker_text.contains("ansi isUnicode"),
        "isUnicode ran: {marker_text:?}"
    );
    assert!(
        !marker_text.contains("ansi setInfo"),
        "the ANSI gate must hold before setInfo: {marker_text:?}"
    );

    // The hello plugin loads with its three entries.
    let hello = candidates
        .iter()
        .find(|c| c.folder_name == "HelloBridge")
        .expect("candidate");
    let info = set
        .load(&mut loader, hello)
        .expect("the hello plugin loads");
    assert_eq!(info.module_name, "HelloBridge.dll");
    assert_eq!(info.display_name, "Hello Bridge");
    assert_eq!(info.first_cmd_id, 22000);
    assert_eq!(info.command_count, 2);

    // The menu items appear.
    let model = set.menu_model();
    let hello_menu = model
        .plugins()
        .iter()
        .find(|p| p.name == "Hello Bridge")
        .expect("the plugin submenu exists");
    assert_eq!(hello_menu.items.len(), 3);
    assert_eq!(hello_menu.items[0].name, "About the bridge");
    assert!(hello_menu.items[1].separator);
    assert_eq!(hello_menu.items[2].name, "Report the command id");
    assert_eq!(
        model.checked(22001),
        Some(true),
        "the checked flag mirrors init2Check"
    );

    // The READY wave reaches the plugin.
    set.notify_ready();
    let marker_text = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        marker_text.contains(&format!("notify {}", NPPN_READY)),
        "NPPN_READY delivered: {marker_text:?}"
    );

    // The commands run: the first reports the handshake handles, the
    // second the command id the host wrote into the plugin's array.
    set.run_command(22000);
    set.run_command(22001);
    let marker_text = std::fs::read_to_string(&marker).unwrap_or_default();
    let expected_handles = format!(
        "handles {:016x} {:016x} {:016x}",
        MAIN, SCI_MAIN, SCI_SECOND
    );
    assert!(
        marker_text.contains(&expected_handles),
        "setInfo delivered the exact handles: {marker_text:?}"
    );
    assert!(
        marker_text.contains("cmd 22001"),
        "the command id was written back into the plugin's array: {marker_text:?}"
    );

    // Shutdown: the SHUTDOWN wave arrives, then the set is empty.
    set.shutdown();
    let marker_text = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        marker_text.contains(&format!("notify {}", NPPN_SHUTDOWN)),
        "NPPN_SHUTDOWN delivered: {marker_text:?}"
    );
    assert!(set.is_shutdown());
    assert_eq!(set.len(), 0);

    // SAFETY: the test binary is single-threaded at this point.
    unsafe { std::env::remove_var("BRIDGE_HELLO_MARKER") };
    let _ = std::fs::remove_file(&marker);
}

/// A minimal PE image with the given machine type: enough header for
/// the loader's architecture gate, never a loadable DLL.
fn minimal_pe(machine: u16) -> Vec<u8> {
    let mut image = vec![0u8; 0x80];
    image[..2].copy_from_slice(b"MZ");
    image[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
    image[0x40..0x44].copy_from_slice(b"PE\0\0");
    image[0x44..0x46].copy_from_slice(&machine.to_le_bytes());
    image
}
