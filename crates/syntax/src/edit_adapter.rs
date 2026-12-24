//! Edit integration: drive Syntax lexers through Edit's engine.
//!
//! Edit's `LexerInstance` trait (upstream `ILexer5` as consumed through
//! `LexInterface`/`LexState`) is the attachment contract the engine uses:
//! `Editor::set_lexer` installs an instance and every lexer-surface
//! message (`SCI_COLOURISE`, `SCI_GETNAMEDSTYLES`, `SCI_PROPERTY*`, …)
//! then flows through it. This module closes that contract from the
//! Syntax side: [`EditLexer`] wraps any catalogue `Lexer5` instance and
//! translates between the two document views — Edit's UTF-8 document with
//! byte offsets, and the `IDocument`-shaped [`Document`](crate::document::Document)
//! with signed positions the lexers were ported against.
//!
//! The dependency is one-way (Syntax → Edit); Edit stays independent of
//! Syntax, and this whole module is behind the `edit` feature so the
//! default crate build stays dependency-free.
//!
//! # Examples
//!
//! ```
//! # #[cfg(feature = "edit")]
//! # {
//! use notepadrust_syntax::edit_adapter::EditLexer;
//! # use notepadrust_edit::Editor;
//! # let mut editor = Editor::new();
//!
//! let lexer = EditLexer::by_name("cpp").expect("cpp is in the catalogue");
//! let boxed = lexer.attach();
//! // editor.set_lexer(boxed) — then SCI_COLOURISE styles + folds
//! // through the lexer.
//! # let _ = boxed;
//! # }
//! ```

use crate::alloc_compat::*;
use crate::lexer_module::Lexer5;

mod edit_document;

pub use edit_document::EditDocument;

/// A `Lexer5` instance adapted to Edit's `LexerInstance` contract.
///
/// The name is captured once on construction so `name()` can return a
/// borrowed string (the `Lexer5` method returns an owned `String`, and
/// Edit stores the name on attach).
pub struct EditLexer {
    lexer: std::sync::Mutex<Box<dyn Lexer5>>,
    name: String,
}

impl EditLexer {
    /// Wrap a catalogue lexer instance.
    pub fn new(mut lexer: Box<dyn Lexer5>) -> Self {
        let name = lexer.get_name();
        Self {
            lexer: std::sync::Mutex::new(lexer),
            name,
        }
    }

    /// Wrap by catalogue name, or `None` when no such lexer exists
    /// (upstream `CreateLexer` returning null for an unknown name).
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        crate::create_lexer(name).map(Self::new)
    }

    /// The captured lexer name.
    #[must_use]
    pub fn lexer_name(&self) -> &str {
        &self.name
    }

    /// Consume the adapter into the boxed `LexerInstance` Edit accepts.
    pub fn attach(self) -> Box<dyn notepadrust_edit::LexerInstance> {
        Box::new(self)
    }
}

/// Create a Syntax lexer for an Edit editor by catalogue name.
///
/// `None` when no lexer with that name exists.
#[must_use]
pub fn create_lexer_for_edit(name: &str) -> Option<EditLexer> {
    EditLexer::by_name(name)
}

impl notepadrust_edit::LexerInstance for EditLexer {
    fn name(&self) -> &str {
        &self.name
    }

    fn identifier(&self) -> i32 {
        // GetIdentifier is pure; the reference answers it without
        // mutating, so a poisoned-lock escape is impossible here.
        self.lexer
            .lock()
            .map(|mut lexer| lexer.get_identifier())
            .unwrap_or(0)
    }

    fn word_list_set(&mut self, n: usize, keywords: &str) -> isize {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.word_list_set(n as i32, keywords.as_bytes()))
            .unwrap_or(-1)
    }

    fn lex(
        &mut self,
        start: usize,
        len: usize,
        init_style: u8,
        doc: &mut notepadrust_edit::Document,
    ) {
        if let Ok(mut lexer) = self.lexer.lock() {
            let mut wrapped = EditDocument::new(doc);
            // Edit resolves the range first, so the length is exact; the
            // signed convention of the interface still transports it.
            lexer.lex(start, len as isize, i32::from(init_style), &mut wrapped);
        }
    }

    fn fold(
        &mut self,
        start: usize,
        len: usize,
        init_style: u8,
        doc: &mut notepadrust_edit::Document,
    ) {
        if let Ok(mut lexer) = self.lexer.lock() {
            let mut wrapped = EditDocument::new(doc);
            lexer.fold(start, len as isize, i32::from(init_style), &mut wrapped);
        }
    }

    fn named_styles(&self) -> i32 {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.named_styles())
            .unwrap_or(0)
    }

    fn name_of_style(&self, style: i32) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.name_of_style(style))
            .unwrap_or_default()
    }

    fn tags_of_style(&self, style: i32) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.tags_of_style(style))
            .unwrap_or_default()
    }

    fn description_of_style(&self, style: i32) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.description_of_style(style))
            .unwrap_or_default()
    }

    fn property_names(&self) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.property_names())
            .unwrap_or_default()
    }

    fn property_type(&self, name: &str) -> i32 {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.property_type(name))
            .unwrap_or(2)
    }

    fn describe_property(&self, name: &str) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.describe_property(name))
            .unwrap_or_default()
    }

    fn property_set(&mut self, key: &str, value: &str) -> isize {
        // The first styling-invalid position the lexer reports; Edit
        // marks the document modified from there (upstream
        // `LexState::PropSet` -> `pdoc->ModifiedAt`).
        self.lexer
            .lock()
            .map(|mut lexer| lexer.property_set(key, value.as_bytes()))
            .unwrap_or(-1)
    }

    fn property_get(&self, key: &str) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| {
                let value = lexer.property_get(key);
                String::from_utf8_lossy(&value).into_owned()
            })
            .unwrap_or_default()
    }

    fn describe_word_list_sets(&self) -> String {
        self.lexer
            .lock()
            .map(|mut lexer| lexer.describe_word_list_sets())
            .unwrap_or_default()
    }
}
