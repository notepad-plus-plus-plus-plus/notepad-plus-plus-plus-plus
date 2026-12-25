//! The lexer interface and module registry.
//!
//! [`Lexer5`] is the Rust equivalent of Scintilla's `ILexer5` interface;
//! [`LexerModule`] mirrors `Lexilla::LexerModule` and [`Catalogue`] mirrors
//! `CatalogueModules`. The global catalogue populated here is what the
//! Lexilla-compatible entry points use.

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::document::Document;
use crate::test_support::TestDocument;

/// Behavioural mode of a lexer instance (roadmap Phase 3,
/// `docs/compatibility.md` is the divergence ledger).
///
/// - [`Mode::Classic`] (the default, the only mode the C ABI exposes):
///   byte-exact reference behaviour, including its quirks and capacity
///   clamps, enforced by the differential fixtures.
/// - [`Mode::Refined`]: the reference's documented intent with its
///   defects fixed. Every observable divergence from classic mode is
///   a ledger row with a dual test pair (classic == pinned bytes,
///   refined == the documented improvement).
///
/// Lexers without refined divergences ignore the mode entirely — for
/// them the two modes are observably identical, which the ledger
/// records with the boundary fixtures that prove it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// Byte-exact reference behaviour (the default).
    #[default]
    Classic,
    /// The reference's documented intent, defects fixed.
    Refined,
}

/// A lexer instance: the Rust equivalent of `Scintilla::ILexer5`.
///
/// Method semantics mirror the C++ interface:
/// - `property_set` returns 0 when the property was known, -1 otherwise.
/// - `word_list_set` returns 0 when the word list exists and changed,
///   -1 when the index is unknown or the list did not change.
/// - `release` is handled by dropping the lexer (the C++ `Release` method
///   maps to destruction); the trait therefore has no `release` method.
pub trait Lexer5: Send {
    /// Interface version: [`crate::constants::LV_RELEASE_5`].
    fn version(&self) -> i32 {
        crate::constants::LV_RELEASE_5
    }

    /// `\n`-joined list of property names (`PropertyNames`).
    fn property_names(&mut self) -> String;
    /// Type of a property (`PropertyType`).
    fn property_type(&mut self, name: &str) -> i32;
    /// Description of a property (`DescribeProperty`).
    fn describe_property(&mut self, name: &str) -> String;
    /// Set a property, returning 0 when known and -1 when unknown
    /// (`PropertySet`).
    fn property_set(&mut self, key: &str, val: &[u8]) -> isize;
    /// Current value of a property (`PropertyGet`).
    fn property_get(&mut self, key: &str) -> Vec<u8>;
    /// `\n`-joined word list descriptions (`DescribeWordListSets`).
    fn describe_word_list_sets(&mut self) -> String;
    /// Replace word list `n`, returning 0 when changed and -1 otherwise
    /// (`WordListSet`).
    fn word_list_set(&mut self, n: i32, wl: &[u8]) -> isize;
    /// Style the range `[start_pos, start_pos + length_doc)` (`Lex`).
    fn lex(&mut self, start_pos: usize, length_doc: isize, init_style: i32, doc: &mut dyn Document);
    /// Fold the range `[start_pos, start_pos + length_doc)` (`Fold`).
    fn fold(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    );
    /// Lexer-specific private operation (`PrivateCall`); the pointer is
    /// transported opaquely as an address, 0 meaning null.
    fn private_call(&mut self, operation: i32, pointer: usize) -> usize {
        let _ = operation;
        let _ = pointer;
        0
    }
    /// Supported line end types (`LineEndTypesSupported`); default is
    /// [`crate::constants::SC_LINE_END_TYPE_DEFAULT`].
    fn line_end_types_supported(&mut self) -> i32 {
        crate::constants::SC_LINE_END_TYPE_DEFAULT
    }
    /// Allocate a substyle range (`AllocateSubStyles`); unsupported by default.
    fn allocate_sub_styles(&mut self, style_base: i32, number_styles: i32) -> i32 {
        let _ = style_base;
        let _ = number_styles;
        -1
    }
    /// First allocated substyle for a base style (`SubStylesStart`).
    fn sub_styles_start(&mut self, style_base: i32) -> i32 {
        let _ = style_base;
        -1
    }
    /// Number of allocated substyles for a base style (`SubStylesLength`).
    fn sub_styles_length(&mut self, style_base: i32) -> i32 {
        let _ = style_base;
        0
    }
    /// Map a substyle back to its base, preserving inactive flags
    /// (`StyleFromSubStyle`).
    fn style_from_sub_style(&mut self, sub_style: i32) -> i32 {
        sub_style
    }
    /// The primary style of `style` (`PrimaryStyleFromStyle`).
    fn primary_style_from_style(&mut self, style: i32) -> i32 {
        style
    }
    /// Free all substyles (`FreeSubStyles`).
    fn free_sub_styles(&mut self) {}
    /// Bind identifiers to a substyle (`SetIdentifiers`).
    fn set_identifiers(&mut self, style: i32, identifiers: &str) {
        let _ = style;
        let _ = identifiers;
    }
    /// Distance from primary to secondary styles (`DistanceToSecondaryStyles`).
    fn distance_to_secondary_styles(&mut self) -> i32 {
        0
    }
    /// The base styles that support substyles (`GetSubStyleBases`), as a
    /// byte list matching the reference `char *` (values are style numbers).
    fn get_sub_style_bases(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// Number of named styles (`NamedStyles`).
    fn named_styles(&mut self) -> i32 {
        0
    }
    /// Name of a style (`NameOfStyle`).
    fn name_of_style(&mut self, style: i32) -> String {
        let _ = style;
        String::new()
    }
    /// Tags of a style (`TagsOfStyle`).
    fn tags_of_style(&mut self, style: i32) -> String {
        let _ = style;
        String::new()
    }
    /// Description of a style (`DescriptionOfStyle`).
    fn description_of_style(&mut self, style: i32) -> String {
        let _ = style;
        String::new()
    }
    /// Lexer name (`GetName`).
    fn get_name(&mut self) -> String;
    /// Lexer identifier (`GetIdentifier`).
    fn get_identifier(&mut self) -> i32;
    /// Select the behavioural mode (roadmap Phase 3). The default is
    /// [`Mode::Classic`] and this default implementation ignores the
    /// call: only lexers with refined-mode divergences (see
    /// `docs/compatibility.md`) override it. The C ABI never sets
    /// anything but [`Mode::Classic`].
    fn set_mode(&mut self, _mode: Mode) {}
    /// Property names that were set in refined mode but are unknown to
    /// this lexer (strict diagnostics — the reference silently accepts
    /// unknown names). Classic mode never records anything; the default
    /// reports an empty list for lexers that have not adopted the
    /// diagnostics surface yet.
    fn unknown_properties(&mut self) -> Vec<String> {
        Vec::new()
    }
}

/// Convenience helper for tests and hosts: run the lexer over the whole
/// document and return the style bytes.
#[must_use]
pub fn lex_whole_document(
    lexer: &mut dyn Lexer5,
    doc: &mut TestDocument,
    init_style: i32,
) -> Vec<u8> {
    let length = doc.length();
    lexer.lex(0, length, init_style, doc);
    doc.styles_text().to_vec()
}

/// A `LexerModule` is responsible for lexing and folding a particular
/// language. The [`Catalogue`] maintains a list of lexer modules which can be
/// searched to find a module appropriate to a particular language.
pub struct LexerModule {
    /// `SCLEX_*` identifier of the language.
    pub language: i32,
    /// Lexer name as used by `CreateLexer` (lower case, as in upstream).
    pub language_name: &'static str,
    /// Word list descriptions, one per keyword list slot. `None` mirrors the
    /// upstream `nullptr` array (no word lists at all, `GetNumWordLists`
    /// returns -1) while `Some(&[])` mirrors an empty descriptor array
    /// (zero word lists).
    pub word_list_descriptions: Option<&'static [&'static str]>,
    /// Style metadata when the lexer defines it.
    pub lex_classes: &'static [LexicalClass],
    /// Factory creating a new lexer instance (`fnFactory`).
    pub factory: fn() -> Box<dyn Lexer5>,
}

impl LexerModule {
    /// Create a new lexer instance (`LexerModule::Create`).
    #[must_use]
    pub fn create(&self) -> Box<dyn Lexer5> {
        (self.factory)()
    }

    /// Number of word lists, or -1 when the module declares none at all
    /// (`GetNumWordLists`).
    #[must_use]
    pub fn num_word_lists(&self) -> i32 {
        match self.word_list_descriptions {
            None => -1,
            Some(descriptions) => descriptions.len() as i32,
        }
    }

    /// Description of word list `index` (`GetWordListDescription`).
    #[must_use]
    pub fn word_list_description(&self, index: usize) -> &'static str {
        self.word_list_descriptions
            .and_then(|descriptions| descriptions.get(index))
            .copied()
            .unwrap_or("")
    }

    /// Number of named styles (`NamedStyles`).
    #[must_use]
    pub fn named_styles(&self) -> usize {
        self.lex_classes.len()
    }
}

/// A catalogue of lexer modules (`CatalogueModules`).
#[derive(Default)]
pub struct Catalogue {
    modules: &'static [&'static LexerModule],
    /// First-party `extended` tail (roadmap Phase 5): empty in the
    /// default build — the observable catalogue contract keeps the
    /// reference's frozen order and size; with the feature on, the
    /// Rust API appends first-party lexers after it. The C ABI
    /// catalogue is unaffected either way.
    extended: &'static [&'static LexerModule],
}

impl Catalogue {
    /// The module at `index` over the concatenated catalogue (base
    /// then `extended` tail).
    const fn module_at(&self, index: usize) -> Option<&'static LexerModule> {
        if index < self.modules.len() {
            Some(self.modules[index])
        } else {
            // `slice::get` is not const-stable; explicit bounds.
            let i = index - self.modules.len();
            if i < self.extended.len() {
                Some(self.extended[i])
            } else {
                None
            }
        }
    }

    /// Find a module by `SCLEX_*` identifier (`Find` by language).
    #[must_use]
    pub fn find_by_id(&self, language: i32) -> Option<&'static LexerModule> {
        self.modules
            .iter()
            .copied()
            .chain(self.extended.iter().copied())
            .find(|lm| lm.language == language)
    }

    /// Find a module by lexer name (`Find` by name).
    #[must_use]
    pub fn find_by_name(&self, language_name: &str) -> Option<&'static LexerModule> {
        self.modules
            .iter()
            .copied()
            .chain(self.extended.iter().copied())
            .find(|lm| lm.language_name == language_name)
    }

    /// Build from a static registration array, in registration order.
    /// `const`, so the global catalogue is initialised at compile time —
    /// thread-safe by construction with no runtime once-initialisation
    /// (`AddLexerModule` fed the reference's mutable module table; here
    /// the table is the frozen registration array).
    #[must_use]
    pub const fn new_const(modules: &'static [&'static LexerModule]) -> Self {
        Self {
            modules,
            extended: &[],
        }
    }

    /// [`Catalogue::new_const`] with the first-party `extended` tail
    /// (roadmap Phase 5) appended after the frozen reference order.
    #[must_use]
    pub const fn new_const_extended(
        modules: &'static [&'static LexerModule],
        extended: &'static [&'static LexerModule],
    ) -> Self {
        Self { modules, extended }
    }

    /// Number of modules in the catalogue (`Count`).
    #[must_use]
    pub fn count(&self) -> usize {
        self.modules.len() + self.extended.len()
    }

    /// Number of modules in the frozen reference catalogue — the part
    /// the C ABI enumerates. The `extended` feature grows the Rust
    /// API's catalogue only; the enumerable C ABI surface
    /// (`GetLexerCount`, `GetLexerName`, `GetLexerFactory` and
    /// index-based creation) is pinned to the reference's modules
    /// regardless of the feature — the documented Phase 5 freeze
    /// decision, revisited only with an additive ABI v2.
    #[must_use]
    pub fn reference_count(&self) -> usize {
        self.modules.len()
    }

    /// Name of the module at `index`, or empty (`Name`).
    #[must_use]
    pub fn name(&self, index: usize) -> &'static str {
        self.module_at(index).map_or("", |lm| lm.language_name)
    }

    /// Create a lexer from the module at `index` (`Create`).
    #[must_use]
    pub fn create(&self, index: usize) -> Option<Box<dyn Lexer5>> {
        self.module_at(index).map(|lm| lm.create())
    }

    /// Iterate the modules in registration order.
    #[must_use]
    pub fn modules(&self) -> &[&'static LexerModule] {
        // The frozen reference order; the `extended` tail is reachable
        // through the index/count/name/create surface (which the
        // campaign and catalogue tests exercise over both parts).
        self.modules
    }

    /// The first-party `extended` tail (Phase 5), after the frozen
    /// reference order.
    #[must_use]
    pub fn extended_modules(&self) -> &[&'static LexerModule] {
        self.extended
    }
}
