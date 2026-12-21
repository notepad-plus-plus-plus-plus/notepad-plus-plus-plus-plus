//! Per-language parse fixtures. Every fixture names the behaviour it
//! pins to the reference: comment-zone rejection, class grouping,
//! brace-balanced bodies, and the sub-level name narrowing.

use npp_function_list::{FunctionListResult, Language, parse};

/// Joins fixture lines so the source stays indented like the document
/// it describes; a `\`-continued string literal would strip the very
/// indentation the Python rules read.
fn doc(lines: &[&str]) -> String {
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn names(language: Language, text: &str) -> Vec<(Option<String>, String)> {
    match parse(language, text) {
        FunctionListResult::Entries(entries) => entries
            .into_iter()
            .map(|entry| (entry.class, entry.name))
            .collect(),
        other => panic!("expected entries, got {other:?}"),
    }
}

#[test]
fn rust_lists_functions_and_skips_comments() {
    let text = doc(&[
        "//! Module doc: `fn fake()` in a line doc comment.",
        "/* fn commented_out() {} */",
        "pub fn visible() {",
        "}",
        "",
        "async unsafe fn edits(buffer: &mut [u8]) -> Option<()> {",
        "}",
        "",
        "extern \"C\" fn callback() {}",
        "",
        "// fn in_comment() {}",
        "const fn constant() {}",
        "let closure = |x| x;",
    ]);
    let found = names(Language::Rust, &text);
    assert_eq!(
        found,
        vec![
            (None, "visible".to_owned()),
            (None, "edits".to_owned()),
            (None, "callback".to_owned()),
            (None, "constant".to_owned()),
        ],
        "doc comments, block comments, and closures are not functions"
    );
}

#[test]
fn rust_lists_indented_methods_inside_impl_blocks() {
    let text = doc(&[
        "impl Counter {",
        "    fn tick(&mut self) {",
        "        self.value += 1;",
        "    }",
        "}",
    ]);
    let found = names(Language::Rust, &text);
    assert_eq!(found, vec![(None, "tick".to_owned())]);
}

#[test]
fn python_groups_methods_by_class_and_keeps_module_functions() {
    let text = doc(&[
        "# def commented(): pass",
        "'''",
        "def in_docstring(): pass",
        "'''",
        "def top_level(spam: int) -> None:",
        "    pass",
        "",
        "class Widget:",
        "    def __init__(self):",
        "        self.x = 0",
        "",
        "    async def refresh(self) -> None:",
        "        pass",
        "",
        "def after_class():",
        "    pass",
    ]);
    let found = names(Language::Python, &text);
    assert_eq!(
        found,
        vec![
            (None, "top_level(spam: int) -> None".to_owned()),
            (Some("Widget".to_owned()), "__init__(self)".to_owned()),
            (
                Some("Widget".to_owned()),
                "refresh(self) -> None".to_owned()
            ),
            (None, "after_class()".to_owned()),
        ],
        "classes group their methods and rows keep the reference's signature display"
    );
}

#[test]
fn python_class_zones_end_at_unindented_lines() {
    let text = doc(&[
        "class A:",
        "  def one(self):",
        "      pass",
        "",
        "def two():",
        "    pass",
    ]);
    let found = names(Language::Python, &text);
    assert_eq!(
        found,
        vec![
            (Some("A".to_owned()), "one(self)".to_owned()),
            (None, "two()".to_owned()),
        ],
        "a function after an unindented line is not a class method"
    );
}

#[test]
fn python_class_rules_anchor_at_column_zero_like_the_reference() {
    let text = doc(&[
        "class Outer:",
        "    def first(self):",
        "        pass",
        "",
        "    class Inner:",
        "        def second(self):",
        "            pass",
    ]);
    let found = names(Language::Python, &text);
    assert_eq!(
        found,
        vec![
            (Some("Outer".to_owned()), "first(self)".to_owned()),
            (Some("Outer".to_owned()), "second(self)".to_owned()),
        ],
        "the reference's `^class` anchor matches column-zero classes only, so the indented Inner class is a method-less member zone and its methods list under Outer, exactly like the reference"
    );
}

#[test]
fn javascript_groups_methods_and_lists_assigned_functions() {
    let text = doc(&[
        "/* function commented() {} */",
        "function declared() {",
        "}",
        "",
        "const handler = function(ev) {",
        "};",
        "",
        "utils.format = function(value) {",
        "};",
        "",
        "class Greeter {",
        "    constructor(name) {",
        "    }",
        "",
        "    greet(prefix) {",
        "        if (prefix) {",
        "            return prefix;",
        "        }",
        "    }",
        "}",
    ]);
    let found = names(Language::JavaScript, &text);
    assert_eq!(
        found,
        vec![
            (None, "declared".to_owned()),
            (None, "handler".to_owned()),
            (Some("utils".to_owned()), "format".to_owned()),
            (Some("Greeter".to_owned()), "constructor".to_owned()),
            (Some("Greeter".to_owned()), "greet".to_owned()),
        ],
        "assigned functions keep their object prefix as the class"
    );
}

#[test]
fn typescript_lists_functions_with_return_types() {
    let text = doc(&[
        "function parse(input: string): number {",
        "    return 0;",
        "}",
        "",
        "const compute = function(a: number, b: number): number {",
        "    return a + b;",
        "};",
    ]);
    let found = names(Language::TypeScript, &text);
    assert_eq!(
        found,
        vec![(None, "parse".to_owned()), (None, "compute".to_owned())]
    );
}

#[test]
fn c_lists_functions_and_ignores_control_and_strings() {
    let text = doc(&[
        "/* int commented(void) { } */",
        "#include <stdio.h>",
        "",
        "static int add(int a, int b)",
        "{",
        "    return a + b;",
        "}",
        "",
        "int",
        "main(void)",
        "{",
        "    if (add(1, 2)) {",
        "        return 0;",
        "    }",
        "    while (0) {",
        "    }",
        "    char *s = \"int fake() {\";",
        "    return 0;",
        "}",
    ]);
    let found = names(Language::C, &text);
    assert_eq!(
        found,
        vec![
            (None, "add(int a, int b)".to_owned()),
            (None, "main(void)".to_owned()),
        ],
        "control flow, preprocessor lines, and string contents are not functions"
    );
}

#[test]
fn cpp_groups_methods_including_inline_bodies_and_qualifies_definitions() {
    let text = doc(&[
        "// void commented() {}",
        "class Counter {",
        "public:",
        "    Counter(int start);",
        "",
        "    int value() const { return value_; }",
        "",
        "    ~Counter();",
        "",
        "    void reset() { value_ = 0; }",
        "};",
        "",
        "int Counter::capacity(int x) {",
        "    return x;",
        "}",
        "",
        "namespace ns {",
        "int helper(int x) {",
        "    return x;",
        "}",
        "}",
    ]);
    let found = names(Language::Cpp, &text);
    assert_eq!(
        found,
        vec![
            (Some("Counter".to_owned()), "value()".to_owned()),
            (Some("Counter".to_owned()), "reset()".to_owned()),
            (None, "capacity(int x)".to_owned()),
            (None, "helper(int x)".to_owned()),
        ],
        "only bodied methods are listed inside classes; declarations without bodies are not, and out-of-line definitions are top-level"
    );
}

#[test]
fn cpp_class_bodies_close_on_braces_not_strings() {
    let text = doc(&[
        "struct Config {",
        "    const char *name = \"}\";",
        "    int order() { return 0; }",
        "};",
        "",
        "void after(void) {",
        "}",
    ]);
    let found = names(Language::Cpp, &text);
    assert_eq!(
        found,
        vec![
            (Some("Config".to_owned()), "order()".to_owned()),
            (None, "after(void)".to_owned()),
        ],
        "a brace inside a string literal neither closes the class zone nor hides the method after it"
    );
}

#[test]
fn toml_lists_table_headings_without_brackets() {
    let text = doc(&[
        "# [commented.table]",
        "[package]",
        "name = \"demo\"",
        "",
        "[dependencies]",
        "regex = \"1\"",
        "",
        "[package.metadata.docs]",
        "all-features = true",
    ]);
    let found = names(Language::Toml, &text);
    assert_eq!(
        found,
        vec![
            (None, "package".to_owned()),
            (None, "dependencies".to_owned()),
            (None, "package.metadata.docs".to_owned()),
        ]
    );
}

#[test]
fn positions_are_byte_offsets_of_the_names() {
    let text = doc(&["pub fn alpha() {}", "pub fn beta() {}"]);
    let FunctionListResult::Entries(entries) = parse(Language::Rust, &text) else {
        panic!("expected entries");
    };
    for entry in &entries {
        let slice = text.get(entry.position..entry.position + entry.name.len());
        assert_eq!(
            slice,
            Some(entry.name.as_str()),
            "the stored position points at {}'s identifier",
            entry.name
        );
    }
    assert_eq!(entries[0].name, "alpha");
    assert_eq!(entries[1].name, "beta");
}

#[test]
fn entries_come_out_in_document_order() {
    let text = doc(&[
        "def late(): pass",
        "",
        "class C:",
        "    def early(self): pass",
    ]);
    let found = names(Language::Python, &text);
    assert_eq!(
        found,
        vec![
            (None, "late()".to_owned()),
            (Some("C".to_owned()), "early(self)".to_owned()),
        ]
    );
}

#[test]
fn oversized_documents_report_too_large() {
    let huge = "fn a() {}\n".repeat(1024 * 1024); // 9 MiB
    assert_eq!(
        parse(Language::Rust, &huge),
        FunctionListResult::TooLarge,
        "the cap keeps a huge document from blocking the panel"
    );
}

#[test]
fn empty_documents_parse_to_empty_entries() {
    assert_eq!(
        parse(Language::Rust, ""),
        FunctionListResult::Entries(Vec::new())
    );
    assert_eq!(
        parse(Language::Python, "# nothing here\n"),
        FunctionListResult::Entries(Vec::new())
    );
}
