# Licensing and provenance — Syntax

## License

Original code in this repository is licensed under your choice of
**MIT** or **Apache-2.0** (the repository's root
[LICENSE-MIT](../../LICENSE-MIT) and
[LICENSE-APACHE](../../LICENSE-APACHE)).

## Third-party material

A small, narrowly-scoped set of files originates from third-party
sources and carries additional obligations. Those obligations apply only
to the listed files, not to the project as a whole.

| Material | Files | Source | License |
| --- | --- | --- | --- |
| Original Rust code | everything except the rows below | written for this project | MIT OR Apache-2.0 |
| Black-box lexer regression corpus (documents + expected outputs) | `crates/syntax/tests/upstream-examples/**` | reference Lexilla `lexilla/test/examples/` | upstream Lexilla license — see `LICENSE-upstream.txt` in that directory |
| Upstream lexer metadata | `crates/syntax/tests/metadata/lexerMetadata.txt` | reference Lexilla `lexilla/test/` data | upstream Lexilla license |
| SCLEX_* identifiers, SCE_* style numbers, property names | `crates/syntax/src/constants.rs` and lexer tables | numeric/string identifiers required for host interoperability | facts, not copyrightable expression |

`LICENSE-upstream.txt` (kept alongside the corpus it covers) preserves
the reference project's licence text and its copyright
notice: *Copyright 1998-2021 by Neil Hodgson*. The corpus is test data
only: it never ships in the built libraries.

## Provenance method

The lexers are a behavioural port: the observable behaviour (styles,
fold levels, keyword handling) of the classic lexer-library interface is
reimplemented in idiomatic Rust, verified byte-for-byte against a
compiled reference through the differential fixtures. The Rust code is
written for this repository; the reference implementation was used as
behavioural specification, not as source to copy. Where the port's tests
needed the reference's own black-box corpus (the
`upstream-examples/` directory), that corpus is vendored with its
upstream licence preserved.

## Decision record

The repository previously had **no license file**. The MIT OR
Apache-2.0 pair was chosen to match the ecosystem's other first-party
repositories. The vendored corpus keeps its upstream obligations
intact.

If a future contribution introduces further third-party material, it
must be recorded in this file at the same time, with file list, origin
and license.
