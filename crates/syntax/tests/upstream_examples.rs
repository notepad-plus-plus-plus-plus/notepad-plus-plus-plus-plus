//! Upstream TestLexers corpus: black-box regression tests against the
//! reference Lexilla project's own expected outputs.
//!
//! This is a port of `lexilla/test/TestLexers.cxx` (Lexilla 5.6.0). The
//! corpus in `tests/upstream-examples/` is vendored byte-exactly from
//! `lexilla/test/examples/`: each language directory holds example documents
//! (many reproducing historical bug reports), their expected styling
//! (`<name>.styled`, `{style}text` runs) and folding (`<name>.folded`) as
//! produced by the C++ reference lexers, and a `SciTE.properties` file with
//! the lexer, keyword lists, sub-styles, options and per-file overrides.
//!
//! Every corpus file is run three ways, all of which must reproduce the
//! reference outputs byte-for-byte:
//! - whole-document `lex` + `fold`,
//! - per-line `lex`/`fold` (line-state restart machinery), and
//! - with CRLF line endings (styles must not differ between `\r` and `\n`,
//!   and the converted output must match the LF run).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use notepadrust_syntax::document::Document;
use notepadrust_syntax::lexer_module::Lexer5;
use notepadrust_syntax::test_support::{TestDocument, utf32_from_utf8};

const BOM: &[u8] = b"\xEF\xBB\xBF";

// ---------------------------------------------------------------------------
// Pattern matching (port of TestLexers.cxx PatternMatch / PathMatch)
// ---------------------------------------------------------------------------

fn int_from_string(s: &[u32]) -> i32 {
    if s.is_empty() {
        return 0;
    }
    let negate = s[0] == u32::from(b'-');
    let digits = if negate { &s[1..] } else { s };
    let mut value: i32 = 0;
    for &d in digits {
        value = value
            .wrapping_mul(10)
            .wrapping_add(d as i32 - i32::from(b'0'));
    }
    if negate { value.wrapping_neg() } else { value }
}

fn pattern_match(pattern: &[u32], text: &[u32]) -> bool {
    if pattern == text {
        true
    } else if pattern.is_empty() {
        false
    } else if pattern[0] == u32::from(b'\\') {
        let pattern = &pattern[1..];
        if pattern.is_empty() {
            return false;
        }
        if text.is_empty() {
            return false;
        }
        if pattern[0] == text[0] {
            return pattern_match(&pattern[1..], &text[1..]);
        }
        false
    } else if pattern[0] == u32::from(b'*') {
        let mut pattern = &pattern[1..];
        let mut text = text;
        if !pattern.is_empty() && pattern[0] == u32::from(b'*') {
            pattern = &pattern[1..];
            // "**" matches anything including "/"
            while !text.is_empty() {
                if pattern_match(pattern, text) {
                    return true;
                }
                text = &text[1..];
            }
        } else {
            while !text.is_empty() {
                if pattern_match(pattern, text) {
                    return true;
                }
                if text[0] == u32::from(b'/') {
                    // "/" not matched by single "*" (reference returns false)
                    return false;
                }
                text = &text[1..];
            }
        }
        // Consumed whole text with wildcard so match if pattern consumed
        pattern.is_empty()
    } else if text.is_empty() {
        false
    } else if pattern[0] == u32::from(b'?') {
        if text[0] == u32::from(b'/') {
            return false;
        }
        pattern_match(&pattern[1..], &text[1..])
    } else if pattern[0] == u32::from(b'[') {
        let mut pattern = &pattern[1..];
        if pattern.is_empty() {
            return false;
        }
        let positive = pattern[0] != u32::from(b'!');
        if !positive {
            pattern = &pattern[1..];
            if pattern.is_empty() {
                return false;
            }
        }
        let mut in_set = false;
        if !pattern.is_empty() && pattern[0] == u32::from(b']') {
            // First is allowed to be ']'
            if pattern[0] == text[0] {
                in_set = true;
            }
            pattern = &pattern[1..];
        }
        let mut start: u32 = 0;
        while !pattern.is_empty() && pattern[0] != u32::from(b']') {
            if pattern[0] == u32::from(b'-') {
                pattern = &pattern[1..];
                if !pattern.is_empty() {
                    let end = pattern[0];
                    if text[0] >= start && text[0] <= end {
                        in_set = true;
                    }
                }
            } else if pattern[0] == text[0] {
                in_set = true;
            }
            if !pattern.is_empty() {
                start = pattern[0];
                pattern = &pattern[1..];
            }
        }
        if !pattern.is_empty() {
            pattern = &pattern[1..];
        }
        if in_set != positive {
            return false;
        }
        pattern_match(pattern, &text[1..])
    } else if pattern[0] == u32::from(b'{') {
        if pattern.len() < 2 {
            return false;
        }
        let Some(end_paren) = pattern.iter().position(|&c| c == u32::from(b'}')) else {
            // Malformed {x} pattern
            return false;
        };
        let paren_expression = &pattern[1..end_paren];
        let mut text = text;
        let mut in_set = false;
        if let Some(dotdot) = paren_expression
            .windows(2)
            .position(|w| w[0] == u32::from(b'.') && w[1] == u32::from(b'.'))
        {
            // Numeric range: {10..20}
            let first_range = &paren_expression[..dotdot];
            let last_range = &paren_expression[dotdot + 2..];
            if first_range.is_empty() || last_range.is_empty() {
                // Malformed {s..e} range pattern
                return false;
            }
            let Some(end_integer) = text.iter().rposition(|&c| {
                c == u32::from(b'-') || (u32::from(b'0')..=u32::from(b'9')).contains(&c)
            }) else {
                // No integer in text
                return false;
            };
            let int_part = &text[..end_integer + 1];
            let first = int_from_string(first_range);
            let last = int_from_string(last_range);
            let value = int_from_string(int_part);
            if (value >= first) && (value <= last) {
                in_set = true;
                text = &text[int_part.len()..];
            }
        } else {
            // Alternates: {a,b,cd}
            let mut paren_expression = paren_expression;
            loop {
                let comma = paren_expression.iter().position(|&c| c == u32::from(b','));
                let final_alt = comma.is_none();
                let one_alt = match comma {
                    Some(c) => &paren_expression[..c],
                    None => paren_expression,
                };
                if text.len() >= one_alt.len() && &text[..one_alt.len()] == one_alt {
                    // match
                    in_set = true;
                    text = &text[one_alt.len()..];
                    break;
                }
                if final_alt {
                    break;
                }
                paren_expression = &paren_expression[one_alt.len() + 1..];
            }
        }
        if !in_set {
            return false;
        }
        pattern_match(&pattern[end_paren + 1..], text)
    } else if pattern[0] == text[0] {
        pattern_match(&pattern[1..], &text[1..])
    } else {
        false
    }
}

fn path_match(pattern: &str, rel_path: &str) -> bool {
    let pattern_u32 = utf32_from_utf8(pattern.as_bytes());
    let rel_path_u32 = utf32_from_utf8(rel_path.as_bytes());
    if pattern_match(&pattern_u32, &rel_path_u32) {
        return true;
    }
    match rel_path_u32.iter().rposition(|&c| c == u32::from(b'/')) {
        None => false,
        Some(last_slash) => {
            // Match against just filename
            let file_name_u32 = &rel_path_u32[last_slash + 1..];
            pattern_match(&pattern_u32, file_name_u32)
        }
    }
}

// ---------------------------------------------------------------------------
// Property map (port of TestLexers.cxx PropertyMap)
// ---------------------------------------------------------------------------

fn string_split(text: &str, separator: char) -> Vec<String> {
    let mut vs = vec![String::new()];
    for ch in text.chars() {
        if ch == separator {
            vs.push(String::new());
        } else {
            vs.last_mut().expect("always one entry").push(ch);
        }
    }
    vs
}

fn is_space_or_tab(ch: char) -> bool {
    ch == ' ' || ch == '\t'
}

/// `std::stoi`: leading whitespace, optional sign, digits, trailing garbage
/// ignored; `None` when there is no integer at all.
fn stoi_prefix(s: &str) -> Option<i32> {
    let t = s.trim_start();
    let mut chars = t.chars();
    let mut neg = false;
    match chars.clone().next() {
        Some('-') => {
            neg = true;
            chars.next();
        }
        Some('+') => {
            chars.next();
        }
        _ => {}
    }
    let mut value: i32 = 0;
    let mut any = false;
    for c in chars {
        if let Some(d) = c.to_digit(10) {
            value = value.wrapping_mul(10).wrapping_add(d as i32);
            any = true;
        } else {
            break;
        }
    }
    if any {
        Some(if neg { -value } else { value })
    } else {
        None
    }
}

/// `atoi`: like [`stoi_prefix`] but yields 0 instead of `None`.
fn atoi(s: &str) -> i32 {
    stoi_prefix(s).unwrap_or(0)
}

struct PropertyMap {
    properties: BTreeMap<String, String>,
}

impl PropertyMap {
    fn evaluate(&self, text: &str) -> String {
        if text.contains(' ') {
            if let Some(expressions) = text.strip_prefix("= ") {
                let parts = string_split(expressions, ';');
                if parts.len() > 1 {
                    for part in &parts[1..] {
                        if *part != parts[0] {
                            return "0".to_string();
                        }
                    }
                    return "1".to_string();
                }
            }
            String::new()
        } else {
            self.get_property(text).unwrap_or_default()
        }
    }

    fn expand(&self, with_vars: &str) -> String {
        let mut with_vars = with_vars.to_string();
        for _ in 0..100 {
            let Some(var_start) = with_vars.rfind("$(") else {
                break;
            };
            let Some(var_end) = with_vars[var_start + 2..]
                .find(')')
                .map(|i| i + var_start + 2)
            else {
                break;
            };
            let var = with_vars[var_start + 2..var_end].to_string();
            let value = self.evaluate(&var);
            with_vars.replace_range(var_start..var_end + 1, &value);
        }
        with_vars
    }

    fn get_file_patterns(key: &str) -> Vec<String> {
        // Malformed patterns are skipped if we require the whole prefix
        // here; a fuzzy search lets us collect and report them.
        let Some(pattern_start) = key.find('*') else {
            return Vec::new();
        };
        let patterns = &key[pattern_start..];
        let mut exts = Vec::new();
        for pat in patterns.split(';') {
            // Only accept patterns in the form *.xyz
            // Only accept patterns in the form *.xyz
            if let Some(ext) = pat.strip_prefix("*.") {
                exts.push(format!(".{ext}"));
            }
        }
        exts
    }

    fn process_line(&mut self, text: &str, mut if_is_true: bool) -> bool {
        // If clause ends with first non-indented line
        if !if_is_true && (text.is_empty() || is_space_or_tab(text.chars().next().unwrap_or(' '))) {
            return false;
        }
        if_is_true = true;
        if let Some(rest) = text.strip_prefix("if ") {
            let value = self.expand(rest);
            if value == "0" || value.is_empty() {
                if_is_true = false;
            }
        } else if let Some(rest) = text.strip_prefix("match ") {
            // Remove trailing white space
            let pattern = rest.trim_end_matches(is_space_or_tab);
            if let Some(file_name_ext) = self.get_property("FileNameExt") {
                if_is_true = path_match(pattern, &file_name_ext);
            } else {
                if_is_true = false;
            }
        } else {
            let text = text.trim_start_matches(is_space_or_tab);
            if text.starts_with('#') {
                return if_is_true;
            }
            if let Some(position_equals) = text.find('=') {
                let key = &text[..position_equals];
                let value = &text[position_equals + 1..];
                self.properties.insert(key.to_string(), value.to_string());
            }
        }
        if_is_true
    }

    fn read_from_file(&mut self, path: &Path) {
        let Ok(content) = fs::read(path) else {
            // Missing property file: no directives, as the reference's
            // ifstream failure leaves the map untouched.
            return;
        };
        let content = String::from_utf8_lossy(&content).into_owned();
        let mut if_is_true = true;
        let mut logical_line = String::new();
        let mut pieces: Vec<&str> = content.split('\n').collect();
        if content.ends_with('\n') {
            pieces.pop();
        }
        for line in pieces {
            // Accidentally have \r\n line ends on Unix system
            let line = line.strip_suffix('\r').unwrap_or(line);
            logical_line.push_str(line);
            if let Some(stripped) = logical_line.strip_suffix('\\') {
                logical_line = stripped.to_string();
            } else {
                if_is_true = self.process_line(&logical_line, if_is_true);
                logical_line.clear();
            }
        }
    }

    fn get_property(&self, key: &str) -> Option<String> {
        self.properties.get(key).cloned()
    }

    fn get_property_for_file(&self, key_prefix: &str, file_name: &str) -> Option<String> {
        for (key, val) in &self.properties {
            if let Some(key_suffix) = key.strip_prefix(key_prefix) {
                if file_name.ends_with(key_suffix) {
                    return Some(val.clone());
                } else if key.contains(';') {
                    // It may be the case that a suite of test files with
                    // various extensions are meant to share a common
                    // configuration, so try to find a matching extension in a
                    // delimited list, e.g., lexer.*.html;*.php;*.asp=hypertext
                    for ext in Self::get_file_patterns(key) {
                        if file_name.ends_with(&ext) {
                            return Some(val.clone());
                        }
                    }
                }
            }
        }
        None
    }

    fn get_property_value(&self, key: &str) -> Option<i32> {
        self.get_property(key).and_then(|v| stoi_prefix(&v))
    }
}

// ---------------------------------------------------------------------------
// Output formats (port of MarkedDocument / FoldedDocument)
// ---------------------------------------------------------------------------

fn marked_document(doc: &TestDocument) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_style: i16 = -1;
    for pos in 0..doc.length() {
        let style_now = i16::from(doc.style_at(pos));
        if style_now != prev_style {
            out.extend_from_slice(format!("{{{}}}", style_now as u8).as_bytes());
            prev_style = style_now;
        }
        let mut ch = [0u8];
        doc.get_char_range(&mut ch, pos);
        out.push(ch[0]);
    }
    out
}

fn print_level(out: &mut Vec<u8>, level: i32) {
    let level_now = level & 0xFFF;
    let level_next = level >> 16;
    let level_flags = (level >> 12) & 0xF;
    let fold_symbol = if level & 0x2000 != 0 {
        '+'
    } else if level_now > 0x400 {
        '|'
    } else {
        ' '
    };
    out.extend_from_slice(
        format!(" {level_flags:x} {level_now:3x} {level_next:3x} {fold_symbol} ").as_bytes(),
    );
}

fn folded_document(doc: &mut TestDocument) -> Vec<u8> {
    let mut out = Vec::new();
    let mut line_prev: isize = -1;
    let mut ch = 0u8;
    for pos in 0..doc.length() {
        let line_now = doc.line_from_position(pos);
        if line_prev < line_now {
            print_level(&mut out, doc.get_level(line_now));
            line_prev = line_now;
        }
        let mut buf = [0u8];
        doc.get_char_range(&mut buf, pos);
        ch = buf[0];
        out.push(ch);
    }
    if ch == b'\n' {
        // Extra empty line
        print_level(&mut out, doc.get_level(line_prev + 1));
    }
    out
}

fn marked_and_folded_document(doc: &mut TestDocument) -> (Vec<u8>, Vec<u8>) {
    (marked_document(doc), folded_document(doc))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn unix_to_windows(s: &mut Vec<u8>) {
    let mut out = Vec::with_capacity(s.len() + 16);
    for &b in s.iter() {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    *s = out;
}

fn windows_to_unix(s: &mut Vec<u8>) {
    s.retain(|&b| b != b'\r');
}

fn first_line_different(a: &[u8], b: &[u8]) -> usize {
    let mut i = 0;
    while i < a.len().min(b.len()) && a[i] == b[i] {
        i += 1;
    }
    a[..i].iter().filter(|&&c| c == b'\n').count()
}

/// Human-readable context around the first difference between two outputs.
fn diff_context(expected: &[u8], got: &[u8]) -> String {
    let mut i = 0;
    while i < expected.len().min(got.len()) && expected[i] == got[i] {
        i += 1;
    }
    let start = i.saturating_sub(60);
    let exp_win = String::from_utf8_lossy(&expected[start..(i + 60).min(expected.len())]);
    let got_win = String::from_utf8_lossy(&got[start..(i + 60).min(got.len())]);
    format!("first difference at byte {i}\nexpected: ...{exp_win}...\ngot     : ...{got_win}...")
}

// ---------------------------------------------------------------------------
// The test proper (port of SetProperties / TestFile / TestCRLF)
// ---------------------------------------------------------------------------

fn set_properties(
    lexer: &mut dyn Lexer5,
    language: &str,
    property_map: &PropertyMap,
    file_name: &str,
) {
    let bases = lexer.get_sub_style_bases();
    if !bases.is_empty() {
        // Allocate a substyle for each possible style
        for &base in &bases {
            let base = i32::from(base);
            // substyles.cpp.11=2
            let key = format!("substyles.{language}.{base}");
            if let Some(substyles_n) = property_map.get_property(&key) {
                let substyles = atoi(&substyles_n);
                let base_style_num = lexer.allocate_sub_styles(base, substyles);
                // substylewords.11.1.$(file.patterns)=std map string vector
                for kw in 0..substyles {
                    let substyle_words = format!("substylewords.{base}.{}.*", kw + 1);
                    if let Some(keyword_n) =
                        property_map.get_property_for_file(&substyle_words, file_name)
                    {
                        lexer.set_identifiers(base_style_num + kw, &keyword_n);
                    }
                }
            }
        }
    }

    // Set keywords, keywords2, ... keywords9, for this file
    for kw in 0..10usize {
        let mut kw_choice = String::from("keywords");
        if kw > 0 {
            kw_choice.push(char::from(b'1' + kw as u8));
        }
        kw_choice.push_str(".*");
        if let Some(keyword_n) = property_map.get_property_for_file(&kw_choice, file_name) {
            lexer.word_list_set(kw as i32, keyword_n.as_bytes());
        }
    }

    // Set parameters of lexer
    for (key, val) in &property_map.properties {
        if key.starts_with("lexer.*") || key.starts_with("keywords") || key.starts_with("substyle")
        {
            // Ignore as processed earlier
        } else {
            lexer.property_set(key, val.as_bytes());
        }
    }
}

fn style_line_by_line(lexer: &mut dyn Lexer5, doc: &mut TestDocument) {
    let lines = doc.line_from_position(doc.length());
    let mut start_line: isize = 0;
    for line in 0..=lines {
        let end_line = doc.line_start(line + 1);
        let mut style_start = 0;
        if start_line > 0 {
            style_start = i32::from(doc.style_at(start_line - 1));
        }
        lexer.lex(start_line as usize, end_line - start_line, style_start, doc);
        lexer.fold(start_line as usize, end_line - start_line, style_start, doc);
        start_line = end_line;
    }
}

/// CRLF equivalence check (port of TestCRLF).
#[allow(clippy::too_many_arguments)]
fn test_crlf(
    rel_path: &str,
    text: &[u8],
    language: &str,
    property_map: &PropertyMap,
    file_name: &str,
    disable_per_line_tests: bool,
    failures: &mut Vec<String>,
) {
    // Convert all line ends to \r\n to check if styles change between \r
    // and \n which makes it difficult to test on different platforms.
    let mut text_buf = text.to_vec();
    windows_to_unix(&mut text_buf);
    let original_is_unix = text_buf == text;
    let text_unix = text_buf.clone();
    unix_to_windows(&mut text_buf);

    let mut lexer = match notepadrust_syntax::create_lexer(language) {
        Some(l) => l,
        None => {
            failures.push(format!("{rel_path}: no lexer for CRLF test"));
            return;
        }
    };
    set_properties(lexer.as_mut(), language, property_map, file_name);

    let mut doc = TestDocument::new();
    doc.set(&text_buf);
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);
    let (styled_text, folded_text) = marked_and_folded_document(&mut doc);

    // Check that the styles of \r and \n agree.
    let mut prev_style: i32 = -1;
    let mut line = 1usize;
    for pos in 0..doc.length() {
        let style_now = i32::from(doc.style_at(pos));
        let ch = *doc.text().get(pos as usize).unwrap_or(&0);
        if ch == b'\n' {
            if style_now != prev_style {
                failures.push(format!(
                    "{rel_path}:{line}: different styles between \\r and \\n at {pos}: {prev_style}, {style_now}"
                ));
            }
            line += 1;
        }
        prev_style = style_now;
    }

    // Lex and fold with \n line ends then check result is same.
    let mut lexer_unix = match notepadrust_syntax::create_lexer(language) {
        Some(l) => l,
        None => return,
    };
    set_properties(lexer_unix.as_mut(), language, property_map, file_name);
    let mut doc_unix = TestDocument::new();
    doc_unix.set(&text_unix);
    lexer_unix.lex(0, doc_unix.length(), 0, &mut doc_unix);
    lexer_unix.fold(0, doc_unix.length(), 0, &mut doc_unix);
    let (styled_text_unix, folded_text_unix) = marked_and_folded_document(&mut doc_unix);

    // Convert results from \n to \r\n run.
    let mut styled_text_unix = styled_text_unix;
    let mut folded_text_unix = folded_text_unix;
    unix_to_windows(&mut styled_text_unix);
    unix_to_windows(&mut folded_text_unix);

    if styled_text != styled_text_unix {
        failures.push(format!(
            "{rel_path}:1: has different styles with \\n versus \\r\\n line ends\n{}",
            diff_context(&styled_text, &styled_text_unix)
        ));
    }
    if folded_text != folded_text_unix {
        failures.push(format!(
            "{rel_path}:1: has different folds with \\n versus \\r\\n line ends\n{}",
            diff_context(&folded_text, &folded_text_unix)
        ));
    }

    // Test line by line lexing/folding with Unix \n line ends.
    if !disable_per_line_tests && !original_is_unix {
        let mut lexer_per_line = match notepadrust_syntax::create_lexer(language) {
            Some(l) => l,
            None => return,
        };
        set_properties(lexer_per_line.as_mut(), language, property_map, file_name);
        let mut doc_per_line = TestDocument::new();
        doc_per_line.set(&text_unix);
        style_line_by_line(lexer_per_line.as_mut(), &mut doc_per_line);
        let (styled_new, folded_new) = marked_and_folded_document(&mut doc_per_line);
        let mut styled_new = styled_new;
        let mut folded_new = folded_new;
        unix_to_windows(&mut styled_new);
        unix_to_windows(&mut folded_new);
        if styled_text != styled_new {
            failures.push(format!(
                "{rel_path}:1: has different per-line styles with CRLF\\n\n{}",
                diff_context(&styled_text, &styled_new)
            ));
        }
        if folded_text != folded_new {
            failures.push(format!(
                "{rel_path}:1: has different per-line folds with CRLF\\n\n{}",
                diff_context(&folded_text, &folded_new)
            ));
        }
    }
}

fn test_file(path: &Path, rel_path: &str, property_map: &PropertyMap) -> Vec<String> {
    let mut failures = Vec::new();
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();

    // Find and create correct lexer.
    let Some(language) = property_map.get_property_for_file("lexer.*", &file_name) else {
        return vec![format!("{rel_path}:1: has no language")];
    };
    let Some(mut lexer) = notepadrust_syntax::create_lexer(&language) else {
        return vec![format!("{rel_path}:1: has no lexer for {language}")];
    };

    set_properties(lexer.as_mut(), &language, property_map, &file_name);

    let mut text = fs::read(path).expect("read example document");
    if text.starts_with(BOM) {
        text.drain(..BOM.len());
    }

    let styled_text = {
        let mut p = path.as_os_str().to_os_string();
        p.push(".styled");
        fs::read(p).unwrap_or_default()
    };
    let folded_text = {
        let mut p = path.as_os_str().to_os_string();
        p.push(".folded");
        fs::read(p).unwrap_or_default()
    };

    let repeat_lex = property_map
        .get_property_value("testlexers.repeat.lex")
        .unwrap_or(1);
    let repeat_fold = property_map
        .get_property_value("testlexers.repeat.fold")
        .unwrap_or(1);

    let mut doc = TestDocument::new();
    doc.set(&text);
    for _ in 0..repeat_lex {
        lexer.lex(0, doc.length(), 0, &mut doc);
    }
    for _ in 0..repeat_fold {
        lexer.fold(0, doc.length(), 0, &mut doc);
    }

    let (styled_text_new, folded_text_new) = marked_and_folded_document(&mut doc);

    if styled_text != styled_text_new {
        let line = first_line_different(&styled_text, &styled_text_new) + 1;
        failures.push(format!(
            "{rel_path}:{line}: has different styles\n{}",
            diff_context(&styled_text, &styled_text_new)
        ));
    }
    if folded_text != folded_text_new {
        let line = first_line_different(&folded_text, &folded_text_new) + 1;
        failures.push(format!(
            "{rel_path}:{line}: has different folds\n{}",
            diff_context(&folded_text, &folded_text_new)
        ));
    }

    let disable_per_line_tests = property_map
        .get_property_value("testlexers.per.line.disable")
        .is_some_and(|v| v != 0);

    // Test line by line lexing/folding.
    if failures.is_empty() && !disable_per_line_tests {
        let Some(mut lexer_per_line) = notepadrust_syntax::create_lexer(&language) else {
            failures.push(format!(
                "{rel_path}:1: has no lexer for per-line {language}"
            ));
            return failures;
        };
        set_properties(lexer_per_line.as_mut(), &language, property_map, &file_name);
        let mut doc_per_line = TestDocument::new();
        doc_per_line.set(&text);
        style_line_by_line(lexer_per_line.as_mut(), &mut doc_per_line);
        let (styled_new, folded_new) = marked_and_folded_document(&mut doc_per_line);
        if styled_text != styled_new {
            let line = first_line_different(&styled_text, &styled_new) + 1;
            failures.push(format!(
                "{rel_path}:{line}: has different per-line styles\n{}",
                diff_context(&styled_text, &styled_new)
            ));
        }
        if folded_text != folded_new {
            let line = first_line_different(&folded_text, &folded_new) + 1;
            failures.push(format!(
                "{rel_path}:{line}: has different per-line folds\n{}",
                diff_context(&folded_text, &folded_new)
            ));
        }
    }

    // CRLF equivalence.
    if failures.is_empty() {
        test_crlf(
            rel_path,
            &text,
            &language,
            property_map,
            &file_name,
            disable_per_line_tests,
            &mut failures,
        );
    }

    failures
}

fn test_directory(directory: &Path, base_path: &Path, report: &mut Vec<String>) -> usize {
    let mut tested = 0usize;
    let Ok(entries) = fs::read_dir(directory) else {
        return 0;
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| !e.path().is_dir())
        .map(|e| e.path())
        .collect();
    files.sort();
    for path in files {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_string();
        if extension != "properties"
            && extension != "styled"
            && extension != "new"
            && extension != "folded"
        {
            let rel_path = path
                .strip_prefix(base_path.parent().unwrap_or(base_path))
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let mut property_map = PropertyMap {
                properties: BTreeMap::new(),
            };
            property_map.properties.insert(
                "FileNameExt".to_string(),
                path.file_name().unwrap().to_string_lossy().into_owned(),
            );
            property_map.read_from_file(&directory.join("SciTE.properties"));
            let failures = test_file(&path, &rel_path, &property_map);
            if !failures.is_empty() {
                report.extend(failures);
            }
            tested += 1;
        }
    }
    tested
}

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("upstream-examples")
}

#[test]
fn upstream_examples_corpus() {
    let base = corpus_dir();
    let mut report: Vec<String> = Vec::new();
    let mut tested = 0usize;
    let mut directories = 0usize;

    let mut stack = vec![base.clone()];
    let mut subdirs: Vec<PathBuf> = Vec::new();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                subdirs.push(p.clone());
                stack.push(p);
            }
        }
    }
    subdirs.sort();
    for dir in subdirs {
        directories += 1;
        tested += test_directory(&dir, &base, &mut report);
    }

    // Guard against accidental corpus loss: the vendored corpus holds 60
    // language directories and 231 example documents.
    assert!(
        directories >= 60,
        "expected the full corpus, found {directories} directories"
    );
    assert!(
        tested >= 231,
        "expected at least 231 example documents, tested {tested}"
    );

    if !report.is_empty() {
        panic!(
            "upstream corpus failures: {}/{} files\n{}",
            report.len(),
            tested,
            report.join("\n")
        );
    }
}
