#!/usr/bin/env python3
"""Generate the plugin bridge ABI constant module from reference headers.

The bridge crate needs the Notepad++ plugin interface message numbers,
notification codes, enums, and docking constants as compile-time facts.
This script reads the behavioural reference headers bundled outside the
repository (paths given on the command line), resolves their limited
C preprocessor expression grammar (`#define NAME (SYM + N)`,
`#define NAME (A | B)`, `#define NAME (SYM << N)`, plain integers, and
C enums with optional explicit or positional values), and emits an
original Rust source module. Interface ordinals and field values are
unprotectable interface facts; all emitted code is original.

Usage:
    python3 tools/gen_constants.py \
        --npp-msgs  <path>/PowerEditor/src/MISC/PluginsManager/Notepad_plus_msgs.h \
        --resource  <path>/PowerEditor/src/resource.h \
        --docking   <path>/PowerEditor/src/WinControls/DockingWnd/Docking.h \
        --dockres   <path>/PowerEditor/src/WinControls/DockingWnd/dockingResource.h \
        --npp-const <path>/PowerEditor/src/MISC/Common/NppConstants.h \
        --scintilla <path>/include/Scintilla.h \
        --out crates/plugin-bridge/src/abi/consts.rs

Run from the repository root. The output is committed; re-run and diff
when the reference snapshot moves.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

# The reference headers reference Win32 basics that are not in their own
# files. WM_USER is the only such symbol the generator needs to resolve.
PREDEFINED = {"WM_USER": 0x0400}


def strip_comments(text: str) -> str:
    """Remove // and /* */ comments and line continuations."""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    text = re.sub(r"//[^\n]*", "", text)
    # Join continuation lines so multi-line defines/enums parse as one.
    text = text.replace("\\\n", " ")
    return text


DEFINE_RE = re.compile(
    r"^\s*#define\s+([A-Za-z_][A-Za-z0-9_]*)\s+(.+?)\s*$", re.M
)
ENUM_RE = re.compile(
    r"enum\s+(?:class\s+)?([A-Za-z_][A-Za-z0-9_]*)?(?:\s*:\s*[A-Za-z_][A-Za-z0-9_:]*)?\s*\{([^}]*)\}"
)


def eval_expr(expr: str, symbols: dict[str, int]) -> int:
    """Evaluate the reference headers' limited expression grammar."""
    # Normalize: allow 0x/0b/decimal literals, identifiers, + | << and parens.
    tokens = expr.strip()
    if not tokens:
        raise ValueError("empty expression")
    # Replace identifiers with their values, then integer-only arithmetic.
    # Boundaries exclude hex-literal tails (`0x00` must stay one token).
    word = r"(?<![0-9A-Za-z_])([A-Za-z_][A-Za-z0-9_]*)(?![0-9A-Za-z_])"
    word_re = re.compile(word)

    def sub_symbol(m: re.Match) -> str:
        name = m.group(1)
        if name in symbols:
            return str(symbols[name])
        raise ValueError(f"unknown symbol {name!r} in {tokens!r}")

    tokens = word_re.sub(sub_symbol, tokens)
    if word_re.search(tokens):
        raise ValueError(f"unresolved identifier in {tokens!r}")
    # C octal literals (e.g. `02`) need a 0o prefix for Python eval.
    tokens = re.sub(r"(?<![0-9a-fA-FxX])0([0-7]+)(?![0-9a-fA-FxX])", r"0o\1", tokens)
    # Whitelist the arithmetic characters the reference grammar uses so
    # nothing else in a macro body can reach eval.
    if not re.fullmatch(r"[0-9a-fA-FoXx+\-|&<>()~\s]*", tokens):
        raise ValueError(f"unsupported expression {tokens!r}")
    value = eval(tokens, {"__builtins__": {}}, {})  # noqa: S307
    if not isinstance(value, int):
        raise ValueError(f"non-integer result for {tokens!r}")
    return value


def parse_defines(text: str) -> dict[str, str]:
    return {m.group(1): m.group(2) for m in DEFINE_RE.finditer(text)}


def parse_enums(text: str) -> dict[str, list[str]]:
    """Return enum name -> list of `NAME` or `NAME = value` entries."""
    out: dict[str, list[str]] = {}
    for m in ENUM_RE.finditer(text):
        body = m.group(2)
        entries = [e.strip() for e in body.split(",")]
        entries = [e for e in entries if e and not e.startswith("//")]
        if not entries:
            continue
        name = m.group(1) or f"ANON{len(out)}"
        out[name] = entries
    return out


def resolve_defines(defines: dict[str, str]) -> dict[str, int]:
    """Resolve #define chains to integers, iteration-order independent."""
    resolved: dict[str, int] = dict(PREDEFINED)
    pending = dict(defines)
    while pending:
        progressed = False
        for name, expr in list(pending.items()):
            # Skip function-like macros and non-integer guards.
            if "(" in expr.split()[0] and not expr.startswith("("):
                del pending[name]
                continue
            try:
                resolved[name] = eval_expr(expr, resolved)
            except ValueError:
                continue
            del pending[name]
            progressed = True
        if not progressed:
            # Remaining defines reference macros we do not model; skip them.
            break
    return resolved


def resolve_enum(entries: list[str]) -> dict[str, int]:
    """Resolve enum entries with positional or explicit values."""
    out: dict[str, int] = {}
    next_val = 0
    for entry in entries:
        if "=" in entry:
            name, value = entry.split("=", 1)
            name = name.strip()
            val = eval_expr(value.strip(), {**out, **PREDEFINED})
            out[name] = val
            next_val = val + 1
        else:
            name = entry.strip()
            out[name] = next_val
            next_val += 1
    return out


def collect(path: Path) -> tuple[dict[str, int], dict[str, dict[str, int]]]:
    text = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    defines = resolve_defines(parse_defines(text))
    enums = {name: resolve_enum(entries) for name, entries in parse_enums(text).items()}
    return defines, enums


HEADER = """\
//! Generated ABI constants for the Notepad++ plugin bridge.
//!
//! DO NOT EDIT BY HAND. Regenerate with `tools/gen_constants.py`
//! (see that script for the provenance note). The values are interface
//! facts read from the behavioural reference headers: Notepad++ 8.9.9.1
//! snapshot `Notepad_plus_msgs.h`, `resource.h`, `Docking.h`,
//! `dockingResource.h`, `NppConstants.h`, and Scintilla 5.7.0
//! `Scintilla.h`. Names and numbers are unprotectable interface
//! requirements; the emitted Rust is original.
"""


def fmt_const(name: str, value: int, kind: str, doc: str) -> str:
    if kind == "u32":
        if value < 0:
            return f"/// {doc}\npub const {name}: u32 = {value} as u32; // {value} (i32)\n"
        return f"/// {doc}\npub const {name}: u32 = {value:#010x};\n"
    if kind == "i32":
        return f"/// {doc}\npub const {name}: i32 = {value};\n"
    raise ValueError(kind)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--npp-msgs", required=True, type=Path)
    ap.add_argument("--resource", required=True, type=Path)
    ap.add_argument("--docking", required=True, type=Path)
    ap.add_argument("--dockres", required=True, type=Path)
    ap.add_argument("--npp-const", required=True, type=Path)
    ap.add_argument("--scintilla", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args()

    npp_def, npp_enums = collect(args.npp_msgs)
    res_def, _ = collect(args.resource)
    dock_def, _ = collect(args.docking)
    dockres_def, _ = collect(args.dockres)
    nppconst_def, nppconst_enums = collect(args.npp_const)
    sci_def, _ = collect(args.scintilla)

    all_def = {}
    for d in (npp_def, res_def, dock_def, dockres_def, nppconst_def, sci_def):
        all_def.update(d)

    lines: list[str] = [HEADER]
    emitted: set[str] = set()

    def section(title: str) -> None:
        lines.append(f"// {title}\n")

    def emit_selected(defs: dict[str, int], prefix: str, doc: str) -> list[str]:
        out = []
        for name in sorted(k for k in defs if k.startswith(prefix)):
            if name in emitted:
                # Base constants (NPPN_FIRST, DMM_MSG, DMN_FIRST, ...) are
                # emitted once in their own section; prefix scans skip them.
                continue
            emitted.add(name)
            out.append(fmt_const(name, defs[name], "u32", doc))
        return out

    def emit_base(defs: dict[str, int], name: str, doc: str) -> None:
        if name in defs and name not in emitted:
            emitted.add(name)
            lines.append(fmt_const(name, defs[name], "u32", doc))

    # ---- Bases and ranges -------------------------------------------------
    section("Message-number bases and command-ID ranges")
    for name in ("NPPMSG", "RUNCOMMAND_USER", "NPPN_FIRST", "DMM_MSG", "DMN_FIRST"):
        emit_base(all_def, name, f"{name} base value")
    for name in (
        "ID_PLUGINS_CMD",
        "ID_PLUGINS_CMD_LIMIT",
        "ID_PLUGINS_CMD_DYNAMIC",
        "ID_PLUGINS_CMD_DYNAMIC_LIMIT",
        "MARKER_PLUGINS",
        "MARKER_PLUGINS_LIMIT",
        "INDICATOR_PLUGINS",
        "INDICATOR_PLUGINS_LIMIT",
    ):
        emit_base(res_def, name, f"{name} range bound")

    # ---- NPPM application messages ---------------------------------------
    section("NPPM_* application messages (plugin -> host)")
    for c in emit_selected(npp_def, "NPPM_", "NPPM message number"):
        lines.append(c)

    # ---- NPPN notifications ----------------------------------------------
    section("NPPN_* application notifications (host -> plugin)")
    for c in emit_selected(npp_def, "NPPN_", "NPPN notification code"):
        lines.append(c)

    # ---- Docking ----------------------------------------------------------
    section("Docking: containers, flags, DMM_ and DMN_ codes")
    for prefix, doc in (
        ("CONT_", "dock container id"),
        ("DWS_", "docked-widget style flag"),
        ("DOCKCONT", "dock container count"),
    ):
        for c in emit_selected({**dock_def, **dockres_def}, prefix, doc):
            lines.append(c)
    for c in emit_selected({**dockres_def, **dock_def}, "DMM_", "DMM docking message"):
        lines.append(c)
    for c in emit_selected({**dockres_def, **dock_def}, "DMN_", "DMN docking notification"):
        lines.append(c)

    # ---- Enums ------------------------------------------------------------
    def emit_enum(source: dict[str, dict[str, int]], enum_name: str, mod: str, doc: str) -> None:
        if enum_name not in source:
            return
        lines.append(f"// {doc}\n")
        lines.append("/// Reference entry names are preserved verbatim, so the\n")
        lines.append("/// `non_upper_case_globals` allowance is name fidelity, not style.\n")
        lines.append("#[allow(non_upper_case_globals)]\n")
        lines.append(f"pub mod {mod} {{\n")
        for name, v in source[enum_name].items():
            lines.append(f"    /// {enum_name} {name}\n    pub const {name}: u32 = {v:#010x};\n")
        lines.append("}\n\n")

    emit_enum(npp_enums, "LangType", "lang_type", "LangType (document language ids)")
    emit_enum(npp_enums, "winVer", "win_ver", "winVer (Windows version ids)")
    emit_enum(npp_enums, "Platform", "platform", "Platform (process architecture ids)")
    emit_enum(nppconst_enums, "UniMode", "uni_mode", "UniMode (buffer encodings)")
    emit_enum(nppconst_enums, "EolType", "eol_type", "EolType (buffer line-ending formats)")

    # ---- Scintilla notification ABI --------------------------------------
    section("SC_MOD_* modification flags and SC_UPDATE_* bits")
    for c in emit_selected(sci_def, "SC_MOD_", "SC_MOD_ modification flag"):
        lines.append(c)
    for name in ("SC_PERFORMED_USER", "SC_PERFORMED_UNDO", "SC_PERFORMED_REDO"):
        if name in sci_def:
            lines.append(fmt_const(name, sci_def[name], "u32", name))
    for c in emit_selected(sci_def, "SC_UPDATE_", "SC_UPDATE_ bit"):
        lines.append(c)
    for name in ("SC_MODEVENTMASKALL",):
        if name in sci_def:
            lines.append(fmt_const(name, sci_def[name], "u32", name))
    section("SCN_* editor notification codes and SCEN_* focus codes")
    for c in emit_selected(sci_def, "SCN_", "SCN notification code"):
        lines.append(c)
    for name in ("SCEN_CHANGE", "SCEN_SETFOCUS", "SCEN_KILLFOCUS"):
        if name in sci_def:
            lines.append(fmt_const(name, sci_def[name], "u32", name))
    section("SCMOD_* keyboard modifiers for SCN_KEY/SCN_DOUBLECLICK")
    for c in emit_selected(sci_def, "SCMOD_", "SCMOD_ modifier flag"):
        lines.append(c)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text("".join(lines), encoding="utf-8")
    count = sum(l.count("pub const ") for l in lines)
    print(f"wrote {count} constants to {args.out}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
