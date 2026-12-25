#!/usr/bin/env python3
"""Regenerate docs/styles.md — the per-lexer style catalogue, generated
from the lexer metadata suite outputs (crates/syntax/tests/metadata/
lexerMetadata.txt and lexerMetadata-firstparty.txt, themselves byte-compared
against the engine in tests/metadata.rs — the shipped LexicalClass arrays,
word-list descriptions and property surfaces).

The result is the same idea as the reference's LexicalStyles.iface, but
generated, tagged and per-lexer. CI regenerates the file and fails the
build on any drift, so the committed table can never diverge from the
code that ships.

Usage: python3 tools/gen_styles_md.py [--check]
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
META = ROOT / "crates/syntax/tests/metadata/lexerMetadata.txt"
META_FP = ROOT / "crates/syntax/tests/metadata/lexerMetadata-firstparty.txt"
CATALOGUE_TOOL = ROOT / "tools/regen_catalogue.py"
OUT = ROOT / "docs/styles.md"

STYLE_RE = re.compile(r"^\s+(\d+) (\S+) \[(.*?)\] (.*)$")
SECTION_RE = re.compile(r"^\s+(Word Lists|Properties|Styles):$")
PROP_RE = re.compile(r"^\s+(string|bool|int)\s+(\S+)\s*$")
PROP_CONT_RE = re.compile(r"^\s{10,}(.*)$")


def sclex_constants():
    """(name, SCLEX constant) from the canonical ported-lexer table."""
    text = CATALOGUE_TOOL.read_text()
    return dict(re.findall(r'\("([^"]+)", "(SCLEX_[A-Z0-9_]+)",', text))


def parse_lexers(path):
    """Parse a lexerMetadata dump into {name: {styles, word_lists, props}}."""
    lexers = {}
    current = None
    section = None
    for raw in path.read_text().splitlines():
        if raw.startswith("Lexer "):
            current = raw.split(" ", 1)[1]
            lexers[current] = {"styles": [], "word_lists": [], "props": []}
            section = None
            continue
        if current is None:
            continue
        if (m := SECTION_RE.match(raw)):
            section = m.group(1).lower().replace(" ", "_")
        elif section == "styles" and (m := STYLE_RE.match(raw)):
            lexers[current]["styles"].append(m.groups())
        elif section == "word_lists" and raw.strip() \
                and not PROP_CONT_RE.match(raw):
            lexers[current]["word_lists"].append(raw.strip())
        elif section == "properties" and (m := PROP_RE.match(raw)):
            lexers[current]["props"].append([m.group(2), m.group(1), ""])
        elif section == "properties" and (m := PROP_CONT_RE.match(raw)) \
                and lexers[current]["props"]:
            # multi-line description continuation, deeper-indented
            lexers[current]["props"][-1][2] = (
                lexers[current]["props"][-1][2] + " " + m.group(1)).strip()
    return lexers


def render(lexers, consts, firstparty):
    lines = [
        "# Per-lexer style catalogue",
        "",
        "Generated from the shipped `LexicalClass` arrays, word-list",
        "descriptions and property surfaces — the byte-compared metadata",
        "suite outputs (`crates/syntax/tests/metadata/lexerMetadata*.txt`,",
        "verified against the engine in `tests/metadata.rs`). The same",
        "idea as the reference's `LexicalStyles.iface`, but generated,",
        "tagged and per-lexer. **Never edit by hand**: regenerate with",
        "`python3 tools/gen_styles_md.py` (CI fails on any drift).",
        "",
        "Style tags follow the reference's convention (`default`,",
        "`comment ...`, `literal ...`, `keyword`, `operator`, ...); the",
        "tag set is exactly what the shipped module declares. The",
        "first-party `extended`-feature lexers (beyond the frozen",
        "reference catalogue) are marked. All style numbers are the",
        "`SCE_*` values a host uses for display mapping. Style-name",
        "arrays ship for the modules that declare them upstream (the",
        "same subset the reference's own `LexicalStyles.iface` covers);",
        "lexers without one are listed with their word lists and",
        "properties and an explicit note.",
        "",
    ]
    # summary table
    lines += [
        "| Lexer | SCLEX | Styles | Word lists | Properties | Class |",
        "| --- | --- | --- | --- | --- | --- |",
    ]
    for name in lexers:
        d = lexers[name]
        lines.append(
            f"| `{name}` | `{consts.get(name, '')}` "
            f"| {len(d['styles'])} | {len(d['word_lists'])} "
            f"| {len(d['props'])} "
            f"| {'first-party (`extended`)' if name in firstparty else 'reference port'} |"
        )
    lines.append("")
    for name, d in lexers.items():
        if not (d["styles"] or d["word_lists"] or d["props"]):
            continue
        lines += [f"## `{name}`" + (
            " *(first-party, `extended` feature)*" if name in firstparty else ""
        ), ""]
        if not d["styles"]:
            lines += [
                "No style-name array ships for this lexer (the reference's",
                "module declares none either — hosts map its `SCE_*` numbers",
                "per the upstream headers).", ""]
        if d["props"]:
            lines += ["**Properties**", ""]
            for pname, kind, desc in d["props"]:
                desc = f" — {desc}" if desc else ""
                lines.append(f"- `{pname}` ({kind}){desc}")
            lines.append("")
        if d["word_lists"]:
            lines += ["**Word lists** (slot order)", ""]
            for slot, wl in enumerate(d["word_lists"]):
                lines.append(f"{slot}. {wl}")
            lines.append("")
        if d["styles"]:
            lines += [
                "| Style | Constant | Tags | Description |",
                "| --- | --- | --- | --- |",
            ]
            for num, const, tags, desc in d["styles"]:
                lines.append(
                    f"| {num} | `{const}` | {tags} | {desc} |")
            lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def main():
    consts = sclex_constants()
    consts["dockerfile"] = "SCLEX_DOCKERFILE"
    consts["hcl"] = "SCLEX_HCL"
    # first-party reference-port exceptions: bib is first-party but sits in
    # the frozen catalogue; the extended-feature lexers sit in the
    # firstparty dump. Mark as first-party only the extended ones.
    extended = {"dockerfile", "hcl"}
    lexers = parse_lexers(META)
    lexers.update(parse_lexers(META_FP))
    text = render(lexers, consts, extended)
    if "--check" in sys.argv:
        if OUT.read_text() != text:
            sys.exit("docs/styles.md is stale: regenerate with "
                     "tools/gen_styles_md.py")
        print("docs/styles.md up to date")
        return
    OUT.write_text(text)
    print(f"docs/styles.md written: {len(lexers)} lexers, "
          f"{sum(len(d['styles']) for d in lexers.values())} styles")


if __name__ == "__main__":
    main()
