# Editing engine — developer notes

The editing engine (`notepadrust-edit`, this crate) is a member of the
NotepadRust workspace. Building, testing, formatting, and linting it is
covered by the repository's root [BUILD.md](../../BUILD.md) — run the
usual workspace commands from the repository root:

```sh
cargo test -p notepadrust-edit
cargo clippy -p notepadrust-edit --all-targets -- -D warnings
```

The dependency set is intentionally small (`fancy-regex`, `thiserror`);
do not add dependencies without a concrete requirement recorded in
`AGENTS.md`.

Two engine-specific workflows live here.

## Case-conversion tables

The case-conversion data in `src/casetables.rs` is generated from
the Unicode Character Database, not maintained by hand. To re-verify the
checked-in tables against a UCD text-file directory (download one release from
<https://www.unicode.org/Public/>, e.g. `17.0.0/ucd`, containing
`UnicodeData.txt`, `SpecialCasing.txt`, and `CaseFolding.txt`):

```sh
python3 scripts/extract_case_tables.py --verify src/casetables.rs --ucd-dir <ucd-dir>
```

Without `--ucd-dir` the script uses the host Python's `unicodedata` (the UCD
version the host Python ships). Regenerate the file with `--write` after
adopting a newer Unicode release, then run the full test suite.

## Benchmarks

`benches/` holds a dependency-free benchmark harness for the
large-document search paths (10 MiB mixed ASCII/Unicode corpus by default).
Run it after performance-sensitive changes and record before/after numbers
in the pull request:

```sh
cargo bench -p notepadrust-edit
```

`BENCH_MB=<n>` overrides the corpus size (useful for quick comparisons). The
harness skips itself in debug builds, so `cargo test --all-targets` is never
slowed down by it. Timing numbers are informational; the harness never
fails a build.
