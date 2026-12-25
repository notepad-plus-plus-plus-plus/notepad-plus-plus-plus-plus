#!/usr/bin/env python3
"""One-shot extraction: pull the curated per-lexer notes out of the
hand-written README table into tools/readme_lexer_notes.py, so the table
region can be regenerated from data + suite artifacts by
tools/gen_readme_table.py from now on (roadmap Phase 8: never
hand-maintained). Run once, then never again — the notes module is the
curated content, the README is generated.

Family rows (lexers sharing one note: `cpp` / `cppnocase`, ...) keep the
names and SCLEX constants as tuples so the generator can restore the
family grouping."""

import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parent.parent
README = ROOT / "README.md"
OUT = ROOT / "tools/readme_lexer_notes.py"

ROW_RE = re.compile(r"^\| ((?:`[^`]+`)(?: / `[^`]+`)*) \(([^)]*)\)([^|]*) \| (.*) \|$")

# README rows written with the rust module name where the catalogue
# language name differs (CreateLexer keys on the catalogue name)
ALIAS = {"dmap": "DMAP", "dmis": "DMIS", "magik": "magiksf"}


def main():
    notes = []
    for line in README.read_text().splitlines():
        m = ROW_RE.match(line)
        if not m:
            continue
        names_part, consts_part, header_tail, note = m.groups()
        names = tuple(
            ALIAS.get(n, n) for n in re.findall(r"`([^`]+)`", names_part))
        # consts_part: `SCLEX_X` or `SCLEX_X` / `SCLEX_Y`; header_tail
        # carries any trailing prose (", also serving ...")
        consts = tuple(re.findall(r"`(SCLEX_[A-Z0-9_]+)`", consts_part))
        extra = (
            re.sub(r"`SCLEX_[A-Z0-9_]+`", "", consts_part).strip(" ,")
            + header_tail.strip(" ,")
        ).strip(" ,")
        assert len(names) == len(consts), (names, consts)
        notes.append((names, consts, extra, note.strip()))
    body = [
        '"""Curated per-lexer notes for the generated README table.',
        "",
        "Extracted from the hand-written README rows (2026-12-25); the",
        "language summaries are curation, everything measured comes from",
        "the suite artifacts by tools/gen_readme_table.py. Keep the prose",
        "here, not in the README. Family rows (shared-source lexers) keep",
        "their names together.",
        '"""',
        "",
        "# (names, SCLEX constants, extra header prose, curated note)",
        "NOTES = [",
    ]
    for names, consts, extra, note in notes:
        body.append(f"    ({names!r}, {consts!r}, {extra!r}, {note!r}),")
    body.append("]")
    OUT.write_text("\n".join(body) + "\n")
    print(f"extracted {len(notes)} note rows "
          f"({sum(len(n[0]) for n in notes)} lexers) -> {OUT}")


if __name__ == "__main__":
    main()
