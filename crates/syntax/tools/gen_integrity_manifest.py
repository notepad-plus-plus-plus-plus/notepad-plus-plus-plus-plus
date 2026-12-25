#!/usr/bin/env python3
"""Regenerate the byte-exactness canary manifest (SHA256SUMS).

Hashes every fixture, upstream-corpus, and golden file under
crates/syntax/tests/ that byte-exact testing depends on, so that
`tests/integrity.rs` can prove the checked-out bytes match the committed
bytes (gitattributes guards against line-ending conversion; this manifest
proves it, catching checkout misconfiguration, editor damage, and
accidental regeneration drift).

Usage: python3 tools/gen_integrity_manifest.py
"""
import hashlib
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TESTS = ROOT / "crates" / "syntax" / "tests"
SUMS = TESTS / "SHA256SUMS"

# Directories whose contents are byte-exact test data. The first-party
# corpus (`bib` and any future no-oracle lexers) follows the same
# discipline; its documentation files are excluded (they are not test
# bytes).
COVERAGE = [
    "fixtures",
    "upstream-examples",
    "metadata",
    "firstparty-examples",
]

# Documentation living inside the corpora is not byte-exact test data.
EXCLUDE_SUFFIXES = [".md"]

# Single files that are byte-exact goldens.
SINGLE_FILES = [
    "property_names.txt",
]


def main() -> int:
    lines = []
    for rel in COVERAGE:
        base = TESTS / rel
        for path in sorted(base.rglob("*")):
            if path.is_file() and path.suffix not in EXCLUDE_SUFFIXES:
                digest = hashlib.sha256(path.read_bytes()).hexdigest()
                lines.append(f"{digest}  {path.relative_to(TESTS).as_posix()}")
    for rel in SINGLE_FILES:
        path = TESTS / rel
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        lines.append(f"{digest}  {rel}")

    lines.sort(key=lambda line: line.split("  ", 1)[1])
    SUMS.write_text("\n".join(lines) + "\n")
    print(f"hashed {len(lines)} files into {SUMS}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
