# Upstream TestLexers corpus

This directory contains the black-box lexer regression corpus from the
reference Lexilla project (`lexilla/test/examples/`), vendored byte-exactly
for use by the `upstream_examples.rs` integration test.

Each language subdirectory holds:

- example documents (many named after historical bug reports, e.g.
  `Bug2245.cxx`, `Issue250RegEx.html`),
- the expected styling output for each document (`<name>.styled`, in
  `{style}text` run format), and fold levels (`<name>.folded`),
- a `SciTE.properties` file describing the lexer, keyword lists, sub-styles,
  options, and per-file overrides (`match`/`if` directives) used by the test.

The corpus is an independent verification source: the expected outputs were
produced by the C++ reference lexers, not by this crate. The Rust port in
this repository must reproduce them byte-for-byte.

`LICENSE-upstream.txt` is the reference project's licence covering these
files.
