//! `PropertyNames()` parity against the compiled C++ reference.
//!
//! The golden `tests/property_names.txt` was produced by
//! `tools/property_names_dump.cpp` compiled against the reference Lexilla
//! sources: one record per catalogue lexer, `<name>\t<prop>\t<prop>...`
//! with the value's newlines escaped as tabs. The reference returns the
//! names in **definition order** (the `std::string names` built by
//! `AppendName`), so this test is order-exact — a reordered option table
//! in a port, or a missing/extra option, fails here.
//!
//! Regenerate the golden with:
//!
//! ```text
//! g++ -std=c++20 -I <lexilla>/include -I <lexilla>/lexlib \
//!     -I <scintilla>/include tools/property_names_dump.cpp \
//!     <lexilla>/lexers/Lex*.cxx <lexilla>/src/Lexilla.cxx \
//!     <lexilla>/test/TestDocument.cxx <lexilla>/lexlib/*.cxx \
//!     -o /tmp/property_names_dump && /tmp/property_names_dump \
//!     > crates/syntax/tests/property_names.txt
//! ```

use std::fs;

fn golden_path() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("property_names.txt")
}

fn escape(names: &str) -> String {
    names.replace('\n', "\t")
}

#[test]
fn property_names_parity() {
    let golden = fs::read_to_string(golden_path()).expect("read property_names.txt");
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;

    for line in golden.lines() {
        let (name, expected) = match line.split_once('\t') {
            Some(pair) => pair,
            None => {
                failures.push(format!("malformed golden line: {line:?}"));
                continue;
            }
        };
        let Some(mut lexer) = notepadrust_syntax::create_lexer(name) else {
            failures.push(format!("{name}: no lexer in our catalogue"));
            continue;
        };
        let got = escape(&lexer.property_names());
        if got != expected {
            failures.push(format!(
                "{name}: PropertyNames order/content differs\n  expected: {expected:?}\n  got     : {got:?}"
            ));
        }
        checked += 1;
    }

    assert_eq!(checked, 139, "golden must cover the whole catalogue");
    assert!(
        failures.is_empty(),
        "PropertyNames divergences ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}
