#!/usr/bin/env python3
"""Regenerate the catalogue registration, the catalogue test, and the ABI
catalogue test from the canonical ported-lexer table, keeping the exact
upstream registration order.

The table below is the full reference catalogue (139 modules) extracted from
the Lexilla 5.6.0 reference `src/Lexilla.cxx` `AddLexerModules` order and the
per-lexer module definitions; it is embedded so the tool is self-contained.
A row's module/descriptor is what OUR port exposes; a lexer not yet ported
raises here, so the table doubles as a porting checklist.

Usage: python3 tools/regen_catalogue.py
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# (upstream name, SCLEX id, rust module, rust descriptor)
TABLE = [
    ("a68k", "SCLEX_A68K", "a68k", "LM_A68K"),  # lmA68k in LexA68k.cxx
    ("abaqus", "SCLEX_ABAQUS", "abaqus", "LM_ABAQUS"),  # lmAbaqus in LexAbaqus.cxx
    ("ada", "SCLEX_ADA", "ada", "LM_ADA"),  # lmAda in LexAda.cxx
    ("apdl", "SCLEX_APDL", "apdl", "LM_APDL"),  # lmAPDL in LexAPDL.cxx
    ("as", "SCLEX_AS", "asm", "LM_AS"),  # lmAs in LexAsm.cxx
    ("asciidoc", "SCLEX_ASCIIDOC", "asciidoc", "LM_ASCIIDOC"),  # lmAsciidoc in LexAsciidoc.cxx
    ("asm", "SCLEX_ASM", "asm", "LM_ASM"),  # lmAsm in LexAsm.cxx
    ("asn1", "SCLEX_ASN1", "asn1", "LM_ASN1"),  # lmAsn1 in LexAsn1.cxx
    ("asy", "SCLEX_ASYMPTOTE", "asy", "LM_ASY"),  # lmASY in LexASY.cxx
    ("au3", "SCLEX_AU3", "au3", "LM_AU3"),  # lmAU3 in LexAU3.cxx
    ("ave", "SCLEX_AVE", "ave", "LM_AVE"),  # lmAVE in LexAVE.cxx
    ("avs", "SCLEX_AVS", "avs", "LM_AVS"),  # lmAVS in LexAVS.cxx
    ("baan", "SCLEX_BAAN", "baan", "LM_BAAN"),  # lmBaan in LexBaan.cxx
    ("bash", "SCLEX_BASH", "bash", "LM_BASH"),  # lmBash in LexBash.cxx
    ("batch", "SCLEX_BATCH", "batch", "LM_BATCH"),  # lmBatch in LexBatch.cxx
    ("bib", "SCLEX_BIBTEX", "bibtex", "LM_BIBTEX"),  # lmBibTeX in LexBibTeX.cxx
    ("blitzbasic", "SCLEX_BLITZBASIC", "basic", "LM_BLITZBASIC"),  # lmBlitzBasic in LexBasic.cxx
    ("bullant", "SCLEX_BULLANT", "bullant", "LM_BULLANT"),  # lmBullant in LexBullant.cxx
    ("caml", "SCLEX_CAML", "caml", "LM_CAML"),  # lmCaml in LexCaml.cxx
    ("cil", "SCLEX_CIL", "cil", "LM_CIL"),  # lmCIL in LexCIL.cxx
    ("clarion", "SCLEX_CLW", "clw", "LM_CLW"),  # lmClw in LexCLW.cxx
    ("clarionnocase", "SCLEX_CLWNOCASE", "clw", "LM_CLW_NOCASE"),  # lmClwNoCase in LexCLW.cxx
    ("cmake", "SCLEX_CMAKE", "cmake", "LM_CMAKE"),  # lmCmake in LexCmake.cxx
    ("COBOL", "SCLEX_COBOL", "cobol", "LM_COBOL"),  # lmCOBOL in LexCOBOL.cxx
    ("coffeescript", "SCLEX_COFFEESCRIPT", "coffeescript", "LM_COFFEESCRIPT"),  # lmCoffeeScript in LexCoffeeScript.cxx
    ("conf", "SCLEX_CONF", "conf", "LM_CONF"),  # lmConf in LexConf.cxx
    ("cpp", "SCLEX_CPP", "cpp", "LM_CPP"),  # lmCPP in LexCPP.cxx
    ("cppnocase", "SCLEX_CPPNOCASE", "cpp", "LM_CPP_NOCASE"),  # lmCPPNoCase in LexCPP.cxx
    ("csound", "SCLEX_CSOUND", "csound", "LM_CSOUND"),  # lmCsound in LexCsound.cxx
    ("css", "SCLEX_CSS", "css", "LM_CSS"),  # lmCss in LexCSS.cxx
    ("d", "SCLEX_D", "d", "LM_D"),  # lmD in LexD.cxx
    ("dart", "SCLEX_DART", "dart", "LM_DART"),  # lmDart in LexDart.cxx
    ("dataflex", "SCLEX_DATAFLEX", "dataflex", "LM_DATAFLEX"),  # lmDataflex in LexDataflex.cxx
    ("diff", "SCLEX_DIFF", "diff", "LM_DIFF"),  # lmDiff in LexDiff.cxx
    ("DMAP", "SCLEX_DMAP", "dmap", "LM_DMAP"),  # lmDMAP in LexDMAP.cxx
    ("DMIS", "SCLEX_DMIS", "dmis", "LM_DMIS"),  # lmDMIS in LexDMIS.cxx
    ("ecl", "SCLEX_ECL", "ecl", "LM_ECL"),  # lmECL in LexECL.cxx
    ("edifact", "SCLEX_EDIFACT", "edifact", "LM_EDIFACT"),  # lmEDIFACT in LexEDIFACT.cxx
    ("eiffel", "SCLEX_EIFFEL", "eiffel", "LM_EIFFEL"),  # lmEiffel in LexEiffel.cxx
    ("eiffelkw", "SCLEX_EIFFELKW", "eiffel", "LM_EIFFELKW"),  # lmEiffelkw in LexEiffel.cxx
    ("erlang", "SCLEX_ERLANG", "erlang", "LM_ERLANG"),  # lmErlang in LexErlang.cxx
    ("errorlist", "SCLEX_ERRORLIST", "errorlist", "LM_ERRORLIST"),  # lmErrorList in LexErrorList.cxx
    ("escript", "SCLEX_ESCRIPT", "escript", "LM_ESCRIPT"),  # lmESCRIPT in LexEScript.cxx
    ("escseq", "SCLEX_ESCSEQ", "escseq", "LM_ESCSEQ"),  # lmEscSeq in LexEscSeq.cxx
    ("f77", "SCLEX_F77", "fortran", "LM_F77"),  # lmF77 in LexFortran.cxx
    ("flagship", "SCLEX_FLAGSHIP", "flagship", "LM_FLAGSHIP"),  # lmFlagShip in LexFlagship.cxx
    ("forth", "SCLEX_FORTH", "forth", "LM_FORTH"),  # lmForth in LexForth.cxx
    ("fortran", "SCLEX_FORTRAN", "fortran", "LM_FORTRAN"),  # lmFortran in LexFortran.cxx
    ("freebasic", "SCLEX_FREEBASIC", "basic", "LM_FREEBASIC"),  # lmFreeBasic in LexBasic.cxx
    ("fsharp", "SCLEX_FSHARP", "fsharp", "LM_FSHARP"),  # lmFSharp in LexFSharp.cxx
    ("gap", "SCLEX_GAP", "gap", "LM_GAP"),  # lmGAP in LexGAP.cxx
    ("gdscript", "SCLEX_GDSCRIPT", "gdscript", "LM_GDSCRIPT"),  # lmGDScript in LexGDScript.cxx
    ("gui4cli", "SCLEX_GUI4CLI", "gui4cli", "LM_GUI4CLI"),  # lmGui4Cli in LexGui4Cli.cxx
    ("haskell", "SCLEX_HASKELL", "haskell", "LM_HASKELL"),  # lmHaskell in LexHaskell.cxx
    ("hollywood", "SCLEX_HOLLYWOOD", "hollywood", "LM_HOLLYWOOD"),  # lmHollywood in LexHollywood.cxx
    ("hypertext", "SCLEX_HTML", "html", "LM_HYPERTEXT"),  # lmHTML in LexHTML.cxx
    ("ihex", "SCLEX_IHEX", "hex", "LM_IHEX"),  # lmIHex in LexHex.cxx
    ("indent", "SCLEX_INDENT", "indent", "LM_INDENT"),  # lmIndent in LexIndent.cxx
    ("inno", "SCLEX_INNOSETUP", "inno", "LM_INNO"),  # lmInno in LexInno.cxx
    ("json", "SCLEX_JSON", "json", "LM_JSON"),  # lmJSON in LexJSON.cxx
    ("julia", "SCLEX_JULIA", "julia", "LM_JULIA"),  # lmJulia in LexJulia.cxx
    ("kix", "SCLEX_KIX", "kix", "LM_KIX"),  # lmKix in LexKix.cxx
    ("kvirc", "SCLEX_KVIRC", "kvirc", "LM_KVIRC"),  # lmKVIrc in LexKVIrc.cxx
    ("latex", "SCLEX_LATEX", "latex", "LM_LATEX"),  # lmLatex in LexLaTeX.cxx
    ("lisp", "SCLEX_LISP", "lisp", "LM_LISP"),  # lmLISP in LexLisp.cxx
    ("literatehaskell", "SCLEX_LITERATEHASKELL", "haskell", "LM_LITERATE_HASKELL"),  # lmLiterateHaskell in LexHaskell.cxx
    ("lot", "SCLEX_LOT", "metapost", "LM_LOT"),  # lmLot in LexMPT.cxx
    ("lout", "SCLEX_LOUT", "lout", "LM_LOUT"),  # lmLout in LexLout.cxx
    ("lua", "SCLEX_LUA", "lua", "LM_LUA"),  # lmLua in LexLua.cxx
    ("magiksf", "SCLEX_MAGIK", "magik", "LM_MAGIK_SF"),  # lmMagikSF in LexMagik.cxx
    ("makefile", "SCLEX_MAKEFILE", "makefile", "LM_MAKE"),  # lmMake in LexMake.cxx
    ("markdown", "SCLEX_MARKDOWN", "markdown", "LM_MARKDOWN"),  # lmMarkdown in LexMarkdown.cxx
    ("matlab", "SCLEX_MATLAB", "matlab", "LM_MATLAB"),  # lmMatlab in LexMatlab.cxx
    ("maxima", "SCLEX_MAXIMA", "maxima", "LM_MAXIMA"),  # lmMaxima in LexMaxima.cxx
    ("metapost", "SCLEX_METAPOST", "metapost", "LM_METAPOST"),  # lmMETAPOST in LexMetapost.cxx
    ("mmixal", "SCLEX_MMIXAL", "mmixal", "LM_MMIXAL"),  # lmMMIXAL in LexMMIXAL.cxx
    ("modula", "SCLEX_MODULA", "modula", "LM_MODULA"),  # lmModula in LexModula.cxx
    ("mssql", "SCLEX_MSSQL", "mssql", "LM_MSSQL"),  # lmMSSQL in LexMSSQL.cxx
    ("mysql", "SCLEX_MYSQL", "mysql", "LM_MYSQL"),  # lmMySQL in LexMySQL.cxx
    ("nim", "SCLEX_NIM", "nim", "LM_NIM"),  # lmNim in LexNim.cxx
    ("nimrod", "SCLEX_NIMROD", "nimrod", "LM_NIMROD"),  # lmNimrod in LexNimrod.cxx
    ("nix", "SCLEX_NIX", "nix", "LM_NIX"),  # lmNix in LexNix.cxx
    ("nncrontab", "SCLEX_NNCRONTAB", "nncrontab", "LM_NNCRONTAB"),  # lmNncrontab in LexCrontab.cxx
    ("nsis", "SCLEX_NSIS", "nsis", "LM_NSIS"),  # lmNsis in LexNsis.cxx
    ("null", "SCLEX_NULL", "null", "LM_NULL"),  # lmNull in LexNull.cxx
    ("octave", "SCLEX_OCTAVE", "matlab", "LM_OCTAVE"),  # lmOctave in LexMatlab.cxx
    ("opal", "SCLEX_OPAL", "opal", "LM_OPAL"),  # lmOpal in LexOpal.cxx
    ("oscript", "SCLEX_OSCRIPT", "oscript", "LM_OSCRIPT"),  # lmOScript in LexOScript.cxx
    ("pascal", "SCLEX_PASCAL", "pascal", "LM_PASCAL"),  # lmPascal in LexPascal.cxx
    ("powerbasic", "SCLEX_POWERBASIC", "pb", "LM_PB"),  # lmPB in LexPB.cxx
    ("perl", "SCLEX_PERL", "perl", "LM_PERL"),  # lmPerl in LexPerl.cxx
    ("phpscript", "SCLEX_PHPSCRIPT", "html", "LM_PHPSCRIPT"),  # lmPHPSCRIPT in LexHTML.cxx
    ("PL/M", "SCLEX_PLM", "plm", "LM_PLM"),  # lmPLM in LexPLM.cxx
    ("po", "SCLEX_PO", "po", "LM_PO"),  # lmPO in LexPO.cxx
    ("pov", "SCLEX_POV", "pov", "LM_POV"),  # lmPOV in LexPOV.cxx
    ("powerpro", "SCLEX_POWERPRO", "powerpro", "LM_POWERPRO"),  # lmPowerPro in LexPowerPro.cxx
    ("powershell", "SCLEX_POWERSHELL", "powershell", "LM_POWERSHELL"),  # lmPowerShell in LexPowerShell.cxx
    ("abl", "SCLEX_PROGRESS", "progress", "LM_PROGRESS"),  # lmProgress in LexProgress.cxx
    ("props", "SCLEX_PROPERTIES", "props", "LM_PROPS"),  # lmProps in LexProps.cxx
    ("ps", "SCLEX_PS", "ps", "LM_PS"),  # lmPS in LexPS.cxx
    ("purebasic", "SCLEX_PUREBASIC", "basic", "LM_PUREBASIC"),  # lmPureBasic in LexBasic.cxx
    ("python", "SCLEX_PYTHON", "python", "LM_PYTHON"),  # lmPython in LexPython.cxx
    ("r", "SCLEX_R", "r", "LM_R"),  # lmR in LexR.cxx
    ("raku", "SCLEX_RAKU", "raku", "LM_RAKU"),  # lmRaku in LexRaku.cxx
    ("rebol", "SCLEX_REBOL", "rebol", "LM_REBOL"),  # lmREBOL in LexRebol.cxx
    ("registry", "SCLEX_REGISTRY", "registry", "LM_REGISTRY"),  # lmRegistry in LexRegistry.cxx
    ("ruby", "SCLEX_RUBY", "ruby", "LM_RUBY"),  # lmRuby in LexRuby.cxx
    ("rust", "SCLEX_RUST", "rust", "LM_RUST"),  # lmRust in LexRust.cxx
    ("sas", "SCLEX_SAS", "sas", "LM_SAS"),  # lmSAS in LexSAS.cxx
    ("scriptol", "SCLEX_SCRIPTOL", "scriptol", "LM_SCRIPTOL"),  # lmScriptol in LexScriptol.cxx
    ("sinex", "SCLEX_SINEX", "sinex", "LM_SINEX"),  # lmSINEX in LexSINEX.cxx
    ("smalltalk", "SCLEX_SMALLTALK", "smalltalk", "LM_SMALLTALK"),  # lmSmalltalk in LexSmalltalk.cxx
    ("SML", "SCLEX_SML", "sml", "LM_SML"),  # lmSML in LexSML.cxx
    ("sorcins", "SCLEX_SORCUS", "sorcus", "LM_SORC"),  # lmSorc in LexSorcus.cxx
    ("specman", "SCLEX_SPECMAN", "specman", "LM_SPECMAN"),  # lmSpecman in LexSpecman.cxx
    ("spice", "SCLEX_SPICE", "spice", "LM_SPICE"),  # lmSpice in LexSpice.cxx
    ("sql", "SCLEX_SQL", "sql", "LM_SQL"),  # lmSQL in LexSQL.cxx
    ("srec", "SCLEX_SREC", "hex", "LM_SREC"),  # lmSrec in LexHex.cxx
    ("stata", "SCLEX_STATA", "stata", "LM_STATA"),  # lmStata in LexStata.cxx
    ("fcST", "SCLEX_STTXT", "sttxt", "LM_STTXT"),  # lmSTTXT in LexSTTXT.cxx
    ("TACL", "SCLEX_TACL", "tacl", "LM_TACL"),  # lmTACL in LexTACL.cxx
    ("tads3", "SCLEX_TADS3", "tads3", "LM_TADS3"),  # lmTADS3 in LexTADS3.cxx
    ("TAL", "SCLEX_TAL", "tal", "LM_TAL"),  # lmTAL in LexTAL.cxx
    ("tcl", "SCLEX_TCL", "tcl", "LM_TCL"),  # lmTCL in LexTCL.cxx
    ("tcmd", "SCLEX_TCMD", "tcmd", "LM_TCMD"),  # lmTCMD in LexTCMD.cxx
    ("tehex", "SCLEX_TEHEX", "hex", "LM_TEHEX"),  # lmTEHex in LexHex.cxx
    ("tex", "SCLEX_TEX", "tex", "LM_TEX"),  # lmTeX in LexTeX.cxx
    ("toml", "SCLEX_TOML", "toml", "LM_TOML"),  # lmTOML in LexTOML.cxx
    ("troff", "SCLEX_TROFF", "troff", "LM_TROFF"),  # lmTroff in LexTroff.cxx
    ("txt2tags", "SCLEX_TXT2TAGS", "txt2tags", "LM_TXT2TAGS"),  # lmTxt2tags in LexTxt2tags.cxx
    ("vb", "SCLEX_VB", "vb", "LM_VB"),  # lmVB in LexVB.cxx
    ("vbscript", "SCLEX_VBSCRIPT", "vb", "LM_VBSCRIPT"),  # lmVBScript in LexVB.cxx
    ("verilog", "SCLEX_VERILOG", "verilog", "LM_VERILOG"),  # lmVerilog in LexVerilog.cxx
    ("vhdl", "SCLEX_VHDL", "vhdl", "LM_VHDL"),  # lmVHDL in LexVHDL.cxx
    ("visualprolog", "SCLEX_VISUALPROLOG", "visualprolog", "LM_VISUALPROLOG"),  # lmVisualProlog in LexVisualProlog.cxx
    ("x12", "SCLEX_X12", "x12", "LM_X12"),  # lmX12 in LexX12.cxx
    ("xml", "SCLEX_XML", "html", "LM_XML"),  # lmXML in LexHTML.cxx
    ("yaml", "SCLEX_YAML", "yaml", "LM_YAML"),  # lmYAML in LexYAML.cxx
    ("zig", "SCLEX_ZIG", "zig", "LM_ZIG"),  # lmZig in LexZig.cxx
]


def ported_names():
    """Catalogue names in exact upstream order, raising on unported modules."""
    lexers_dir = ROOT / "crates" / "syntax" / "src" / "lexers"
    existing = {p.stem for p in lexers_dir.glob("*.rs")}
    result = []
    for name, _sclex, mod, desc in TABLE:
        if mod not in existing:
            raise SystemExit(
                f"module lexers/{mod}.rs for lexer '{name}' does not exist; "
                f"port it or mark it unported in TABLE")
        _ = desc
        result.append(name)
    return result


def catalogue_body(names):
    body = []
    for name in names:
        mod, desc = next((m, d) for n, _s, m, d in TABLE if n == name)
        body.append(f"        catalogue.add(&lexers::{mod}::{desc});")
    return "\n".join(body)


def main():
    names = ported_names()
    n = len(names)

    lib = ROOT / "crates" / "syntax" / "src" / "lib.rs"
    s = lib.read_text()
    body = catalogue_body(names)
    s = re.sub(
        r"(?:[ \t]*catalogue\.add\(&lexers::[a-z0-9_]+::LM_[A-Z0-9_]+\);\n)+",
        body + "\n",
        s,
        count=1,
    )
    test_lines = [f"        assert_eq!(cat.count(), {n});"]
    for i, name in enumerate(names):
        test_lines.append(f'        assert_eq!(cat.name({i}), "{name}");')
    s = re.sub(
        r"[ \t]*assert_eq!\(cat\.count\(\), \d+\);\n"
        r"(?:        assert_eq!\(cat\.name\(\d+\), \"[^\"]+\"\);\n)+",
        "\n".join(test_lines) + "\n",
        s,
        count=1,
    )
    # Purge stale catalogue-name assertion runs left by earlier
    # regenerations (the primary substitution only rewrites the first
    # contiguous run; old runs after it would assert outdated indices).
    fresh_block = "\n".join(test_lines[1:]) + "\n"
    for run in re.findall(r"(?:        assert_eq!\(cat\.name\(\d+\), \"[^\"]+\"\);\n)+", s):
        if run != fresh_block:
            s = s.replace(run, "", 1)
    # Every count assertion stays current, wherever it appears.
    s = re.sub(r"assert_eq!\(cat\.count\(\), \d+\);", f"assert_eq!(cat.count(), {n});", s)
    lib.write_text(s)

    abi = ROOT / "crates" / "syntax-cabi" / "src" / "abi_tests.rs"
    s = abi.read_text()
    s = re.sub(r"assert_eq!\(count, \d+\);", f"assert_eq!(count, {n});", s)
    abi_lines = []
    for i, name in enumerate(names):
        abi_lines.append(
            "    unsafe {{ GetLexerName({i}, buffer.as_mut_ptr(), 64) }};\n"
            '    assert_eq!(cstr(buffer.as_ptr()), "{name}");'.format(i=i, name=name)
        )
    s = re.sub(
        r"unsafe \{ GetLexerName\(0, buffer\.as_mut_ptr\(\), 64\) \};\n"
        r"    assert_eq!\(cstr\(buffer\.as_ptr\(\)\), \"[^\"]+\"\);\n"
        r"(?:    unsafe \{ GetLexerName\(\d+, buffer\.as_mut_ptr\(\), 64\) \};\n"
        r"    assert_eq!\(cstr\(buffer\.as_ptr\(\)\), \"[^\"]+\"\);\n)+",
        "\n".join(abi_lines) + "\n",
        s,
        count=1,
    )
    # Purge stale GetLexerName enumeration runs from earlier regenerations.
    fresh_abi = "\n".join(abi_lines) + "\n"
    for run in re.findall(
        r"(?:    unsafe \{ GetLexerName\(\d+, buffer\.as_mut_ptr\(\), 64\) \};\n"
        r"    assert_eq!\(cstr\(buffer\.as_ptr\(\)\), \"[^\"]+\"\);\n)+",
        s,
    ):
        if run != fresh_abi:
            s = s.replace(run, "", 1)
    abi.write_text(s)

    print(f"catalogue regenerated: {n} lexers")


if __name__ == "__main__":
    main()
