//! The host side of the WASM parity corpus: asserts the committed
//! `expected.txt` still matches a host run of the same computation the
//! wasm example performs (`crates/syntax-wasm`). The node harness
//! (`tools/wasm_harness.js`) compares the wasm build against the same
//! table, so the table can never drift from the code.

#[path = "../../syntax-wasm/src/corpus.rs"]
mod corpus;

use notepadrust_syntax::document::Document;
use notepadrust_syntax::test_support::TestDocument;

/// Mirrors `checksum` in `examples/wasm_highlight/main.rs` — kept in
/// sync by the equality asserted here.
#[must_use]
fn checksum(doc: &[u8], lexer_name: &str) -> u32 {
    fn fnv(bytes: &[u8]) -> u32 {
        let mut h: u32 = 0x811c_9dc5;
        for &b in bytes {
            h ^= u32::from(b);
            h = h.wrapping_mul(0x0100_0193);
        }
        h
    }
    let mut lexer = notepadrust_syntax::create_lexer(lexer_name)
        .unwrap_or_else(|| panic!("lexer {lexer_name} in catalogue"));
    lexer.property_set("fold", b"1");
    let mut host = TestDocument::new();
    host.set(doc);
    let len = host.length();
    lexer.lex(0, len, 0, &mut host);
    lexer.fold(0, len, 0, &mut host);

    let mut acc = fnv(&host.styles_text()[..len as usize]);
    let lines = host.line_from_position(len) as usize + 1;
    for line in 0..=lines {
        let level = host.get_level(line as isize);
        let state = host.get_line_state(line as isize);
        acc = fnv(&acc.to_le_bytes());
        acc ^= fnv(&level.to_le_bytes());
        acc = acc.wrapping_mul(0x0100_0193) ^ fnv(&state.to_le_bytes());
    }
    acc
}

#[test]
fn host_matches_committed_expected_table() {
    let expected = include_str!("../../syntax-wasm/expected.txt");
    let lines: Vec<&str> = expected.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines.len(),
        corpus::DOCS.len(),
        "expected.txt must cover the whole corpus"
    );
    for ((name, doc), line) in corpus::DOCS.iter().zip(lines.iter()) {
        let (exp_name, exp_sum) = line.split_once(' ').expect("name checksum");
        assert_eq!(*name, exp_name, "corpus/table order mismatch");
        assert_eq!(
            format!("{:08x}", checksum(doc, name)),
            exp_sum,
            "lexer {name} diverged from the committed table — regenerate \
             expected.txt with a host run of the example (see \
             tools/gen_wasm_corpus.py) or fix the regression"
        );
    }
}
