//! Syntax: a standalone Rust lexical analysis and syntax-highlighting
//! engine designed to work with Edit.
//!
//! Syntax turns document text into styled tokens through language lexers.
//! It is a first-party engine of the notepadrust ecosystem; lexer names,
//! identifiers and observable behaviour follow the classic lexer-library
//! conventions so hosts can drive it with familiar configuration.
//!
//! # Structure
//!
//! - [`constants`] — fixed `SCLEX_*` identifiers, `SCE_*` style numbers and
//!   other protocol constants.
//! - [`document`] — the [`Document`](document::Document) trait hosts
//!   implement to expose text, styling and per-line state to lexers.
//! - [`lex_accessor`] / [`style_context`] — the lexer-side infrastructure
//!   (ports of `LexAccessor`, `StyleContext`, and `Accessor::IndentAmount`).
//! - [`word_list`] / [`prop_set`] / [`option_set`] / [`sub_styles`] /
//!   [`sparse_state`] / [`character_set`] / [`character_category`] —
//!   supporting data structures.
//! - [`lexer_module`] — the [`Lexer5`](lexer_module::Lexer5) interface,
//!   [`LexerModule`](lexer_module::LexerModule) descriptors and the
//!   [`catalogue`].
//! - [`lexers`] — the language lexers.
//! - [`test_support`] — a [`TestDocument`](test_support::TestDocument) used
//!   by the behaviour tests, mirroring upstream `TestDocument.cxx`.
//! - [`edit_adapter`] — the optional `edit`-feature integration module that
//!   drives these lexers through Edit's `LexerInstance` contract.
//!
//! # Compatibility
//!
//! Lexer names, `SCLEX_*` identifiers, style numbers, word list slots,
//! property names and their semantics are identical to upstream Lexilla so
//! hosts can configure lexers exactly as they do with the C++ library.
//! The `notepadrust-syntax-cabi` crate additionally exposes the classic
//! C ABI entry points of `Lexilla.h`.
//!
//! # Examples
//!
//! Style and fold a document with a named lexer. The host implements the
//! [`Document`](document::Document) trait to expose its text buffer and to
//! receive styles, line states and fold levels; here the ready-made
//! [`TestDocument`](test_support::TestDocument) stands in for it:
//!
//! ```
//! use notepadrust_syntax::constants::{
//!     SCE_C_WORD, SC_FOLDLEVELBASE, SC_FOLDLEVELHEADERFLAG,
//! };
//! use notepadrust_syntax::document::Document;
//! use notepadrust_syntax::test_support::TestDocument;
//!
//! // Create a lexer by name; `lexer_name_from_id` maps SCLEX_* the same way.
//! let mut lexer = notepadrust_syntax::create_lexer("cpp").unwrap();
//!
//! // Configure it like a classic host: keyword lists by slot index ...
//! assert_eq!(lexer.word_list_set(0, b"int return"), 0);
//! // ... and options through property names.
//! assert_eq!(lexer.property_set("fold", b"1"), 0);
//!
//! let mut doc = TestDocument::new();
//! doc.set(b"int main() {\n    return 0;\n}\n");
//!
//! // Style the whole document, then fold it. Both take a position and a
//! // length, so an edit re-lexes only the changed region (from the start
//! // of the edited line, with the style of the character before it).
//! lexer.lex(0, doc.length(), 0, &mut doc);
//! lexer.fold(0, doc.length(), 0, &mut doc);
//!
//! // One style byte per text byte: `int` is classified as a keyword ...
//! assert_eq!(doc.style_at(0) as i32, SCE_C_WORD);
//! // ... and the `{` line is a fold header: its level word packs the
//! // line's level, the next line's level (shifted), and the header flag.
//! assert_eq!(
//!     doc.get_level(0),
//!     SC_FOLDLEVELBASE | ((SC_FOLDLEVELBASE + 1) << 16) | SC_FOLDLEVELHEADERFLAG
//! );
//! ```

pub mod character_category;
pub mod character_set;
pub mod constants;
pub mod document;
#[cfg(feature = "edit")]
pub mod edit_adapter;
pub mod in_list;
pub mod lex_accessor;
pub mod lexer_module;
pub mod lexers;
pub mod option_set;
pub mod prop_set;
pub mod sparse_state;
pub mod style_context;
pub mod sub_styles;
pub mod test_support;
pub mod word_list;

/// The catalogue of lexers implemented by this crate, in the reference
/// library's exact registration order — all 139 upstream names.
///
/// `LexerNameFromID`, `GetLexerCount`/`GetLexerName` and `CreateLexer`
/// therefore behave like the C++ library. `tools/regen_catalogue.py`
/// regenerates the `catalogue.add` calls below and their tests from an
/// embedded copy of the upstream registration table; `bib` is the one
/// first-party implementation (the reference colouriser crashes, see
/// `lexers/bibtex.rs`).
pub fn catalogue() -> &'static lexer_module::Catalogue {
    static CATALOGUE: std::sync::OnceLock<lexer_module::Catalogue> = std::sync::OnceLock::new();
    CATALOGUE.get_or_init(|| {
        let mut catalogue = lexer_module::Catalogue::default();
        catalogue.add(&lexers::a68k::LM_A68K);
        catalogue.add(&lexers::abaqus::LM_ABAQUS);
        catalogue.add(&lexers::ada::LM_ADA);
        catalogue.add(&lexers::apdl::LM_APDL);
        catalogue.add(&lexers::asm::LM_AS);
        catalogue.add(&lexers::asciidoc::LM_ASCIIDOC);
        catalogue.add(&lexers::asm::LM_ASM);
        catalogue.add(&lexers::asn1::LM_ASN1);
        catalogue.add(&lexers::asy::LM_ASY);
        catalogue.add(&lexers::au3::LM_AU3);
        catalogue.add(&lexers::ave::LM_AVE);
        catalogue.add(&lexers::avs::LM_AVS);
        catalogue.add(&lexers::baan::LM_BAAN);
        catalogue.add(&lexers::bash::LM_BASH);
        catalogue.add(&lexers::batch::LM_BATCH);
        catalogue.add(&lexers::bibtex::LM_BIBTEX);
        catalogue.add(&lexers::basic::LM_BLITZBASIC);
        catalogue.add(&lexers::bullant::LM_BULLANT);
        catalogue.add(&lexers::caml::LM_CAML);
        catalogue.add(&lexers::cil::LM_CIL);
        catalogue.add(&lexers::clw::LM_CLW);
        catalogue.add(&lexers::clw::LM_CLW_NOCASE);
        catalogue.add(&lexers::cmake::LM_CMAKE);
        catalogue.add(&lexers::cobol::LM_COBOL);
        catalogue.add(&lexers::coffeescript::LM_COFFEESCRIPT);
        catalogue.add(&lexers::conf::LM_CONF);
        catalogue.add(&lexers::cpp::LM_CPP);
        catalogue.add(&lexers::cpp::LM_CPP_NOCASE);
        catalogue.add(&lexers::csound::LM_CSOUND);
        catalogue.add(&lexers::css::LM_CSS);
        catalogue.add(&lexers::d::LM_D);
        catalogue.add(&lexers::dart::LM_DART);
        catalogue.add(&lexers::dataflex::LM_DATAFLEX);
        catalogue.add(&lexers::diff::LM_DIFF);
        catalogue.add(&lexers::dmap::LM_DMAP);
        catalogue.add(&lexers::dmis::LM_DMIS);
        catalogue.add(&lexers::ecl::LM_ECL);
        catalogue.add(&lexers::edifact::LM_EDIFACT);
        catalogue.add(&lexers::eiffel::LM_EIFFEL);
        catalogue.add(&lexers::eiffel::LM_EIFFELKW);
        catalogue.add(&lexers::erlang::LM_ERLANG);
        catalogue.add(&lexers::errorlist::LM_ERRORLIST);
        catalogue.add(&lexers::escript::LM_ESCRIPT);
        catalogue.add(&lexers::escseq::LM_ESCSEQ);
        catalogue.add(&lexers::fortran::LM_F77);
        catalogue.add(&lexers::flagship::LM_FLAGSHIP);
        catalogue.add(&lexers::forth::LM_FORTH);
        catalogue.add(&lexers::fortran::LM_FORTRAN);
        catalogue.add(&lexers::basic::LM_FREEBASIC);
        catalogue.add(&lexers::fsharp::LM_FSHARP);
        catalogue.add(&lexers::gap::LM_GAP);
        catalogue.add(&lexers::gdscript::LM_GDSCRIPT);
        catalogue.add(&lexers::gui4cli::LM_GUI4CLI);
        catalogue.add(&lexers::haskell::LM_HASKELL);
        catalogue.add(&lexers::hollywood::LM_HOLLYWOOD);
        catalogue.add(&lexers::html::LM_HYPERTEXT);
        catalogue.add(&lexers::hex::LM_IHEX);
        catalogue.add(&lexers::indent::LM_INDENT);
        catalogue.add(&lexers::inno::LM_INNO);
        catalogue.add(&lexers::json::LM_JSON);
        catalogue.add(&lexers::julia::LM_JULIA);
        catalogue.add(&lexers::kix::LM_KIX);
        catalogue.add(&lexers::kvirc::LM_KVIRC);
        catalogue.add(&lexers::latex::LM_LATEX);
        catalogue.add(&lexers::lisp::LM_LISP);
        catalogue.add(&lexers::haskell::LM_LITERATE_HASKELL);
        catalogue.add(&lexers::metapost::LM_LOT);
        catalogue.add(&lexers::lout::LM_LOUT);
        catalogue.add(&lexers::lua::LM_LUA);
        catalogue.add(&lexers::magik::LM_MAGIK_SF);
        catalogue.add(&lexers::makefile::LM_MAKE);
        catalogue.add(&lexers::markdown::LM_MARKDOWN);
        catalogue.add(&lexers::matlab::LM_MATLAB);
        catalogue.add(&lexers::maxima::LM_MAXIMA);
        catalogue.add(&lexers::metapost::LM_METAPOST);
        catalogue.add(&lexers::mmixal::LM_MMIXAL);
        catalogue.add(&lexers::modula::LM_MODULA);
        catalogue.add(&lexers::mssql::LM_MSSQL);
        catalogue.add(&lexers::mysql::LM_MYSQL);
        catalogue.add(&lexers::nim::LM_NIM);
        catalogue.add(&lexers::nimrod::LM_NIMROD);
        catalogue.add(&lexers::nix::LM_NIX);
        catalogue.add(&lexers::nncrontab::LM_NNCRONTAB);
        catalogue.add(&lexers::nsis::LM_NSIS);
        catalogue.add(&lexers::null::LM_NULL);
        catalogue.add(&lexers::matlab::LM_OCTAVE);
        catalogue.add(&lexers::opal::LM_OPAL);
        catalogue.add(&lexers::oscript::LM_OSCRIPT);
        catalogue.add(&lexers::pascal::LM_PASCAL);
        catalogue.add(&lexers::pb::LM_PB);
        catalogue.add(&lexers::perl::LM_PERL);
        catalogue.add(&lexers::html::LM_PHPSCRIPT);
        catalogue.add(&lexers::plm::LM_PLM);
        catalogue.add(&lexers::po::LM_PO);
        catalogue.add(&lexers::pov::LM_POV);
        catalogue.add(&lexers::powerpro::LM_POWERPRO);
        catalogue.add(&lexers::powershell::LM_POWERSHELL);
        catalogue.add(&lexers::progress::LM_PROGRESS);
        catalogue.add(&lexers::props::LM_PROPS);
        catalogue.add(&lexers::ps::LM_PS);
        catalogue.add(&lexers::basic::LM_PUREBASIC);
        catalogue.add(&lexers::python::LM_PYTHON);
        catalogue.add(&lexers::r::LM_R);
        catalogue.add(&lexers::raku::LM_RAKU);
        catalogue.add(&lexers::rebol::LM_REBOL);
        catalogue.add(&lexers::registry::LM_REGISTRY);
        catalogue.add(&lexers::ruby::LM_RUBY);
        catalogue.add(&lexers::rust::LM_RUST);
        catalogue.add(&lexers::sas::LM_SAS);
        catalogue.add(&lexers::scriptol::LM_SCRIPTOL);
        catalogue.add(&lexers::sinex::LM_SINEX);
        catalogue.add(&lexers::smalltalk::LM_SMALLTALK);
        catalogue.add(&lexers::sml::LM_SML);
        catalogue.add(&lexers::sorcus::LM_SORC);
        catalogue.add(&lexers::specman::LM_SPECMAN);
        catalogue.add(&lexers::spice::LM_SPICE);
        catalogue.add(&lexers::sql::LM_SQL);
        catalogue.add(&lexers::hex::LM_SREC);
        catalogue.add(&lexers::stata::LM_STATA);
        catalogue.add(&lexers::sttxt::LM_STTXT);
        catalogue.add(&lexers::tacl::LM_TACL);
        catalogue.add(&lexers::tads3::LM_TADS3);
        catalogue.add(&lexers::tal::LM_TAL);
        catalogue.add(&lexers::tcl::LM_TCL);
        catalogue.add(&lexers::tcmd::LM_TCMD);
        catalogue.add(&lexers::hex::LM_TEHEX);
        catalogue.add(&lexers::tex::LM_TEX);
        catalogue.add(&lexers::toml::LM_TOML);
        catalogue.add(&lexers::troff::LM_TROFF);
        catalogue.add(&lexers::txt2tags::LM_TXT2TAGS);
        catalogue.add(&lexers::vb::LM_VB);
        catalogue.add(&lexers::vb::LM_VBSCRIPT);
        catalogue.add(&lexers::verilog::LM_VERILOG);
        catalogue.add(&lexers::vhdl::LM_VHDL);
        catalogue.add(&lexers::visualprolog::LM_VISUALPROLOG);
        catalogue.add(&lexers::x12::LM_X12);
        catalogue.add(&lexers::html::LM_XML);
        catalogue.add(&lexers::yaml::LM_YAML);
        catalogue.add(&lexers::zig::LM_ZIG);

        // First-party lexers beyond the reference catalogue (roadmap
        // Phase 5): shipped behind the opt-in `extended` feature.
        // The DEFAULT build keeps the exact reference catalogue (the
        // observable C ABI contract: 139 modules, this order); the
        // Rust API grows only when the feature is enabled. The C ABI
        // catalogue is frozen — first-party IDs allocate from 200.
        #[cfg(feature = "extended")]
        catalogue.add(&lexers::dockerfile::LM_DOCKERFILE);
        catalogue
    })
}

/// Create a lexer instance by name (`CreateLexer`).
///
/// Returns `None` when no lexer with that name exists.
#[must_use]
pub fn create_lexer(name: &str) -> Option<Box<dyn lexer_module::Lexer5>> {
    let cat = catalogue();
    let index = (0..cat.count()).find(|i| cat.name(*i) == name)?;
    cat.create(index)
}

/// Create a lexer instance in refined mode (`Mode::Refined`), by name.
///
/// Refined mode implements the reference's documented intent with its
/// defects fixed; every observable divergence from classic behaviour is
/// recorded in `docs/compatibility.md` (the divergence ledger) with a
/// dual test pair. For lexers without divergences the modes are
/// observably identical. The C ABI keeps classic mode only.
///
/// In addition to the 139 catalogue names, this function accepts
/// refined-only language aliases — configurations the reference serves
/// through a general lexer with wrong-for-the-language defaults, here
/// resolved to the underlying lexer with the correct default applied:
///
/// | alias | lexer | applied default |
/// | --- | --- | --- |
/// | `"go"` | `cpp` | `lexer.cpp.digit.separator = "_"` (upstream Issue #401: the reference default `'` is wrong for Go, where literals separate digits with `_`) |
///
/// Returns `None` when neither an alias nor a catalogue lexer with
/// that name exists.
#[must_use]
pub fn create_lexer_refined(name: &str) -> Option<Box<dyn lexer_module::Lexer5>> {
    let mut lexer = create_lexer(alias_target(name))?;
    apply_alias_default(name, lexer.as_mut());
    lexer.set_mode(lexer_module::Mode::Refined);
    Some(lexer)
}

/// Refined-only aliases resolve to their underlying catalogue lexer.
/// Everything else (including catalogue names) maps to itself.
fn alias_target(name: &str) -> &str {
    match name {
        "go" => "cpp",
        _ => name,
    }
}

/// Apply the language-correct default of a refined alias (the property
/// is set through the ordinary `property_set`, so it is observable and
/// overridable by the host like any explicitly set property).
fn apply_alias_default(name: &str, lexer: &mut dyn lexer_module::Lexer5) {
    if name == "go" {
        lexer.property_set("lexer.cpp.digit.separator", b"_");
    }
}

/// Name of the lexer with `SCLEX_*` identifier `identifier`
/// (`LexerNameFromID`), or `None` when unknown.
#[must_use]
pub fn lexer_name_from_id(identifier: i32) -> Option<&'static str> {
    catalogue()
        .find_by_id(identifier)
        .map(|lm| lm.language_name)
}

/// Default namespace of the library (`GetNameSpace`). The value is part of
/// the observable C ABI surface (`GetNameSpace` returns it), so it is kept
/// stable for hosts that consume it.
pub const NAMESPACE: &str = "lexilla";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_registration_and_ids() {
        let cat = catalogue();
        // The default build keeps the exact reference catalogue; the
        // `extended` feature appends the first-party lexers after it.
        #[cfg(feature = "extended")]
        assert_eq!(cat.count(), 140);
        #[cfg(not(feature = "extended"))]
        assert_eq!(cat.count(), 139);
        assert_eq!(cat.name(0), "a68k");
        assert_eq!(cat.name(1), "abaqus");
        assert_eq!(cat.name(2), "ada");
        assert_eq!(cat.name(3), "apdl");
        assert_eq!(cat.name(4), "as");
        assert_eq!(cat.name(5), "asciidoc");
        assert_eq!(cat.name(6), "asm");
        assert_eq!(cat.name(7), "asn1");
        assert_eq!(cat.name(8), "asy");
        assert_eq!(cat.name(9), "au3");
        assert_eq!(cat.name(10), "ave");
        assert_eq!(cat.name(11), "avs");
        assert_eq!(cat.name(12), "baan");
        assert_eq!(cat.name(13), "bash");
        assert_eq!(cat.name(14), "batch");
        assert_eq!(cat.name(15), "bib");
        assert_eq!(cat.name(16), "blitzbasic");
        assert_eq!(cat.name(17), "bullant");
        assert_eq!(cat.name(18), "caml");
        assert_eq!(cat.name(19), "cil");
        assert_eq!(cat.name(20), "clarion");
        assert_eq!(cat.name(21), "clarionnocase");
        assert_eq!(cat.name(22), "cmake");
        assert_eq!(cat.name(23), "COBOL");
        assert_eq!(cat.name(24), "coffeescript");
        assert_eq!(cat.name(25), "conf");
        assert_eq!(cat.name(26), "cpp");
        assert_eq!(cat.name(27), "cppnocase");
        assert_eq!(cat.name(28), "csound");
        assert_eq!(cat.name(29), "css");
        assert_eq!(cat.name(30), "d");
        assert_eq!(cat.name(31), "dart");
        assert_eq!(cat.name(32), "dataflex");
        assert_eq!(cat.name(33), "diff");
        assert_eq!(cat.name(34), "DMAP");
        assert_eq!(cat.name(35), "DMIS");
        assert_eq!(cat.name(36), "ecl");
        assert_eq!(cat.name(37), "edifact");
        assert_eq!(cat.name(38), "eiffel");
        assert_eq!(cat.name(39), "eiffelkw");
        assert_eq!(cat.name(40), "erlang");
        assert_eq!(cat.name(41), "errorlist");
        assert_eq!(cat.name(42), "escript");
        assert_eq!(cat.name(43), "escseq");
        assert_eq!(cat.name(44), "f77");
        assert_eq!(cat.name(45), "flagship");
        assert_eq!(cat.name(46), "forth");
        assert_eq!(cat.name(47), "fortran");
        assert_eq!(cat.name(48), "freebasic");
        assert_eq!(cat.name(49), "fsharp");
        assert_eq!(cat.name(50), "gap");
        assert_eq!(cat.name(51), "gdscript");
        assert_eq!(cat.name(52), "gui4cli");
        assert_eq!(cat.name(53), "haskell");
        assert_eq!(cat.name(54), "hollywood");
        assert_eq!(cat.name(55), "hypertext");
        assert_eq!(cat.name(56), "ihex");
        assert_eq!(cat.name(57), "indent");
        assert_eq!(cat.name(58), "inno");
        assert_eq!(cat.name(59), "json");
        assert_eq!(cat.name(60), "julia");
        assert_eq!(cat.name(61), "kix");
        assert_eq!(cat.name(62), "kvirc");
        assert_eq!(cat.name(63), "latex");
        assert_eq!(cat.name(64), "lisp");
        assert_eq!(cat.name(65), "literatehaskell");
        assert_eq!(cat.name(66), "lot");
        assert_eq!(cat.name(67), "lout");
        assert_eq!(cat.name(68), "lua");
        assert_eq!(cat.name(69), "magiksf");
        assert_eq!(cat.name(70), "makefile");
        assert_eq!(cat.name(71), "markdown");
        assert_eq!(cat.name(72), "matlab");
        assert_eq!(cat.name(73), "maxima");
        assert_eq!(cat.name(74), "metapost");
        assert_eq!(cat.name(75), "mmixal");
        assert_eq!(cat.name(76), "modula");
        assert_eq!(cat.name(77), "mssql");
        assert_eq!(cat.name(78), "mysql");
        assert_eq!(cat.name(79), "nim");
        assert_eq!(cat.name(80), "nimrod");
        assert_eq!(cat.name(81), "nix");
        assert_eq!(cat.name(82), "nncrontab");
        assert_eq!(cat.name(83), "nsis");
        assert_eq!(cat.name(84), "null");
        assert_eq!(cat.name(85), "octave");
        assert_eq!(cat.name(86), "opal");
        assert_eq!(cat.name(87), "oscript");
        assert_eq!(cat.name(88), "pascal");
        assert_eq!(cat.name(89), "powerbasic");
        assert_eq!(cat.name(90), "perl");
        assert_eq!(cat.name(91), "phpscript");
        assert_eq!(cat.name(92), "PL/M");
        assert_eq!(cat.name(93), "po");
        assert_eq!(cat.name(94), "pov");
        assert_eq!(cat.name(95), "powerpro");
        assert_eq!(cat.name(96), "powershell");
        assert_eq!(cat.name(97), "abl");
        assert_eq!(cat.name(98), "props");
        assert_eq!(cat.name(99), "ps");
        assert_eq!(cat.name(100), "purebasic");
        assert_eq!(cat.name(101), "python");
        assert_eq!(cat.name(102), "r");
        assert_eq!(cat.name(103), "raku");
        assert_eq!(cat.name(104), "rebol");
        assert_eq!(cat.name(105), "registry");
        assert_eq!(cat.name(106), "ruby");
        assert_eq!(cat.name(107), "rust");
        assert_eq!(cat.name(108), "sas");
        assert_eq!(cat.name(109), "scriptol");
        assert_eq!(cat.name(110), "sinex");
        assert_eq!(cat.name(111), "smalltalk");
        assert_eq!(cat.name(112), "SML");
        assert_eq!(cat.name(113), "sorcins");
        assert_eq!(cat.name(114), "specman");
        assert_eq!(cat.name(115), "spice");
        assert_eq!(cat.name(116), "sql");
        assert_eq!(cat.name(117), "srec");
        assert_eq!(cat.name(118), "stata");
        assert_eq!(cat.name(119), "fcST");
        assert_eq!(cat.name(120), "TACL");
        assert_eq!(cat.name(121), "tads3");
        assert_eq!(cat.name(122), "TAL");
        assert_eq!(cat.name(123), "tcl");
        assert_eq!(cat.name(124), "tcmd");
        assert_eq!(cat.name(125), "tehex");
        assert_eq!(cat.name(126), "tex");
        assert_eq!(cat.name(127), "toml");
        assert_eq!(cat.name(128), "troff");
        assert_eq!(cat.name(129), "txt2tags");
        assert_eq!(cat.name(130), "vb");
        assert_eq!(cat.name(131), "vbscript");
        assert_eq!(cat.name(132), "verilog");
        assert_eq!(cat.name(133), "vhdl");
        assert_eq!(cat.name(134), "visualprolog");
        assert_eq!(cat.name(135), "x12");
        assert_eq!(cat.name(136), "xml");
        assert_eq!(cat.name(137), "yaml");
        assert_eq!(cat.name(138), "zig");
        #[cfg(feature = "extended")]
        assert_eq!(cat.name(139), "dockerfile");
        assert_eq!(
            cat.find_by_id(constants::SCLEX_BASH)
                .map(|lm| lm.language_name),
            Some("bash")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_BATCH)
                .map(|lm| lm.language_name),
            Some("batch")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_CPP)
                .map(|lm| lm.language_name),
            Some("cpp")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_CPPNOCASE)
                .map(|lm| lm.language_name),
            Some("cppnocase")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_JSON)
                .map(|lm| lm.language_name),
            Some("json")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_PYTHON)
                .map(|lm| lm.language_name),
            Some("python")
        );
        assert_eq!(
            cat.find_by_id(constants::SCLEX_SQL)
                .map(|lm| lm.language_name),
            Some("sql")
        );
        assert!(cat.find_by_id(9999).is_none());
    }

    #[test]
    fn create_lexer_by_name_and_id() {
        assert!(create_lexer("cpp").is_some());
        assert!(create_lexer("python").is_some());
        assert!(create_lexer("json").is_some());
        assert!(create_lexer("bash").is_some());
        assert!(create_lexer("batch").is_some());
        assert!(create_lexer("pascal").is_some());
        assert!(create_lexer("powershell").is_some());
        assert!(create_lexer("vb").is_some());
        assert!(create_lexer("vbscript").is_some());
        assert!(create_lexer("sql").is_some());
        assert!(create_lexer("toml").is_some());
        assert!(create_lexer("nosuchlexer").is_none());
        assert_eq!(lexer_name_from_id(constants::SCLEX_PYTHON), Some("python"));
        assert_eq!(lexer_name_from_id(5555), None);
    }

    #[test]
    fn lexer_simple_property_semantics() {
        // Port of testLexerSimple.cxx "SetAndGet": PropertySet returns 0
        // when the value is new or changed and -1 when unchanged, and
        // PropertyGet round-trips through the property set.
        let mut lexer = create_lexer("tex").expect("tex lexer");
        assert_eq!(lexer.get_identifier(), constants::SCLEX_TEX);
        assert_eq!(lexer.get_name(), "tex");
        // New setting -> 0
        assert_eq!(lexer.property_set("lexer.tex.comment.process", b"8"), 0);
        // Changed setting -> 0
        assert_eq!(lexer.property_set("lexer.tex.comment.process", b"1"), 0);
        // Same setting -> -1
        assert_eq!(lexer.property_set("lexer.tex.comment.process", b"1"), -1);
        assert_eq!(
            lexer.property_get("lexer.tex.comment.process"),
            b"1".to_vec()
        );
    }
}
