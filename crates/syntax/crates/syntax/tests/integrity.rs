//! Repository byte-integrity canaries.
//!
//! Three checks that "git will protect us" turns into "the suite proves
//! the bytes":
//!
//! 1. **gitattributes paths**: every pattern in `.gitattributes` that
//!    references `crates/` must match at least one real file. The guards
//!    once pointed at the pre-rename `crates/lexilla` paths and were
//!    silently protecting nothing.
//! 2. **SHA-256 canary**: every byte-exact test input under `tests/`
//!    (differential fixtures, the upstream corpus, the metadata snapshot,
//!    the property-names golden) must hash to the committed value in
//!    `tests/SHA256SUMS` — catching checkout line-ending conversion,
//!    editor damage, and accidental regeneration drift. Regenerate with
//!    `tools/gen_integrity_manifest.py` after a deliberate change.
//! 3. **manifest coherence**: `fixtures/manifest.json` must describe
//!    exactly the `.txt`/`.expected` files present.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

fn tests_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

/// Naive glob supporting `*` (no `/`), `**` (any), `?`, and literals —
/// enough for the `.gitattributes` patterns in this repository.
fn glob_matches(pattern: &str, path: &str) -> bool {
    fn match_segments(pat: &[&str], seg: &[&str]) -> bool {
        match (pat.first(), seg.first()) {
            (None, None) => true,
            (None, Some(_)) => false,
            // `**` matches zero or more whole segments, including none.
            (Some(&"**"), _) => {
                match_segments(&pat[1..], seg)
                    || (!seg.is_empty() && match_segments(pat, &seg[1..]))
            }
            (Some(_), None) => false,
            (Some(&p), Some(&s)) => match_literal(p, s) && match_segments(&pat[1..], &seg[1..]),
        }
    }

    fn match_literal(pat: &str, text: &str) -> bool {
        let pat: Vec<char> = pat.chars().collect();
        let text: Vec<char> = text.chars().collect();
        fn rec(pat: &[char], text: &[char]) -> bool {
            match (pat.first(), text.first()) {
                (None, None) => true,
                (None, Some(_)) => false,
                (Some('*'), _) => {
                    for skip in 0..=text.len() {
                        if rec(&pat[1..], &text[skip..]) {
                            return true;
                        }
                    }
                    false
                }
                (Some('?'), Some(_)) => rec(&pat[1..], &text[1..]),
                (Some(&c), Some(&t)) => c == t && rec(&pat[1..], &text[1..]),
                (Some(_), None) => false,
            }
        }
        rec(&pat, &text)
    }

    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    match_segments(&pattern, &path)
}

#[test]
fn gitattributes_patterns_reference_real_files() {
    let content =
        fs::read_to_string(repo_root().join(".gitattributes")).expect("read .gitattributes");
    let repo = repo_root();
    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;

    for line in content.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        // A line is `<pattern> <attrs...>`; only repo-relative path
        // patterns matter here.
        let pattern = line.split_whitespace().next().unwrap_or("");
        if !pattern.starts_with("crates/") {
            continue;
        }
        let matcher = pattern;
        let mut found = false;
        let scan_root = repo.join("crates");
        if let Ok(dir) = scan_root.canonicalize() {
            for path in walk_files(&dir) {
                let rel = path
                    .strip_prefix(repo.canonicalize().unwrap_or(repo.clone()))
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                if glob_matches(matcher, &rel) {
                    found = true;
                    break;
                }
            }
        }
        if !found {
            failures.push(format!("pattern matches no file: {pattern}"));
        }
        checked += 1;
    }

    assert!(checked >= 6, "expected to check the fixture/corpus guards");
    assert!(
        failures.is_empty(),
        "stale .gitattributes patterns ({}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}

#[test]
fn sha256_canary_matches_committed_bytes() {
    let sums_path = tests_dir().join("SHA256SUMS");
    let content = fs::read_to_string(&sums_path).expect("read SHA256SUMS");

    let mut expected: BTreeMap<String, String> = BTreeMap::new();
    for line in content.lines() {
        let (digest, rel) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("malformed SHA256SUMS line: {line:?}"));
        expected.insert(rel.to_string(), digest.to_string());
    }

    let mut failures: Vec<String> = Vec::new();
    let mut checked = 0usize;
    for (rel, digest) in &expected {
        let path = tests_dir().join(rel);
        let Ok(bytes) = fs::read(&path) else {
            failures.push(format!("missing file: {rel}"));
            continue;
        };
        let actual = sha256_hex(&bytes);
        if &actual != digest {
            failures.push(format!(
                "{rel}: hash mismatch (expected {digest}, got {actual})"
            ));
        }
        checked += 1;
    }
    assert!(
        checked > 1800,
        "canary must cover the fixture/corpus/golden files ({checked} checked)"
    );
    assert!(
        failures.is_empty(),
        "byte-integrity failures ({}):\n{}\nIf these changes are deliberate, regenerate with tools/gen_integrity_manifest.py",
        failures.len(),
        failures.join("\n")
    );
}

fn sha256_hex(bytes: &[u8]) -> String {
    // SHA-256 over the data without external crates: the algorithm is
    // small enough to implement inline for the canary.
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut msg = bytes.to_vec();
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn fixture_manifest_covers_present_files() {
    let manifest = fs::read_to_string(tests_dir().join("fixtures/manifest.json"))
        .expect("read fixtures manifest");
    let value: serde_json::Value = serde_json::from_str(&manifest).expect("parse manifest");

    let mut referenced: BTreeMap<String, ()> = BTreeMap::new();
    for entry in value.as_array().expect("manifest is a list") {
        for key in ["text_file", "expected_file"] {
            let file = entry[key].as_str().expect("file name");
            referenced.insert(format!("fixtures/{file}"), ());
        }
    }

    let mut present: BTreeMap<String, ()> = BTreeMap::new();
    for path in walk_files(&tests_dir().join("fixtures")) {
        let rel = path
            .strip_prefix(tests_dir())
            .expect("under tests")
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "fixtures/SHA256SUMS" || rel == "fixtures/manifest.json" {
            continue;
        }
        present.insert(rel, ());
    }

    let missing: Vec<String> = referenced
        .keys()
        .filter(|r| !present.contains_key(*r))
        .cloned()
        .collect();
    let extra: Vec<String> = present
        .keys()
        .filter(|p| !referenced.contains_key(*p))
        .cloned()
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "manifest/files mismatch\nmissing on disk: {missing:?}\nnot in manifest: {extra:?}"
    );
}

/// The completeness side of the canary: every file under the byte-exact
/// corpora (and every single-file golden) must be *listed* in
/// `SHA256SUMS`. The hash test above proves a listed file is unaltered;
/// this test proves no byte-exact file can exist unlisted — a corpus
/// addition that skips `tools/gen_integrity_manifest.py` fails here.
/// Documentation files living inside the corpora (`.md`) are not test
/// bytes and are exempt.
#[test]
fn sha256sums_list_every_corpus_file() {
    let sums_path = tests_dir().join("SHA256SUMS");
    let content = fs::read_to_string(&sums_path).expect("read SHA256SUMS");
    let mut listed: BTreeMap<String, ()> = BTreeMap::new();
    for line in content.lines() {
        let (digest, rel) = line
            .split_once("  ")
            .unwrap_or_else(|| panic!("malformed SHA256SUMS line: {line:?}"));
        assert_eq!(digest.len(), 64, "malformed digest for {rel}");
        listed.insert(rel.to_string(), ());
    }

    let mut on_disk: BTreeMap<String, ()> = BTreeMap::new();
    for corpus in [
        "fixtures",
        "upstream-examples",
        "metadata",
        "firstparty-examples",
    ] {
        for path in walk_files(&tests_dir().join(corpus)) {
            let rel = path
                .strip_prefix(tests_dir())
                .expect("under tests")
                .to_string_lossy()
                .replace('\\', "/");
            on_disk.insert(rel, ());
        }
    }
    on_disk.insert("property_names.txt".to_string(), ());

    let missing: Vec<String> = on_disk
        .keys()
        .filter(|p| {
            let path = tests_dir().join(p);
            let is_doc = path.extension().is_some_and(|e| e == "md");
            !listed.contains_key(*p) && !is_doc
        })
        .cloned()
        .collect();
    let extra: Vec<String> = listed
        .keys()
        .filter(|l| !on_disk.contains_key(*l))
        .cloned()
        .collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "SHA256SUMS/files mismatch\non disk but not listed: {missing:?}\nlisted but absent: {extra:?}"
    );
}
