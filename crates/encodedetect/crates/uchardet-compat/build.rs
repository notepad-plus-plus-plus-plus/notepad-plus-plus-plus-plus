//! Build script for the `uchardet` compatibility cdylib.
//!
//! Mirrors upstream uchardet's `src/symbols.cmake`: the shared library
//! exports *exactly* the twelve public `uchardet_*` symbols and nothing
//! else, and carries upstream's soname (`libuchardet.so.0` on Linux,
//! `libuchardet.0.dylib` on macOS).

use std::env;
use std::fs;
use std::path::PathBuf;

/// The complete exported symbol set (see `src/symbols.txt`).
const SYMBOLS: &str = include_str!("symbols.txt");

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR set"));

    let symbols: Vec<&str> = SYMBOLS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    if target_os == "linux" {
        let script = out_dir.join("uchardet.version");
        // Anonymous version script, byte-for-byte the same form as
        // upstream's `src/symbols.cmake` (no version node name, so no
        // symbol versioning is imposed on consumers).
        let body: String = symbols
            .iter()
            .map(|s| format!("\t{s};\n"))
            .collect::<Vec<_>>()
            .join("");
        fs::write(&script, format!("{{\n global:\n{body} local: *;\n}};\n"))
            .expect("write version script");
        println!(
            "cargo:rustc-cdylib-link-arg=-Wl,--version-script={}",
            script.display()
        );
        println!("cargo:rustc-cdylib-link-arg=-Wl,-soname,libuchardet.so.0");
    } else if target_os == "macos" {
        let list = out_dir.join("uchardet.symbols");
        let body: String = symbols
            .iter()
            .map(|s| format!("_{s}\n"))
            .collect::<Vec<_>>()
            .join("");
        fs::write(&list, body).expect("write exported symbols list");
        println!(
            "cargo:rustc-cdylib-link-arg=-Wl,-exported_symbols_list,{}",
            list.display()
        );
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,libuchardet.0.dylib");
    }
    // Windows: `#[unsafe(no_mangle)] pub extern "C"` items are exported
    // by the linker automatically; no extra flags needed.
}
