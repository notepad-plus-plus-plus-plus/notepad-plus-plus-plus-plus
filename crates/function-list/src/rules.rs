//! The per-language rule sets, ported from the reference's
//! `functionList/*.xml` files.
//!
//! Three flavours of adaptation were needed, and all are deliberate:
//!
//! * The reference's rules use Boost regex's `\K` marker so the stored
//!   position lands inside the match, and negative look-aheads to skip
//!   keyword statements. The `regex` crate supports neither. `\K`'s job
//!   is done by the sub-level name expressions (the reference's own
//!   `nameExpr` chain), which narrow a whole-declaration match down to
//!   the symbol; the keyword exclusions move into the engine as a
//!   [`reject`](crate::FunctionPattern::reject) list tested against the
//!   narrowed name's first word.
//! * The C and C++ XML files use Boost subroutines (`(?&VALID_ID)`)
//!   and recursion, which the `regex` crate does not have. Their rules
//!   here are practical signature grammars covering the same
//!   declarations; nested parentheses in a parameter list are not
//!   listed.
//! * Python's `+?…(?=…)` signature tail becomes a final name expression
//!   that backtracks off the trailing colon and comment, producing the
//!   same signature display.
//!
//! Documented differences from the bundled reference rules:
//!
//! * `rust.xml` misses `pub fn` and `pub(crate) fn` (no `pub` in its
//!   specifier list), which would hide most real-world Rust functions;
//!   this port accepts `pub` and `pub(...)` before `fn`.
//! * `cpp.xml` and `javascript.js.xml` exclude comments but not string
//!   literals, so a brace inside a string closes a class zone early.
//!   This port includes string literals in the skip zones for those
//!   languages, like the reference's own `c.xml` already does.
//! * The C and C++ type grammars require a separator (whitespace or a
//!   pointer star) after every type token. The reference's subroutine
//!   grammar achieves the same effect; a plain greedy translation
//!   would let a type token eat the head of `while` and present the
//!   tail as a declarator (that tail still reaches the `reject` test,
//!   but the separator keeps the declarator honest in the first
//!   place).
//! * Python function rows keep the reference's signature display, but
//!   continuation-style defs (`def f(a,` at line end) are skipped
//!   entirely rather than shown truncated.

use fancy_regex::Regex;

use crate::{ClassRange, FunctionPattern, RuleSet, compile};

/// A brace-delimited body: the open pattern, and the precompiled
/// `(open|close)` alternation the balanced walk uses.
fn braces(open: &str, close: &str) -> (Regex, Regex) {
    let open_re = compile(open);
    let open_close = compile(&format!("({open}|{close})"));
    (open_re, open_close)
}

/// The Rust rules: the `functionParser` shape of the reference's
/// `rust.xml` — a unit parser, no classes.
pub(crate) fn rust_rules() -> RuleSet {
    const ID: &str = "[A-Za-z_][A-Za-z0-9_]*";
    RuleSet {
        comment: compile(r"/\*[\s\S]*?\*/|//[^\n]*"),
        class_range: None,
        unit: Some(FunctionPattern {
            main: compile(&format!(
                r#"(?m)^[ \t]*(?:(?:pub(?:\([^\n)]*\))?|async|const|unsafe)[ \t]+|extern[ \t]+"[^"\n]*"[ \t]+)*fn[ \t]+{ID}"#
            )),
            // The reference's `\K` after `fn\s+` becomes the standard
            // skip-a-word chain: `fn tick` → ` tick` → `tick`.
            name: vec![
                compile(&format!(r"fn[ \t]+{ID}")),
                compile(&format!(r"[ \t]+{ID}")),
                compile(ID),
            ],
            class: Vec::new(),
            reject: &[],
        }),
    }
}

/// The Python rules: the reference's `python.xml`, a mix parser —
/// classes as zones (their block is indentation, not braces), methods
/// inside, and module-level functions outside. Function rows keep the
/// reference's signature display (`refresh(self) -> None`).
pub(crate) fn python_rules() -> RuleSet {
    // The def statement to the end of its line, including the trailing
    // colon and an inline comment; the last name expression then backs
    // the colon and comment off again.
    const DEF_LINE: &str = r"[^\n]+:[ \t]*(?:#[^\n]*)?";
    let def_names = || {
        vec![
            compile(&format!(r"def[ \t]+{DEF_LINE}")),
            compile(&format!(r"[ \t]+{DEF_LINE}")),
            // Greedy to the line end, then backtracked onto one
            // non-space, non-colon, non-comment character: the signature
            // without its trailing colon or comment.
            compile(r"[^\n#]*[^\s:#]"),
        ]
    };
    RuleSet {
        comment: compile(r"(?s)'''.*?'''|#[^\n]*"),
        class_range: Some(ClassRange {
            // The reference's class zone runs from `^class ` to the
            // first unindented line (`.*?(?=\n\S|\Z)`); expressed here
            // as the header line followed by indented or blank lines.
            main: compile(r"(?m)^class[ \t][^\n]*\n(?:[ \t][^\n]*\n|\n)*(?:[ \t][^\n]*)?"),
            braces: false,
            open: compile("x^"),
            open_close: compile("x^"),
            name: vec![
                compile(r"class[ \t]+\w+[ \t]*[(:]"),
                compile(r"\w+[ \t]*[(:]"),
                compile(r"\w+"),
            ],
            function: FunctionPattern {
                main: compile(&format!(r"(?:async[ \t]+)?def[ \t]+{DEF_LINE}")),
                name: def_names(),
                class: Vec::new(),
                reject: &[],
            },
        }),
        unit: Some(FunctionPattern {
            main: compile(&format!(r"(?m)^(?:async[ \t]+)?def[ \t]+{DEF_LINE}")),
            name: def_names(),
            class: Vec::new(),
            reject: &[],
        }),
    }
}

/// The JavaScript rules: the reference's `javascript.js.xml`, a mix
/// parser — `class` bodies as zones with methods inside, and
/// `function`-keyword declarations (including `name =` / `name :`
/// assignments) outside.
pub(crate) fn javascript_rules() -> RuleSet {
    const WORD: &str = r"[A-Za-z_$][\w$]*";
    let (open, open_close) = braces(r"\{", r"\}");
    RuleSet {
        comment: compile(r#"(?s)/\*.*?\*/|//[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#),
        class_range: Some(ClassRange {
            main: compile(&format!(r"\bclass[ \t]+{WORD}[^{{;}}]*\{{")),
            braces: true,
            open,
            open_close,
            name: vec![
                compile(&format!(r"class[ \t]+{WORD}")),
                compile(&format!(r"[ \t]+{WORD}")),
                compile(WORD),
            ],
            function: FunctionPattern {
                main: compile(&format!(
                    r"\b(?:(?:static|async)[ \t]+)?{WORD}[ \t]*\([^()]*\)[ \t]*\{{"
                )),
                name: vec![compile(&format!(r"{WORD}[ \t]*\(")), compile(WORD)],
                class: Vec::new(),
                // The reference excludes control-keyword methods with a
                // negative look-ahead; the engine rejects the narrowed
                // name's first word instead.
                reject: &["if", "while", "for", "switch"],
            },
        }),
        unit: Some(FunctionPattern {
            main: compile(&format!(
                r"(?m)(?:(?:^|[\s;}}])(?:{WORD}\.)*{WORD}[ \t]*[:=][ \t]*)?function([ \t]+{WORD})?[ \t]*\([^()]*\)[ \t]*\{{"
            )),
            name: vec![
                compile(&format!(r"{WORD}[ \t]*[:=]|{WORD}[ \t]*\(")),
                compile(WORD),
            ],
            // The reference's dotted-prefix class expressions keep the
            // `obj` of `obj.method = function` as the entry's class.
            class: vec![
                compile(&format!(r"(?:{WORD}\.)*{WORD}\.")),
                compile(&format!(r"(?:{WORD}\.)*{WORD}")),
            ],
            reject: &[],
        }),
    }
}

/// The TypeScript rules: the reference's `typescript.xml` — the
/// JavaScript unit parser with an optional return type before the
/// body's brace, and no class range (the reference file lists none).
pub(crate) fn typescript_rules() -> RuleSet {
    const WORD: &str = r"[A-Za-z_$][\w$]*";
    RuleSet {
        comment: compile(r#"(?s)/\*.*?\*/|//[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#),
        class_range: None,
        unit: Some(FunctionPattern {
            main: compile(&format!(
                r"(?m)(?:(?:^|[\s;}}])(?:{WORD}\.)*{WORD}[ \t]*[:=][ \t]*)?function([ \t]+{WORD})?[ \t]*\([^()]*\)([ \t]*:[ \t]*[^{{}}()]+)?[ \t]*\{{"
            )),
            name: vec![
                compile(&format!(r"{WORD}[ \t]*[:=]|{WORD}[ \t]*\(")),
                compile(WORD),
            ],
            class: vec![
                compile(&format!(r"(?:{WORD}\.)*{WORD}\.")),
                compile(&format!(r"(?:{WORD}\.)*{WORD}")),
            ],
            reject: &[],
        }),
    }
}

/// The C rules: a practical signature grammar standing in for the
/// reference's Boost-subroutine `c.xml` pattern — storage-class and
/// type keywords, an optional pointer, a declarator whose identifier is
/// not a control keyword, a parameter list without nested parentheses,
/// and the opening brace of the body.
pub(crate) fn c_rules() -> RuleSet {
    RuleSet {
        // The reference's `c.xml` commentExpr includes string literals
        // so a brace inside a string never opens a zone.
        comment: compile(r#"(?s)/\*.*?\*/|//[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#),
        class_range: None,
        unit: Some(FunctionPattern {
            // The `(type-token | star)+` shape requires a separator
            // after every word, which keeps the pattern from splitting a
            // keyword (`whil` + `e`) and matching the tail as the
            // declarator; keyword statements still reach the engine's
            // reject test through their full declarator word.
            main: compile(
                r"(?m)^[ \t]*(?:(?:auto|register|static|extern|typedef|const|volatile|unsigned|signed|long|short|struct|union|enum|inline)[ \t\n]+)*(?:[A-Za-z_]\w*[ \t\n\*]+|\*[ \t\n\*]+)*[A-Za-z_]\w*[ \t]*\([^()]*\)[ \t]*\n?[ \t]*\{",
            ),
            // The reference's C display keeps the parameter list:
            // `add(int a, int b)`, positioned at the identifier.
            name: vec![compile(r"[A-Za-z_]\w*[ \t]*\([^()]*\)")],
            class: Vec::new(),
            reject: &[
                "if", "for", "while", "switch", "return", "else", "do", "sizeof",
            ],
        }),
    }
}

/// The C++ rules: the reference's `cpp.xml` shape — classes and structs
/// as brace-balanced zones with methods inside, and free definitions
/// with optional namespace qualification outside.
pub(crate) fn cpp_rules() -> RuleSet {
    const REJECT: &[&str] = &[
        "if", "for", "while", "switch", "catch", "return", "else", "do", "sizeof",
    ];
    let (open, open_close) = braces(r"\{", r"\}");
    RuleSet {
        comment: compile(r#"(?s)/\*.*?\*/|//[^\n]*|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"#),
        class_range: Some(ClassRange {
            main: compile(
                r"(?m)^[ \t]*(?:template[ \t]*<[^<>\n]*>[ \t]*)?(?:class|struct)[ \t]+[A-Za-z_]\w*(?:::\w+)*(?:[ \t]*<[^<>\n]*>)?(?:[ \t]*final)?[ \t]*(?::[ \t\n]*[^{]*)?[^{;]*\{",
            ),
            braces: true,
            open,
            open_close,
            name: vec![
                compile(r"(?:class|struct)[ \t]+[A-Za-z_]\w*"),
                compile(r"[ \t]+[A-Za-z_]\w*"),
                compile(r"[A-Za-z_]\w*"),
            ],
            function: FunctionPattern {
                // Inside a class: optional access/virtual/template
                // prefixes, an optional class qualifier, a name, a
                // parameter list, the const/noexcept/override/final
                // tail, and the body's opening brace.
                main: compile(
                    r"[ \t]*(?:(?:public|private|protected|virtual|static|inline|explicit|constexpr|const)[ \t]+|template[ \t]*<[^<>]*>[ \t]+)*(?:[A-Za-z_]\w*::)*~?[A-Za-z_]\w*[ \t]*\([^()]*\)[ \t]*(?:const[ \t]*)?(?:noexcept[ \t]*)?(?:override[ \t]*)?(?:final[ \t]*)?[ \t]*\{",
                ),
                name: vec![compile(r"~?[A-Za-z_]\w*[ \t]*\([^()]*\)")],
                class: Vec::new(),
                reject: REJECT,
            },
        }),
        unit: Some(FunctionPattern {
            main: compile(
                r"(?m)^[ \t]*(?:(?:auto|register|static|extern|typedef|constexpr|const|volatile|unsigned|signed|long|short|struct|union|enum|inline|virtual)[ \t\n]+)*(?:[A-Za-z_]\w*(?:::\w+)*[ \t\n\*]+|\*[ \t\n\*]+)*(?:[A-Za-z_]\w*::)*~?[A-Za-z_]\w*[ \t]*\([^()]*\)[ \t]*(?:const[ \t]*)?(?:noexcept[ \t]*)?(?:override[ \t]*)?[ \t\n]*\{",
            ),
            name: vec![compile(r"~?[A-Za-z_]\w*[ \t]*\([^()]*\)")],
            class: Vec::new(),
            reject: REJECT,
        }),
    }
}

/// The TOML rules: the reference's `toml.xml` — every table heading is
/// a row, shown without its brackets.
pub(crate) fn toml_rules() -> RuleSet {
    RuleSet {
        comment: compile(r"#[^\n]*"),
        class_range: None,
        unit: Some(FunctionPattern {
            main: compile(r#"(?m)^[ \t]*\[[\w.\-"\']+\]"#),
            name: vec![compile(r#"\[[\w.\-"\']+\]"#), compile(r#"[\w.\-"\']+"#)],
            class: Vec::new(),
            reject: &[],
        }),
    }
}

/// The compiled rule set for `language`.
pub(crate) fn rules(language: crate::Language) -> &'static RuleSet {
    crate::cached_rules(language)
}
