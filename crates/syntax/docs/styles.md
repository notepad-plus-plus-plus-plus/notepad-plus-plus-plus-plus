# Per-lexer style catalogue

Generated from the shipped `LexicalClass` arrays, word-list
descriptions and property surfaces — the byte-compared metadata
suite outputs (`crates/syntax/tests/metadata/lexerMetadata*.txt`,
verified against the engine in `tests/metadata.rs`). The same
idea as the reference's `LexicalStyles.iface`, but generated,
tagged and per-lexer. **Never edit by hand**: regenerate with
`python3 tools/gen_styles_md.py` (CI fails on any drift).

Style tags follow the reference's convention (`default`,
`comment ...`, `literal ...`, `keyword`, `operator`, ...); the
tag set is exactly what the shipped module declares. The
first-party `extended`-feature lexers (beyond the frozen
reference catalogue) are marked. All style numbers are the
`SCE_*` values a host uses for display mapping. Style-name
arrays ship for the modules that declare them upstream (the
same subset the reference's own `LexicalStyles.iface` covers);
lexers without one are listed with their word lists and
properties and an explicit note.

| Lexer | SCLEX | Styles | Word lists | Properties | Class |
| --- | --- | --- | --- | --- | --- |
| `a68k` | `SCLEX_A68K` | 0 | 6 | 0 | reference port |
| `abaqus` | `SCLEX_ABAQUS` | 0 | 6 | 0 | reference port |
| `ada` | `SCLEX_ADA` | 0 | 1 | 0 | reference port |
| `apdl` | `SCLEX_APDL` | 0 | 6 | 0 | reference port |
| `as` | `SCLEX_AS` | 17 | 8 | 10 | reference port |
| `asciidoc` | `SCLEX_ASCIIDOC` | 0 | 0 | 0 | reference port |
| `asm` | `SCLEX_ASM` | 17 | 8 | 10 | reference port |
| `asn1` | `SCLEX_ASN1` | 0 | 4 | 0 | reference port |
| `asy` | `SCLEX_ASYMPTOTE` | 0 | 2 | 0 | reference port |
| `au3` | `SCLEX_AU3` | 0 | 8 | 0 | reference port |
| `ave` | `SCLEX_AVE` | 0 | 0 | 0 | reference port |
| `avs` | `SCLEX_AVS` | 0 | 6 | 0 | reference port |
| `baan` | `SCLEX_BAAN` | 0 | 8 | 9 | reference port |
| `bash` | `SCLEX_BASH` | 14 | 2 | 10 | reference port |
| `batch` | `SCLEX_BATCH` | 9 | 2 | 0 | reference port |
| `bib` | `SCLEX_BIBTEX` | 0 | 1 | 0 | reference port |
| `blitzbasic` | `SCLEX_BLITZBASIC` | 0 | 4 | 7 | reference port |
| `bullant` | `SCLEX_BULLANT` | 0 | 1 | 0 | reference port |
| `caml` | `SCLEX_CAML` | 0 | 3 | 0 | reference port |
| `cil` | `SCLEX_CIL` | 11 | 3 | 4 | reference port |
| `clarion` | `SCLEX_CLW` | 0 | 9 | 0 | reference port |
| `clarionnocase` | `SCLEX_CLWNOCASE` | 0 | 9 | 0 | reference port |
| `cmake` | `SCLEX_CMAKE` | 0 | 3 | 0 | reference port |
| `COBOL` | `SCLEX_COBOL` | 0 | 3 | 0 | reference port |
| `coffeescript` | `SCLEX_COFFEESCRIPT` | 0 | 4 | 0 | reference port |
| `conf` | `SCLEX_CONF` | 0 | 2 | 0 | reference port |
| `cpp` | `SCLEX_CPP` | 28 | 9 | 25 | reference port |
| `cppnocase` | `SCLEX_CPPNOCASE` | 28 | 9 | 25 | reference port |
| `csound` | `SCLEX_CSOUND` | 0 | 3 | 0 | reference port |
| `css` | `SCLEX_CSS` | 0 | 8 | 0 | reference port |
| `d` | `SCLEX_D` | 0 | 7 | 11 | reference port |
| `dart` | `SCLEX_DART` | 28 | 4 | 1 | reference port |
| `dataflex` | `SCLEX_DATAFLEX` | 0 | 4 | 0 | reference port |
| `diff` | `SCLEX_DIFF` | 12 | 0 | 1 | reference port |
| `DMAP` | `SCLEX_DMAP` | 0 | 3 | 0 | reference port |
| `DMIS` | `SCLEX_DMIS` | 0 | 6 | 0 | reference port |
| `ecl` | `SCLEX_ECL` | 0 | 1 | 0 | reference port |
| `edifact` | `SCLEX_EDIFACT` | 0 | 0 | 2 | reference port |
| `eiffel` | `SCLEX_EIFFEL` | 0 | 1 | 0 | reference port |
| `eiffelkw` | `SCLEX_EIFFELKW` | 0 | 1 | 0 | reference port |
| `erlang` | `SCLEX_ERLANG` | 0 | 6 | 0 | reference port |
| `errorlist` | `SCLEX_ERRORLIST` | 43 | 0 | 2 | reference port |
| `escript` | `SCLEX_ESCRIPT` | 0 | 3 | 0 | reference port |
| `escseq` | `SCLEX_ESCSEQ` | 164 | 0 | 1 | reference port |
| `f77` | `SCLEX_F77` | 0 | 3 | 0 | reference port |
| `flagship` | `SCLEX_FLAGSHIP` | 0 | 5 | 0 | reference port |
| `forth` | `SCLEX_FORTH` | 0 | 6 | 0 | reference port |
| `fortran` | `SCLEX_FORTRAN` | 0 | 3 | 0 | reference port |
| `freebasic` | `SCLEX_FREEBASIC` | 0 | 4 | 7 | reference port |
| `fsharp` | `SCLEX_FSHARP` | 0 | 5 | 8 | reference port |
| `gap` | `SCLEX_GAP` | 0 | 4 | 0 | reference port |
| `gdscript` | `SCLEX_GDSCRIPT` | 17 | 4 | 8 | reference port |
| `gui4cli` | `SCLEX_GUI4CLI` | 0 | 5 | 0 | reference port |
| `haskell` | `SCLEX_HASKELL` | 0 | 3 | 10 | reference port |
| `hollywood` | `SCLEX_HOLLYWOOD` | 0 | 4 | 2 | reference port |
| `hypertext` | `SCLEX_HTML` | 113 | 12 | 16 | reference port |
| `ihex` | `SCLEX_IHEX` | 0 | 0 | 0 | reference port |
| `indent` | `SCLEX_INDENT` | 0 | 0 | 0 | reference port |
| `inno` | `SCLEX_INNOSETUP` | 0 | 6 | 0 | reference port |
| `json` | `SCLEX_JSON` | 0 | 2 | 4 | reference port |
| `julia` | `SCLEX_JULIA` | 22 | 4 | 7 | reference port |
| `kix` | `SCLEX_KIX` | 0 | 0 | 0 | reference port |
| `kvirc` | `SCLEX_KVIRC` | 0 | 2 | 0 | reference port |
| `latex` | `SCLEX_LATEX` | 0 | 0 | 0 | reference port |
| `lisp` | `SCLEX_LISP` | 0 | 2 | 0 | reference port |
| `literatehaskell` | `SCLEX_LITERATEHASKELL` | 0 | 3 | 10 | reference port |
| `lot` | `SCLEX_LOT` | 0 | 0 | 0 | reference port |
| `lout` | `SCLEX_LOUT` | 0 | 3 | 0 | reference port |
| `lua` | `SCLEX_LUA` | 21 | 10 | 1 | reference port |
| `magiksf` | `SCLEX_MAGIK` | 0 | 6 | 0 | reference port |
| `makefile` | `SCLEX_MAKEFILE` | 7 | 1 | 0 | reference port |
| `markdown` | `SCLEX_MARKDOWN` | 25 | 0 | 1 | reference port |
| `matlab` | `SCLEX_MATLAB` | 0 | 1 | 0 | reference port |
| `maxima` | `SCLEX_MAXIMA` | 0 | 0 | 0 | reference port |
| `metapost` | `SCLEX_METAPOST` | 0 | 2 | 0 | reference port |
| `mmixal` | `SCLEX_MMIXAL` | 0 | 3 | 0 | reference port |
| `modula` | `SCLEX_MODULA` | 0 | 6 | 0 | reference port |
| `mssql` | `SCLEX_MSSQL` | 0 | 7 | 0 | reference port |
| `mysql` | `SCLEX_MYSQL` | 0 | 9 | 0 | reference port |
| `nim` | `SCLEX_NIM` | 17 | 1 | 3 | reference port |
| `nimrod` | `SCLEX_NIMROD` | 0 | 1 | 0 | reference port |
| `nix` | `SCLEX_NIX` | 17 | 4 | 1 | reference port |
| `nncrontab` | `SCLEX_NNCRONTAB` | 0 | 3 | 0 | reference port |
| `nsis` | `SCLEX_NSIS` | 0 | 4 | 0 | reference port |
| `null` | `SCLEX_NULL` | 0 | 0 | 0 | reference port |
| `octave` | `SCLEX_OCTAVE` | 0 | 1 | 0 | reference port |
| `opal` | `SCLEX_OPAL` | 0 | 2 | 0 | reference port |
| `oscript` | `SCLEX_OSCRIPT` | 0 | 6 | 0 | reference port |
| `pascal` | `SCLEX_PASCAL` | 16 | 1 | 5 | reference port |
| `powerbasic` | `SCLEX_POWERBASIC` | 0 | 1 | 0 | reference port |
| `perl` | `SCLEX_PERL` | 45 | 1 | 7 | reference port |
| `phpscript` | `SCLEX_PHPSCRIPT` | 113 | 7 | 16 | reference port |
| `PL/M` | `SCLEX_PLM` | 0 | 1 | 0 | reference port |
| `po` | `SCLEX_PO` | 0 | 0 | 0 | reference port |
| `pov` | `SCLEX_POV` | 0 | 8 | 0 | reference port |
| `powerpro` | `SCLEX_POWERPRO` | 0 | 4 | 0 | reference port |
| `powershell` | `SCLEX_POWERSHELL` | 0 | 6 | 0 | reference port |
| `abl` | `SCLEX_PROGRESS` | 0 | 4 | 5 | reference port |
| `props` | `SCLEX_PROPERTIES` | 6 | 0 | 3 | reference port |
| `ps` | `SCLEX_PS` | 0 | 5 | 0 | reference port |
| `purebasic` | `SCLEX_PUREBASIC` | 0 | 4 | 7 | reference port |
| `python` | `SCLEX_PYTHON` | 21 | 4 | 15 | reference port |
| `r` | `SCLEX_R` | 16 | 4 | 5 | reference port |
| `raku` | `SCLEX_RAKU` | 0 | 7 | 5 | reference port |
| `rebol` | `SCLEX_REBOL` | 0 | 1 | 0 | reference port |
| `registry` | `SCLEX_REGISTRY` | 0 | 0 | 2 | reference port |
| `ruby` | `SCLEX_RUBY` | 37 | 3 | 2 | reference port |
| `rust` | `SCLEX_RUST` | 26 | 7 | 11 | reference port |
| `sas` | `SCLEX_SAS` | 0 | 3 | 0 | reference port |
| `scriptol` | `SCLEX_SCRIPTOL` | 0 | 0 | 0 | reference port |
| `sinex` | `SCLEX_SINEX` | 0 | 1 | 0 | reference port |
| `smalltalk` | `SCLEX_SMALLTALK` | 0 | 1 | 0 | reference port |
| `SML` | `SCLEX_SML` | 0 | 3 | 0 | reference port |
| `sorcins` | `SCLEX_SORCUS` | 0 | 3 | 0 | reference port |
| `specman` | `SCLEX_SPECMAN` | 0 | 5 | 0 | reference port |
| `spice` | `SCLEX_SPICE` | 0 | 3 | 0 | reference port |
| `sql` | `SCLEX_SQL` | 0 | 8 | 9 | reference port |
| `srec` | `SCLEX_SREC` | 0 | 0 | 0 | reference port |
| `stata` | `SCLEX_STATA` | 0 | 2 | 0 | reference port |
| `fcST` | `SCLEX_STTXT` | 0 | 6 | 0 | reference port |
| `TACL` | `SCLEX_TACL` | 0 | 3 | 0 | reference port |
| `tads3` | `SCLEX_TADS3` | 0 | 4 | 0 | reference port |
| `TAL` | `SCLEX_TAL` | 0 | 2 | 0 | reference port |
| `tcl` | `SCLEX_TCL` | 0 | 9 | 0 | reference port |
| `tcmd` | `SCLEX_TCMD` | 0 | 2 | 0 | reference port |
| `tehex` | `SCLEX_TEHEX` | 0 | 0 | 0 | reference port |
| `tex` | `SCLEX_TEX` | 0 | 7 | 0 | reference port |
| `toml` | `SCLEX_TOML` | 0 | 1 | 0 | reference port |
| `troff` | `SCLEX_TROFF` | 0 | 5 | 0 | reference port |
| `txt2tags` | `SCLEX_TXT2TAGS` | 0 | 0 | 0 | reference port |
| `vb` | `SCLEX_VB` | 13 | 4 | 2 | reference port |
| `vbscript` | `SCLEX_VBSCRIPT` | 13 | 4 | 2 | reference port |
| `verilog` | `SCLEX_VERILOG` | 0 | 0 | 10 | reference port |
| `vhdl` | `SCLEX_VHDL` | 0 | 7 | 0 | reference port |
| `visualprolog` | `SCLEX_VISUALPROLOG` | 24 | 4 | 2 | reference port |
| `x12` | `SCLEX_X12` | 0 | 0 | 1 | reference port |
| `xml` | `SCLEX_XML` | 27 | 12 | 16 | reference port |
| `yaml` | `SCLEX_YAML` | 10 | 1 | 2 | reference port |
| `zig` | `SCLEX_ZIG` | 19 | 4 | 1 | reference port |
| `dockerfile` | `SCLEX_DOCKERFILE` | 8 | 2 | 2 | first-party (`extended`) |
| `hcl` | `SCLEX_HCL` | 10 | 2 | 2 | first-party (`extended`) |
| `swift` | `` | 11 | 2 | 2 | reference port |
| `kotlin` | `` | 11 | 2 | 2 | reference port |
| `groovy` | `` | 10 | 2 | 2 | reference port |

## `a68k`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. CPU instructions
1. Registers
2. Directives
3. Extended instructions
4. Comment special words
5. Doxygen keywords

## `abaqus`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. processors
1. commands
2. slashommands
3. starcommands
4. arguments
5. functions

## `ada`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `apdl`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. processors
1. commands
2. slashommands
3. starcommands
4. arguments
5. functions

## `as`

**Properties**

- `lexer.asm.comment.delimiter` (string) — Character used for COMMENT directive's delimiter, replacing the standard "~".
- `fold` (bool)
- `fold.asm.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.asm.comment.multiline` (bool) — Set this property to 1 to enable folding multi-line comments.
- `fold.asm.comment.explicit` (bool) — This option enables folding explicit fold points when using the Asm lexer. Explicit fold points allows adding extra folding by placing a ;{ comment at the start and a ;} at the end of a section that should fold.
- `fold.asm.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard ;{.
- `fold.asm.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard ;}.
- `fold.asm.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)
- `lexer.as.comment.character` (string) — Overrides the default comment character (which is ';' for asm and '#' for as).

**Word lists** (slot order)

0. CPU instructions
1. FPU instructions
2. Registers
3. Directives
4. Directive operands
5. Extended instructions
6. Directives4Foldstart
7. Directives4Foldend

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_ASM_DEFAULT` | default | White space |
| 1 | `SCE_ASM_COMMENT` | comment line | Comment |
| 2 | `SCE_ASM_NUMBER` | literal numeric | Number |
| 3 | `SCE_ASM_STRING` | literal string | String |
| 4 | `SCE_ASM_OPERATOR` | operator | Operator |
| 5 | `SCE_ASM_IDENTIFIER` | identifier | Identifier |
| 6 | `SCE_ASM_CPUINSTRUCTION` | keyword | CPU Instruction |
| 7 | `SCE_ASM_MATHINSTRUCTION` | keyword | FPU Instruction |
| 8 | `SCE_ASM_REGISTER` | keyword identifier | Register |
| 9 | `SCE_ASM_DIRECTIVE` | keyword | Directive |
| 10 | `SCE_ASM_DIRECTIVEOPERAND` | keyword | Directive Operand |
| 11 | `SCE_ASM_COMMENTBLOCK` | comment | Comment block |
| 12 | `SCE_ASM_CHARACTER` | literal string | Single quoted string |
| 13 | `SCE_ASM_STRINGEOL` | error literal string | End of line where string is not closed |
| 14 | `SCE_ASM_EXTINSTRUCTION` | keyword | Extended Instruction |
| 15 | `SCE_ASM_COMMENTDIRECTIVE` | comment | Directive Comment |
| 16 | `SCE_ASM_STRINGBACKQUOTE` | literal string | Back quoted string |

## `asm`

**Properties**

- `lexer.asm.comment.delimiter` (string) — Character used for COMMENT directive's delimiter, replacing the standard "~".
- `fold` (bool)
- `fold.asm.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.asm.comment.multiline` (bool) — Set this property to 1 to enable folding multi-line comments.
- `fold.asm.comment.explicit` (bool) — This option enables folding explicit fold points when using the Asm lexer. Explicit fold points allows adding extra folding by placing a ;{ comment at the start and a ;} at the end of a section that should fold.
- `fold.asm.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard ;{.
- `fold.asm.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard ;}.
- `fold.asm.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)
- `lexer.as.comment.character` (string) — Overrides the default comment character (which is ';' for asm and '#' for as).

**Word lists** (slot order)

0. CPU instructions
1. FPU instructions
2. Registers
3. Directives
4. Directive operands
5. Extended instructions
6. Directives4Foldstart
7. Directives4Foldend

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_ASM_DEFAULT` | default | White space |
| 1 | `SCE_ASM_COMMENT` | comment line | Comment |
| 2 | `SCE_ASM_NUMBER` | literal numeric | Number |
| 3 | `SCE_ASM_STRING` | literal string | String |
| 4 | `SCE_ASM_OPERATOR` | operator | Operator |
| 5 | `SCE_ASM_IDENTIFIER` | identifier | Identifier |
| 6 | `SCE_ASM_CPUINSTRUCTION` | keyword | CPU Instruction |
| 7 | `SCE_ASM_MATHINSTRUCTION` | keyword | FPU Instruction |
| 8 | `SCE_ASM_REGISTER` | keyword identifier | Register |
| 9 | `SCE_ASM_DIRECTIVE` | keyword | Directive |
| 10 | `SCE_ASM_DIRECTIVEOPERAND` | keyword | Directive Operand |
| 11 | `SCE_ASM_COMMENTBLOCK` | comment | Comment block |
| 12 | `SCE_ASM_CHARACTER` | literal string | Single quoted string |
| 13 | `SCE_ASM_STRINGEOL` | error literal string | End of line where string is not closed |
| 14 | `SCE_ASM_EXTINSTRUCTION` | keyword | Extended Instruction |
| 15 | `SCE_ASM_COMMENTDIRECTIVE` | comment | Directive Comment |
| 16 | `SCE_ASM_STRINGBACKQUOTE` | literal string | Back quoted string |

## `asn1`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Attributes
2. Descriptors
3. Types

## `asy`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Secondary keywords and identifiers

## `au3`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. #autoit keywords
1. #autoit functions
2. #autoit macros
3. #autoit Sent keys
4. #autoit Pre-processors
5. #autoit Special
6. #autoit Expand
7. #autoit UDF

## `avs`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Filters
2. Plugins
3. Functions
4. Clip properties
5. User defined functions

## `baan`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.preprocessor` (bool)
- `fold.compact` (bool)
- `fold.baan.syntax.based` (bool) — Set this property to 0 to disable syntax based folding, which is folding based on '{' & '('.
- `fold.baan.keywords.based` (bool) — Set this property to 0 to disable keywords based folding, which is folding based on  for, if, on (case), repeat, select, while and fold ends based on endfor, endif, endcase, until, endselect, endwhile respectively.Also folds declarations which are grouped together.
- `fold.baan.sections` (bool) — Set this property to 0 to disable folding of Main Sections as well as Sub Sections.
- `fold.baan.inner.level` (bool) — Set this property to 1 to enable folding of inner levels of select statements.Disabled by default. case and if statements are also eligible
- `lexer.baan.styling.within.preprocessor` (bool) — For Baan code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).

**Word lists** (slot order)

0. Baan & BaanSQL Reserved Keywords
1. Baan Standard functions
2. Baan Functions Abridged
3. Baan Main Sections
4. Baan Sub Sections
5. PreDefined Variables
6. PreDefined Attributes
7. Enumerates

## `bash`

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `lexer.bash.styling.inside.string` (bool) — Set this property to 1 to highlight shell expansions inside string.
- `lexer.bash.styling.inside.backticks` (bool) — Set this property to 1 to highlight shell expansions inside backticks.
- `lexer.bash.styling.inside.parameter` (bool) — Set this property to 1 to highlight shell expansions inside ${} parameter expansion.
- `lexer.bash.styling.inside.heredoc` (bool) — Set this property to 1 to highlight shell expansions inside here document.
- `lexer.bash.command.substitution` (int) — Set how to highlight $() command substitution. 0 (the default) highlighted as backticks. 1 highlighted inside. 2 highlighted inside with extra scope tracking.
- `lexer.bash.nested.backticks` (bool) — Set this property to 0 to disable nested backquoted command substitution.
- `lexer.bash.special.parameter` (string) — Set shell (default is Bash) special parameters.

**Word lists** (slot order)

0. Keywords
1. Sub-Style Bases:

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_SH_DEFAULT` | default | White space |
| 1 | `SCE_SH_ERROR` | error | Error |
| 2 | `SCE_SH_COMMENTLINE` | comment line | Line comment: # |
| 3 | `SCE_SH_NUMBER` | literal numeric | Number |
| 4 | `SCE_SH_WORD` | keyword | Keyword |
| 5 | `SCE_SH_STRING` | literal string | String |
| 6 | `SCE_SH_CHARACTER` | literal string | Single quoted string |
| 7 | `SCE_SH_OPERATOR` | operator | Operators |
| 8 | `SCE_SH_IDENTIFIER` | identifier | Identifiers |
| 9 | `SCE_SH_SCALAR` | identifier | Scalar variable |
| 10 | `SCE_SH_PARAM` | identifier | Parameter |
| 11 | `SCE_SH_BACKTICKS` | literal string | Backtick quoted command |
| 12 | `SCE_SH_HERE_DELIM` | operator | Heredoc delimiter |
| 13 | `SCE_SH_HERE_Q` | here-doc literal string | Heredoc quoted string |

## `batch`

**Word lists** (slot order)

0. Internal Commands
1. External Commands

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_BAT_DEFAULT` | default | White space |
| 1 | `SCE_BAT_COMMENT` | comment | Line comment |
| 2 | `SCE_BAT_WORD` | keyword | Keyword |
| 3 | `SCE_BAT_LABEL` | label | Label |
| 4 | `SCE_BAT_HIDE` | preprocessor | Hide line @ |
| 5 | `SCE_BAT_COMMAND` | identifier | Command |
| 6 | `SCE_BAT_IDENTIFIER` | identifier | Identifier |
| 7 | `SCE_BAT_OPERATOR` | operator | Operator |
| 8 | `SCE_BAT_AFTER_LABEL` | comment | After label |

## `bib`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Entry Names

## `blitzbasic`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.basic.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.basic.comment.explicit` (bool) — This option enables folding explicit fold points when using the Basic lexer. Explicit fold points allows adding extra folding by placing a ;{ (BB/PB) or '{ (FB) comment at the start and a ;} (BB/PB) or '} (FB) at the end of a section that should be folded.
- `fold.basic.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard ;{ (BB/PB) or '{ (FB).
- `fold.basic.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard ;} (BB/PB) or '} (FB).
- `fold.basic.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)

**Word lists** (slot order)

0. BlitzBasic Keywords
1. user1
2. user2
3. user3

## `bullant`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `caml`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Keywords2
2. Keywords3

## `cil`

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.cil.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.compact` (bool)

**Word lists** (slot order)

0. Primary CIL keywords
1. Metadata
2. Opcode instructions

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_CIL_DEFAULT` | default | White space |
| 1 | `SCE_CIL_COMMENT` | comment | Multi-line comment |
| 2 | `SCE_CIL_COMMENTLINE` | comment line | Line comment |
| 3 | `SCE_CIL_WORD` | keyword | Keyword 1 |
| 4 | `SCE_CIL_WORD2` | keyword | Keyword 2 |
| 5 | `SCE_CIL_WORD3` | keyword | Keyword 3 |
| 6 | `SCE_CIL_STRING` | literal string | Double quoted string |
| 7 | `SCE_CIL_LABEL` | label | Code label |
| 8 | `SCE_CIL_OPERATOR` | operator | Operators |
| 9 | `SCE_CIL_IDENTIFIER` | identifier | Identifiers |
| 10 | `SCE_CIL_STRINGEOL` | error literal string | String is not closed |

## `clarion`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Clarion Keywords
1. Compiler Directives
2. Built-in Procedures and Functions
3. Runtime Expressions
4. Structure and Data Types
5. Attributes
6. Standard Equates
7. Reserved Words (Labels)
8. Reserved Words (Procedure Labels)

## `clarionnocase`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Clarion Keywords
1. Compiler Directives
2. Built-in Procedures and Functions
3. Runtime Expressions
4. Structure and Data Types
5. Attributes
6. Standard Equates
7. Reserved Words (Labels)
8. Reserved Words (Procedure Labels)

## `cmake`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Commands
1. Parameters
2. UserDefined

## `COBOL`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. A Keywords
1. B Keywords
2. Extended Keywords

## `coffeescript`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Secondary keywords
2. Unused
3. Global classes

## `conf`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Directives
1. Parameters

## `cpp`

**Properties**

- `styling.within.preprocessor` (bool) — For C++ code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).
- `lexer.cpp.allow.dollars` (bool) — Set to 0 to disallow the '$' character in identifiers with the cpp lexer.
- `lexer.cpp.allow.hashes` (bool) — Set to 1 to allow the '#' character in identifiers.
- `lexer.cpp.enable.preprocessor` (bool) — Set to 0 to disable recognition of preprocessor directives.
- `lexer.cpp.track.preprocessor` (bool) — Set to 1 to interpret #if/#else/#endif to grey out code that is not active.
- `lexer.cpp.update.preprocessor` (bool) — Set to 1 to update preprocessor definitions when #define found.
- `lexer.cpp.verbatim.strings.allow.escapes` (bool) — Set to 1 to allow verbatim strings to contain escape sequences.
- `lexer.cpp.triplequoted.strings` (bool) — Set to 1 to enable highlighting of triple-quoted strings.
- `lexer.cpp.hashquoted.strings` (bool) — Set to 1 to enable highlighting of hash-quoted strings.
- `lexer.cpp.backquoted.strings` (int) — Set how to highlighting back-quoted strings. 0 (the default) no highlighting. 1 highlighted as Go raw string. 2 highlighted as JavaScript template literal.
- `lexer.cpp.escape.sequence` (bool) — Set to 1 to enable highlighting of escape sequences in strings
- `lexer.cpp.continuation.only.in.strings` (bool) — Set to 1 to only handle line continuation inside string literals
- `lexer.cpp.digit.separator` (string) — Set which character may separate digits in numeric literals. "'" (the default) allows separation with single quotes. "_" allows separation with underscores. "" disallows separating by any character.
- `fold` (bool)
- `fold.cpp.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.comment` (bool) — This option enables folding multi-line comments and explicit fold points when using the C++ lexer. Explicit fold points allows adding extra folding by placing a //{ comment at the start and a //} at the end of a section that should fold.
- `fold.cpp.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.cpp.comment.explicit` (bool) — Set this property to 0 to disable folding explicit fold points when fold.comment=1.
- `fold.cpp.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard //{.
- `fold.cpp.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard //}.
- `fold.cpp.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.cpp.preprocessor.at.else` (bool) — This option enables folding on a preprocessor #else or #endif line of an #if statement.
- `fold.preprocessor` (bool) — This option enables folding preprocessor directives when using the C++ lexer. Includes C#'s explicit #region and #endregion folding directives.
- `fold.compact` (bool)
- `fold.at.else` (bool) — This option enables C++ folding on a "} else {" line of an if statement.

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Secondary keywords and identifiers
2. Documentation comment keywords
3. Global classes and typedefs
4. Preprocessor definitions
5. Task marker and error marker keywords
6. Sub-Style Bases:
7. 11
8. 17

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_C_DEFAULT` | default | White space |
| 1 | `SCE_C_COMMENT` | comment | Comment: /* */. |
| 2 | `SCE_C_COMMENTLINE` | comment line | Line Comment: //. |
| 3 | `SCE_C_COMMENTDOC` | comment documentation | Doc comment: block comments beginning with /** or /*! |
| 4 | `SCE_C_NUMBER` | literal numeric | Number |
| 5 | `SCE_C_WORD` | keyword | Keyword |
| 6 | `SCE_C_STRING` | literal string | Double quoted string |
| 7 | `SCE_C_CHARACTER` | literal string character | Single quoted string |
| 8 | `SCE_C_UUID` | literal uuid | UUIDs (only in IDL) |
| 9 | `SCE_C_PREPROCESSOR` | preprocessor | Preprocessor |
| 10 | `SCE_C_OPERATOR` | operator | Operators |
| 11 | `SCE_C_IDENTIFIER` | identifier | Identifiers |
| 12 | `SCE_C_STRINGEOL` | error literal string | End of line where string is not closed |
| 13 | `SCE_C_VERBATIM` | literal string multiline raw | Verbatim strings for C# |
| 14 | `SCE_C_REGEX` | literal regex | Regular expressions for JavaScript |
| 15 | `SCE_C_COMMENTLINEDOC` | comment documentation line | Doc Comment Line: line comments beginning with /// or //!. |
| 16 | `SCE_C_WORD2` | identifier | Keywords2 |
| 17 | `SCE_C_COMMENTDOCKEYWORD` | comment documentation keyword | Comment keyword |
| 18 | `SCE_C_COMMENTDOCKEYWORDERROR` | error comment documentation keyword | Comment keyword error |
| 19 | `SCE_C_GLOBALCLASS` | identifier | Global class |
| 20 | `SCE_C_STRINGRAW` | literal string multiline raw | Raw strings for C++0x |
| 21 | `SCE_C_TRIPLEVERBATIM` | literal string multiline raw | Triple-quoted strings for Vala |
| 22 | `SCE_C_HASHQUOTEDSTRING` | literal string | Hash-quoted strings for Pike |
| 23 | `SCE_C_PREPROCESSORCOMMENT` | comment preprocessor | Preprocessor stream comment |
| 24 | `SCE_C_PREPROCESSORCOMMENTDOC` | comment preprocessor documentation | Preprocessor stream doc comment |
| 25 | `SCE_C_USERLITERAL` | literal | User defined literals |
| 26 | `SCE_C_TASKMARKER` | comment taskmarker | Task Marker |
| 27 | `SCE_C_ESCAPESEQUENCE` | literal string escapesequence | Escape sequence |

## `cppnocase`

**Properties**

- `styling.within.preprocessor` (bool) — For C++ code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).
- `lexer.cpp.allow.dollars` (bool) — Set to 0 to disallow the '$' character in identifiers with the cpp lexer.
- `lexer.cpp.allow.hashes` (bool) — Set to 1 to allow the '#' character in identifiers.
- `lexer.cpp.enable.preprocessor` (bool) — Set to 0 to disable recognition of preprocessor directives.
- `lexer.cpp.track.preprocessor` (bool) — Set to 1 to interpret #if/#else/#endif to grey out code that is not active.
- `lexer.cpp.update.preprocessor` (bool) — Set to 1 to update preprocessor definitions when #define found.
- `lexer.cpp.verbatim.strings.allow.escapes` (bool) — Set to 1 to allow verbatim strings to contain escape sequences.
- `lexer.cpp.triplequoted.strings` (bool) — Set to 1 to enable highlighting of triple-quoted strings.
- `lexer.cpp.hashquoted.strings` (bool) — Set to 1 to enable highlighting of hash-quoted strings.
- `lexer.cpp.backquoted.strings` (int) — Set how to highlighting back-quoted strings. 0 (the default) no highlighting. 1 highlighted as Go raw string. 2 highlighted as JavaScript template literal.
- `lexer.cpp.escape.sequence` (bool) — Set to 1 to enable highlighting of escape sequences in strings
- `lexer.cpp.continuation.only.in.strings` (bool) — Set to 1 to only handle line continuation inside string literals
- `lexer.cpp.digit.separator` (string) — Set which character may separate digits in numeric literals. "'" (the default) allows separation with single quotes. "_" allows separation with underscores. "" disallows separating by any character.
- `fold` (bool)
- `fold.cpp.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.comment` (bool) — This option enables folding multi-line comments and explicit fold points when using the C++ lexer. Explicit fold points allows adding extra folding by placing a //{ comment at the start and a //} at the end of a section that should fold.
- `fold.cpp.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.cpp.comment.explicit` (bool) — Set this property to 0 to disable folding explicit fold points when fold.comment=1.
- `fold.cpp.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard //{.
- `fold.cpp.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard //}.
- `fold.cpp.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.cpp.preprocessor.at.else` (bool) — This option enables folding on a preprocessor #else or #endif line of an #if statement.
- `fold.preprocessor` (bool) — This option enables folding preprocessor directives when using the C++ lexer. Includes C#'s explicit #region and #endregion folding directives.
- `fold.compact` (bool)
- `fold.at.else` (bool) — This option enables C++ folding on a "} else {" line of an if statement.

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Secondary keywords and identifiers
2. Documentation comment keywords
3. Global classes and typedefs
4. Preprocessor definitions
5. Task marker and error marker keywords
6. Sub-Style Bases:
7. 11
8. 17

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_C_DEFAULT` | default | White space |
| 1 | `SCE_C_COMMENT` | comment | Comment: /* */. |
| 2 | `SCE_C_COMMENTLINE` | comment line | Line Comment: //. |
| 3 | `SCE_C_COMMENTDOC` | comment documentation | Doc comment: block comments beginning with /** or /*! |
| 4 | `SCE_C_NUMBER` | literal numeric | Number |
| 5 | `SCE_C_WORD` | keyword | Keyword |
| 6 | `SCE_C_STRING` | literal string | Double quoted string |
| 7 | `SCE_C_CHARACTER` | literal string character | Single quoted string |
| 8 | `SCE_C_UUID` | literal uuid | UUIDs (only in IDL) |
| 9 | `SCE_C_PREPROCESSOR` | preprocessor | Preprocessor |
| 10 | `SCE_C_OPERATOR` | operator | Operators |
| 11 | `SCE_C_IDENTIFIER` | identifier | Identifiers |
| 12 | `SCE_C_STRINGEOL` | error literal string | End of line where string is not closed |
| 13 | `SCE_C_VERBATIM` | literal string multiline raw | Verbatim strings for C# |
| 14 | `SCE_C_REGEX` | literal regex | Regular expressions for JavaScript |
| 15 | `SCE_C_COMMENTLINEDOC` | comment documentation line | Doc Comment Line: line comments beginning with /// or //!. |
| 16 | `SCE_C_WORD2` | identifier | Keywords2 |
| 17 | `SCE_C_COMMENTDOCKEYWORD` | comment documentation keyword | Comment keyword |
| 18 | `SCE_C_COMMENTDOCKEYWORDERROR` | error comment documentation keyword | Comment keyword error |
| 19 | `SCE_C_GLOBALCLASS` | identifier | Global class |
| 20 | `SCE_C_STRINGRAW` | literal string multiline raw | Raw strings for C++0x |
| 21 | `SCE_C_TRIPLEVERBATIM` | literal string multiline raw | Triple-quoted strings for Vala |
| 22 | `SCE_C_HASHQUOTEDSTRING` | literal string | Hash-quoted strings for Pike |
| 23 | `SCE_C_PREPROCESSORCOMMENT` | comment preprocessor | Preprocessor stream comment |
| 24 | `SCE_C_PREPROCESSORCOMMENTDOC` | comment preprocessor documentation | Preprocessor stream doc comment |
| 25 | `SCE_C_USERLITERAL` | literal | User defined literals |
| 26 | `SCE_C_TASKMARKER` | comment taskmarker | Task Marker |
| 27 | `SCE_C_ESCAPESEQUENCE` | literal string escapesequence | Escape sequence |

## `csound`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Opcodes
1. Header Statements
2. User keywords

## `css`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. CSS1 Properties
1. Pseudo-classes
2. CSS2 Properties
3. CSS3 Properties
4. Pseudo-elements
5. Browser-Specific CSS Properties
6. Browser-Specific Pseudo-classes
7. Browser-Specific Pseudo-elements

## `d`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.d.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.comment` (bool)
- `fold.d.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.d.comment.explicit` (bool) — Set this property to 0 to disable folding explicit fold points when fold.comment=1.
- `fold.d.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard //{.
- `fold.d.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard //}.
- `fold.d.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)
- `lexer.d.fold.at.else` (int) — This option enables D folding on a "} else {" line of an if statement.
- `fold.at.else` (bool)

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Secondary keywords and identifiers
2. Documentation comment keywords
3. Type definitions and aliases
4. Keywords 5
5. Keywords 6
6. Keywords 7

## `dart`

**Properties**

- `fold` (bool)

**Word lists** (slot order)

0. Primary keywords
1. Secondary keywords
2. Tertiary keywords
3. Global type definitions

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_DART_DEFAULT` | default | White space |
| 1 | `SCE_DART_COMMENTLINE` | comment line | Comment: // |
| 2 | `SCE_DART_COMMENTLINEDOC` | comment line documentation | Comment: /// |
| 3 | `SCE_DART_COMMENTBLOCK` | comment | Comment: /* */ |
| 4 | `SCE_DART_COMMENTBLOCKDOC` | comment documentation | Comment: /** */ |
| 5 | `SCE_DART_STRING_SQ` | literal string | Single quoted string |
| 6 | `SCE_DART_STRING_DQ` | literal string | Double quoted string |
| 7 | `SCE_DART_TRIPLE_STRING_SQ` | literal string multiline | Single quoted multiline string |
| 8 | `SCE_DART_TRIPLE_STRING_DQ` | literal string multiline | Double quoted multiline string |
| 9 | `SCE_DART_RAWSTRING_SQ` | literal string raw | Single quoted raw string |
| 10 | `SCE_DART_RAWSTRING_DQ` | literal string raw | Double quoted raw string |
| 11 | `SCE_DART_TRIPLE_RAWSTRING_SQ` | literal string multiline raw | Single quoted multiline raw string |
| 12 | `SCE_DART_TRIPLE_RAWSTRING_DQ` | literal string multiline raw | Double quoted multiline raw string |
| 13 | `SCE_DART_ESCAPECHAR` | literal string escapesequence | Escape sequence |
| 14 | `SCE_DART_IDENTIFIER` | identifier | Identifier |
| 15 | `SCE_DART_IDENTIFIER_STRING` | identifier interpolated | Identifier following $ inside strings |
| 16 | `SCE_DART_OPERATOR` | operator | Operator |
| 17 | `SCE_DART_OPERATOR_STRING` | operator interpolated | Braces following $ inside string |
| 18 | `SCE_DART_SYMBOL_IDENTIFIER` | identifier symbol | Symbol name introduced by # |
| 19 | `SCE_DART_SYMBOL_OPERATOR` | operator symbol | Operator introduced by # |
| 20 | `SCE_DART_NUMBER` | literal numeric | Number |
| 21 | `SCE_DART_KEY` | key | Keys preceding ':' and named parameters |
| 22 | `SCE_DART_METADATA` | preprocessor | Metadata introduced by @ |
| 23 | `SCE_DART_KW_PRIMARY` | keyword | Primary keywords |
| 24 | `SCE_DART_KW_SECONDARY` | identifier | Secondary keywords |
| 25 | `SCE_DART_KW_TERTIARY` | identifier | Tertiary keywords |
| 26 | `SCE_DART_KW_TYPE` | identifier | Global types |
| 27 | `SCE_DART_STRINGEOL` | error literal string | End of line where string is not closed |

## `dataflex`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Scope open
2. Scope close
3. Operators

## `diff`

**Properties**

- `fold` (bool)

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_DIFF_DEFAULT` | default | Default |
| 1 | `SCE_DIFF_COMMENT` | comment | Comment |
| 2 | `SCE_DIFF_COMMAND` | literal string | Command |
| 3 | `SCE_DIFF_HEADER` | literal string | Source and destination file |
| 4 | `SCE_DIFF_POSITION` | literal string | Position |
| 5 | `SCE_DIFF_DELETED` | default | Line removal |
| 6 | `SCE_DIFF_ADDED` | default | Line addition |
| 7 | `SCE_DIFF_CHANGED` | default | Line changed |
| 8 | `SCE_DIFF_PATCH_ADD` | default | Patch add |
| 9 | `SCE_DIFF_PATCH_DELETE` | default | Patch delete |
| 10 | `SCE_DIFF_REMOVED_PATCH_ADD` | default | Removed patch add |
| 11 | `SCE_DIFF_REMOVED_PATCH_DELETE` | default | Removed patch delete |

## `DMAP`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Intrinsic functions
2. Extended and user defined functions

## `DMIS`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. DMIS Major Words
1. DMIS Minor Words
2. Unsupported DMIS Major Words
3. Unsupported DMIS Minor Words
4. Keywords for code folding start
5. Corresponding keywords for code folding end

## `ecl`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `edifact`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool) — Whether to apply folding to document or not
- `lexer.edifact.highlight.un.all` (bool) — Whether to apply UN* highlighting to all UN segments, or just to UNH

## `eiffel`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `eiffelkw`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `erlang`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Erlang Reserved words
1. Erlang BIFs
2. Erlang Preprocessor
3. Erlang Module Attributes
4. Erlang Documentation
5. Erlang Documentation Macro

## `errorlist`

**Properties**

- `lexer.errorlist.value.separate` (bool) — For lines in the output pane that are matches from Find in Files or GCC-stylediagnostics, style the path and line number separately from the rest of theline with style 21 used for the rest of the line.This allows matched text to be more easily distinguished from its location.
- `lexer.errorlist.escape.sequences` (bool) — Set to 1 to interpret escape sequences.

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_ERR_DEFAULT` | diagnostic | Text |
| 1 | `SCE_ERR_PYTHON` | diagnostic | Python Error |
| 2 | `SCE_ERR_GCC` | diagnostic | GCC Error |
| 3 | `SCE_ERR_MS` | diagnostic | Microsoft Error |
| 4 | `SCE_ERR_CMD` | default | Command or return status |
| 5 | `SCE_ERR_BORLAND` | diagnostic | Borland error and warning messages |
| 6 | `SCE_ERR_PERL` | diagnostic | Perl error and warning messages |
| 7 | `SCE_ERR_NET` | diagnostic | .NET tracebacks |
| 8 | `SCE_ERR_LUA` | diagnostic | Lua error and warning messages |
| 9 | `SCE_ERR_CTAG` | diagnostic | ctags |
| 10 | `SCE_ERR_DIFF_CHANGED` | default | Diff changed ! |
| 11 | `SCE_ERR_DIFF_ADDITION` | default | Diff addition + |
| 12 | `SCE_ERR_DIFF_DELETION` | default | Diff deletion - |
| 13 | `SCE_ERR_DIFF_MESSAGE` | default | Diff message --- |
| 14 | `SCE_ERR_PHP` | diagnostic | PHP error |
| 15 | `SCE_ERR_ELF` | diagnostic | Essential Lahey Fortran 90 error |
| 16 | `SCE_ERR_IFC` | diagnostic | Intel Fortran Compiler error |
| 17 | `SCE_ERR_IFORT` | diagnostic | Intel Fortran Compiler v8.0 error/warning |
| 18 | `SCE_ERR_ABSF` | diagnostic | Absoft Pro Fortran 90/95 v8.2 error or warning |
| 19 | `SCE_ERR_TIDY` | diagnostic | HTML Tidy |
| 20 | `SCE_ERR_JAVA_STACK` | diagnostic | Java runtime stack trace |
| 21 | `SCE_ERR_VALUE` | default | Text matched with find in files and message part of GCC errors |
| 22 | `SCE_ERR_GCC_INCLUDED_FROM` | diagnostic | GCC showing include path to following error |
| 23 | `SCE_ERR_ESCSEQ` | escapesequence | Escape sequence |
| 24 | `SCE_ERR_ESCSEQ_UNKNOWN` | escapesequence | Escape sequence unknown |
| 25 | `SCE_ERR_GCC_EXCERPT` | diagnostic | GCC showing excerpt of code with pointer |
| 26 | `SCE_ERR_BASH` | diagnostic | Bash diagnostic |
| 40 | `SCE_ERR_ES_BLACK` | default | Black |
| 41 | `SCE_ERR_ES_RED` | default | Red |
| 42 | `SCE_ERR_ES_GREEN` | default | Green |
| 43 | `SCE_ERR_ES_BROWN` | default | Brown |
| 44 | `SCE_ERR_ES_BLUE` | default | Blue |
| 45 | `SCE_ERR_ES_MAGENTA` | default | Magenta |
| 46 | `SCE_ERR_ES_CYAN` | default | Cyan |
| 47 | `SCE_ERR_ES_GRAY` | default | Gray |
| 48 | `SCE_ERR_ES_DARK_GRAY` | default | Dark Gray |
| 49 | `SCE_ERR_ES_BRIGHT_RED` | default | Bright Red |
| 50 | `SCE_ERR_ES_BRIGHT_GREEN` | default | Bright Green |
| 51 | `SCE_ERR_ES_YELLOW` | default | Yellow |
| 52 | `SCE_ERR_ES_BRIGHT_BLUE` | default | Bright Blue |
| 53 | `SCE_ERR_ES_BRIGHT_MAGENTA` | default | Bright Magenta |
| 54 | `SCE_ERR_ES_BRIGHT_CYAN` | default | Bright Cyan |
| 55 | `SCE_ERR_ES_WHITE` | default | White |

## `escript`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Intrinsic functions
2. Extended and user defined functions

## `escseq`

**Properties**

- `lexer.escseq.colour.text` (bool) — Set to 1 to colour text following the escape sequences.

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_ESCSEQ_DEFAULT` | default | Default |
| 1 | `SCE_ESCSEQ_BLACK_DEFAULT` | default | Black Default |
| 2 | `SCE_ESCSEQ_RED_DEFAULT` | default | Red Default |
| 3 | `SCE_ESCSEQ_GREEN_DEFAULT` | default | Green Default |
| 4 | `SCE_ESCSEQ_YELLOW_DEFAULT` | default | Yellow Default |
| 5 | `SCE_ESCSEQ_BLUE_DEFAULT` | default | Blue Default |
| 6 | `SCE_ESCSEQ_MAGENTA_DEFAULT` | default | Magenta Default |
| 7 | `SCE_ESCSEQ_CYAN_DEFAULT` | default | Cyan Default |
| 8 | `SCE_ESCSEQ_WHITE_DEFAULT` | default | White Default |
| 9 | `SCE_ESCSEQ_DEFAULT_BLACK` | default | Default Black |
| 10 | `SCE_ESCSEQ_BLACK_BLACK` | default | Black Black |
| 11 | `SCE_ESCSEQ_RED_BLACK` | default | Red Black |
| 12 | `SCE_ESCSEQ_GREEN_BLACK` | default | Green Black |
| 13 | `SCE_ESCSEQ_YELLOW_BLACK` | default | Yellow Black |
| 14 | `SCE_ESCSEQ_BLUE_BLACK` | default | Blue Black |
| 15 | `SCE_ESCSEQ_MAGENTA_BLACK` | default | Magenta Black |
| 16 | `SCE_ESCSEQ_CYAN_BLACK` | default | Cyan Black |
| 17 | `SCE_ESCSEQ_WHITE_BLACK` | default | White Black |
| 18 | `SCE_ESCSEQ_DEFAULT_RED` | default | Default Red |
| 19 | `SCE_ESCSEQ_BLACK_RED` | default | Black Red |
| 20 | `SCE_ESCSEQ_RED_RED` | default | Red Red |
| 21 | `SCE_ESCSEQ_GREEN_RED` | default | Green Red |
| 22 | `SCE_ESCSEQ_YELLOW_RED` | default | Yellow Red |
| 23 | `SCE_ESCSEQ_BLUE_RED` | default | Blue Red |
| 24 | `SCE_ESCSEQ_MAGENTA_RED` | default | Magenta Red |
| 25 | `SCE_ESCSEQ_CYAN_RED` | default | Cyan Red |
| 26 | `SCE_ESCSEQ_WHITE_RED` | default | White Red |
| 27 | `SCE_ESCSEQ_DEFAULT_GREEN` | default | Default Green |
| 28 | `SCE_ESCSEQ_BLACK_GREEN` | default | Black Green |
| 29 | `SCE_ESCSEQ_RED_GREEN` | default | Red Green |
| 30 | `SCE_ESCSEQ_GREEN_GREEN` | default | Green Green |
| 40 | `SCE_ESCSEQ_YELLOW_GREEN` | default | Yellow Green |
| 41 | `SCE_ESCSEQ_BLUE_GREEN` | default | Blue Green |
| 42 | `SCE_ESCSEQ_MAGENTA_GREEN` | default | Magenta Green |
| 43 | `SCE_ESCSEQ_CYAN_GREEN` | default | Cyan Green |
| 44 | `SCE_ESCSEQ_WHITE_GREEN` | default | White Green |
| 45 | `SCE_ESCSEQ_DEFAULT_YELLOW` | default | Default Yellow |
| 46 | `SCE_ESCSEQ_BLACK_YELLOW` | default | Black Yellow |
| 47 | `SCE_ESCSEQ_RED_YELLOW` | default | Red Yellow |
| 48 | `SCE_ESCSEQ_GREEN_YELLOW` | default | Green Yellow |
| 49 | `SCE_ESCSEQ_YELLOW_YELLOW` | default | Yellow Yellow |
| 50 | `SCE_ESCSEQ_BLUE_YELLOW` | default | Blue Yellow |
| 51 | `SCE_ESCSEQ_MAGENTA_YELLOW` | default | Magenta Yellow |
| 52 | `SCE_ESCSEQ_CYAN_YELLOW` | default | Cyan Yellow |
| 53 | `SCE_ESCSEQ_WHITE_YELLOW` | default | White Yellow |
| 54 | `SCE_ESCSEQ_DEFAULT_BLUE` | default | Default Blue |
| 55 | `SCE_ESCSEQ_BLACK_BLUE` | default | Black Blue |
| 56 | `SCE_ESCSEQ_RED_BLUE` | default | Red Blue |
| 57 | `SCE_ESCSEQ_GREEN_BLUE` | default | Green Blue |
| 58 | `SCE_ESCSEQ_YELLOW_BLUE` | default | Yellow Blue |
| 59 | `SCE_ESCSEQ_BLUE_BLUE` | default | Blue Blue |
| 60 | `SCE_ESCSEQ_MAGENTA_BLUE` | default | Magenta Blue |
| 61 | `SCE_ESCSEQ_CYAN_BLUE` | default | Cyan Blue |
| 62 | `SCE_ESCSEQ_WHITE_BLUE` | default | White Blue |
| 63 | `SCE_ESCSEQ_DEFAULT_MAGENTA` | default | Default Magenta |
| 64 | `SCE_ESCSEQ_BLACK_MAGENTA` | default | Black Magenta |
| 65 | `SCE_ESCSEQ_RED_MAGENTA` | default | Red Magenta |
| 66 | `SCE_ESCSEQ_GREEN_MAGENTA` | default | Green Magenta |
| 67 | `SCE_ESCSEQ_YELLOW_MAGENTA` | default | Yellow Magenta |
| 68 | `SCE_ESCSEQ_BLUE_MAGENTA` | default | Blue Magenta |
| 69 | `SCE_ESCSEQ_MAGENTA_MAGENTA` | default | Magenta Magenta |
| 70 | `SCE_ESCSEQ_CYAN_MAGENTA` | default | Cyan Magenta |
| 71 | `SCE_ESCSEQ_WHITE_MAGENTA` | default | White Magenta |
| 72 | `SCE_ESCSEQ_DEFAULT_CYAN` | default | Default Cyan |
| 73 | `SCE_ESCSEQ_BLACK_CYAN` | default | Black Cyan |
| 74 | `SCE_ESCSEQ_RED_CYAN` | default | Red Cyan |
| 75 | `SCE_ESCSEQ_GREEN_CYAN` | default | Green Cyan |
| 76 | `SCE_ESCSEQ_YELLOW_CYAN` | default | Yellow Cyan |
| 77 | `SCE_ESCSEQ_BLUE_CYAN` | default | Blue Cyan |
| 78 | `SCE_ESCSEQ_MAGENTA_CYAN` | default | Magenta Cyan |
| 79 | `SCE_ESCSEQ_CYAN_CYAN` | default | Cyan Cyan |
| 80 | `SCE_ESCSEQ_WHITE_CYAN` | default | White Cyan |
| 81 | `SCE_ESCSEQ_DEFAULT_WHITE` | default | Default White |
| 82 | `SCE_ESCSEQ_BLACK_WHITE` | default | Black White |
| 83 | `SCE_ESCSEQ_RED_WHITE` | default | Red White |
| 84 | `SCE_ESCSEQ_GREEN_WHITE` | default | Green White |
| 85 | `SCE_ESCSEQ_YELLOW_WHITE` | default | Yellow White |
| 86 | `SCE_ESCSEQ_BLUE_WHITE` | default | Blue White |
| 87 | `SCE_ESCSEQ_MAGENTA_WHITE` | default | Magenta White |
| 88 | `SCE_ESCSEQ_CYAN_WHITE` | default | Cyan White |
| 89 | `SCE_ESCSEQ_WHITE_WHITE` | default | White White |
| 90 | `SCE_ESCSEQ_BOLD_DEFAULT` | default | Bold Default |
| 91 | `SCE_ESCSEQ_BOLD_BLACK_DEFAULT` | default | Bold Black Default |
| 92 | `SCE_ESCSEQ_BOLD_RED_DEFAULT` | default | Bold Red Default |
| 93 | `SCE_ESCSEQ_BOLD_GREEN_DEFAULT` | default | Bold Green Default |
| 94 | `SCE_ESCSEQ_BOLD_YELLOW_DEFAULT` | default | Bold Yellow Default |
| 95 | `SCE_ESCSEQ_BOLD_BLUE_DEFAULT` | default | Bold Blue Default |
| 96 | `SCE_ESCSEQ_BOLD_MAGENTA_DEFAULT` | default | Bold Magenta Default |
| 97 | `SCE_ESCSEQ_BOLD_CYAN_DEFAULT` | default | Bold Cyan Default |
| 98 | `SCE_ESCSEQ_BOLD_WHITE_DEFAULT` | default | Bold White Default |
| 99 | `SCE_ESCSEQ_BOLD_DEFAULT_BLACK` | default | Bold Default Black |
| 100 | `SCE_ESCSEQ_BOLD_BLACK_BLACK` | default | Bold Black Black |
| 101 | `SCE_ESCSEQ_BOLD_RED_BLACK` | default | Bold Red Black |
| 102 | `SCE_ESCSEQ_BOLD_GREEN_BLACK` | default | Bold Green Black |
| 103 | `SCE_ESCSEQ_BOLD_YELLOW_BLACK` | default | Bold Yellow Black |
| 104 | `SCE_ESCSEQ_BOLD_BLUE_BLACK` | default | Bold Blue Black |
| 105 | `SCE_ESCSEQ_BOLD_MAGENTA_BLACK` | default | Bold Magenta Black |
| 106 | `SCE_ESCSEQ_BOLD_CYAN_BLACK` | default | Bold Cyan Black |
| 107 | `SCE_ESCSEQ_BOLD_WHITE_BLACK` | default | Bold White Black |
| 108 | `SCE_ESCSEQ_BOLD_DEFAULT_RED` | default | Bold Default Red |
| 109 | `SCE_ESCSEQ_BOLD_BLACK_RED` | default | Bold Black Red |
| 110 | `SCE_ESCSEQ_BOLD_RED_RED` | default | Bold Red Red |
| 111 | `SCE_ESCSEQ_BOLD_GREEN_RED` | default | Bold Green Red |
| 112 | `SCE_ESCSEQ_BOLD_YELLOW_RED` | default | Bold Yellow Red |
| 113 | `SCE_ESCSEQ_BOLD_BLUE_RED` | default | Bold Blue Red |
| 114 | `SCE_ESCSEQ_BOLD_MAGENTA_RED` | default | Bold Magenta Red |
| 115 | `SCE_ESCSEQ_BOLD_CYAN_RED` | default | Bold Cyan Red |
| 116 | `SCE_ESCSEQ_BOLD_WHITE_RED` | default | Bold White Red |
| 117 | `SCE_ESCSEQ_BOLD_DEFAULT_GREEN` | default | Bold Default Green |
| 118 | `SCE_ESCSEQ_BOLD_BLACK_GREEN` | default | Bold Black Green |
| 119 | `SCE_ESCSEQ_BOLD_RED_GREEN` | default | Bold Red Green |
| 120 | `SCE_ESCSEQ_BOLD_GREEN_GREEN` | default | Bold Green Green |
| 121 | `SCE_ESCSEQ_BOLD_YELLOW_GREEN` | default | Bold Yellow Green |
| 122 | `SCE_ESCSEQ_BOLD_BLUE_GREEN` | default | Bold Blue Green |
| 123 | `SCE_ESCSEQ_BOLD_MAGENTA_GREEN` | default | Bold Magenta Green |
| 124 | `SCE_ESCSEQ_BOLD_CYAN_GREEN` | default | Bold Cyan Green |
| 125 | `SCE_ESCSEQ_BOLD_WHITE_GREEN` | default | Bold White Green |
| 126 | `SCE_ESCSEQ_BOLD_DEFAULT_YELLOW` | default | Bold Default Yellow |
| 127 | `SCE_ESCSEQ_BOLD_BLACK_YELLOW` | default | Bold Black Yellow |
| 128 | `SCE_ESCSEQ_BOLD_RED_YELLOW` | default | Bold Red Yellow |
| 129 | `SCE_ESCSEQ_BOLD_GREEN_YELLOW` | default | Bold Green Yellow |
| 130 | `SCE_ESCSEQ_BOLD_YELLOW_YELLOW` | default | Bold Yellow Yellow |
| 131 | `SCE_ESCSEQ_BOLD_BLUE_YELLOW` | default | Bold Blue Yellow |
| 132 | `SCE_ESCSEQ_BOLD_MAGENTA_YELLOW` | default | Bold Magenta Yellow |
| 133 | `SCE_ESCSEQ_BOLD_CYAN_YELLOW` | default | Bold Cyan Yellow |
| 134 | `SCE_ESCSEQ_BOLD_WHITE_YELLOW` | default | Bold White Yellow |
| 135 | `SCE_ESCSEQ_BOLD_DEFAULT_BLUE` | default | Bold Default Blue |
| 136 | `SCE_ESCSEQ_BOLD_BLACK_BLUE` | default | Bold Black Blue |
| 137 | `SCE_ESCSEQ_BOLD_RED_BLUE` | default | Bold Red Blue |
| 138 | `SCE_ESCSEQ_BOLD_GREEN_BLUE` | default | Bold Green Blue |
| 139 | `SCE_ESCSEQ_BOLD_YELLOW_BLUE` | default | Bold Yellow Blue |
| 140 | `SCE_ESCSEQ_BOLD_BLUE_BLUE` | default | Bold Blue Blue |
| 141 | `SCE_ESCSEQ_BOLD_MAGENTA_BLUE` | default | Bold Magenta Blue |
| 142 | `SCE_ESCSEQ_BOLD_CYAN_BLUE` | default | Bold Cyan Blue |
| 143 | `SCE_ESCSEQ_BOLD_WHITE_BLUE` | default | Bold White Blue |
| 144 | `SCE_ESCSEQ_BOLD_DEFAULT_MAGENTA` | default | Bold Default Magenta |
| 145 | `SCE_ESCSEQ_BOLD_BLACK_MAGENTA` | default | Bold Black Magenta |
| 146 | `SCE_ESCSEQ_BOLD_RED_MAGENTA` | default | Bold Red Magenta |
| 147 | `SCE_ESCSEQ_BOLD_GREEN_MAGENTA` | default | Bold Green Magenta |
| 148 | `SCE_ESCSEQ_BOLD_YELLOW_MAGENTA` | default | Bold Yellow Magenta |
| 149 | `SCE_ESCSEQ_BOLD_BLUE_MAGENTA` | default | Bold Blue Magenta |
| 150 | `SCE_ESCSEQ_BOLD_MAGENTA_MAGENTA` | default | Bold Magenta Magenta |
| 151 | `SCE_ESCSEQ_BOLD_CYAN_MAGENTA` | default | Bold Cyan Magenta |
| 152 | `SCE_ESCSEQ_BOLD_WHITE_MAGENTA` | default | Bold White Magenta |
| 153 | `SCE_ESCSEQ_BOLD_DEFAULT_CYAN` | default | Bold Default Cyan |
| 154 | `SCE_ESCSEQ_BOLD_BLACK_CYAN` | default | Bold Black Cyan |
| 155 | `SCE_ESCSEQ_BOLD_RED_CYAN` | default | Bold Red Cyan |
| 156 | `SCE_ESCSEQ_BOLD_GREEN_CYAN` | default | Bold Green Cyan |
| 157 | `SCE_ESCSEQ_BOLD_YELLOW_CYAN` | default | Bold Yellow Cyan |
| 158 | `SCE_ESCSEQ_BOLD_BLUE_CYAN` | default | Bold Blue Cyan |
| 159 | `SCE_ESCSEQ_BOLD_MAGENTA_CYAN` | default | Bold Magenta Cyan |
| 160 | `SCE_ESCSEQ_BOLD_CYAN_CYAN` | default | Bold Cyan Cyan |
| 161 | `SCE_ESCSEQ_BOLD_WHITE_CYAN` | default | Bold White Cyan |
| 162 | `SCE_ESCSEQ_BOLD_DEFAULT_WHITE` | default | Bold Default White |
| 163 | `SCE_ESCSEQ_BOLD_BLACK_WHITE` | default | Bold Black White |
| 164 | `SCE_ESCSEQ_BOLD_RED_WHITE` | default | Bold Red White |
| 165 | `SCE_ESCSEQ_BOLD_GREEN_WHITE` | default | Bold Green White |
| 166 | `SCE_ESCSEQ_BOLD_YELLOW_WHITE` | default | Bold Yellow White |
| 167 | `SCE_ESCSEQ_BOLD_BLUE_WHITE` | default | Bold Blue White |
| 168 | `SCE_ESCSEQ_BOLD_MAGENTA_WHITE` | default | Bold Magenta White |
| 169 | `SCE_ESCSEQ_BOLD_CYAN_WHITE` | default | Bold Cyan White |
| 170 | `SCE_ESCSEQ_BOLD_WHITE_WHITE` | default | Bold White White |
| 171 | `SCE_ESCSEQ_IDENTIFIER` | default | Sequence Identifier |
| 172 | `SCE_ESCSEQ_UNKNOWN` | default | Sequence Unknown |

## `f77`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Intrinsic functions
2. Extended and user defined functions

## `flagship`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords Commands
1. Std Library Functions
2. Procedure, return, exit
3. Class (oop)
4. Doxygen keywords

## `forth`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. control keywords
1. keywords
2. definition words
3. prewords with one argument
4. prewords with two arguments
5. string definition keywords

## `fortran`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Intrinsic functions
2. Extended and user defined functions

## `freebasic`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.basic.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.basic.comment.explicit` (bool) — This option enables folding explicit fold points when using the Basic lexer. Explicit fold points allows adding extra folding by placing a ;{ (BB/PB) or '{ (FB) comment at the start and a ;} (BB/PB) or '} (FB) at the end of a section that should be folded.
- `fold.basic.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard ;{ (BB/PB) or '{ (FB).
- `fold.basic.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard ;} (BB/PB) or '} (FB).
- `fold.basic.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)

**Word lists** (slot order)

0. FreeBasic Keywords
1. FreeBasic PreProcessor Keywords
2. user defined 1
3. user defined 2

## `fsharp`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.compact` (bool)
- `fold.comment` (bool) — Setting this option to 0 disables comment folding in F# files.
- `fold.fsharp.comment.stream` (bool) — Setting this option to 0 disables folding of ML-style comments in F# files when fold.comment=1.
- `fold.fsharp.comment.multiline` (bool) — Setting this option to 0 disables folding of grouped line comments in F# files when fold.comment=1.
- `fold.fsharp.preprocessor` (bool) — Setting this option to 1 enables folding of F# compiler directives.
- `fold.fsharp.quotes` (bool) — Setting this option to 1 enables folding of multi-line strings in F# files.
- `fold.fsharp.imports` (bool) — Setting this option to 0 disables folding of F# import declarations.

**Word lists** (slot order)

0. standard language keywords
1. core functions, including those in the FSharp.Collections namespace
2. built-in types, core namespaces, modules
3. optional
4. optional

## `gap`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords 1
1. Keywords 2
2. Keywords 3 (unused)
3. Keywords 4 (unused)

## `gdscript`

**Properties**

- `lexer.gdscript.whinge.level` (int) — For GDScript code, checks whether indenting is consistent. The default, 0 turns off indentation checking, 1 checks whether each line is potentially inconsistent with the previous line, 2 checks whether any space characters occur before a tab character in the indentation, 3 checks whether any spaces are in the indentation, and 4 checks for any tab characters in the indentation. 1 is a good level to use.
- `lexer.gdscript.literals.binary` (bool) — Set to 0 to not recognise binary and octal literals: 0b1011 0o712.
- `lexer.gdscript.strings.over.newline` (bool) — Set to 1 to allow strings to span newline characters.
- `lexer.gdscript.keywords2.no.sub.identifiers` (bool) — When enabled, it will not style keywords2 items that are used as a sub-identifier. Example: when set, will not highlight "foo.open" when "open" is a keywords2 item.
- `fold` (bool)
- `fold.gdscript.quotes` (bool) — This option enables folding multi-line quoted strings when using the GDScript lexer.
- `fold.compact` (bool)
- `lexer.gdscript.unicode.identifiers` (bool) — Set to 0 to not recognise Unicode identifiers.

**Word lists** (slot order)

0. Keywords
1. Highlighted identifiers
2. Sub-Style Bases:
3. 11

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_GD_DEFAULT` | default | White space |
| 1 | `SCE_GD_COMMENTLINE` | comment line | Comment |
| 2 | `SCE_GD_NUMBER` | literal numeric | Number |
| 3 | `SCE_GD_STRING` | literal string | String |
| 4 | `SCE_GD_CHARACTER` | literal string | Single quoted string |
| 5 | `SCE_GD_WORD` | keyword | Keyword |
| 6 | `SCE_GD_TRIPLE` | literal string | Triple quotes |
| 7 | `SCE_GD_TRIPLEDOUBLE` | literal string | Triple double quotes |
| 8 | `SCE_GD_CLASSNAME` | identifier | Class name definition |
| 9 | `SCE_GD_FUNCNAME` | identifier | Function or method name definition |
| 10 | `SCE_GD_OPERATOR` | operator | Operators |
| 11 | `SCE_GD_IDENTIFIER` | identifier | Identifiers |
| 12 | `SCE_GD_COMMENTBLOCK` | comment | Comment-blocks |
| 13 | `SCE_GD_STRINGEOL` | error literal string | End of line where string is not closed |
| 14 | `SCE_GD_WORD2` | identifier | Highlighted identifiers |
| 15 | `SCE_GD_ANNOTATION` | annotation | Annotations |
| 16 | `SCE_GD_NODEPATH` | path | Node path |

## `gui4cli`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Globals
1. Events
2. Attributes
3. Control
4. Commands

## `haskell`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `lexer.haskell.allow.hash` (bool) — Set to 0 to disallow the '#' character at the end of identifiers and literals with the haskell lexer (GHC -XMagicHash extension)
- `lexer.haskell.allow.quotes` (bool) — Set to 0 to disable highlighting of Template Haskell name quotations and promoted constructors (GHC -XTemplateHaskell and -XDataKinds extensions)
- `lexer.haskell.allow.questionmark` (bool) — Set to 1 to allow the '?' character at the start of identifiers with the haskell lexer (GHC & Hugs -XImplicitParams extension)
- `lexer.haskell.import.safe` (bool) — Set to 0 to disallow "safe" keyword in imports (GHC -XSafe, -XTrustworthy, -XUnsafe extensions)
- `lexer.haskell.cpp` (bool) — Set to 0 to disable C-preprocessor highlighting (-XCPP extension)
- `styling.within.preprocessor` (bool) — For Haskell code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).
- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.haskell.imports` (bool) — Set to 1 to enable folding of import declarations

**Word lists** (slot order)

0. Keywords
1. FFI
2. Reserved operators

## `hollywood`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.compact` (bool)

**Word lists** (slot order)

0. Hollywood keywords
1. Hollywood standard API functions
2. Hollywood plugin API functions
3. Hollywood plugin methods

## `hypertext`

**Properties**

- `asp.default.language` (int) — Script in ASP code is initially assumed to be in JavaScript. To change this to VBScript set asp.default.language to 2. Python is 3.
- `html.tags.case.sensitive` (bool) — For XML and HTML, setting this property to 1 will make tags match in a case sensitive way which is the expected behaviour for XML and XHTML.
- `lexer.xml.allow.scripts` (bool) — Set to 0 to disable scripts in XML.
- `lexer.xml.allow.php` (int) — Set to 0 to disable PHP in XML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.allow.php` (int) — Set to 0 to disable PHP in HTML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.mako` (bool) — Set to 1 to enable the mako template language.
- `lexer.html.django` (bool) — Set to 1 to enable the django template language.
- `lexer.xml.allow.asp` (bool) — Set to 0 to disable ASP in XML.
- `lexer.html.allow.asp` (bool) — Set to 0 to disable ASP in HTML.
- `fold` (bool)
- `fold.html` (bool) — Folding is turned on or off for HTML and XML files with this option. The fold option must also be on for folding to occur.
- `fold.html.preprocessor` (bool) — Folding is turned on or off for scripts embedded in HTML files with this option. The default is on.
- `fold.compact` (bool)
- `fold.hypertext.comment` (bool) — Allow folding for comments in scripts embedded in HTML. The default is off.
- `fold.hypertext.heredoc` (bool) — Allow folding for heredocs in scripts embedded in HTML. The default is off.
- `fold.xml.at.tag.open` (bool) — Enable folding for XML at the start of open tag. The default is off.

**Word lists** (slot order)

0. HTML elements and attributes
1. JavaScript keywords
2. VBScript keywords
3. Python keywords
4. PHP keywords
5. SGML and DTD keywords
6. Sub-Style Bases:
7. 46
8. 61
9. 74
10. 96
11. 121

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_H_DEFAULT` | default | Text |
| 1 | `SCE_H_TAG` | tag | Tags |
| 2 | `SCE_H_TAGUNKNOWN` | error tag | Unknown Tags |
| 3 | `SCE_H_ATTRIBUTE` | attribute | Attributes |
| 4 | `SCE_H_ATTRIBUTEUNKNOWN` | error attribute | Unknown Attributes |
| 5 | `SCE_H_NUMBER` | literal numeric | Numbers |
| 6 | `SCE_H_DOUBLESTRING` | literal string | Double quoted strings |
| 7 | `SCE_H_SINGLESTRING` | literal string | Single quoted strings |
| 8 | `SCE_H_OTHER` | tag operator | Other inside tag, including space and '=' |
| 9 | `SCE_H_COMMENT` | comment | Comment |
| 10 | `SCE_H_ENTITY` | literal | Entities |
| 11 | `SCE_H_TAGEND` | tag | XML style tag ends '/>' |
| 12 | `SCE_H_XMLSTART` | identifier | XML identifier start '<?' |
| 13 | `SCE_H_XMLEND` | identifier | XML identifier end '?>' |
| 14 | `SCE_H_SCRIPT` | error | Internal state which should never be visible |
| 15 | `SCE_H_ASP` | preprocessor | ASP <% ... %> |
| 16 | `SCE_H_ASPAT` | preprocessor | ASP <%@ ... %> |
| 17 | `SCE_H_CDATA` | literal | CDATA |
| 18 | `SCE_H_QUESTION` | preprocessor | PHP |
| 19 | `SCE_H_VALUE` | literal string | Unquoted values |
| 20 | `SCE_H_XCCOMMENT` | comment | ASP.NET, JSP Comment <%-- ... --%> |
| 21 | `SCE_H_SGML_DEFAULT` | default | SGML tags <! ... > |
| 22 | `SCE_H_SGML_COMMAND` | preprocessor | SGML command |
| 23 | `SCE_H_SGML_1ST_PARAM` | preprocessor | SGML 1st param |
| 24 | `SCE_H_SGML_DOUBLESTRING` | literal string | SGML double string |
| 25 | `SCE_H_SGML_SIMPLESTRING` | literal string | SGML single string |
| 26 | `SCE_H_SGML_ERROR` | error | SGML error |
| 27 | `SCE_H_SGML_SPECIAL` | literal | SGML special (#XXXX type) |
| 28 | `SCE_H_SGML_ENTITY` | literal | SGML entity |
| 29 | `SCE_H_SGML_COMMENT` | comment | SGML comment |
| 30 | `SCE_H_SGML_1ST_PARAM_COMMENT` | error comment | SGML first parameter - lexer internal. It is an error if any text is in this style. |
| 31 | `SCE_H_SGML_BLOCK_DEFAULT` | default | SGML block |
| 40 | `SCE_HJ_START` | client javascript default | JS Start - allows eol filled background to not start on same line as SCRIPT tag |
| 41 | `SCE_HJ_DEFAULT` | client javascript default | JS Default |
| 42 | `SCE_HJ_COMMENT` | client javascript comment | JS Comment |
| 43 | `SCE_HJ_COMMENTLINE` | client javascript comment line | JS Line Comment |
| 44 | `SCE_HJ_COMMENTDOC` | client javascript comment documentation | JS Doc comment |
| 45 | `SCE_HJ_NUMBER` | client javascript literal numeric | JS Number |
| 46 | `SCE_HJ_WORD` | client javascript identifier | JS Word |
| 47 | `SCE_HJ_KEYWORD` | client javascript keyword | JS Keyword |
| 48 | `SCE_HJ_DOUBLESTRING` | client javascript literal string | JS Double quoted string |
| 49 | `SCE_HJ_SINGLESTRING` | client javascript literal string | JS Single quoted string |
| 50 | `SCE_HJ_SYMBOLS` | client javascript operator | JS Symbols |
| 51 | `SCE_HJ_STRINGEOL` | client javascript error literal string | JavaScript EOL |
| 52 | `SCE_HJ_REGEX` | client javascript literal regex | JavaScript RegEx |
| 53 | `SCE_HJ_TEMPLATELITERAL` | client javascript literal template | JS Template Literal |
| 55 | `SCE_HJA_START` | server javascript default | JS Start - allows eol filled background to not start on same line as SCRIPT tag |
| 56 | `SCE_HJA_DEFAULT` | server javascript default | JS Default |
| 57 | `SCE_HJA_COMMENT` | server javascript comment | JS Comment |
| 58 | `SCE_HJA_COMMENTLINE` | server javascript comment line | JS Line Comment |
| 59 | `SCE_HJA_COMMENTDOC` | server javascript comment documentation | JS Doc comment |
| 60 | `SCE_HJA_NUMBER` | server javascript literal numeric | JS Number |
| 61 | `SCE_HJA_WORD` | server javascript identifier | JS Word |
| 62 | `SCE_HJA_KEYWORD` | server javascript keyword | JS Keyword |
| 63 | `SCE_HJA_DOUBLESTRING` | server javascript literal string | JS Double quoted string |
| 64 | `SCE_HJA_SINGLESTRING` | server javascript literal string | JS Single quoted string |
| 65 | `SCE_HJA_SYMBOLS` | server javascript operator | JS Symbols |
| 66 | `SCE_HJA_STRINGEOL` | server javascript error literal string | JavaScript EOL |
| 67 | `SCE_HJA_REGEX` | server javascript literal regex | JavaScript RegEx |
| 68 | `SCE_HJA_TEMPLATELITERAL` | server javascript literal template | JS Template Literal |
| 70 | `SCE_HB_START` | client basic default | Start |
| 71 | `SCE_HB_DEFAULT` | client basic default | Default |
| 72 | `SCE_HB_COMMENTLINE` | client basic comment line | Comment |
| 73 | `SCE_HB_NUMBER` | client basic literal numeric | Number |
| 74 | `SCE_HB_WORD` | client basic keyword | KeyWord |
| 75 | `SCE_HB_STRING` | client basic literal string | String |
| 76 | `SCE_HB_IDENTIFIER` | client basic identifier | Identifier |
| 77 | `SCE_HB_STRINGEOL` | client basic literal string | Unterminated string |
| 80 | `SCE_HBA_START` | server basic default | Start |
| 81 | `SCE_HBA_DEFAULT` | server basic default | Default |
| 82 | `SCE_HBA_COMMENTLINE` | server basic comment line | Comment |
| 83 | `SCE_HBA_NUMBER` | server basic literal numeric | Number |
| 84 | `SCE_HBA_WORD` | server basic keyword | KeyWord |
| 85 | `SCE_HBA_STRING` | server basic literal string | String |
| 86 | `SCE_HBA_IDENTIFIER` | server basic identifier | Identifier |
| 87 | `SCE_HBA_STRINGEOL` | server basic literal string | Unterminated string |
| 90 | `SCE_HP_START` | client python default | Embedded Python |
| 91 | `SCE_HP_DEFAULT` | client python default | Embedded Python |
| 92 | `SCE_HP_COMMENTLINE` | client python comment line | Comment |
| 93 | `SCE_HP_NUMBER` | client python literal numeric | Number |
| 94 | `SCE_HP_STRING` | client python literal string | String |
| 95 | `SCE_HP_CHARACTER` | client python literal string character | Single quoted string |
| 96 | `SCE_HP_WORD` | client python keyword | Keyword |
| 97 | `SCE_HP_TRIPLE` | client python literal string | Triple quotes |
| 98 | `SCE_HP_TRIPLEDOUBLE` | client python literal string | Triple double quotes |
| 99 | `SCE_HP_CLASSNAME` | client python identifier | Class name definition |
| 100 | `SCE_HP_DEFNAME` | client python identifier | Function or method name definition |
| 101 | `SCE_HP_OPERATOR` | client python operator | Operators |
| 102 | `SCE_HP_IDENTIFIER` | client python identifier | Identifiers |
| 104 | `SCE_HPHP_COMPLEX_VARIABLE` | server php identifier | PHP complex variable |
| 105 | `SCE_HPA_START` | server python default | ASP Python |
| 106 | `SCE_HPA_DEFAULT` | server python default | ASP Python |
| 107 | `SCE_HPA_COMMENTLINE` | server python comment line | Comment |
| 108 | `SCE_HPA_NUMBER` | server python literal numeric | Number |
| 109 | `SCE_HPA_STRING` | server python literal string | String |
| 110 | `SCE_HPA_CHARACTER` | server python literal string character | Single quoted string |
| 111 | `SCE_HPA_WORD` | server python keyword | Keyword |
| 112 | `SCE_HPA_TRIPLE` | server python literal string | Triple quotes |
| 113 | `SCE_HPA_TRIPLEDOUBLE` | server python literal string | Triple double quotes |
| 114 | `SCE_HPA_CLASSNAME` | server python identifier | Class name definition |
| 115 | `SCE_HPA_DEFNAME` | server python identifier | Function or method name definition |
| 116 | `SCE_HPA_OPERATOR` | server python operator | Operators |
| 117 | `SCE_HPA_IDENTIFIER` | server python identifier | Identifiers |
| 118 | `SCE_HPHP_DEFAULT` | server php default | Default |
| 119 | `SCE_HPHP_HSTRING` | server php literal string | Double quoted String |
| 120 | `SCE_HPHP_SIMPLESTRING` | server php literal string | Single quoted string |
| 121 | `SCE_HPHP_WORD` | server php keyword | Keyword |
| 122 | `SCE_HPHP_NUMBER` | server php literal numeric | Number |
| 123 | `SCE_HPHP_VARIABLE` | server php identifier | Variable |
| 124 | `SCE_HPHP_COMMENT` | server php comment | Comment |
| 125 | `SCE_HPHP_COMMENTLINE` | server php comment line | One line comment |
| 126 | `SCE_HPHP_HSTRING_VARIABLE` | server php literal string identifier | PHP variable in double quoted string |
| 127 | `SCE_HPHP_OPERATOR` | server php operator | PHP operator |

## `inno`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Sections
1. Keywords
2. Parameters
3. Preprocessor directives
4. Pascal keywords
5. User defined keywords

## `json`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `lexer.json.escape.sequence` (bool) — Set to 1 to enable highlighting of escape sequences in strings
- `lexer.json.allow.comments` (bool) — Set to 1 to enable highlighting of line/block comments in JSON
- `fold.compact` (bool)
- `fold` (bool)

**Word lists** (slot order)

0. JSON Keywords
1. JSON-LD Keywords

## `julia`

**Properties**

- `fold` (bool)
- `fold.compact` (bool)
- `fold.comment` (bool)
- `fold.julia.docstring` (bool) — Fold multiline triple-doublequote strings, usually used to document a function or type above the definition.
- `fold.julia.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `lexer.julia.highlight.typeannotation` (bool) — This option enables highlighting of the type identifier after `::`.
- `lexer.julia.highlight.lexerror` (bool) — This option enables highlighting of syntax error int character or number definition.

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Built in types
2. Other keywords
3. Built in functions

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_JULIA_DEFAULT` | default | White space |
| 1 | `SCE_JULIA_COMMENT` | comment | Comment |
| 2 | `SCE_JULIA_NUMBER` | literal numeric | Number |
| 3 | `SCE_JULIA_KEYWORD1` | keyword | Reserved keywords |
| 4 | `SCE_JULIA_KEYWORD2` | identifier | Builtin type names |
| 5 | `SCE_JULIA_KEYWORD3` | identifier | Constants |
| 6 | `SCE_JULIA_CHAR` | literal string character | Single quoted string |
| 7 | `SCE_JULIA_OPERATOR` | operator | Operator |
| 8 | `SCE_JULIA_BRACKET` | bracket operator | Bracket operator |
| 9 | `SCE_JULIA_IDENTIFIER` | identifier | Identifier |
| 10 | `SCE_JULIA_STRING` | literal string | Double quoted String |
| 11 | `SCE_JULIA_SYMBOL` | literal string symbol | Symbol |
| 12 | `SCE_JULIA_MACRO` | macro preprocessor | Macro |
| 13 | `SCE_JULIA_STRINGINTERP` | literal string interpolated | String interpolation |
| 14 | `SCE_JULIA_DOCSTRING` | literal string documentation | Docstring |
| 15 | `SCE_JULIA_STRINGLITERAL` | literal string | String literal prefix |
| 16 | `SCE_JULIA_COMMAND` | literal string command | Command |
| 17 | `SCE_JULIA_COMMANDLITERAL` | literal string command | Command literal prefix |
| 18 | `SCE_JULIA_TYPEANNOT` | identifier type | Type annotation identifier |
| 19 | `SCE_JULIA_LEXERROR` | lexer error | Lexing error |
| 20 | `SCE_JULIA_KEYWORD4` | identifier | Builtin function names |
| 21 | `SCE_JULIA_TYPEOPERATOR` | operator type | Type annotation operator |

## `kvirc`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. primary
1. function_keywords

## `lisp`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Functions and special operators
1. Keywords

## `literatehaskell`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `lexer.haskell.allow.hash` (bool) — Set to 0 to disallow the '#' character at the end of identifiers and literals with the haskell lexer (GHC -XMagicHash extension)
- `lexer.haskell.allow.quotes` (bool) — Set to 0 to disable highlighting of Template Haskell name quotations and promoted constructors (GHC -XTemplateHaskell and -XDataKinds extensions)
- `lexer.haskell.allow.questionmark` (bool) — Set to 1 to allow the '?' character at the start of identifiers with the haskell lexer (GHC & Hugs -XImplicitParams extension)
- `lexer.haskell.import.safe` (bool) — Set to 0 to disallow "safe" keyword in imports (GHC -XSafe, -XTrustworthy, -XUnsafe extensions)
- `lexer.haskell.cpp` (bool) — Set to 0 to disable C-preprocessor highlighting (-XCPP extension)
- `styling.within.preprocessor` (bool) — For Haskell code, determines whether all preprocessor code is styled in the preprocessor style (0, the default) or only from the initial # to the end of the command word(1).
- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.haskell.imports` (bool) — Set to 1 to enable folding of import declarations

**Word lists** (slot order)

0. Keywords
1. FFI
2. Reserved operators

## `lout`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Predefined identifiers
1. Predefined delimiters
2. Predefined keywords

## `lua`

**Properties**

- `fold.compact` (bool)

**Word lists** (slot order)

0. Keywords
1. Basic functions
2. String, (table) & math functions
3. (coroutines), I/O & system facilities
4. user1
5. user2
6. user3
7. user4
8. Sub-Style Bases:
9. 11

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_LUA_DEFAULT` | default | White space: Visible only in View Whitespace mode (or if it has a back colour) |
| 1 | `SCE_LUA_COMMENT` | comment | Block comment (Lua 5.0) |
| 2 | `SCE_LUA_COMMENTLINE` | comment line | Line comment |
| 3 | `SCE_LUA_COMMENTDOC` | comment documentation | Doc comment |
| 4 | `SCE_LUA_NUMBER` | literal numeric | Number |
| 5 | `SCE_LUA_WORD` | keyword | Keyword |
| 6 | `SCE_LUA_STRING` | literal string | (Double quoted) String |
| 7 | `SCE_LUA_CHARACTER` | literal string character | Character (Single quoted string) |
| 8 | `SCE_LUA_LITERALSTRING` | literal string | Literal string |
| 9 | `SCE_LUA_PREPROCESSOR` | preprocessor | Preprocessor (obsolete in Lua 4.0 and up) |
| 10 | `SCE_LUA_OPERATOR` | operator | Operators |
| 11 | `SCE_LUA_IDENTIFIER` | identifier | Identifier (everything else...) |
| 12 | `SCE_LUA_STRINGEOL` | error literal string | End of line where string is not closed |
| 13 | `SCE_LUA_WORD2` | identifier | Other keywords |
| 14 | `SCE_LUA_WORD3` | identifier | Other keywords |
| 15 | `SCE_LUA_WORD4` | identifier | Other keywords |
| 16 | `SCE_LUA_WORD5` | identifier | Other keywords |
| 17 | `SCE_LUA_WORD6` | identifier | Other keywords |
| 18 | `SCE_LUA_WORD7` | identifier | Other keywords |
| 19 | `SCE_LUA_WORD8` | identifier | Other keywords |
| 20 | `SCE_LUA_LABEL` | label | Labels |

## `magiksf`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Accessors (local, global, self, super, thisthread)
1. Pragmatic (pragma, private)
2. Containers (method, block, proc)
3. Flow (if, then, elif, else)
4. Characters (space, tab, newline, return)
5. Fold Containers (method, proc, block, if, loop)

## `makefile`

**Word lists** (slot order)

0. Directives

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_MAKE_DEFAULT` | default | White space |
| 1 | `SCE_MAKE_COMMENT` | comment | Comment |
| 2 | `SCE_MAKE_PREPROCESSOR` | preprocessor | Preprocessor |
| 3 | `SCE_MAKE_IDENTIFIER` | identifier | Identifiers |
| 4 | `SCE_MAKE_OPERATOR` | operator | Operator |
| 5 | `SCE_MAKE_TARGET` | identifier | Identifiers |
| 9 | `SCE_MAKE_IDEOL` | error identifier | Incomplete identifier reference |

## `markdown`

**Properties**

- `lexer.markdown.header.eolfill` (bool) — Set to 1 to highlight all ATX header text.

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_MARKDOWN_DEFAULT` | default | Regular text |
| 1 | `SCE_MARKDOWN_LINE_BEGIN` | default | Special |
| 2 | `SCE_MARKDOWN_STRONG1` | default | Strong emphasis (bold) |
| 3 | `SCE_MARKDOWN_STRONG2` | default | Strong emphasis (bold) |
| 4 | `SCE_MARKDOWN_EM1` | default | Emphasis (italic) |
| 5 | `SCE_MARKDOWN_EM2` | default | Emphasis (italic) |
| 6 | `SCE_MARKDOWN_HEADER1` | default | Level-one header |
| 7 | `SCE_MARKDOWN_HEADER2` | default | Level-two header |
| 8 | `SCE_MARKDOWN_HEADER3` | default | Level-three header |
| 9 | `SCE_MARKDOWN_HEADER4` | default | Level-four header |
| 10 | `SCE_MARKDOWN_HEADER5` | default | Level-five header |
| 11 | `SCE_MARKDOWN_HEADER6` | default | Level-six header |
| 12 | `SCE_MARKDOWN_PRECHAR` | default | Prechar (up to three indent spaces) |
| 13 | `SCE_MARKDOWN_ULIST_ITEM` | default | Unordered list item |
| 14 | `SCE_MARKDOWN_OLIST_ITEM` | default | Ordered list item |
| 15 | `SCE_MARKDOWN_BLOCKQUOTE` | default | Block quote |
| 16 | `SCE_MARKDOWN_STRIKEOUT` | default | Strikeout |
| 17 | `SCE_MARKDOWN_HRULE` | default | Horizontal rule |
| 18 | `SCE_MARKDOWN_LINK` | default | Link or image |
| 19 | `SCE_MARKDOWN_CODE` | default | Inline code |
| 20 | `SCE_MARKDOWN_CODE2` | default | Inline code (quotes code containing a single backtick) |
| 21 | `SCE_MARKDOWN_CODEBK` | default | Code block |
| 22 | `SCE_MARKDOWN_FRONT_MARK` | default | Front matter marker |
| 23 | `SCE_MARKDOWN_FRONT` | default | Front matter |
| 24 | `SCE_MARKDOWN_FRONT_KEY` | default | Front matter key |

## `matlab`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `metapost`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. MetaPost
1. MetaFun

## `mmixal`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Operation Codes
1. Special Register
2. Predefined Symbols

## `modula`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. ReservedKeywords
2. Operators
3. PragmaKeyswords
4. EscapeCodes
5. DoxygeneKeywords

## `mssql`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Statements
1. Data Types
2. System tables
3. Global variables
4. Functions
5. System Stored Procedures
6. Operators

## `mysql`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Major Keywords
1. Keywords
2. Database Objects
3. Functions
4. System Variables
5. Procedure keywords
6. User Keywords 1
7. User Keywords 2
8. User Keywords 3

## `nim`

**Properties**

- `lexer.nim.raw.strings.highlight.ident` (bool) — Set to 1 to enable highlighting generalized raw string identifiers. Generalized raw string identifiers are anything other than r (or R).
- `fold` (bool)
- `fold.compact` (bool)

**Word lists** (slot order)

0. Keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_NIM_DEFAULT` | default | White space |
| 1 | `SCE_NIM_COMMENT` | comment block | Block comment |
| 2 | `SCE_NIM_COMMENTDOC` | comment block doc | Block doc comment |
| 3 | `SCE_NIM_COMMENTLINE` | comment line | Line comment |
| 4 | `SCE_NIM_COMMENTLINEDOC` | comment doc | Line doc comment |
| 5 | `SCE_NIM_NUMBER` | literal numeric | Number |
| 6 | `SCE_NIM_STRING` | literal string | String |
| 7 | `SCE_NIM_CHARACTER` | literal string | Single quoted string |
| 8 | `SCE_NIM_WORD` | keyword | Keyword |
| 9 | `SCE_NIM_TRIPLE` | literal string | Triple quotes |
| 10 | `SCE_NIM_TRIPLEDOUBLE` | literal string | Triple double quotes |
| 11 | `SCE_NIM_BACKTICKS` | operator definition | Identifiers |
| 12 | `SCE_NIM_FUNCNAME` | identifier | Function name definition |
| 13 | `SCE_NIM_STRINGEOL` | error literal string | String is not closed |
| 14 | `SCE_NIM_NUMERROR` | numeric error | Numeric format error |
| 15 | `SCE_NIM_OPERATOR` | operator | Operators |
| 16 | `SCE_NIM_IDENTIFIER` | identifier | Identifiers |

## `nimrod`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `nix`

**Properties**

- `fold` (bool)

**Word lists** (slot order)

0. Keywords 1
1. Keywords 2
2. Keywords 3
3. Keywords 4

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_NIX_DEFAULT` | default | White space |
| 1 | `SCE_NIX_COMMENTLINE` | comment line | Comment: // |
| 2 | `SCE_NIX_COMMENTBLOCK` | comment | Comment: /* */ |
| 3 | `SCE_NIX_STRING` | literal string | Double quoted string |
| 4 | `SCE_NIX_STRING_MULTILINE` | literal string multiline | Single quoted multiline string |
| 5 | `SCE_NIX_ESCAPECHAR` | literal string escapesequence | Escape sequence |
| 6 | `SCE_NIX_IDENTIFIER` | identifier | Identifier |
| 7 | `SCE_NIX_OPERATOR` | operator | Operator |
| 8 | `SCE_NIX_OPERATOR_STRING` | operator interpolated | Braces following $ inside string |
| 9 | `SCE_NIX_NUMBER` | literal numeric | Number |
| 10 | `SCE_NIX_KEY` | key | Keys preceding '=' |
| 11 | `SCE_NIX_PATH` | identifier | Path literal |
| 12 | `SCE_NIX_KEYWORD1` | keyword | Primary keywords |
| 13 | `SCE_NIX_KEYWORD2` | identifier | Keywords 2 |
| 14 | `SCE_NIX_KEYWORD3` | identifier | Keywords 3 |
| 15 | `SCE_NIX_KEYWORD4` | identifier | Keywords 4 |
| 16 | `SCE_NIX_STRINGEOL` | error literal string | End of line where string is not closed |

## `nncrontab`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Section keywords and Forth words
1. nnCrontab keywords
2. Modifiers

## `nsis`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Functions
1. Variables
2. Lables
3. UserDefined

## `octave`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `opal`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Sorts

## `oscript`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords and reserved words
1. Literal constants
2. Literal operators
3. Built-in value and reference types
4. Built-in global functions
5. Built-in static objects

## `pascal`

**Properties**

- `lexer.pascal.smart.highlighting` (bool) — Set to 0 to not completely handle some complex features like 'property'.
- `fold` (bool)
- `fold.comment` (bool)
- `fold.preprocessor` (bool)
- `fold.compact` (bool)

**Word lists** (slot order)

0. Keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_PAS_DEFAULT` | default | White space |
| 1 | `SCE_PAS_IDENTIFIER` | identifier | Identifier |
| 2 | `SCE_PAS_COMMENT` | comment | Comment: { ... } |
| 3 | `SCE_PAS_COMMENT2` | comment | Comment: (* ... *) |
| 4 | `SCE_PAS_COMMENTLINE` | comment line | Line Comment: // ... |
| 5 | `SCE_PAS_PREPROCESSOR` | preprocessor | Preprocessor: {$ ... } |
| 6 | `SCE_PAS_PREPROCESSOR2` | preprocessor | Preprocessor: (*$ ... *) |
| 7 | `SCE_PAS_NUMBER` | literal numeric | Number |
| 8 | `SCE_PAS_HEXNUMBER` | literal numeric | Hex Number |
| 9 | `SCE_PAS_WORD` | keyword | Keyword |
| 10 | `SCE_PAS_STRING` | literal string | Single quoted string |
| 11 | `SCE_PAS_STRINGEOL` | error literal string | End of line where string is not closed |
| 12 | `SCE_PAS_CHARACTER` | literal string character | Character |
| 13 | `SCE_PAS_OPERATOR` | operator | Operator |
| 14 | `SCE_PAS_ASM` | assembler | Inline Assembler |
| 15 | `SCE_PAS_MULTILINESTRING` | literal string multiline | Triple quoted multiline string |

## `powerbasic`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `perl`

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.perl.pod` (bool) — Set to 0 to disable folding Pod blocks when using the Perl lexer.
- `fold.perl.package` (bool) — Set to 0 to disable folding packages when using the Perl lexer.
- `fold.perl.comment.explicit` (bool) — Set to 0 to disable explicit folding.
- `fold.perl.at.else` (bool) — This option enables Perl folding on a "} else {" line of an if statement.

**Word lists** (slot order)

0. Keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_PL_DEFAULT` | default | white space |
| 1 | `SCE_PL_ERROR` | error | error |
| 2 | `SCE_PL_COMMENTLINE` | comment line | comment |
| 3 | `SCE_PL_POD` | data | pod: = at beginning of line |
| 4 | `SCE_PL_NUMBER` | literal numeric | number |
| 5 | `SCE_PL_WORD` | keyword | keyword |
| 6 | `SCE_PL_STRING` | literal string interpolated | double quoted string |
| 7 | `SCE_PL_CHARACTER` | literal string | single quoted string |
| 8 | `SCE_PL_PUNCTUATION` | operator | symbols / punctuation. currently not used |
| 9 | `SCE_PL_PREPROCESSOR` | preprocessor unused | preprocessor. currently not used |
| 10 | `SCE_PL_OPERATOR` | operator | operators |
| 11 | `SCE_PL_IDENTIFIER` | identifier | identifiers (functions, etc.) |
| 12 | `SCE_PL_SCALAR` | identifier | scalars: $var |
| 13 | `SCE_PL_ARRAY` | identifier | array: @var |
| 14 | `SCE_PL_HASH` | identifier | hash: %var |
| 15 | `SCE_PL_SYMBOLTABLE` | identifier | symbol table: *var |
| 16 | `SCE_PL_VARIABLE_INDEXER` | identifier unused | sce_pl_variable_indexer allocated but unused |
| 17 | `SCE_PL_REGEX` | literal regex | regex: /re/ or m{re} |
| 18 | `SCE_PL_REGSUBST` | literal regex | substitution: s/re/ore/ |
| 19 | `SCE_PL_LONGQUOTE` | literal string | long quote (qq, qr, qw, qx) -- obsolete: replaced by qq, qx, qr, qw |
| 20 | `SCE_PL_BACKTICKS` | literal string interpolated | back ticks |
| 21 | `SCE_PL_DATASECTION` | data | data section: __data__ or __end__ at beginning of line |
| 22 | `SCE_PL_HERE_DELIM` | here-doc literal string | here-doc (delimiter) |
| 23 | `SCE_PL_HERE_Q` | here-doc literal string | here-doc (single quoted, q) |
| 24 | `SCE_PL_HERE_QQ` | here-doc literal string interpolated | here-doc (double quoted, qq) |
| 25 | `SCE_PL_HERE_QX` | here-doc literal interpolated | here-doc (back ticks, qx) |
| 26 | `SCE_PL_STRING_Q` | literal string | single quoted string, generic |
| 27 | `SCE_PL_STRING_QQ` | literal string interpolated | qq = double quoted string |
| 28 | `SCE_PL_STRING_QX` | literal string interpolated | qx = back ticks |
| 29 | `SCE_PL_STRING_QR` | literal regex | qr = regex |
| 30 | `SCE_PL_STRING_QW` | literal string interpolated | qw = array |
| 31 | `SCE_PL_POD_VERB` | data | pod: verbatim paragraphs |
| 40 | `SCE_PL_SUB_PROTOTYPE` | identifier | subroutine prototype |
| 41 | `SCE_PL_FORMAT_IDENT` | identifier | format identifier |
| 42 | `SCE_PL_FORMAT` | literal string | format body |
| 43 | `SCE_PL_STRING_VAR` | identifier interpolated | double quoted string (interpolated variable) |
| 44 | `SCE_PL_XLAT` | literal string | translation: tr{}{} y{}{} |
| 54 | `SCE_PL_REGEX_VAR` | identifier interpolated | regex: /re/ or m{re} (interpolated variable) |
| 55 | `SCE_PL_REGSUBST_VAR` | identifier interpolated | substitution: s/re/ore/ (interpolated variable) |
| 57 | `SCE_PL_BACKTICKS_VAR` | identifier interpolated | back ticks (interpolated variable) |
| 61 | `SCE_PL_HERE_QQ_VAR` | identifier interpolated | here-doc (double quoted, qq) (interpolated variable) |
| 62 | `SCE_PL_HERE_QX_VAR` | identifier interpolated | here-doc (back ticks, qx) (interpolated variable) |
| 64 | `SCE_PL_STRING_QQ_VAR` | identifier interpolated | qq = double quoted string (interpolated variable) |
| 65 | `SCE_PL_STRING_QX_VAR` | identifier interpolated | qx = back ticks (interpolated variable) |
| 66 | `SCE_PL_STRING_QR_VAR` | identifier interpolated | qr = regex (interpolated variable) |

## `phpscript`

**Properties**

- `asp.default.language` (int) — Script in ASP code is initially assumed to be in JavaScript. To change this to VBScript set asp.default.language to 2. Python is 3.
- `html.tags.case.sensitive` (bool) — For XML and HTML, setting this property to 1 will make tags match in a case sensitive way which is the expected behaviour for XML and XHTML.
- `lexer.xml.allow.scripts` (bool) — Set to 0 to disable scripts in XML.
- `lexer.xml.allow.php` (int) — Set to 0 to disable PHP in XML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.allow.php` (int) — Set to 0 to disable PHP in HTML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.mako` (bool) — Set to 1 to enable the mako template language.
- `lexer.html.django` (bool) — Set to 1 to enable the django template language.
- `lexer.xml.allow.asp` (bool) — Set to 0 to disable ASP in XML.
- `lexer.html.allow.asp` (bool) — Set to 0 to disable ASP in HTML.
- `fold` (bool)
- `fold.html` (bool) — Folding is turned on or off for HTML and XML files with this option. The fold option must also be on for folding to occur.
- `fold.html.preprocessor` (bool) — Folding is turned on or off for scripts embedded in HTML files with this option. The default is on.
- `fold.compact` (bool)
- `fold.hypertext.comment` (bool) — Allow folding for comments in scripts embedded in HTML. The default is off.
- `fold.hypertext.heredoc` (bool) — Allow folding for heredocs in scripts embedded in HTML. The default is off.
- `fold.xml.at.tag.open` (bool) — Enable folding for XML at the start of open tag. The default is off.

**Word lists** (slot order)

0. PHP keywords
1. Sub-Style Bases:
2. 46
3. 61
4. 74
5. 96
6. 121

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_H_DEFAULT` | default | Text |
| 1 | `SCE_H_TAG` | tag | Tags |
| 2 | `SCE_H_TAGUNKNOWN` | error tag | Unknown Tags |
| 3 | `SCE_H_ATTRIBUTE` | attribute | Attributes |
| 4 | `SCE_H_ATTRIBUTEUNKNOWN` | error attribute | Unknown Attributes |
| 5 | `SCE_H_NUMBER` | literal numeric | Numbers |
| 6 | `SCE_H_DOUBLESTRING` | literal string | Double quoted strings |
| 7 | `SCE_H_SINGLESTRING` | literal string | Single quoted strings |
| 8 | `SCE_H_OTHER` | tag operator | Other inside tag, including space and '=' |
| 9 | `SCE_H_COMMENT` | comment | Comment |
| 10 | `SCE_H_ENTITY` | literal | Entities |
| 11 | `SCE_H_TAGEND` | tag | XML style tag ends '/>' |
| 12 | `SCE_H_XMLSTART` | identifier | XML identifier start '<?' |
| 13 | `SCE_H_XMLEND` | identifier | XML identifier end '?>' |
| 14 | `SCE_H_SCRIPT` | error | Internal state which should never be visible |
| 15 | `SCE_H_ASP` | preprocessor | ASP <% ... %> |
| 16 | `SCE_H_ASPAT` | preprocessor | ASP <%@ ... %> |
| 17 | `SCE_H_CDATA` | literal | CDATA |
| 18 | `SCE_H_QUESTION` | preprocessor | PHP |
| 19 | `SCE_H_VALUE` | literal string | Unquoted values |
| 20 | `SCE_H_XCCOMMENT` | comment | ASP.NET, JSP Comment <%-- ... --%> |
| 21 | `SCE_H_SGML_DEFAULT` | default | SGML tags <! ... > |
| 22 | `SCE_H_SGML_COMMAND` | preprocessor | SGML command |
| 23 | `SCE_H_SGML_1ST_PARAM` | preprocessor | SGML 1st param |
| 24 | `SCE_H_SGML_DOUBLESTRING` | literal string | SGML double string |
| 25 | `SCE_H_SGML_SIMPLESTRING` | literal string | SGML single string |
| 26 | `SCE_H_SGML_ERROR` | error | SGML error |
| 27 | `SCE_H_SGML_SPECIAL` | literal | SGML special (#XXXX type) |
| 28 | `SCE_H_SGML_ENTITY` | literal | SGML entity |
| 29 | `SCE_H_SGML_COMMENT` | comment | SGML comment |
| 30 | `SCE_H_SGML_1ST_PARAM_COMMENT` | error comment | SGML first parameter - lexer internal. It is an error if any text is in this style. |
| 31 | `SCE_H_SGML_BLOCK_DEFAULT` | default | SGML block |
| 40 | `SCE_HJ_START` | client javascript default | JS Start - allows eol filled background to not start on same line as SCRIPT tag |
| 41 | `SCE_HJ_DEFAULT` | client javascript default | JS Default |
| 42 | `SCE_HJ_COMMENT` | client javascript comment | JS Comment |
| 43 | `SCE_HJ_COMMENTLINE` | client javascript comment line | JS Line Comment |
| 44 | `SCE_HJ_COMMENTDOC` | client javascript comment documentation | JS Doc comment |
| 45 | `SCE_HJ_NUMBER` | client javascript literal numeric | JS Number |
| 46 | `SCE_HJ_WORD` | client javascript identifier | JS Word |
| 47 | `SCE_HJ_KEYWORD` | client javascript keyword | JS Keyword |
| 48 | `SCE_HJ_DOUBLESTRING` | client javascript literal string | JS Double quoted string |
| 49 | `SCE_HJ_SINGLESTRING` | client javascript literal string | JS Single quoted string |
| 50 | `SCE_HJ_SYMBOLS` | client javascript operator | JS Symbols |
| 51 | `SCE_HJ_STRINGEOL` | client javascript error literal string | JavaScript EOL |
| 52 | `SCE_HJ_REGEX` | client javascript literal regex | JavaScript RegEx |
| 53 | `SCE_HJ_TEMPLATELITERAL` | client javascript literal template | JS Template Literal |
| 55 | `SCE_HJA_START` | server javascript default | JS Start - allows eol filled background to not start on same line as SCRIPT tag |
| 56 | `SCE_HJA_DEFAULT` | server javascript default | JS Default |
| 57 | `SCE_HJA_COMMENT` | server javascript comment | JS Comment |
| 58 | `SCE_HJA_COMMENTLINE` | server javascript comment line | JS Line Comment |
| 59 | `SCE_HJA_COMMENTDOC` | server javascript comment documentation | JS Doc comment |
| 60 | `SCE_HJA_NUMBER` | server javascript literal numeric | JS Number |
| 61 | `SCE_HJA_WORD` | server javascript identifier | JS Word |
| 62 | `SCE_HJA_KEYWORD` | server javascript keyword | JS Keyword |
| 63 | `SCE_HJA_DOUBLESTRING` | server javascript literal string | JS Double quoted string |
| 64 | `SCE_HJA_SINGLESTRING` | server javascript literal string | JS Single quoted string |
| 65 | `SCE_HJA_SYMBOLS` | server javascript operator | JS Symbols |
| 66 | `SCE_HJA_STRINGEOL` | server javascript error literal string | JavaScript EOL |
| 67 | `SCE_HJA_REGEX` | server javascript literal regex | JavaScript RegEx |
| 68 | `SCE_HJA_TEMPLATELITERAL` | server javascript literal template | JS Template Literal |
| 70 | `SCE_HB_START` | client basic default | Start |
| 71 | `SCE_HB_DEFAULT` | client basic default | Default |
| 72 | `SCE_HB_COMMENTLINE` | client basic comment line | Comment |
| 73 | `SCE_HB_NUMBER` | client basic literal numeric | Number |
| 74 | `SCE_HB_WORD` | client basic keyword | KeyWord |
| 75 | `SCE_HB_STRING` | client basic literal string | String |
| 76 | `SCE_HB_IDENTIFIER` | client basic identifier | Identifier |
| 77 | `SCE_HB_STRINGEOL` | client basic literal string | Unterminated string |
| 80 | `SCE_HBA_START` | server basic default | Start |
| 81 | `SCE_HBA_DEFAULT` | server basic default | Default |
| 82 | `SCE_HBA_COMMENTLINE` | server basic comment line | Comment |
| 83 | `SCE_HBA_NUMBER` | server basic literal numeric | Number |
| 84 | `SCE_HBA_WORD` | server basic keyword | KeyWord |
| 85 | `SCE_HBA_STRING` | server basic literal string | String |
| 86 | `SCE_HBA_IDENTIFIER` | server basic identifier | Identifier |
| 87 | `SCE_HBA_STRINGEOL` | server basic literal string | Unterminated string |
| 90 | `SCE_HP_START` | client python default | Embedded Python |
| 91 | `SCE_HP_DEFAULT` | client python default | Embedded Python |
| 92 | `SCE_HP_COMMENTLINE` | client python comment line | Comment |
| 93 | `SCE_HP_NUMBER` | client python literal numeric | Number |
| 94 | `SCE_HP_STRING` | client python literal string | String |
| 95 | `SCE_HP_CHARACTER` | client python literal string character | Single quoted string |
| 96 | `SCE_HP_WORD` | client python keyword | Keyword |
| 97 | `SCE_HP_TRIPLE` | client python literal string | Triple quotes |
| 98 | `SCE_HP_TRIPLEDOUBLE` | client python literal string | Triple double quotes |
| 99 | `SCE_HP_CLASSNAME` | client python identifier | Class name definition |
| 100 | `SCE_HP_DEFNAME` | client python identifier | Function or method name definition |
| 101 | `SCE_HP_OPERATOR` | client python operator | Operators |
| 102 | `SCE_HP_IDENTIFIER` | client python identifier | Identifiers |
| 104 | `SCE_HPHP_COMPLEX_VARIABLE` | server php identifier | PHP complex variable |
| 105 | `SCE_HPA_START` | server python default | ASP Python |
| 106 | `SCE_HPA_DEFAULT` | server python default | ASP Python |
| 107 | `SCE_HPA_COMMENTLINE` | server python comment line | Comment |
| 108 | `SCE_HPA_NUMBER` | server python literal numeric | Number |
| 109 | `SCE_HPA_STRING` | server python literal string | String |
| 110 | `SCE_HPA_CHARACTER` | server python literal string character | Single quoted string |
| 111 | `SCE_HPA_WORD` | server python keyword | Keyword |
| 112 | `SCE_HPA_TRIPLE` | server python literal string | Triple quotes |
| 113 | `SCE_HPA_TRIPLEDOUBLE` | server python literal string | Triple double quotes |
| 114 | `SCE_HPA_CLASSNAME` | server python identifier | Class name definition |
| 115 | `SCE_HPA_DEFNAME` | server python identifier | Function or method name definition |
| 116 | `SCE_HPA_OPERATOR` | server python operator | Operators |
| 117 | `SCE_HPA_IDENTIFIER` | server python identifier | Identifiers |
| 118 | `SCE_HPHP_DEFAULT` | server php default | Default |
| 119 | `SCE_HPHP_HSTRING` | server php literal string | Double quoted String |
| 120 | `SCE_HPHP_SIMPLESTRING` | server php literal string | Single quoted string |
| 121 | `SCE_HPHP_WORD` | server php keyword | Keyword |
| 122 | `SCE_HPHP_NUMBER` | server php literal numeric | Number |
| 123 | `SCE_HPHP_VARIABLE` | server php identifier | Variable |
| 124 | `SCE_HPHP_COMMENT` | server php comment | Comment |
| 125 | `SCE_HPHP_COMMENTLINE` | server php comment line | One line comment |
| 126 | `SCE_HPHP_HSTRING_VARIABLE` | server php literal string identifier | PHP variable in double quoted string |
| 127 | `SCE_HPHP_OPERATOR` | server php operator | PHP operator |

## `PL/M`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `pov`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Language directives
1. Objects & CSG & Appearance
2. Types & Modifiers & Items
3. Predefined Identifiers
4. Predefined Functions
5. User defined 1
6. User defined 2
7. User defined 3

## `powerpro`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keyword list 1
1. Keyword list 2
2. Keyword list 3
3. Keyword list 4

## `powershell`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Commands
1. Cmdlets
2. Aliases
3. Functions
4. User1
5. DocComment

## `abl`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.abl.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.comment` (bool) — This option enables folding multi-line comments and explicit fold points when using the ABL lexer.
- `fold.abl.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.compact` (bool)

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Keywords that opens a block, only when used to begin a syntactic line
2. Keywords that opens a block anywhere in a syntactic line
3. Task Marker

## `props`

**Properties**

- `lexer.props.allow.initial.spaces` (bool) — For properties files, set to 0 to style all lines that start with whitespace in the default style. This is not suitable for SciTE .properties files which use indentation for flow control but can be used for RFC2822 text where indentation is used for continuation lines.
- `fold` (bool)
- `fold.compact` (bool)

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_PROPS_DEFAULT` | default | Default |
| 1 | `SCE_PROPS_COMMENT` | comment | Comment |
| 2 | `SCE_PROPS_SECTION` | keyword | Section |
| 3 | `SCE_PROPS_ASSIGNMENT` | operator | Assignment operator |
| 4 | `SCE_PROPS_DEFVAL` | literal string | Default value (@) |
| 5 | `SCE_PROPS_KEY` | identifier | Key |

## `ps`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. PS Level 1 operators
1. PS Level 2 operators
2. PS Level 3 operators
3. RIP-specific operators
4. User-defined operators

## `purebasic`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.basic.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.basic.comment.explicit` (bool) — This option enables folding explicit fold points when using the Basic lexer. Explicit fold points allows adding extra folding by placing a ;{ (BB/PB) or '{ (FB) comment at the start and a ;} (BB/PB) or '} (FB) at the end of a section that should be folded.
- `fold.basic.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard ;{ (BB/PB) or '{ (FB).
- `fold.basic.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard ;} (BB/PB) or '} (FB).
- `fold.basic.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `fold.compact` (bool)

**Word lists** (slot order)

0. PureBasic Keywords
1. PureBasic PreProcessor Keywords
2. user defined 1
3. user defined 2

## `python`

**Properties**

- `tab.timmy.whinge.level` (int) — For Python code, checks whether indenting is consistent. The default, 0 turns off indentation checking, 1 checks whether each line is potentially inconsistent with the previous line, 2 checks whether any space characters occur before a tab character in the indentation, 3 checks whether any spaces are in the indentation, and 4 checks for any tab characters in the indentation. 1 is a good level to use.
- `lexer.python.literals.binary` (bool) — Set to 0 to not recognise Python 3 binary and octal literals: 0b1011 0o712.
- `lexer.python.strings.u` (bool) — Set to 0 to not recognise Python Unicode literals u"x" as used before Python 3.
- `lexer.python.strings.b` (bool) — Set to 0 to not recognise Python 3 bytes literals b"x".
- `lexer.python.strings.f` (bool) — Set to 0 to not recognise Python 3.6 f-string literals f"var={var}".
- `lexer.python.strings.f.pep.701` (bool) — Set to 0 to use pre-PEP 701 / Python 3.12 f-string lexing.
- `lexer.python.strings.t` (bool) — Set to 0 to not recognise Python 3.14 t-string literals t"var={var}".
- `lexer.python.strings.over.newline` (bool) — Set to 1 to allow strings to span newline characters.
- `lexer.python.keywords2.no.sub.identifiers` (bool) — When enabled, it will not style keywords2 items that are used as a sub-identifier. Example: when set, will not highlight "foo.open" when "open" is a keywords2 item.
- `fold` (bool)
- `fold.quotes.python` (bool) — This option enables folding multi-line quoted strings when using the Python lexer.
- `fold.compact` (bool)
- `lexer.python.unicode.identifiers` (bool) — Set to 0 to not recognise Python 3 Unicode identifiers.
- `lexer.python.identifier.attributes` (int) — Set to 1 to recognise Python identifier attributes.
- `lexer.python.decorator.attributes` (int) — Set to 1 to recognise Python decorator attributes.

**Word lists** (slot order)

0. Keywords
1. Highlighted identifiers
2. Sub-Style Bases:
3. 11

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_P_DEFAULT` | default | White space |
| 1 | `SCE_P_COMMENTLINE` | comment line | Comment |
| 2 | `SCE_P_NUMBER` | literal numeric | Number |
| 3 | `SCE_P_STRING` | literal string | String |
| 4 | `SCE_P_CHARACTER` | literal string | Single quoted string |
| 5 | `SCE_P_WORD` | keyword | Keyword |
| 6 | `SCE_P_TRIPLE` | literal string | Triple quotes |
| 7 | `SCE_P_TRIPLEDOUBLE` | literal string | Triple double quotes |
| 8 | `SCE_P_CLASSNAME` | identifier | Class name definition |
| 9 | `SCE_P_DEFNAME` | identifier | Function or method name definition |
| 10 | `SCE_P_OPERATOR` | operator | Operators |
| 11 | `SCE_P_IDENTIFIER` | identifier | Identifiers |
| 12 | `SCE_P_COMMENTBLOCK` | comment | Comment-blocks |
| 13 | `SCE_P_STRINGEOL` | error literal string | End of line where string is not closed |
| 14 | `SCE_P_WORD2` | identifier | Highlighted identifiers |
| 15 | `SCE_P_DECORATOR` | preprocessor | Decorators |
| 16 | `SCE_P_FSTRING` | literal string interpolated | F-String |
| 17 | `SCE_P_FCHARACTER` | literal string interpolated | Single quoted f-string |
| 18 | `SCE_P_FTRIPLE` | literal string interpolated | Triple quoted f-string |
| 19 | `SCE_P_FTRIPLEDOUBLE` | literal string interpolated | Triple double quoted f-string |
| 20 | `SCE_P_ATTRIBUTE` | identifier | Attribute of identifier |

## `r`

**Properties**

- `fold` (bool)
- `fold.compact` (bool)
- `fold.at.else` (bool) — This option enables R folding on a "} else {" line of an if statement.
- `lexer.r.unicode.identifiers` (bool) — Set to 0 to not recognise R Unicode identifiers.
- `lexer.r.escape.sequence` (bool) — Set to 1 to enable highlighting of escape sequences in strings.

**Word lists** (slot order)

0. Language Keywords
1. Functions from Base-Priority R Packages
2. Functions from Recommended-Priority R Packages
3. Sub-Style Bases:

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_R_DEFAULT` | default | White space |
| 1 | `SCE_R_COMMENT` | comment line | Comment |
| 2 | `SCE_R_KWORD` | keyword | Keywords |
| 3 | `SCE_R_BASEKWORD` | identifier | Keywords 2 |
| 4 | `SCE_R_OTHERKWORD` | identifier | Keywords 3 |
| 5 | `SCE_R_NUMBER` | literal numeric | Number |
| 6 | `SCE_R_STRING` | literal string | Double quoted String |
| 7 | `SCE_R_STRING2` | literal string | Single quoted String |
| 8 | `SCE_R_OPERATOR` | operator | Operator |
| 9 | `SCE_R_IDENTIFIER` | identifier | Identifier |
| 10 | `SCE_R_INFIX` | operator | Infix operator |
| 11 | `SCE_R_INFIXEOL` | error operator | End of line where infix operator is not closed |
| 12 | `SCE_R_BACKTICKS` | backtick | Backticks |
| 13 | `SCE_R_RAWSTRING` | literal string raw | Double quoted raw string |
| 14 | `SCE_R_RAWSTRING2` | literal string raw | Single quoted raw string |
| 15 | `SCE_R_ESCAPESEQUENCE` | literal string escapesequence | Escape sequence |

## `raku`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.raku.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.raku.comment.pod` (bool) — Set this property to 0 to disable folding POD comments when fold.comment=1.

**Word lists** (slot order)

0. Keywords and identifiers
1. Functions
2. Types basic
3. Types composite
4. Types domain-specific
5. Types exception
6. Adverbs

## `rebol`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `registry`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold.compact` (bool)
- `fold` (bool)

## `ruby`

**Properties**

- `fold.compact` (bool)
- `fold.comment` (bool)

**Word lists** (slot order)

0. Keywords
1. Sub-Style Bases:
2. 11

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_RB_DEFAULT` | default | White space |
| 1 | `SCE_RB_ERROR` | error | Error |
| 2 | `SCE_RB_COMMENTLINE` | comment | Comment |
| 3 | `SCE_RB_POD` | data | POD |
| 4 | `SCE_RB_NUMBER` | literal numeric | Number |
| 5 | `SCE_RB_WORD` | keyword | Keyword |
| 6 | `SCE_RB_STRING` | literal string | Quoted string |
| 7 | `SCE_RB_CHARACTER` | literal string character | Quoted string |
| 8 | `SCE_RB_CLASSNAME` | identifier | Class name definition |
| 9 | `SCE_RB_DEFNAME` | identifier | Function or method name definition |
| 10 | `SCE_RB_OPERATOR` | operator | Operator |
| 11 | `SCE_RB_IDENTIFIER` | identifier | Identifiers |
| 12 | `SCE_RB_REGEX` | literal regex | RegEx |
| 13 | `SCE_RB_GLOBAL` | identifier | Global |
| 14 | `SCE_RB_SYMBOL` | identifier symbol |  |
| 15 | `SCE_RB_MODULE_NAME` | identifier | Module name |
| 16 | `SCE_RB_INSTANCE_VAR` | identifier | Instance variable |
| 17 | `SCE_RB_CLASS_VAR` | identifier | Class variable |
| 18 | `SCE_RB_BACKTICKS` | literal string interpolated | Back ticks |
| 19 | `SCE_RB_DATASECTION` | data | Data section |
| 20 | `SCE_RB_HERE_DELIM` | here-doc literal string | Here-doc (delimiter) |
| 21 | `SCE_RB_HERE_Q` | here-doc literal string | Here-doc (single quoted, q) |
| 22 | `SCE_RB_HERE_QQ` | here-doc literal string | Here-doc (double quoted, qq) |
| 23 | `SCE_RB_HERE_QX` | here-doc literal string | Here-doc (back ticks, qx) |
| 24 | `SCE_RB_STRING_Q` | literal string | Single quoted string, generic |
| 25 | `SCE_RB_STRING_QQ` | literal string interpolated | qq = double quoted string |
| 26 | `SCE_RB_STRING_QX` | literal string interpolated | qx = back ticks |
| 27 | `SCE_RB_STRING_QR` | literal regex | qr = regex |
| 28 | `SCE_RB_STRING_QW` | literal string interpolated | qw = array |
| 29 | `SCE_RB_WORD_DEMOTED` | keyword | Keyword demoted |
| 30 | `SCE_RB_STDIN` | file | Standard input stream |
| 31 | `SCE_RB_STDOUT` | file | Standard output stream |
| 40 | `SCE_RB_STDERR` | file | Standard error stream |
| 41 | `SCE_RB_STRING_W` | literal string | String array |
| 42 | `SCE_RB_STRING_I` | literal string | Symbol array |
| 43 | `SCE_RB_STRING_QI` | literal string interpolated | Interpolable symbol array |
| 44 | `SCE_RB_STRING_QS` | identifier symbol | Symbol |

## `rust`

**Properties**

- `fold` (bool)
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.at.else` (bool)
- `fold.rust.syntax.based` (bool) — Set this property to 0 to disable syntax based folding.
- `fold.rust.comment.multiline` (bool) — Set this property to 0 to disable folding multi-line comments when fold.comment=1.
- `fold.rust.comment.explicit` (bool) — Set this property to 0 to disable folding explicit fold points when fold.comment=1.
- `fold.rust.explicit.start` (string) — The string to use for explicit fold start points, replacing the standard //{.
- `fold.rust.explicit.end` (string) — The string to use for explicit fold end points, replacing the standard //}.
- `fold.rust.explicit.anywhere` (bool) — Set this property to 1 to enable explicit fold points anywhere, not just in line comments.
- `lexer.rust.fold.at.else` (int) — This option enables Rust folding on a "} else {" line of an if statement.

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Built in types
2. Other keywords
3. Keywords 4
4. Keywords 5
5. Keywords 6
6. Keywords 7

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_RUST_DEFAULT` | default | White space |
| 1 | `SCE_RUST_COMMENTBLOCK` | comment | Comment |
| 2 | `SCE_RUST_COMMENTLINE` | comment line | Line comment |
| 3 | `SCE_RUST_COMMENTBLOCKDOC` | comment documentation | Doc comment |
| 4 | `SCE_RUST_COMMENTLINEDOC` | comment documentation line | Doc comment line |
| 5 | `SCE_RUST_NUMBER` | literal numeric | Number |
| 6 | `SCE_RUST_WORD` | keyword | Keywords |
| 7 | `SCE_RUST_WORD2` | identifier | Keywords 2 |
| 8 | `SCE_RUST_WORD3` | identifier | Keywords 3 |
| 9 | `SCE_RUST_WORD4` | identifier | Keywords 4 |
| 10 | `SCE_RUST_WORD5` | identifier | Keywords 5 |
| 11 | `SCE_RUST_WORD6` | identifier | Keywords 6 |
| 12 | `SCE_RUST_WORD7` | identifier | Keywords 7 |
| 13 | `SCE_RUST_STRING` | literal string | Regular string |
| 14 | `SCE_RUST_STRINGR` | literal string raw | Raw string |
| 15 | `SCE_RUST_CHARACTER` | literal string character | Character |
| 16 | `SCE_RUST_OPERATOR` | operator | Operator |
| 17 | `SCE_RUST_IDENTIFIER` | identifier | Identifier |
| 18 | `SCE_RUST_LIFETIME` | annotation | Lifetime |
| 19 | `SCE_RUST_MACRO` | macro preprocessor | Macro |
| 20 | `SCE_RUST_LEXERROR` | error | Lexical error |
| 21 | `SCE_RUST_BYTESTRING` | literal string | Byte string |
| 22 | `SCE_RUST_BYTESTRINGR` | literal string raw | Raw byte string |
| 23 | `SCE_RUST_BYTECHARACTER` | literal string character | Byte character |
| 24 | `SCE_RUST_CSTRING` | literal string | C string |
| 25 | `SCE_RUST_CSTRINGR` | literal string raw | Raw C string |

## `sas`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Language Keywords
1. Macro Keywords
2. Types

## `sinex`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. SNX

## `smalltalk`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Special selectors

## `SML`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Keywords2
2. Keywords3

## `sorcins`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Command
1. Parameter
2. Constant

## `specman`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Primary keywords and identifiers
1. Secondary keywords and identifiers
2. Sequence keywords and identifiers
3. User defined keywords and identifiers
4. Unused

## `spice`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Keywords2
2. Keywords3

## `sql`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool)
- `fold.sql.at.else` (bool) — This option enables SQL folding on a "ELSE" and "ELSIF" line of an IF statement.
- `fold.comment` (bool)
- `fold.compact` (bool)
- `fold.sql.only.begin` (bool) — Set to 1 to only fold on 'begin' but not other keywords.
- `lexer.sql.backticks.identifier` (bool) — Recognise backtick quoting of identifiers.
- `lexer.sql.numbersign.comment` (bool) — If "lexer.sql.numbersign.comment" property is set to 0 a line beginning with '#' will not be a comment.
- `sql.backslash.escapes` (bool) — Enables backslash as an escape character in SQL.
- `lexer.sql.allow.dotted.word` (bool) — Set to 1 to colourise recognized words with dots (recommended for Oracle PL/SQL objects).

**Word lists** (slot order)

0. Keywords
1. Database Objects
2. PLDoc
3. SQL*Plus
4. User Keywords 1
5. User Keywords 2
6. User Keywords 3
7. User Keywords 4

## `stata`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Language Keywords
1. Types

## `fcST`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Types
2. Functions
3. FB
4. Local_Var
5. Local_Pragma

## `TACL`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Builtins
1. Labels
2. Commands

## `tads3`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. TADS3 Keywords
1. User defined 1
2. User defined 2
3. User defined 3

## `TAL`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Builtins

## `tcl`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. TCL Keywords
1. TK Keywords
2. iTCL Keywords
3. tkCommands
4. expand
5. user1
6. user2
7. user3
8. user4

## `tcmd`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Internal Commands
1. Aliases

## `tex`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. TeX, eTeX, pdfTeX, Omega
1. ConTeXt Dutch
2. ConTeXt English
3. ConTeXt German
4. ConTeXt Czech
5. ConTeXt Italian
6. ConTeXt Romanian

## `toml`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords

## `troff`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Predefined requests
1. Flow control requests/commands with conditionals
2. Flow control requests/commands without conditionals
3. Requests and commands, initiating ignore blocks
4. Requests and commands with end-macros

## `vb`

**Properties**

- `fold` (bool)
- `lexer.vb.strings.multiline` (bool) — Set to 1 to allow strings to continue over line ends.

**Word lists** (slot order)

0. Keywords
1. user1
2. user2
3. user3

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_B_DEFAULT` | default | White space |
| 1 | `SCE_B_COMMENT` | comment | Comment: ' |
| 2 | `SCE_B_NUMBER` | literal numeric | Number |
| 3 | `SCE_B_KEYWORD` | keyword | Keyword |
| 4 | `SCE_B_STRING` | literal string | Double quoted string |
| 5 | `SCE_B_PREPROCESSOR` | preprocessor | Preprocessor |
| 6 | `SCE_B_OPERATOR` | operator | Operators |
| 7 | `SCE_B_IDENTIFIER` | identifier | Identifiers |
| 8 | `SCE_B_DATE` | literal date | Date |
| 9 | `SCE_B_STRINGEOL` | error literal string | End of line where string is not closed |
| 10 | `SCE_B_KEYWORD2` | identifier | Keywords2 |
| 11 | `SCE_B_KEYWORD3` | identifier | Keywords3 |
| 12 | `SCE_B_KEYWORD4` | identifier | Keywords4 |

## `vbscript`

**Properties**

- `fold` (bool)
- `lexer.vb.strings.multiline` (bool) — Set to 1 to allow strings to continue over line ends.

**Word lists** (slot order)

0. Keywords
1. user1
2. user2
3. user3

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_B_DEFAULT` | default | White space |
| 1 | `SCE_B_COMMENT` | comment | Comment: ' |
| 2 | `SCE_B_NUMBER` | literal numeric | Number |
| 3 | `SCE_B_KEYWORD` | keyword | Keyword |
| 4 | `SCE_B_STRING` | literal string | Double quoted string |
| 5 | `SCE_B_PREPROCESSOR` | preprocessor | Preprocessor |
| 6 | `SCE_B_OPERATOR` | operator | Operators |
| 7 | `SCE_B_IDENTIFIER` | identifier | Identifiers |
| 8 | `SCE_B_DATE` | literal date | Date |
| 9 | `SCE_B_STRINGEOL` | error literal string | End of line where string is not closed |
| 10 | `SCE_B_KEYWORD2` | identifier | Keywords2 |
| 11 | `SCE_B_KEYWORD3` | identifier | Keywords3 |
| 12 | `SCE_B_KEYWORD4` | identifier | Keywords4 |

## `verilog`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold.comment` (bool) — This option enables folding multi-line comments when using the Verilog lexer.
- `fold.preprocessor` (bool) — This option enables folding preprocessor directives when using the Verilog lexer.
- `fold.compact` (bool)
- `fold.at.else` (bool) — This option enables folding on the else line of an if statement.
- `fold.verilog.flags` (bool) — This option enables folding module definitions. Typically source files contain only one module definition so this option is somewhat useless.
- `lexer.verilog.track.preprocessor` (bool) — Set to 1 to interpret `if/`else/`endif to grey out code that is not active.
- `lexer.verilog.update.preprocessor` (bool) — Set to 1 to update preprocessor definitions when `define, `undef, or `undefineall found.
- `lexer.verilog.portstyling` (bool) — Set to 1 to style input, output, and inout ports differently from regular keywords.
- `lexer.verilog.allupperkeywords` (bool) — Set to 1 to style identifiers that are all uppercase as documentation keyword.
- `lexer.verilog.fold.preprocessor.else` (bool) — This option enables folding on `else and `elsif preprocessor directives.

## `vhdl`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Word lists** (slot order)

0. Keywords
1. Operators
2. Attributes
3. Standard Functions
4. Standard Packages
5. Standard Types
6. User Words

## `visualprolog`

**Properties**

- `lexer.visualprolog.verbatim.strings` (bool) — Set to 0 to disable highlighting verbatim strings using '@'.
- `lexer.visualprolog.backquoted.strings` (bool) — Set to 1 to enable using back quotes (``) to delimit strings.

**Word lists** (slot order)

0. Major keywords (class, predicates, ...)
1. Minor keywords (if, then, try, ...)
2. Directive keywords without the '#' (include, requires, ...)
3. Documentation keywords without the '@' (short, detail, ...)

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_VISUALPROLOG_DEFAULT` | default | Default style |
| 1 | `SCE_VISUALPROLOG_KEY_MAJOR` | keyword major | Major keyword |
| 2 | `SCE_VISUALPROLOG_KEY_MINOR` | keyword minor | Minor keyword |
| 3 | `SCE_VISUALPROLOG_KEY_DIRECTIVE` | keyword preprocessor | Directove keyword |
| 4 | `SCE_VISUALPROLOG_COMMENT_BLOCK` | comment | Multiline comment /* */ |
| 5 | `SCE_VISUALPROLOG_COMMENT_LINE` | comment line | Line comment % ... |
| 6 | `SCE_VISUALPROLOG_COMMENT_KEY` | comment documentation keyword | Doc keyword in comment % @short ... |
| 7 | `SCE_VISUALPROLOG_COMMENT_KEY_ERROR` | comment | A non recognized doc keyword % @qqq ... |
| 8 | `SCE_VISUALPROLOG_IDENTIFIER` | identifier | Identifier (black) |
| 9 | `SCE_VISUALPROLOG_VARIABLE` | variable identifier | Variable (green) |
| 10 | `SCE_VISUALPROLOG_ANONYMOUS` | variable anonymous identifier | Anonymous Variable _XXX (dimmed green) |
| 11 | `SCE_VISUALPROLOG_NUMBER` | numeric | Number |
| 12 | `SCE_VISUALPROLOG_OPERATOR` | operator | Operator |
| 13 | `SCE_VISUALPROLOG_UNUSED1` | unused |  |
| 14 | `SCE_VISUALPROLOG_UNUSED2` | unused |  |
| 15 | `SCE_VISUALPROLOG_UNUSED3` | unused |  |
| 16 | `SCE_VISUALPROLOG_STRING_QUOTE` | literal string quote | Quotes surrounding string literals |
| 17 | `SCE_VISUALPROLOG_STRING_ESCAPE` | literal string escapesequence | Escape sequence in string literal |
| 18 | `SCE_VISUALPROLOG_STRING_ESCAPE_ERROR` | error literal string escapesequence | Error in escape sequence in string literal |
| 19 | `SCE_VISUALPROLOG_UNUSED4` | unused |  |
| 20 | `SCE_VISUALPROLOG_STRING` | literal string | String literal |
| 21 | `SCE_VISUALPROLOG_UNUSED5` | unused |  |
| 22 | `SCE_VISUALPROLOG_STRING_EOL` | literal string multiline raw escapesequence | Verbatim/multiline string literal EOL |
| 23 | `SCE_VISUALPROLOG_EMBEDDED` | literal string embedded | Embedded syntax [| ... |] |

## `x12`

No style-name array ships for this lexer (the reference's
module declares none either — hosts map its `SCE_*` numbers
per the upstream headers).

**Properties**

- `fold` (bool) — Whether to apply folding to document or not

## `xml`

**Properties**

- `asp.default.language` (int) — Script in ASP code is initially assumed to be in JavaScript. To change this to VBScript set asp.default.language to 2. Python is 3.
- `html.tags.case.sensitive` (bool) — For XML and HTML, setting this property to 1 will make tags match in a case sensitive way which is the expected behaviour for XML and XHTML.
- `lexer.xml.allow.scripts` (bool) — Set to 0 to disable scripts in XML.
- `lexer.xml.allow.php` (int) — Set to 0 to disable PHP in XML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.allow.php` (int) — Set to 0 to disable PHP in HTML, 1 to accept <?php and <?=, 2 to also accept <?.The default is 2.
- `lexer.html.mako` (bool) — Set to 1 to enable the mako template language.
- `lexer.html.django` (bool) — Set to 1 to enable the django template language.
- `lexer.xml.allow.asp` (bool) — Set to 0 to disable ASP in XML.
- `lexer.html.allow.asp` (bool) — Set to 0 to disable ASP in HTML.
- `fold` (bool)
- `fold.html` (bool) — Folding is turned on or off for HTML and XML files with this option. The fold option must also be on for folding to occur.
- `fold.html.preprocessor` (bool) — Folding is turned on or off for scripts embedded in HTML files with this option. The default is on.
- `fold.compact` (bool)
- `fold.hypertext.comment` (bool) — Allow folding for comments in scripts embedded in HTML. The default is off.
- `fold.hypertext.heredoc` (bool) — Allow folding for heredocs in scripts embedded in HTML. The default is off.
- `fold.xml.at.tag.open` (bool) — Enable folding for XML at the start of open tag. The default is off.

**Word lists** (slot order)

0. HTML elements and attributes
1. JavaScript keywords
2. VBScript keywords
3. Python keywords
4. PHP keywords
5. SGML and DTD keywords
6. Sub-Style Bases:
7. 46
8. 61
9. 74
10. 96
11. 121

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_H_DEFAULT` | default | Default |
| 1 | `SCE_H_TAG` | tag | Tags |
| 2 | `SCE_H_TAGUNKNOWN` | error tag | Unknown Tags |
| 3 | `SCE_H_ATTRIBUTE` | attribute | Attributes |
| 4 | `SCE_H_ATTRIBUTEUNKNOWN` | error attribute | Unknown Attributes |
| 5 | `SCE_H_NUMBER` | literal numeric | Numbers |
| 6 | `SCE_H_DOUBLESTRING` | literal string | Double quoted strings |
| 7 | `SCE_H_SINGLESTRING` | literal string | Single quoted strings |
| 8 | `SCE_H_OTHER` | tag operator | Other inside tag, including space and '=' |
| 9 | `SCE_H_COMMENT` | comment | Comment |
| 10 | `SCE_H_ENTITY` | literal | Entities |
| 11 | `SCE_H_TAGEND` | tag | XML style tag ends '/>' |
| 12 | `SCE_H_XMLSTART` | identifier | XML identifier start '<?' |
| 13 | `SCE_H_XMLEND` | identifier | XML identifier end '?>' |
| 17 | `SCE_H_CDATA` | literal | CDATA |
| 18 | `SCE_H_QUESTION` | preprocessor | Question |
| 19 | `SCE_H_VALUE` | literal string | Unquoted Value |
| 21 | `SCE_H_SGML_DEFAULT` | default | SGML tags <! ... > |
| 22 | `SCE_H_SGML_COMMAND` | preprocessor | SGML command |
| 23 | `SCE_H_SGML_1ST_PARAM` | preprocessor | SGML 1st param |
| 24 | `SCE_H_SGML_DOUBLESTRING` | literal string | SGML double string |
| 25 | `SCE_H_SGML_SIMPLESTRING` | literal string | SGML single string |
| 26 | `SCE_H_SGML_ERROR` | error | SGML error |
| 27 | `SCE_H_SGML_SPECIAL` | literal | SGML special (#XXXX type) |
| 28 | `SCE_H_SGML_ENTITY` | literal | SGML entity |
| 29 | `SCE_H_SGML_COMMENT` | comment | SGML comment |
| 31 | `SCE_H_SGML_BLOCK_DEFAULT` | default | SGML block |

## `yaml`

**Properties**

- `fold` (bool)
- `fold.comment.yaml` (bool) — Set to 1 to allow folding of comment blocks in YAML.

**Word lists** (slot order)

0. Keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_YAML_DEFAULT` | default | Default |
| 1 | `SCE_YAML_COMMENT` | comment | Comment |
| 2 | `SCE_YAML_IDENTIFIER` | identifier | Identifier |
| 3 | `SCE_YAML_KEYWORD` | keyword | Keyword |
| 4 | `SCE_YAML_NUMBER` | number | Number |
| 5 | `SCE_YAML_REFERENCE` | identifier | Reference/repeating value |
| 6 | `SCE_YAML_DOCUMENT` | operator | Document delimiting line |
| 7 | `SCE_YAML_TEXT` | literal string | Text |
| 8 | `SCE_YAML_ERROR` | error | Text |
| 9 | `SCE_YAML_OPERATOR` | operator | Operator |

## `zig`

**Properties**

- `fold` (bool)

**Word lists** (slot order)

0. Primary keywords
1. Secondary keywords
2. Tertiary keywords
3. Global type definitions

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_ZIG_DEFAULT` | default | White space |
| 1 | `SCE_ZIG_COMMENTLINE` | comment line | Comment: // |
| 2 | `SCE_ZIG_COMMENTLINEDOC` | comment line documentation | Comment: /// |
| 3 | `SCE_ZIG_COMMENTLINETOP` | comment line documentation | Comment: //! |
| 4 | `SCE_ZIG_NUMBER` | literal numeric | Number |
| 5 | `SCE_ZIG_OPERATOR` | operator | Operator |
| 6 | `SCE_ZIG_CHARACTER` | literal string character | Single quoted string |
| 7 | `SCE_ZIG_STRING` | literal string | Double quoted string |
| 8 | `SCE_ZIG_MULTISTRING` | literal string multiline | Multiline string introduced by two backslashes |
| 9 | `SCE_ZIG_ESCAPECHAR` | literal string escapesequence | Escape sequence |
| 10 | `SCE_ZIG_IDENTIFIER` | identifier | Identifier |
| 11 | `SCE_ZIG_FUNCTION` | identifier | Function definition |
| 12 | `SCE_ZIG_BUILTIN_FUNCTION` | identifier | Builtin function |
| 13 | `SCE_ZIG_KW_PRIMARY` | keyword | Primary keywords |
| 14 | `SCE_ZIG_KW_SECONDARY` | identifier | Secondary keywords |
| 15 | `SCE_ZIG_KW_TERTIARY` | identifier | Tertiary keywords |
| 16 | `SCE_ZIG_KW_TYPE` | identifier | Global types |
| 17 | `SCE_ZIG_IDENTIFIER_STRING` | identifier | Identifier using @"" syntax |
| 18 | `SCE_ZIG_STRINGEOL` | error literal string | End of line where string is not closed |

## `dockerfile` *(first-party, `extended` feature)*

**Properties**

- `fold` (bool) — Set this property to 0 to disable stage folding.
- `fold.compact` (bool) — Set this property to 1 to mark blank lines as fold points.

**Word lists** (slot order)

0. Instructions
1. Parameters

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_DOCKERFILE_DEFAULT` | default | White space |
| 1 | `SCE_DOCKERFILE_COMMENT` | comment | Comment |
| 2 | `SCE_DOCKERFILE_INSTRUCTION` | keyword | Build instruction |
| 3 | `SCE_DOCKERFILE_PARAMETER` | parameter | Parameter: AS stage alias, --flag or heredoc opener |
| 4 | `SCE_DOCKERFILE_VARIABLE` | variable | Variable substitution |
| 5 | `SCE_DOCKERFILE_STRING` | string | Quoted string |
| 6 | `SCE_DOCKERFILE_NUMBER` | number | Number |
| 7 | `SCE_DOCKERFILE_HEREDOC` | string heredoc | Heredoc content |

## `hcl` *(first-party, `extended` feature)*

**Properties**

- `fold` (bool) — Set this property to 0 to disable block folding.
- `fold.compact` (bool) — Set this property to 1 to mark blank lines as fold points.

**Word lists** (slot order)

0. Block types
1. Value keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_HCL_DEFAULT` | default | White space |
| 1 | `SCE_HCL_COMMENT` | comment | Comment (#, // and /* */) |
| 2 | `SCE_HCL_IDENTIFIER` | identifier | Identifier or attribute name |
| 3 | `SCE_HCL_BLOCK` | keyword block | Block type keyword (word list 0) |
| 4 | `SCE_HCL_KEYWORD` | keyword | Value keyword (word list 1) |
| 5 | `SCE_HCL_STRING` | string | Quoted string (single-line) |
| 6 | `SCE_HCL_NUMBER` | number | Number |
| 7 | `SCE_HCL_OPERATOR` | operator | Operator or delimiter (incl. <<[-]DELIM openers) |
| 8 | `SCE_HCL_HEREDOC` | string heredoc | Heredoc content |
| 9 | `SCE_HCL_INTERPOLATION` | variable interpolation | ${...} interpolation inside strings and heredocs |

## `swift`

**Properties**

- `fold` (bool) — Set this property to 0 to disable block folding.
- `fold.compact` (bool) — Set this property to 1 to mark blank lines as fold points.

**Word lists** (slot order)

0. Keywords
1. Type names

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_SWIFT_DEFAULT` | default | White space |
| 1 | `SCE_SWIFT_COMMENT` | comment | Comment (//, nested /* */, #! shebang) |
| 2 | `SCE_SWIFT_KEYWORD` | keyword | Keyword (word list 0) |
| 3 | `SCE_SWIFT_IDENTIFIER` | identifier | Identifier (incl. backtick-quoted) |
| 4 | `SCE_SWIFT_TYPE` | type | Type name (word list 1) |
| 5 | `SCE_SWIFT_NUMBER` | number | Number |
| 6 | `SCE_SWIFT_STRING` | string | String (single-line, raw #"..."#, multi-line content) |
| 7 | `SCE_SWIFT_OPERATOR` | operator | Operator or delimiter (incl. the """ opener token) |
| 8 | `SCE_SWIFT_INTERPOLATION` | variable interpolation | \( ... ) interpolation inside a string |
| 9 | `SCE_SWIFT_ATTRIBUTE` | attribute | Attribute (@available, @objc, ...) |
| 10 | `SCE_SWIFT_DIRECTIVE` | preprocessor directive | Compiler directive (#if, #selector, ...) |

## `kotlin`

**Properties**

- `fold` (bool) — Set this property to 0 to disable block folding.
- `fold.compact` (bool) — Set this property to 1 to mark blank lines as fold points.

**Word lists** (slot order)

0. Hard keywords
1. Soft keywords and modifiers

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_KOTLIN_DEFAULT` | default | White space |
| 1 | `SCE_KOTLIN_COMMENT` | comment | Comment (//, nested /* */, #! shebang) |
| 2 | `SCE_KOTLIN_KEYWORD` | keyword | Hard keyword (word list 0) |
| 3 | `SCE_KOTLIN_IDENTIFIER` | identifier | Identifier (incl. backtick-quoted) |
| 4 | `SCE_KOTLIN_SOFTKEYWORD` | keyword modifier | Soft keyword or modifier (word list 1) |
| 5 | `SCE_KOTLIN_NUMBER` | number | Number |
| 6 | `SCE_KOTLIN_STRING` | string | String (escaped single-line, raw """ content) |
| 7 | `SCE_KOTLIN_OPERATOR` | operator | Operator or delimiter (incl. the """ opener token) |
| 8 | `SCE_KOTLIN_INTERPOLATION` | variable interpolation | $name / ${ ... } string template |
| 9 | `SCE_KOTLIN_CHAR` | string char | Character literal ('c', '\n', '\u0041') |
| 10 | `SCE_KOTLIN_ATTRIBUTE` | attribute | Annotation or label reference (@Inject, break@loop) |

## `groovy`

**Properties**

- `fold` (bool) — Set this property to 0 to disable block folding.
- `fold.compact` (bool) — Set this property to 1 to mark blank lines as fold points.

**Word lists** (slot order)

0. Hard keywords
1. Modifiers, primitive types and soft keywords

| Style | Constant | Tags | Description |
| --- | --- | --- | --- |
| 0 | `SCE_GROOVY_DEFAULT` | default | White space |
| 1 | `SCE_GROOVY_COMMENT` | comment | Comment (//, nested /* */, #! shebang) |
| 2 | `SCE_GROOVY_KEYWORD` | keyword | Hard keyword (word list 0) |
| 3 | `SCE_GROOVY_IDENTIFIER` | identifier | Identifier |
| 4 | `SCE_GROOVY_SOFTKEYWORD` | keyword type | Modifier, primitive type or soft keyword (word list 1) |
| 5 | `SCE_GROOVY_NUMBER` | number | Number |
| 6 | `SCE_GROOVY_STRING` | string | String ('...', "...", '''...''', """...""", /slashy/) |
| 7 | `SCE_GROOVY_OPERATOR` | operator | Operator or delimiter (incl. the '''/""" opener tokens) |
| 8 | `SCE_GROOVY_INTERPOLATION` | variable interpolation | $name / ${ ... } GString interpolation |
| 9 | `SCE_GROOVY_ATTRIBUTE` | attribute | Annotation (@SuppressWarnings) |
