//! Windows executable branding: the version resource and the
//! application icon (AGENTS.md §15 — the product identity is
//! `Notepad`; the version strings must match what the binary itself
//! reports, including the release pipeline's pre-release stamp).
//!
//! The resource block only builds for Windows targets; the resource
//! writer is a pure-Rust PE resource compiler, so this works on
//! Windows CI and in cross builds alike.

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/notepad.ico");
    println!("cargo:rerun-if-env-changed=NOTEPAD_BUILD_PRERELEASE");
    println!("cargo:rerun-if-env-changed=NOTEPAD_OFFICIAL_BUILD");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let stamp = env::var("NOTEPAD_BUILD_PRERELEASE").unwrap_or_default();
    let display_version = format!("{version}{stamp}");

    // The numeric file version carries four fields; the display
    // version keeps the pre-release stamp verbatim.
    let mut numeric = version
        .split('.')
        .map(|field| field.parse::<u64>().unwrap_or(0))
        .collect::<Vec<_>>();
    numeric.resize(4, 0);

    let mut resource = winresource::WindowsResource::new();
    // rc.exe runs with the toolkit's working directory, so the icon
    // reference must be absolute to resolve, and the resource compiler
    // only understands Windows-style backslash separators. The icon
    // lives with the workspace's shared assets, not inside the crate.
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("cargo sets the manifest dir");
    let icon = std::path::Path::new(&manifest_dir)
        .join("..")
        .join("..")
        .join("assets")
        .join("icons")
        .join("notepad.ico");
    let icon = icon
        .to_str()
        .expect("the icon path is valid UTF-8")
        .replace('/', "\\");
    resource.set_icon(&icon);
    resource.set("FileDescription", "Notepad");
    resource.set("ProductName", "Notepad");
    resource.set("CompanyName", "notepadrust contributors");
    resource.set("LegalCopyright", "Copyright (c) notepadrust contributors");
    resource.set("OriginalFilename", "notepad.exe");
    resource.set("InternalName", "notepad");
    resource.set(
        "FileVersion",
        &numeric
            .iter()
            .map(|f| f.to_string())
            .collect::<Vec<_>>()
            .join("."),
    );
    resource.set("ProductVersion", &display_version);
    resource
        .compile()
        .expect("the Windows version resource compiles");
}
