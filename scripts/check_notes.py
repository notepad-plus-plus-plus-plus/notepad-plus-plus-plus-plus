#!/usr/bin/env python3
"""Verify the notes extraction covers the whole catalogue."""
import json
import re
import sys

sys.path.insert(0, "tools")
from readme_lexer_notes import NOTES

have = {n for names, _, _, _ in NOTES for n in names}
cat = []
for line in open("crates/syntax/tests/metadata/lexerMetadata.txt"):
    if line.startswith("Lexer "):
        cat.append(line.split(" ", 1)[1].strip())
fp = []
for line in open("crates/syntax/tests/metadata/lexerMetadata-firstparty.txt"):
    if line.startswith("Lexer "):
        fp.append(line.split(" ", 1)[1].strip())
print(f"catalogue: {len(cat)}, firstparty: {fp}, notes cover: {len(have)}")
missing = [c for c in cat + fp if c not in have]
extra = [h for h in have if h not in cat and h not in fp]
print("missing:", missing)
print("extra:", extra)
