//! A minimal Rust host: implement [`Document`], drive a lexer, dump
//! highlight runs — then perform an edit and demonstrate the incremental
//! re-lex protocol.
//!
//! This is the whole host integration surface. A host keeps:
//!
//! - the text bytes,
//! - one style byte per byte of text,
//! - one fold level per line,
//! - one line state per line (the lexer's private context),
//!
//! and lets the engine read and write them through the trait. An editor
//! implements the same methods over its real buffer (the `edit` feature
//! does exactly this for Edit); this example keeps everything in plain
//! vectors so the mechanics stay visible.
//!
//! ```text
//! cargo run -p notepadrust-syntax-example-rust-host -- cpp sample.c
//! ```

use notepadrust_syntax::constants::{DV_RELEASE_4, SC_FOLDLEVELBASE};
use notepadrust_syntax::document::{Document, SciPosition};

// ---------------------------------------------------------------------------
// The host document: text + styles + levels + line states + line starts
// ---------------------------------------------------------------------------

struct HostDocument {
    text: Vec<u8>,
    styles: Vec<u8>,
    levels: Vec<i32>,
    line_states: Vec<i32>,
    line_starts: Vec<usize>,
    style_pos: usize,
}

impl HostDocument {
    fn new(text: &[u8]) -> Self {
        let mut line_starts = vec![0];
        for (i, &b) in text.iter().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        if line_starts.last() != Some(&text.len()) {
            line_starts.push(text.len());
        }
        let lines = line_starts.len();
        HostDocument {
            text: text.to_vec(),
            styles: vec![0; text.len()],
            levels: vec![SC_FOLDLEVELBASE; lines],
            line_states: vec![0; lines],
            line_starts,
            style_pos: 0,
        }
    }

    /// A dump of styled runs, one line per line, with the fold level word.
    fn dump(&self) -> String {
        let mut out = String::new();
        for (line, &start) in self.line_starts.iter().enumerate() {
            let end = self.line_end_raw(line);
            let mut pos = start;
            let mut runs: Vec<String> = Vec::new();
            while pos < end {
                let style = self.styles[pos];
                let run_start = pos;
                while pos < end && self.styles[pos] == style {
                    pos += 1;
                }
                let text = String::from_utf8_lossy(&self.text[run_start..pos]);
                runs.push(format!("{style} {:?}", text));
            }
            out.push_str(&format!(
                "line {line}: state={} level={:#010x} | {}\n",
                self.line_states[line],
                self.levels[line],
                if runs.is_empty() {
                    "·".to_string()
                } else {
                    runs.join(", ")
                }
            ));
        }
        out
    }

    fn line_end_raw(&self, line: usize) -> usize {
        // end of the line's content, excluding the terminator
        let mut end = if line + 1 < self.line_starts.len() {
            self.line_starts[line + 1]
        } else {
            self.text.len()
        };
        while end > 0 && (self.text[end - 1] == b'\n' || self.text[end - 1] == b'\r') {
            end -= 1;
        }
        end
    }
}

// The Document contract: defensive clamps, never panics — lexers may ask
// for out-of-range positions on adversarial documents, and a host must
// answer without crashing (this is the same discipline the behaviour
// suite's TestDocument follows).
impl Document for HostDocument {
    fn version(&self) -> i32 {
        DV_RELEASE_4
    }
    fn set_error_status(&mut self, status: i32) {
        eprintln!("lexer error status: {status}");
    }
    fn length(&self) -> SciPosition {
        self.text.len() as SciPosition
    }
    fn get_char_range(&self, buffer: &mut [u8], position: SciPosition) {
        let start = position.clamp(0, self.text.len() as SciPosition) as usize;
        let end = (start + buffer.len()).min(self.text.len());
        buffer[..end - start].copy_from_slice(&self.text[start..end]);
        for b in &mut buffer[end - start..] {
            *b = 0;
        }
    }
    fn style_at(&self, position: SciPosition) -> u8 {
        if (0..self.text.len() as SciPosition).contains(&position) {
            self.styles[position as usize]
        } else {
            0
        }
    }
    fn line_from_position(&self, position: SciPosition) -> SciPosition {
        if position < 0 {
            return 0;
        }
        let mut line = 0;
        while line + 1 < self.line_starts.len() && self.line_starts[line + 1] <= position as usize {
            line += 1;
        }
        line as SciPosition
    }
    fn line_start(&self, line: SciPosition) -> SciPosition {
        let lines = self.line_starts.len() as SciPosition;
        if line < 0 {
            0
        } else if line >= lines {
            self.text.len() as SciPosition
        } else {
            self.line_starts[line as usize] as SciPosition
        }
    }
    fn line_end(&self, line: SciPosition) -> SciPosition {
        if line < 0 {
            return 0;
        }
        if line + 1 >= self.line_starts.len() as SciPosition {
            return self.text.len() as SciPosition;
        }
        self.line_end_raw(line as usize) as SciPosition
    }
    fn get_level(&self, line: SciPosition) -> i32 {
        if let Some(&level) = self.levels.get(line as usize) {
            level
        } else {
            SC_FOLDLEVELBASE
        }
    }
    fn set_level(&mut self, line: SciPosition, level: i32) -> i32 {
        if let Some(slot) = self.levels.get_mut(line as usize) {
            std::mem::replace(slot, level)
        } else {
            SC_FOLDLEVELBASE
        }
    }
    fn get_line_state(&self, line: SciPosition) -> i32 {
        self.line_states.get(line as usize).copied().unwrap_or(0)
    }
    fn set_line_state(&mut self, line: SciPosition, state: i32) -> i32 {
        if let Some(slot) = self.line_states.get_mut(line as usize) {
            std::mem::replace(slot, state)
        } else {
            0
        }
    }
    fn start_styling(&mut self, position: SciPosition) {
        self.style_pos = position.clamp(0, self.text.len() as SciPosition) as usize;
    }
    fn set_style_for(&mut self, length: SciPosition, style: u8) -> bool {
        let end = (self.style_pos + length.max(0) as usize).min(self.text.len());
        if end < self.style_pos {
            return false;
        }
        for b in &mut self.styles[self.style_pos..end] {
            *b = style;
        }
        self.style_pos = end;
        true
    }
    fn set_styles(&mut self, length: SciPosition, styles: &[u8]) -> bool {
        let n = (length.max(0) as usize).min(styles.len());
        let end = (self.style_pos + n).min(self.text.len());
        if end < self.style_pos {
            return false;
        }
        self.styles[self.style_pos..end].copy_from_slice(&styles[..end - self.style_pos]);
        self.style_pos = end;
        true
    }
    fn decoration_set_current_indicator(&mut self, indicator: i32) {
        let _ = indicator; // decorations unused in this example
    }
    fn decoration_fill_range(
        &mut self,
        position: SciPosition,
        value: i32,
        fill_length: SciPosition,
    ) {
        let _ = (position, value, fill_length);
    }
    fn change_lexer_state(&mut self, start: SciPosition, end: SciPosition) {
        let _ = (start, end); // no dependent caches to invalidate here
    }
    fn code_page(&self) -> i32 {
        65001 // UTF-8
    }
    fn is_dbcs_lead_byte(&self, ch: u8) -> bool {
        let _ = ch; // not a DBCS code page
        false
    }
    fn get_line_indentation(&mut self, line: SciPosition) -> i32 {
        // space columns before the first non-space character
        let start = self.line_start(line) as usize;
        let end = self.line_end_raw(self.line_from_position(start as SciPosition) as usize);
        let mut indent = 0;
        for &b in &self.text[start..end] {
            match b {
                b' ' => indent += 1,
                b'\t' => indent += 4,
                _ => break,
            }
        }
        indent
    }
    fn get_relative_position(
        &self,
        position_start: SciPosition,
        character_offset: SciPosition,
    ) -> SciPosition {
        // UTF-8 aware walk (this host is always UTF-8)
        let mut pos = position_start.clamp(0, self.text.len() as SciPosition);
        let mut remaining = character_offset;
        while remaining != 0 {
            let width = utf8_width(self.text[pos as usize]);
            if remaining > 0 {
                if (pos as usize) + width > self.text.len() {
                    return -1;
                }
                pos += width as SciPosition;
                remaining -= 1;
            } else if pos > 0 {
                // walk back to the previous character start
                pos -= 1;
                while pos > 0 && (self.text[pos as usize] & 0xC0) == 0x80 {
                    pos -= 1;
                }
                remaining += 1;
            } else {
                return -1;
            }
        }
        pos
    }
    fn get_character_and_width(
        &self,
        position: SciPosition,
        width: Option<&mut SciPosition>,
    ) -> i32 {
        if !(0..self.text.len() as SciPosition).contains(&position) {
            if let Some(w) = width {
                *w = 1;
            }
            return 0;
        }
        let at = position as usize;
        let w = utf8_width(self.text[at]);
        if let Some(w_out) = width {
            *w_out = w as SciPosition;
        }
        let mut bytes = [0u8; 4];
        bytes[..w.min(4)].copy_from_slice(&self.text[at..(at + w).min(self.text.len())]);
        let mut ch = 0i32;
        for &b in &bytes[..w.min(4)] {
            ch = (ch << 8) | i32::from(b);
        }
        ch
    }
}

fn utf8_width(b: u8) -> usize {
    match b {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF4 => 4,
        _ => 1,
    }
}

// ---------------------------------------------------------------------------
// Driving a lexer
// ---------------------------------------------------------------------------

fn main() {
    let mut args = std::env::args().skip(1);
    let lexer_name = args.next().unwrap_or_else(|| "cpp".to_string());
    let text = match args.next() {
        Some(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| {
            eprintln!("cannot read {path}: {e}");
            std::process::exit(1);
        }),
        None => "int main() {\n    // a comment\n    return 0;\n}\n".to_string(),
    };

    let mut lexer = notepadrust_syntax::create_lexer(&lexer_name)
        .unwrap_or_else(|| panic!("no lexer named {lexer_name}"));

    // Configure like a classic host: keyword lists by slot, options by
    // property name. -1 from word_list_set/property_set means "already
    // that value", not an error.
    println!(
        "lexer: {} (SCLEX id {})",
        lexer.get_name(),
        lexer.get_identifier()
    );
    lexer.word_list_set(0, b"int return void char if else");
    lexer.property_set("fold", b"1");

    // Whole-file run: styles, then fold levels.
    let mut doc = HostDocument::new(text.as_bytes());
    lexer.lex(0, doc.length(), 0, &mut doc);
    lexer.fold(0, doc.length(), 0, &mut doc);
    print!("\n== whole file ==\n{}", doc.dump());

    // The incremental re-lex protocol (the init-style rule): to re-lex
    // an edit at position P, restart from the START OF THE EDITED LINE
    // with the style of the byte just before that line (0 for the first
    // line) as initStyle, and let the per-line states carry the rest.
    // Lexing a range styles exactly that range; folding a range recomputes
    // levels from that line on (a level word covers the line and the
    // next line's level, so the folder knows where a header ends).
    let edited_line = 1usize;
    let start = doc.line_start(edited_line as SciPosition) as usize;
    let end = doc.line_start(edited_line as SciPosition + 1) as usize;
    let init_style = if start > 0 {
        i32::from(doc.style_at((start - 1) as SciPosition))
    } else {
        0
    };

    // Simulate the edit: replace line 1's comment with a string.
    let new_line = b"    \"now a string\";\n";
    let old_len = end - start;
    doc.text.splice(start..end, new_line.iter().copied());
    let delta = new_line.len() as isize - old_len as isize;
    if delta > 0 {
        let extra = delta as usize;
        doc.styles.insert(start, 0);
        doc.styles
            .splice(start..start, std::iter::repeat_n(0, extra - 1));
    } else if delta < 0 {
        doc.styles.truncate(doc.text.len());
    }
    // rebuild line starts for the new geometry
    let mut line_starts = vec![0];
    for (i, &b) in doc.text.iter().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    if line_starts.last() != Some(&doc.text.len()) {
        line_starts.push(doc.text.len());
    }
    doc.line_starts = line_starts;

    let line_end = doc.line_start(edited_line as SciPosition + 1);
    let span = (line_end - start as SciPosition) as isize;
    lexer.lex(start, span, init_style, &mut doc);
    lexer.fold(
        start,
        (doc.text.len() - start) as isize,
        init_style,
        &mut doc,
    );
    print!(
        "\n== after editing line {edited_line} (re-lexed from its start) ==\n{}",
        doc.dump()
    );

    // Style names come from the lexer's own metadata surface.
    println!("style names: {}", lexer.name_of_style(0));
}
