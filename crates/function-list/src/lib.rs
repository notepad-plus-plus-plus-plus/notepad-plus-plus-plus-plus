//! Per-language symbol parsing for the Function List panel.
//!
//! This is a port of the reference's `functionParser.cpp` engine: each
//! language gets a rule set (comment expression, optional class-range
//! rules, function rules with sub-level name expressions), and parsing
//! walks the document once, producing every symbol with the byte offset
//! its tree row navigates to.
//!
//! The reference loads its rule sets from the XML files under
//! `functionList/` and runs them through Scintilla's POSIX-flavoured
//! Boost regex with `\K` markers. This crate expresses the same rules
//! with the `regex` crate: `\K`'s "the stored position is inside the
//! match" job is done by the sub-level name expressions, which narrow a
//! whole-declaration match down to the symbol's name the same way the
//! reference's `parseSubLevel` does.
//!
//! All positions are byte offsets into the document text, the same
//! offset model the editor's ranges and markers use.
//!
//! # Bounded work
//!
//! Parsing materialises the document once (the `regex` crate searches a
//! `&str`, not the editor's rope) and walks it; documents beyond
//! [`PARSE_CAP_BYTES`] are reported as [`FunctionListResult::TooLarge`]
//! rather than parsed, so a refresh cannot trigger a pathological pass
//! over a huge buffer.

use std::sync::OnceLock;

mod engine;
mod rules;

pub use engine::FunctionListResult;

/// The languages with a parser: the shipped-highlighting subset of the
/// reference's association map. A language absent here (YAML today, for
/// which the reference also ships no parser) has no rule set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Python,
    JavaScript,
    TypeScript,
    C,
    Cpp,
    Toml,
}

impl Language {
    /// The display name the panel shows for the rule set.
    pub fn label(self) -> &'static str {
        match self {
            Language::Rust => "Rust",
            Language::Python => "Python",
            Language::JavaScript => "JavaScript",
            Language::TypeScript => "TypeScript",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::Toml => "TOML",
        }
    }
}

/// One row of the Function List panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionEntry {
    /// The symbol's display name: the reference's `foundInfo::_data`.
    /// The C and Python rules keep the parameter list or signature in
    /// the display, exactly like their bundled XML rules.
    pub name: String,
    /// The class or struct the symbol belongs to: the reference's
    /// `foundInfo::_data2`. A top-level symbol has `None`.
    pub class: Option<String>,
    /// Where the displayed symbol starts, in bytes from the document
    /// start — the reference's `foundInfo::_pos`, used as the
    /// navigation target.
    pub position: usize,
}

/// The largest document parsed; bigger ones are skipped so a refresh
/// cannot block on a generated multi-megabyte buffer. Four MiB covers
/// real-world source files many times over.
pub const PARSE_CAP_BYTES: usize = 4 * 1024 * 1024;

/// Parses `text` as `language`, returning the symbols a Function List
/// panel shows: every entry carries the name its row displays and the
/// byte offset the editor jumps to. [`FunctionListResult::NoParser`]
/// means this language has no rule set (the reference's
/// absent-association case); empty entries mean the parse ran and found
/// nothing.
pub fn parse(language: Language, text: &str) -> FunctionListResult {
    if text.len() > PARSE_CAP_BYTES {
        return FunctionListResult::TooLarge;
    }
    FunctionListResult::Entries(engine::parse(rules::rules(language), text))
}

/// A compiled rule set for one language, the shape of the reference's
/// XML `<parser>`: a comment expression, an optional class range, and
/// a function pattern.
pub(crate) struct RuleSet {
    /// Zones inside which nothing is reported: comments and (where the
    /// reference rule includes them) string literals.
    pub comment: fancy_regex::Regex,
    /// The optional `classRange`: classes with methods parsed inside
    /// their body.
    pub class_range: Option<ClassRange>,
    /// The `function` rules; for the mix parsers this runs outside the
    /// class zones, the reference's `FunctionMixParser`.
    pub unit: Option<FunctionPattern>,
}

/// The reference's `classRange` node.
pub(crate) struct ClassRange {
    /// The class-declaration pattern.
    pub main: fancy_regex::Regex,
    /// Whether the class body is delimited by balanced open/close
    /// symbols (braces). Python's zones end at the first unindented
    /// line instead, so they carry no brace walk.
    pub braces: bool,
    /// The open symbol, to tell an open from a close in `open_close`.
    pub open: fancy_regex::Regex,
    /// The precompiled `(open|close)` alternation the balanced walk
    /// steps through.
    pub open_close: fancy_regex::Regex,
    /// Sub-level expressions narrowing a class match to its name.
    pub name: Vec<fancy_regex::Regex>,
    /// The functions parsed inside the class body.
    pub function: FunctionPattern,
}

/// The reference's `function` node: a declaration match plus the
/// sub-level expressions that narrow it to the symbol's name (and
/// optionally its class).
pub(crate) struct FunctionPattern {
    pub main: fancy_regex::Regex,
    pub name: Vec<fancy_regex::Regex>,
    pub class: Vec<fancy_regex::Regex>,
    /// Keywords whose declarator disqualifies a match, the reference's
    /// negative look-ahead (`(?!(?:if|while|for|switch)\s*\()`). The
    /// `regex` crate has no look-around, so the engine tests the narrowed
    /// name's first word instead and skips the entry, resuming the scan
    /// inside the statement's body — the same text the reference's
    /// look-around-then-rescan reaches.
    pub reject: &'static [&'static str],
}

/// Compiles `pattern`; a failure here is a programming error in this
/// crate, caught by its tests, never a user-facing failure at runtime.
pub(crate) fn compile(pattern: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(pattern)
        .unwrap_or_else(|error| panic!("function-list rule failed to compile: {error}"))
}

/// The single compiled rule set per language, built on first use.
pub(crate) fn cached_rules(language: Language) -> &'static RuleSet {
    static RUST: OnceLock<RuleSet> = OnceLock::new();
    static PYTHON: OnceLock<RuleSet> = OnceLock::new();
    static JAVASCRIPT: OnceLock<RuleSet> = OnceLock::new();
    static TYPESCRIPT: OnceLock<RuleSet> = OnceLock::new();
    static C: OnceLock<RuleSet> = OnceLock::new();
    static CPP: OnceLock<RuleSet> = OnceLock::new();
    static TOML: OnceLock<RuleSet> = OnceLock::new();
    match language {
        Language::Rust => RUST.get_or_init(rules::rust_rules),
        Language::Python => PYTHON.get_or_init(rules::python_rules),
        Language::JavaScript => JAVASCRIPT.get_or_init(rules::javascript_rules),
        Language::TypeScript => TYPESCRIPT.get_or_init(rules::typescript_rules),
        Language::C => C.get_or_init(rules::c_rules),
        Language::Cpp => CPP.get_or_init(rules::cpp_rules),
        Language::Toml => TOML.get_or_init(rules::toml_rules),
    }
}
