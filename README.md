<div align="center">

# Syntax

**Syntax is a standalone Rust lexical analysis and syntax-highlighting engine designed to work with Edit.**

Language lexers, styling infrastructure, and a Lexilla-compatible C ABI —
built for byte-exact behavioural parity with the classic lexer-library
interface conventions.

[![CI](https://github.com/notepadrust/Syntax/actions/workflows/ci.yml/badge.svg?branch=develop)](https://github.com/notepadrust/Syntax/actions/workflows/ci.yml)

</div>

Syntax is a standalone Rust lexical analysis and syntax-highlighting engine
designed to work with Edit: it turns document text into styled tokens
through language lexers, driven by Edit (or any host implementing the
document interface). Lexer names, `SCLEX_*` identifiers, style numbers, word
list slots, and property names follow the classic lexer-library conventions
so existing host configuration ports over unchanged.

## Status

The full upstream catalogue is ported: all 125 upstream lexers (138 catalogue
entries including aliases) are implemented and verified against the C++
reference byte-for-byte. Verification runs on three independent layers:

1. **Differential fixtures** (1109 fixture pairs): self-authored documents
   run through both the Rust port and the compiled C++ reference; style
   bytes and fold levels must match exactly.
2. **Upstream TestLexers corpus** (`crates/syntax/tests/upstream-examples/`, 231 documents
   in 60 language directories): the reference project's own black-box
   regression suite — historical bug reports with `.styled`/`.folded`
   expected outputs — run three ways (whole document, per line, and with
   CRLF line endings), all byte-exact.
3. **Metadata conformance** (`tests/metadata/`): every lexer's style names,
   tags and descriptions, word list descriptions, properties (names, types,
   descriptions), sub-style bases, Unicode-line-end capability and the
   catalogue order itself are checked against the reference
   `lexerMetadata.txt` (139 upstream lexers minus `bib`, which the reference
   crashes on for every input).

4. **Edit integration** (`--features edit`, `tests/edit_integration.rs`):
   the lexers driven through Edit's `LexerInstance` contract —
   `SCI_COLOURISE` style and fold bytes on an Edit document equal the
   reference-document bytes for the same text, keyword lists installed
   through `SCI_SETKEYWORDS` reach the lexer, and incremental re-lexing
   from a mid-document position reproduces the whole-document result.

| Component | Status |
| --- | --- |
| Lexer infrastructure (`LexAccessor`, `StyleContext`, `WordList`, `PropSetSimple`, `OptionSet`, `SubStyles`, `SparseState`, `CharacterSet`, `CharacterCategory`) | Implemented, unit tested against upstream test suites |
| `a68k` (`SCLEX_A68K`) | Implemented, differentially verified against the C++ reference (68k assembly: styles reset per line, `;` comments whose uppercase words classify against the alert list with `\<doxygen>` keyword detection, `\`-prefixed local labels including the `\\@` macro-local form, `%`/`$` binary/hex numbers, strings that include the terminal quote, `\n` macro arguments, one- and two-char operators) |
| `abaqus` (`SCLEX_ABAQUS`) | Implemented, differentially verified against the C++ reference (`**` comment lines, `*keyword` lines with `,`-separated `param=value` arguments, data lines colouring only numbers/strings/commas, anything else flagged with the processor error style, whole-line fold levels from the `*step`/`*part`/`*instance`/`*assembly` vs `*end…` block words with comment and data line grouping) |
| `ada` (`SCLEX_ADA`) | Implemented, differentially verified against the C++ reference (comments, string/character contexts with EOL error styles, `<<label>>` validity checks, based literals and Ada number validation, identifier validity rules, apostrophe/attribute line state) |
| `apdl` (`SCLEX_APDL`) | Implemented, differentially verified against the C++ reference (`!` line and `!!` block comments, strings tracking the opening quote kind, six keyword lists with `*`/`/` command introducers after non-graphic characters, exponent-sign numbers, and `*if`/`*do`/`*dowhile` vs `*endif`/`*enddo` token folding with whitespace-tolerant scanning) |
| `as` (`SCLEX_AS`) | Implemented, differentially verified against the C++ reference (GNU Assembler profile: `#` comments with the `lexer.as.comment.character` override, AT&T-style registers) |
| `asciidoc` (`SCLEX_ASCIIDOC`) | Implemented, differentially verified against the C++ reference (Markdown-derived: six heading levels, `*`/`.` list markers, blockquotes, single/double strong and emphasis spans, `+literal+`, links, attribute lines, block comments and `----`/`++++`/`////`/`....` fenced blocks that survive newlines, escaped characters, directive/macro/admonition keyword table) |
| `asn1` (`SCLEX_ASN1`) | Implemented, differentially verified against the C++ reference (four keyword lists, `--` comments, strings, `::=` operator with `{ … }` OID definitions and trap-number sub-loops) |
| `asy` (`SCLEX_ASYMPTOTE`) | Implemented, differentially verified against the C++ reference (two keyword lists, `@`-prefixed identifiers, `/* */`/`//` comments, strings and characters with escapes and EOL error takeover, `#` first-line skipping, generic backslash line continuation, brace folding plus `draw`/`pair`/`label` drawing-line run detection) |
| `au3` (`SCLEX_AU3`) | Implemented, differentially verified against the C++ reference (AutoIt v3: `#cs`/`#comments-start` block comments with the `;` line-skip quirk, `$variables`, `@macros`, `#include <…>` angle-bracket strings, send-key highlighting inside strings incl. `{key count}` second parameters and re-entry after `}`, `_` continuation backtracking, last-word fix-up, the folder counting first words with `if … then` gating, `select`/`switch` double folds and `fold.comment` mode 2) |
| `ave` (`SCLEX_AVE`) | Implemented, differentially verified against the C++ reference (six keyword lists classified from lower-cased identifiers, `'` line comments, `#` enumeration tokens, strings that do not leak onto the next line, and keyword/brace/paren folding from `then`/`for`/`while` vs `end`/`elseif`) |
| `avs` (`SCLEX_AVS`) | Implemented, differentially verified against the C++ reference (six keyword lists, nested `/* */` and `[* *]` comments with per-line state, `"""` triple strings, loose numbers, block-comment and brace folding) |
| `baan` (`SCLEX_BAAN`) | Implemented, differentially verified against the C++ reference (Baan 3GL/4GL: `|` and `|*` comments, `dllusage` documentation blocks, strings that end-of-line unless the next line starts with `^`, `-0x` hex and signed `e` numbers with invalid-run identifier restyling, `#` preprocessor known-tag table with `#pragma`/`#define` line flags, abridged keyword matching via `~` lists, `:`-appended section keywords, `domain`/`function` definition styling, the table/SQL/DLL identifier shape table (`tccom001`, `rcd.txxx001`, `._index#`, …), syntax/keyword/section/inner-level folding options) |
| `asm` (`SCLEX_ASM`) | Implemented, differentially verified against the C++ reference (MASM/NASM: eight keyword lists, `COMMENT ~…~` directive comments with the `lexer.asm.comment.delimiter` override, three string quote kinds with escapes and EOL errors, syntax-based directive folding plus explicit `;{`/`;}` fold markers and multi-line comment folding) |
| `bash` (`SCLEX_BASH`) | Implemented, differentially verified against the C++ reference |
| `batch` (`SCLEX_BATCH`) | Implemented, differentially verified against the C++ reference |
| `bullant` (`SCLEX_BULLANT`) | Implemented, differentially verified against the C++ reference (raw-index colouriser using the C-family styles: `@off`/`@on` block comments, `#` line comments, doubled-quote escapes in strings and characters with EOL takeover, keyword classification of lower-cased words, and fold levels computed inside the colouriser from `method`/`case`/`class`/… openers vs `end` with the once-per-line rule) |
| `caml` (`SCLEX_CAML`) | Implemented, differentially verified against the C++ reference (OCaml + SML modes: based numbers via the `baseT` table, `` ` `` tag names, `#` directives, char-literal vs identifier fallback, nested `(* *)` comments, `lexer.caml.magic` read-only comments riding the high style bit, SML embedded-whitespace backtrack) |
| `cil` (`SCLEX_CIL`) | Implemented, differentially verified against the C++ reference (MSIL: labels only at line start when not beginning with `.`/digit, string line continuations, `//`/`/* */` comments, three keyword lists, brace folding with `fold.cil.comment.multiline`) |
| `clarion` / `clarionnocase` (`SCLEX_CLW` / `SCLEX_CLWNOCASE`) | Implemented, differentially verified against the C++ reference (column-1 labels with dot-syntax restart, nine keyword lists, `!`/`|` comments, `@` picture strings with parenthesis counting, integer/real constants with hex `A-F` and base `B`/`O`/`H` suffixes, `:`-terminated standard equates; the nocase variant upper-cases identifiers before lookups) |
| `blitzbasic` / `purebasic` / `freebasic` (`SCLEX_BLITZBASIC` / `SCLEX_PUREBASIC` / `SCLEX_FREEBASIC`) | Implemented, differentially verified against the C++ reference (shared character-classification lexer: `.` labels, `#constants` and preprocessor tokens, the QBASIC `' $Include` hack, `/'` `/` block comments with Doxygen keyword styling, `&h`/`&b`/`%` number forms, per-variant multi-word fold tokens with the single-blank rule and explicit markers) |
| `fsharp` (`SCLEX_FSHARP`) | Implemented, differentially verified against the C++ reference (F# 5.0: five keyword lists with identifier-prefix rules, nestable `(* *)` stream comments in the line state, `[<…>]` attributes, `<@…@>` quotations, `` ``…`` `` quoted identifiers, character literals with Unicode escapes, plain/`@`-verbatim/triple-quoted strings, preprocessor `#` directives, bash-derived folding) |
| `cmake` (`SCLEX_CMAKE`) | Implemented, differentially verified against the C++ reference |
| `csound` (`SCLEX_CSOUND`) | Implemented, differentially verified against the C++ reference (opcode/header/user keyword lists, p/a/k/i/g rate-variable classification by leading letter, `instr`/`endin` instrument folding) |
| `cpp` / `cppnocase` (`SCLEX_CPP` / `SCLEX_CPPNOCASE`), also serving JavaScript and TypeScript as upstream does (no dedicated JavaScript module exists) | Implemented, differentially verified against the C++ reference (preprocessor, raw/triple/backquoted strings incl. `${}` template interpolation, regex-literal disambiguation, inactive blocks, sub-styles, folding; JavaScript and TypeScript host keyword sets from the reference `langs.model.xml` covered by dedicated fixtures) |
| `coffeescript` (`SCLEX_COFFEESCRIPT`) | Implemented, differentially verified against the C++ reference (`#` and `###` comments, regex detection from the previous non-white character or preceding keyword with postfix-operator disambiguation, `///` verbose regexes with `#` comment lines, `#{}` interpolation into nested states, `@instance` properties, Python-style indentation folding with `fold.coffeescript.comment` comment-block folding) |
| `conf` (`SCLEX_CONF`) | Implemented, differentially verified against the C++ reference (Apache-style config: `#` comments, `.ext` sections, directive/parameter keyword classification of lower-cased words, backslash-aware strings, IP detection for dotted numbers) |
| `css` (`SCLEX_CSS`, incl. SCSS/LESS/HSS modes) | Implemented, differentially verified against the C++ reference |
| `d` (`SCLEX_D`) | Implemented, differentially verified against the C++ reference (nested `/+ +/` comments through per-line state, `/** */`/`///` doc comments with Doxygen keyword classification and error styles, hex/exponent number scanning, `r"…"`/backtick strings with `c`/`w`/`d` suffixes, `..` range operator, brace/nested-comment/explicit/`at.else` folding) |
| `dart` (`SCLEX_DART`) | Implemented, differentially verified against the C++ reference (Notepad4-derived: nested `/* */` and doc variants with the level in the line state, all eight string forms incl. raw and triple multiline, escapes incl. `\u{…}`, `$identifier`/`${expr}` interpolation through a (outer state, brace count) stack with backtracking to the start line, `@metadata`, `#symbol` identifiers/operators, map-key/named-parameter before `:`, four keyword lists, brace folding) |
| `dataflex` (`SCLEX_DATAFLEX`) | Implemented, differentially verified against the C++ reference (Pascal-derived: `//` and `#REM` comments, `#` preprocessor commands, `$`/`|CI$` hex numbers, `{meta tags}`, image lines, quote-kind state carried in the line state, `!` iCode, `file.field` suppression of keyword/scope classification, image-stream/comment-run/`#command` nesting/scope-pair folding with `fold.dataflex.compilerlist`) |
| `diff` (`SCLEX_DIFF`) | Implemented, differentially verified against the C++ reference |
| `dmap` (`SCLEX_DMAP`) | Implemented, differentially verified against the C++ reference (MSC Nastran: data after column 72 and `$` comments ignored via the Fortran-derived machine, three keyword lists classified lower-cased, doubled-quote escapes in both string kinds, and `do while`/`then` vs `else if`/`enddo`/`endif` keyword folding) |
| `dmis` (`SCLEX_DMIS`) | Implemented, differentially verified against the C++ reference (DMIS metrology: `$$` comments, `(label)` forms suppressed after `IF` major words via the per-line flag, upper-cased word classification across four lists, folding from start/end word lists with comment/string positions excluded) |
| `ecl` (`SCLEX_ECL`) | Implemented, differentially verified against the C++ reference (C-like ECL: `#` preprocessor with backslash continuations, `///` doxygen comments with doc-keyword/error states, `@"…"` verbatim strings, `u'c'` qualified characters, `/regex/` after `(=,`, `uuid` runs, seven keyword lists with value-type digit/underscore stripping, brace/comment/box/`#region` folding) |
| `edifact` (`SCLEX_EDIFACT`) | Implemented, differentially verified against the C++ reference (UNA-header-driven separators with `?` release escapes, UNH/UNG highlighting gated by `lexer.edifact.highlight.un.all`, whole-segment-on-one-line validation, UNH/UNG vs UNT/UNE folding) |
| `eiffel` / `eiffelkw` (`SCLEX_EIFFEL` / `SCLEX_EIFFELKW`) | Implemented, differentially verified against the C++ reference (`--` comments, `%` string escapes, both folding schemes: indentation with blank-line lookahead and the class/feature keyword rules with the `deferred` suppression) |
| `errorlist` (`SCLEX_ERRORLIST`) | Implemented, differentially verified against the C++ reference (whole-line recognition of tool diagnostics — Python, GCC, Microsoft, Borland, Perl, .NET, Lua, ctags, diff, PHP, Fortran compilers, HTML Tidy, Java stack traces, Bash, GCC excerpts — through the hand-rolled state machine, `lexer.errorlist.value.separate` styling the matched value part as style 21, `lexer.errorlist.escape.sequences` colourising `ESC [` sequences with the SGR colour matrix) |
| `escript` (`SCLEX_ESCRIPT`) | Implemented, differentially verified against the C++ reference (three keyword lists with the `escript.case.sensitive` option, generic backslash line continuation, `/* */` and `//` comments, brace vs operator characters, and word3 folding plus `//{`/`//}` explicit fold markers in line comments) |
| `escseq` (`SCLEX_ESCSEQ`) | Implemented, differentially verified against the C++ reference (whole-line colourising of `ESC [` control sequence introducers: `m`-terminated sequences styled as identifiers and, with `lexer.escseq.colour.text`, restyling the following text from the full SGR fore/back/bold parameter matrix, `K` sequences, unterminated sequences unknown to line end) |
| `f77` (`SCLEX_F77`) | Implemented, differentially verified against the C++ reference (fixed-format column rules: label field, column-6 continuation, past-column-72 text, `C`/`*` comment lines, `CDEC$`-style directives, keyword folding) |
| `flagship` (`SCLEX_FLAGSHIP`) | Implemented, differentially verified against the C++ reference (Harbour/xBase: five keyword lists with the `_C` inactive twins for `#pragma begindump` disabled blocks, `.and.`/`.or.`/`.not.` word operators, `.t.`/`.f.`/`nil` constants, Doxygen `@keywords` in doc comments with error styling, `#include <...>` with the quote-kind carry, `{^date}` braces, indentation folding with blank-line lookahead) |
| `fortran` (`SCLEX_FORTRAN`) | Implemented, differentially verified against the C++ reference (free-format `&` continuations with trailing `!` comments, BOZ `b'…'`/`o'…'`/`z'…'` literals, `.eq.`-style operators, doubled-quote strings, labels, `!dec$` directives, `forall`/`where` single-line form handling, `select` constructs, column-aligned comment-block folding, do-label suppression) |
| `forth` (`SCLEX_FORTH`) | Implemented, differentially verified against the C++ reference (six keyword slots, `\\` and `( )` comments, `$hex`/`%binary`/decimal numbers, `: definition` highlighting, `{locale}` blocks) |
| `gui4cli` (`SCLEX_GUI4CLI`) | Implemented, differentially verified against the C++ reference (first-word classification of capitalised command words against globals/attributes/controls/commands/events, `//` and `/* */` comments, quote-kind string tracking, `;` end-of-command operator, `\` escapes applying inside strings too, folding at event/global lines) |
| `haskell` / `literatehaskell` (`SCLEX_HASKELL` / `SCLEX_LITERATEHASKELL`) | Implemented, differentially verified against the C++ reference (keyword-mode machinery for `import qualified/safe/… as/hiding`, `module`, `foreign` FFI and `type family`, capital-qualified module names, constructor operators vs the lone `::` cons, MagicHash `foo##`/`42##`, `0x`/`0o`/exponent numbers, `--` comments with the `-->` operator takeover, nested `{- -}` block comments cycling three styles by nesting level, `{-# … #-}` pragmas with inner `--`/`{-` handling (including the line-start `#-}` preprocessor-hijack quirk), `#` preprocessor mode with `styling.within.preprocessor`, Template Haskell quotes `'n`/`''T`/promoted `':~>`/`'[T]`, `?` implicit parameters, `\`-newline continuations in strings and preprocessor lines, bird-track `>` and LaTeX `\begin{code}`/`\end{code}` literate modes carried through the line state, Python-style indentation folder with `fold.haskell.imports` and the first-import-line offset) |
| `hollywood` (`SCLEX_HOLLYWOOD`) | Implemented, differentially verified against the C++ reference (BlitzBasic/PureBasic/Lua-derived: 128-entry classification table where `.` counts as an identifier for plugin commands, `;` and `/* */` comments that do not close inside strings, `[[ ]]` string blocks, `$`/`0x`/`.5` numbers, `@` preprocessor tokens, `#` constants, four keyword lists with later lists overwriting earlier ones, `function`/`endfunction` folding) |
| `hypertext` (`SCLEX_HTML`) | Implemented, differentially verified against the C++ reference (tags, attributes, entities, comments, CDATA, SGML/DTD, embedded JS/VBScript/Python, PHP and ASP pre-processors, heredocs, Mako/Django, folding) |
| `x12` (`SCLEX_X12`) | Implemented, differentially verified against the C++ reference (envelope validation from the fixed-layout ISA header incl. element markers at all 16 fixed offsets, separator scanning to the following GS/IEA, ISA/IEA/GS/GE/ST/SE segment kinds with fold changes, multi-character segment separators with CRLF tails) |
| `xml` (`SCLEX_XML`) | Implemented, differentially verified against the C++ reference (XML declaration, processing instructions, CDATA, DTD blocks, folding) |
| `ihex` / `tehex` / `srec` (`SCLEX_IHEX` / `SCLEX_TEHEX` / `SCLEX_SREC`) | Implemented, differentially verified against the C++ reference (Intel HEX / Tektronix extended HEX / Motorola S-Record record parsers: start codes, byte-count validation against the counted digit pairs, address-field kinds, odd/even data digit-pair styling, one- or two's-complement checksum verification with wrong-checksum styling, garbage after the record end, and Intel HEX folding of data records under extended-address records) |
| `phpscript` (`SCLEX_PHPSCRIPT`) | Implemented, differentially verified against the C++ reference |
| `PL/M` (`SCLEX_PLM`) | Implemented, differentially verified against the C++ reference (raw-index colouriser: `/* */` comments, `'…''` doubled-quote strings, `$`-introduced control sequences to end of line, `$`-containing numbers and identifiers, multi-character `<=`/`=>`/`>>` operators, keyword classification of lower-cased identifiers, and `procedure`/`do`/`end` plus comment folding) |
| `po` (`SCLEX_PO`) | Implemented, differentially verified against the C++ reference (Gettext catalogs: comment/reference/flags/programmer-comment lines with the `fuzzy` takeover, line-state carried text kinds with escape handling and the three end-of-line error styles, line-state-equality folding) |
| `powerpro` (`SCLEX_POWERPRO`) | Implemented, differentially verified against the C++ reference (`//` and leading-`;` comments, `/* */` blocks, `?""` verbatim and `?#` alternate strings, `;;+` continuations, `function <name>`/`@label` highlighting with the trailing-word buffer so the last keyword at EOF is classified, `if … do` one-liner aware folding, always case-insensitive) |
| `json` (`SCLEX_JSON`) | Implemented, differentially verified against the C++ reference |
| `julia` (`SCLEX_JULIA`) | Implemented, differentially verified against the C++ reference (four keyword lists with `begin`/`end` bracket demotion, `#=`/`=#` nested block comments in the line state, `_`-separated numbers with the `..` interval takeover, char literals with `lexer.julia.highlight.lexerror`, triple-quoted docstrings and ``` `commands` ``` with triple-backtick forms, `raw"…"` strings that disable interpolation, `$var`/`$(expr)` interpolation with paren nesting, `:symbol`s, `@macros`, `::` type annotations, transpose-aware `'`, Unicode identifiers and operators) |
| `kix` (`SCLEX_KIX`) | Implemented, differentially verified against the C++ reference (`;` and `/* */` comments, `@macro` classification, `$variables`, keyword/function lists, numbers) |
| `kvirc` (`SCLEX_KVIRC`) | Implemented, differentially verified against the C++ reference (`#` comments with the channel-name/array-length compromise, `/* */` blocks, `"` strings embedding `$functions` and `%variables` with escapes, words whose text is read back from the document, module/namespace keyword matching for `.`/`:`-containing words, folding via `fold.kvirc.verbatim.blocks`) |
| `latex` (`SCLEX_LATEX`) | Implemented, differentially verified against the C++ reference (hand-rolled scanner: `\command` with `[optional]` arguments, `\begin{…}`/`\end{…}` tag validation with error styles, `$…$`/`$$…$$`/`\(…\)`/`\[…\]` math modes tracked per line so math environments nest, `{verbatim}`/`{lstlisting}`/`{comment}` environments and `\verb` delimiters, `\begin`/`\end` plus section-command folding carried through the per-line fold save state) |
| `lisp` (`SCLEX_LISP`) | Implemented, differentially verified against the C++ reference (two keyword slots, `;` and `#| |#` comments, `#` macro dispatch with radix literals and character literals, quoted symbols, `*special*` variables, operator-based parenthesis folding) |
| `lot` (`SCLEX_LOT`) | Implemented, differentially verified against the C++ reference (MPT LOT test-result transcripts: line-type detection from the first non-blank character, PASSED/FAILED/ABORTED end-of-lot messages, CR+LF-only record handling, pass/fail run folding) |
| `lout` (`SCLEX_LOUT`) | Implemented, differentially verified against the C++ reference (Lout: `@`-leading identifier classification, first-word-in-line keywords, delimiter operators, `@Begin`/`@End` and brace folding) |
| `lua` (`SCLEX_LUA`) | Implemented, differentially verified against the C++ reference |
| `makefile` (`SCLEX_MAKEFILE`) | Implemented, differentially verified against the C++ reference |
| `matlab` / `octave` (`SCLEX_MATLAB` / `SCLEX_OCTAVE`) | Implemented, differentially verified against the C++ reference (transpose-vs-string apostrophe tracking, `end` keyword/number by bracket depth, `!` commands, `...` continuation, nested block comments with line-state depth, `arguments` blocks and classdef scopes, keyword folding) |
| `opal` (`SCLEX_OPAL`) | Implemented, differentially verified against the C++ reference (hand-rolled scanner: `-` opens a comment only when followed by dash+space/tab, `/* */` blocks, `"` strings denying multi-line with backslash parity tracking, `_`/`-`-carrying case-sensitive words against Keywords and Sorts lists, `true`/`false` boolean constants) |
| `oscript` (`SCLEX_OSCRIPT`) | Implemented, differentially verified against the C++ reference (Livelink OScript: six-way identifier classification with `(`-method calls, `.`-member property access and static objects, `label:` recognition, `$`/`$$` globals, doubled-quote strings that cannot span lines, number runs accepting `E`/`.`/signed-`E`, the `#ifdef DOC` documentation-comment block, `//` and `/* */` comment folding, `#ifdef`/`#endif` and opener-keyword vs `end`/`until` folding) |
| `markdown` (`SCLEX_MARKDOWN`) | Implemented, differentially verified against the C++ reference |
| `maxima` (`SCLEX_MAXIMA`) | Implemented, differentially verified against the C++ reference (comment backtrack on resume, operators, `$`/`;` command endings, exponent-sign numbers, function-vs-variable classification by following `(`) |
| `perl` (`SCLEX_PERL`) | Implemented, differentially verified against the C++ reference (quote-like operators, regex disambiguation, here-docs incl. indented, POD, formats, sub prototypes, interpolated variable segments, POD/package/comment/heredoc folding) |
| `pascal` (`SCLEX_PASCAL`, incl. smart highlighting and multiline strings) | Implemented, differentially verified against the C++ reference |
| `powerbasic` (`SCLEX_POWERBASIC`) | Implemented, differentially verified against the C++ reference (`rem`→comment and `asm`→assembler keyword takeovers, `%`/`$` constants, `&h`/`&b`/`&o` based numbers, `#` keywords, `!` assembler lines, SUB/FUNCTION/STATIC/CALLBACK/MACRO folding via the uppercase matcher with single-line-macro detection) |
| `pov` (`SCLEX_POV`) | Implemented, differentially verified against the C++ reference (POV-Ray SDL: eight keyword lists with directive validation and bad-directive styling, nested `/* */` comments per-line, `//{`/`//}` explicit fold points, 256-character string cap, directive/brace/comment folding) |
| `powershell` (`SCLEX_POWERSHELL`, incl. here-strings and doc comments) | Implemented, differentially verified against the C++ reference |
| `abl` (`SCLEX_PROGRESS`) | Implemented, differentially verified against the C++ reference (Progress 4GL: CPP-derived with nestable `/* */` comments tracked in the line state, `~` continuations incl. inside strings, `&` preprocessor statements at sentence starts, compound `a.b.c` identifiers, `@annotations`, comment task markers, sentence-start keyword lists 2/3 opening blocks with `end…`/`forward…` closing styles, sentence-state reconstruction via backwards scan, keyword folding) |
| `props` (`SCLEX_PROPERTIES`) | Implemented, differentially verified against the C++ reference |
| `sql` (`SCLEX_SQL`, incl. PL/SQL folding and SQL*Plus) | Implemented, differentially verified against the C++ reference |
| `stata` (`SCLEX_STATA`) | Implemented, differentially verified against the C++ reference (keyword/type classification of identifiers, `*` comments only before any non-comment character on the line, `/* */` and `//` comments, strings escaping only `$`, `` ` `` and `\`, number words that accept hex forms and suffixes, and `{`/`}` folding with `fold.at.else`) |
| `fcST` (`SCLEX_STTXT`) | Implemented, differentially verified against the C++ reference (IEC 6-1-31-3 Structured Text: `(* *)`/`//` comments, `{pragma}` blocks, `$`-suppressed string termination, `#`-numbers falling through hex-number and date/time forms, VAR-section and keyword folding with comment-line and pragma runs) |
| `TACL` (`SCLEX_TACL`) | Implemented, differentially verified against the C++ reference (Tandem Advanced Command Language: `{`/`{*`/`==` comments, `comment` keyword takeover to EOL, `#`/`|`/`^`/`_` identifiers, `[`/`]` bracket folding, `{$region}` preprocessor folds) |
| `tads3` (`SCLEX_TADS3`) | Implemented, differentially verified against the C++ reference (Text Adventure Development System: single vs double quoted strings with separate styles and line-state carry, `<< … >>` expression interpolation (single-quoted strings nest inside, double-quoted strings resume as `SCE_T3_X_STRING`), `<.library directives>`, `{message parameters}`, embedded HTML tags with quoted attribute strings including nested `<< … >>` re-entry, `is in`/`not in` whitespace look-ahead, user keyword lists 1–3 consulted in reverse order, `#` preprocessor, hex/exponent numbers, `...` placeholder, folding of brace-style and braceless top level blocks with the `T3_EXPECTING*` bits packed into the high fold-level half plus string/comment transitions) |
| `TAL` (`SCLEX_TAL`) | Implemented, differentially verified against the C++ reference (Tandem Application Language in C-family styles: `!`/`!*` comments, `?`-preprocessor with backslash continuation, `$`/`^` identifiers, `asm` blocks styled as regex, begin/block/end folding with the `?section` restart) |
| `tcl` (`SCLEX_TCL`) | Implemented, differentially verified against the C++ reference (nine keyword slots, `${}` brace substitution, `$var(...)` substitution, quoted words with `[` sub-command tracking, comment boxes and `#~` block comments, command-expected tracking, `{keyword}` expansion words, folding performed inside the colouriser with line-state carry) |
| `tcmd` (`SCLEX_TCMD`) | Implemented, differentially verified against the C++ reference (Take Command/TCC: line-buffered CMD-style word scanner with special keywords accepting `cd\`/`echo.`/`path=` forms, `%n` arguments, `%~`/`%%~` modified variables, `%x…%` environment variables, `!var!` delayed expansion, `::` fake labels, drive-change lines, `@` hide commands, `(...)`/DO/IFF/SWITCH/TEXT folding) |
| `toml` (`SCLEX_TOML`, incl. tables, dotted/quoted keys, date-times and folding) | Implemented, differentially verified against the C++ reference |
| `troff` (`SCLEX_TROFF`) | Implemented, differentially verified against the C++ reference (Groff/Heirloom/Neatroff incl. man pages: request/command word classification against five keyword lists, the full escape scanner — string/macro/number registers, fonts, sizes, colours, glyphs, drawing/movement, device control, `\!`/`\?…\?` transparent embeds and `\{`/`\}` code blocks with the recursive bracket/quote length scanners — flow-control requests recursing into `'s1's2'` comparisons and brace-balanced numeric conditions, `\` and `\#` line continuations via the line state, `.ig` ignore blocks ended by backtracking over pending styles to the block start's end-mac argument, and end-macro (`.de`/`.am`-style) block folding with `fold.compact` lone-dot handling) |
| `python` (`SCLEX_PYTHON`) | Implemented, differentially verified against the C++ reference |
| `ruby` (`SCLEX_RUBY`) | Implemented, differentially verified against the C++ reference (keyword demotion of modifier forms, class/module/def name classification, `?`-character literals with control/escape sequences, symbols incl. operator symbols, globals, percent literals `%q %Q %r %w %W %x %i %I %s`, regexes with option tails, `#{}` interpolation with nested expression tracking, here-docs (indentable, quoted delimiters), `=begin/=end` POD, `__END__` data sections, indentation-echoing folding with endless-method fix-up) |
| `rust` (`SCLEX_RUST`) | Implemented, differentially verified against the C++ reference (raw strings/identifiers, byte/C strings, lifetimes, numeric escapes, doc comments, syntax/explicit folding) |
| `vhdl` (`SCLEX_VHDL`) | Implemented, differentially verified against the C++ reference (seven keyword slots, `--`/`--!`/`/* */` comments, strings with doubled quotes, character-literal vs tick disambiguation, extended identifiers `\\name\\`, structure-based folding with next-level in the high 16 bits) |
| `visualprolog` (`SCLEX_VISUALPROLOG`) | Implemented, differentially verified against the C++ reference (major/minor/directive/documentation keyword lists, nested `/* */` comments with `@doc` words, `[| … |]` embedded syntax with `{| … |}:ident` placeholders, Unicode-category identifier/variable/anonymous-variable classification, `@`-verbatim strings, line state packing verbatim flag, closing quote and the comment/embedded/placeholder stack, `{`/`}` folding) |
| `vb` / `vbscript` (`SCLEX_VB` / `SCLEX_VBSCRIPT`) | Implemented, differentially verified against the C++ reference |
| `zig` (`SCLEX_ZIG`) | Implemented, differentially verified against the C++ reference (`//`, `///` and `//!` comments tracked in the line state, `\\` multiline strings, escape sequences with `x`/`u{…}` digit counts, four keyword lists, `@builtin` identifiers, `@"identifier strings"`, decimal numbers continuing through `e`/`E` signs and non-`..` dots, brace folding that also folds comment runs and multiline strings) |
| `txt2tags` (`SCLEX_TXT2TAGS`) | Implemented, differentially verified against the C++ reference (`=`/`+` headers with list-title exceptions, `%`/`%!`/`%!preproc`/`%!postproc` whole-line states, fenced code blocks, `"""` block quotes, 20+-hyphen rules, inline bold/italic/underline/strikeout/code/table markup, the reference's quirky link scanning) |
| `yaml` (`SCLEX_YAML`) | Implemented, differentially verified against the C++ reference |
| Lexilla.h compatible C ABI | Implemented; Linux cdylib exports verified, Windows `Lexilla.dll` build exercised in CI. Runtime verification on a Windows Scintilla host is pending |
| `r` (`SCLEX_R`) | Implemented, differentially verified against the C++ reference (hex/exponent numbers with `L`/`i` qualifiers, `...`/`..N` objects, Unicode XID identifiers, backtick identifiers, `%..%` infix with EOL error style, `r"(...)"`-style raw strings with line-state delimiter/dash carry, escape-sequence option, identifier sub-styles, `{`/`}` folding with `fold.at.else`) |
| `raku` (`SCLEX_RAKU`) | Implemented, differentially verified against the C++ reference (formerly Perl 6: `#`( … `)` embedded multi-line comments with repeated delimiters, `=begin pod` POD blocks, Q language with `q`/`qq`/`qw`/`qx`/`qqw`/`qqx`/`qqww` and `:adverb` forms, `rx`/`s`/`m`/`tr`/`y`/bare `regex`/`rule`/`token` regexes with twin-capture second halves, `:to`/`:heredoc` heredocs with `qq` variable highlighting, version numbers, sigil/twigil/special/dynamic variables, `class`/`grammar` name highlighting, folding of code blocks, POD, comment runs and embedded comments) |
| `rebol` (`SCLEX_REBOL`) | Implemented, differentially verified against the C++ reference (`REBOL […]` preface state, `;` comments and `comment {`-driven block comments, nested `{ }` braced strings with the level carried in the line state, quoted strings and `#"` characters, `#{…}` binaries, pair/tuple/date/time numbers, `$money`, `%files`, URLs, emails, issues, tags, path refinements preserving keyword styles, `[`/`]` folding, eight keyword lists with list 8 precedence) |
| `registry` (`SCLEX_REGISTRY`) | Implemented, differentially verified against the C++ reference (Windows `.reg` files: `;` comments, value names detected by the trailing `=` lookahead, `:`-within-10 value types, `[-HKEY…]` deleted keys, `{GUID}` detection in strings and key paths, `\` escapes, `%1`/`%*` string parameters, `=`/`@`-gated hex digits and operators, key-path folding) |
| `ps` (`SCLEX_PS`) | Implemented, differentially verified against the C++ reference (`%` comments and the full DSC machinery (`%%Header:` values, `%%+` continuations), radix numbers `16#FF` with name-fallback on malformed forms, `/literal` and `//immeval`, `(text)` strings with nested parens and line-state carry, `<hex>` and `<~Base85~>` strings with bad-character styling, `ps.level` keyword gating, `{ }` procedure folding with `fold.at.else`) |
| `tex` (`SCLEX_TEX`) | Implemented, differentially verified against the C++ reference (Hans Hagen's context-conformant scheme: `%` comments, specials/groups/symbols, `\commands` classified per interface with the `auto.if`/`newif` machinery, `\^^xx` tokens, `% interface=...` first-line detection across all ConTeXt interfaces incl. the empty `latex` slot, folding from paired/unpaired commands, `%%--{{`/`%%}}--` markers, `\[`/`\]` and comment runs) |
| `sas` (`SCLEX_SAS`) | Implemented, differentially verified against the C++ reference (four keyword lists, `* … ;` comments, `/* */` and `//` forms, `%macro` classification; the reference's inert folder is ported faithfully, including its `SCE_R_OPERATOR` copy-paste quirk) |
| `scriptol` (`SCLEX_SCRIPTOL`) | Implemented, differentially verified against the C++ reference (backtick line comments and `` `` `` persistent comments, `//` and `/* */` comments, quote strings with backslash escapes and `'''`/`"""` triples, dotted identifiers styled with operator dots, `class`-prefixed class names, indentation folding that treats comment leaders as whitespace) |
| `sinex` (`SCLEX_SINEX`) | Implemented, differentially verified against the C++ reference (line-oriented: `*` comments, `+BLOCK`/`-BLOCK` record kinds, finite-state-machine real-number and `YY:DDD:SSSSS` date detection word by word, multi-line comment-run folding via `fold.comment`) |
| `smalltalk` (`SCLEX_SMALLTALK`) | Implemented, differentially verified against the C++ reference (classification-table driven: `"comments"`, `'strings'` with doubled quotes, `#symbols` incl. `#'quoted'` and binary-selector symbols, `$characters`, radix `2r1010`/scaled `3s14`/exponent numbers, `:=`, `^`, keyword-send identifiers, globals by capitalisation, self/super/nil/bools, special selectors from keyword list 0) |
| `nsis` (`SCLEX_NSIS`) | Implemented, differentially verified against the C++ reference (`;`/`#` comments with `\` continuations and `/* */` boxes, three quote styles with `$\` escapes and `$VAR`/`${VAR}` in-string highlighting, the full `!`-directive/`Section`/`Function`/`PageEx` word classification with `nsis.ignorecase`/`nsis.uservars`, numbers, and argument-word folding with next-line `!else`) |
| `null` (`SCLEX_NULL`) | Implemented, differentially verified against the C++ reference (plain text: all style bytes 0, only the final segment marked) |
| `inno` (`SCLEX_INNOSETUP`) | Implemented, differentially verified against the C++ reference (`[Sections]` with the code/messages mode line-state, `;` comments, `#` preprocessor, `{...}` inline expansions, quoted strings with EOL fallback, identifiers with the next-non-blank `=`/`:` keyword/parameter lookahead, Pascal `{ }`/`(* *)`/`//` comments in the code section, section-header folding) |
| `indent` (`SCLEX_INDENT`) | Implemented, differentially verified against the C++ reference (plain styling with indentation-based fold levels: one level per leading space, white/header flags from consecutive lines) |
| `bibtex` (`SCLEX_BIBTEX`) | Investigated, port deferred: the upstream `LexBibTeX.cxx` in the Lexilla 5.6.0 reference crashes under the reference harness on **every** input (the colouriser walks one line past the document end — `endPos = lengthDocument + 1` — so the line-end folding bookkeeping reads `TestDocument::lineLevels.at()` out of range, throwing `std::out_of_range` and in some paths faulting; multi-field entries `@a{x, y = z}` fault before any style is emitted). No reference output exists, so the port cannot be differentially verified; the port must wait for an upstream fix (same class as the known POD-on-line-0 crash but unrecoverable by input choice) |
| `erlang` (`SCLEX_ERLANG`) | Implemented, differentially verified against the C++ reference (three-level `%`/`%%`/`%%%` comments with `@doc`/`@spec` documentation keywords and the `to-late-to-comment` rule, atoms unquoted/`'quoted'`, `atom@node` names, `#records`, `?macros`, radix/float/exponent numerals, variables, strings, `$` characters, operators, `-preprocessor`/module attributes, `module:function` forms, keyword/brace/comment folding) |
| `COBOL` (`SCLEX_COBOL`) | Implemented, differentially verified against the C++ reference (fixed-form `*`/`/` comment lines keyed on the column counter and `*>` inline comments, quoted strings/literals, A/B/extended keyword classification with the `PIC 9(4)V99`-style number check, `?` column-0 preprocessor lines, the division/declaratives/section/paragraph containment line state, and folding from the containment bit count with the Area-A header rule and the header-removal pass) |
| `verilog` (`SCLEX_VERILOG`) | Implemented, differentially verified against the C++ reference (five keyword lists with the port-styling `input`/`output`/`inout`/`.port` line state, `` ` `` preprocessor directives with the full definition table and per-line `LinePPState` history (`ifdef`/`else`/`elsif`/`endif`/`define`/`undef`/`undefineall`), the inactive-code `0x40` style bit, `protected` regions, escaped identifiers, strings with EOL error style, comment-word documentation keywords, and the keyword-driven folder with case/fork/class/typedef/extern line states, comment folding and preprocessor folds) |
| `gap` (`SCLEX_GAP`) | Implemented, differentially verified against the C++ reference (four keyword lists, identifiers with escaped and `$` forms, numbers flowing into identifiers, `#` comments, strings/chars with EOL error styles, operators, line continuations, and `function`/`do`/`if`/`repeat` keyword folding) |
| `gdscript` (`SCLEX_GDSCRIPT`) | Implemented, differentially verified against the C++ reference (Python-derived: `#` and `##` comments, both quote kinds plus triple-quoted strings, `0x`/`0o`/`0b` literals, `@annotations` at line start, `$Node/Path` and `%UniqueNode` node paths, `class`/`func`/`extends` name-definition tracking with keywords2 sub-identifier suppression, identifier sub-styles, indentation-whinge indicator) |
| `SML` (`SCLEX_SML`) | Implemented, differentially verified against the C++ reference (three keyword lists, `` ` `` tag names, `#` line directives, base-prefixed numbers with `l`/`n` suffixes and exponent forms, operators with the `()`/`[]` keyword pair, four-level nested `(* *)` comments riding the style bits, characters/strings with escape handling, and the `lexer.caml.magic` path) |
| `sorcins` (`SCLEX_SORCUS`) | Implemented, differentially verified against the C++ reference (SORCUS install scripts: numbers exclude `M`-preceded digits which instead join identifiers, `;`/`'` comments, `"` strings with EOL error, `=` as the only operator) |
| `specman` (`SCLEX_SPECMAN`) | Implemented, differentially verified against the C++ reference (four keyword lists, `//` and `--` comments with `//!`/`--!` bang variants, `'<`/'>` HDL path delimiters, `'` signals, `$n` regex tags, `#`-only preprocessor lines with whitespace skipping, brace folding with `//{`/`--{` markers and `fold.at.else`) |
| `spice` (`SCLEX_SPICE`) | Implemented, differentially verified against the C++ reference (three keyword lists, `*`/`*~` comments, exponent-sign numbers, delimiter styling, line-state carried apostrophe rule) |
| `metapost` (`SCLEX_METAPOST`) | Implemented, differentially verified against the C++ reference (Hans Hagen's scheme: `%` comments, `"strings"`, `btex`/`etex`/`verbatimtex` TeX passages, `:=` clauses, specials/groups/symbols/commands, the `interface=...` first-line selection with the MetaFun extra list, and folding from keyword lists 3/4 via the word parser) |
| `mmixal` (`SCLEX_MMIXAL`) | Implemented, differentially verified against the C++ reference (leading-whitespace analysis, `@i` includes, label/opcode/reference states, registers, `#hex`, strings/chars) |
| `modula` (`SCLEX_MODULA`) | Implemented, differentially verified against the C++ reference (Modula-2/3: `(* *)` and `(**` doxygen comments with `@key` words, `<* *>` pragmas with `KEYWORD` pragma keys, mixed-case identifiers in default style, base-`N`-`_` based numbers, octal/listed escape codes with `STRSPEC`/`CHARSPEC` and `BADSTR` error styles, keyword-driven folding) |
| `magik` (`SCLEX_MAGIK`) | Implemented, differentially verified against the C++ reference (GE Smallworld: `_pragma`-style keywords classified against five lists, `#`/`##` comments, `"` strings, `:` symbolic expressions with `|..|` escapes, `@` labels, `%` characters, `#`/`"` handling before every state check so they start comments/strings even mid-keyword, folding from the sixth "Fold Containers" list with `fold.compact` bracket blocks) |
| `mssql` (`SCLEX_MSSQL`) | Implemented, differentially verified against the C++ reference (seven keyword lists with data-type-preferring word classification, `@variable`/`@@global` variables, doubled-quote `'string'`s, `"column"`/`[column]` names, `--` comments and line-state-tracked nested `/* */` comments, indent-based `fold`/`fold.comment`/`fold.compact` folding with `begin`/`case`/`end` levels) |
| `mysql` (`SCLEX_MYSQL`) | Implemented, differentially verified against the C++ reference (nine keyword lists classified from lowered identifiers with functions demoted without `(`, `@@system.variable` lookups, `` `quoted` `` identifiers with doubling, `#` and `-- ` comments, `/*! … */` hidden versioned commands adding `0x40` to the active styles, `{<placeholder>}` markers, `-- {`/`-- }` and begin/end/then/when/hidden-command folding with `fold.sql.only.begin`) |
| `nim` (`SCLEX_NIM`) | Implemented, differentially verified against the C++ reference (nested `#[ ]` and `##[ ]##` doc block comments through the line state, format-error number reporting, type suffixes like `'u8`, raw strings incl. `R"""` and generalized raw string identifiers, backtick operator definitions vs function names, option-gated highlight paths) |
| `nimrod` (`SCLEX_NIMROD`) | Implemented, differentially verified against the C++ reference (older Nim lexer on Python styles: raw-Accessor colouriser, case-insensitive keyword scanning that lower-cases and drops underscores, `r"…"`/`"""…"""` strings, `'c'` characters, `'suffix` numbers, backtick identifiers, Python-style indentation folder) |
| `nncrontab` (`SCLEX_NNCRONTAB`) | Implemented, differentially verified against the C++ reference (`#(…)#` task markers, escaped comments, `%ENV%` variables inside strings, word classification with the `i--` push-back) |
| `nix` (`SCLEX_NIX`) | Implemented, differentially verified against the C++ reference (Dart-derived: `#` comments, `"` strings with escapes, `''` multiline strings with `''$`/`'''`/`''\` escapes, `${…}` interpolation through a stack of (outer state, brace count) with nesting recorded in the line state for re-lex backtracking, attribute-set key and path-literal lookaheads incl. `<nixpkgs>` search paths, four keyword lists) |
| Catalogue completeness | Every upstream catalogue lexer is ported except BibTeX, which is documented unportable (the reference crashes on all input — see the upstream-quirks notes) |

The catalogue registers lexers with the same names and `SCLEX_*` identifiers
as upstream Lexilla, so a classic-host-compatible configuration ports over exactly
like the C++ library: `CreateLexer("cpp")`, keyword lists by slot,
`lexer.cpp.*` properties, and the same `SCE_*` style numbers.

## Usage

The host drives a lexer through the [`Document`] trait: it exposes the text
buffer, receives the style bytes, and stores per-line lexing state and fold
levels. A lexer instance is created by name (or mapped from an `SCLEX_*`
identifier with `lexer_name_from_id`), configured like a classic host
(keyword lists by slot index, options by property name), and then styles and
folds a position range:

```rust
use notepadrust_syntax::constants::{SCE_C_WORD, SC_FOLDLEVELBASE, SC_FOLDLEVELHEADERFLAG};
use notepadrust_syntax::document::Document;
use notepadrust_syntax::test_support::TestDocument; // any Document works

let mut lexer = notepadrust_syntax::create_lexer("cpp").unwrap();
assert_eq!(lexer.word_list_set(0, b"int return"), 0); // keywords by slot
assert_eq!(lexer.property_set("fold", b"1"), 0);     // options by name

let mut doc = TestDocument::new();
doc.set(b"int main() {\n    return 0;\n}\n");

lexer.lex(0, doc.length(), 0, &mut doc);  // style [start, start+len)
lexer.fold(0, doc.length(), 0, &mut doc); // fold levels for the range

assert_eq!(doc.style_at(0) as i32, SCE_C_WORD);
// A level word packs the line's level, the next line's level, and flags.
assert_eq!(
    doc.get_level(0),
    SC_FOLDLEVELBASE | ((SC_FOLDLEVELBASE + 1) << 16) | SC_FOLDLEVELHEADERFLAG
);
```

`lex` and `fold` take a position and a length, so an edit re-lexes only the
changed region: restart from the start of the edited line with the style of
the character before it, and let the line states carry the context. The
[`TestDocument`] shown above is the ready-made in-memory implementation the
behaviour tests use; an editor host implements `Document` over its own
buffer (Edit does this through the `edit` feature's `edit_adapter`, which
also satisfies Edit's `LexerInstance` contract so `Editor::set_lexer` accepts
these lexers directly).

[`Document`]: crates/syntax/src/document.rs
[`TestDocument`]: crates/syntax/src/test_support.rs

## How parity is verified

1. **Upstream unit tests.** The tests of `WordList`, `PropSetSimple`,
   `SparseState`, `CharacterSet`, `OptionSet`, and `InList` from the
   reference repository are ported as Rust tests.
2. **Differential fixtures.** `tools/generate_fixtures.py` builds the
   original C++ lexers (via a `reference_dump.cpp` harness kept next to the
   reference checkout), lexes a battery of 274 documents with configured
   keywords and properties, and stores the style bytes and fold levels under
   `crates/syntax/tests/fixtures/`. The Rust port must reproduce those
   outputs byte for byte; the fixtures are committed so `cargo test` needs
   no C++ toolchain.
3. **ABI round trip.** The C ABI tests fabricate a host `IDocument` object
   and drive `CreateLexer`, the `ILexer5` method table, styling, folding, and
   release exactly as a C++ host would. On top of that, a real C++ host
   program (`crates/syntax-cabi/host/host_roundtrip.cxx`, interface
   declarations transcribed from the reference `Lexilla.h`/`ILexer.h`)
   loads the built shared library, resolves all eight entry points, checks
   the catalogue (names, identifiers, a factory for every entry), and
   lexes and folds documents through genuine virtual dispatch — CI runs it
   on Linux against `liblexilla.so` and on Windows with MSVC against
   `Lexilla.dll`.

## Supported systems

| Platform | Status |
| --- | --- |
| Linux x64 | Development and testing platform; cdylib builds, C++ host round-trip in CI |
| Windows x64 | Delivery target (with Notepad); builds and the MSVC C++ host round-trip against `Lexilla.dll` are exercised in CI |

## Building

Prerequisites: a stable Rust toolchain (see `rust-toolchain.toml`; rustfmt
and clippy components are used by CI).

```sh
cargo build                 # library
cargo build -p notepadrust-syntax-cabi # also produces liblexilla.so / Lexilla.dll
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

### Edit integration feature

`cargo test --workspace --features edit` additionally verifies the Edit
adapter (`edit_adapter`): `EditLexer::by_name("cpp")` (or any catalogue
name) attaches a lexer through `Editor::set_lexer`, and the engine's
lexer-surface messages then flow through it. The dependency is one-way
(Syntax depends on Edit, never the reverse) and off by default, so the
plain library build has no engine dependency. The manifest resolves
`notepadrust-edit` from the reviewed Git revision (clean checkouts and
CI work out of the box); local development against a sibling Edit
checkout overrides it through an untracked `.cargo/config.toml`
`[patch]` entry.

## Benchmarks

`crates/syntax/benches/lexing.rs` is a dependency-free harness (median of
batches timed with `std::time::Instant`) that runs the same vendored corpus
documents the byte-exactness tests verify, plus `@1m` variants tiled to
about 1 MiB for large-document behaviour:

```sh
cargo bench -p notepadrust-syntax --bench lexing              # all cases
cargo bench -p notepadrust-syntax --bench lexing -- python    # only "python"
cargo bench -p notepadrust-syntax --bench lexing -- --quick --json  # short, JSON lines
```

Each case reports whole-document `lex` throughput, whole-document `fold`
throughput (folding enabled; `-` when the lexer has no separate folder —
hypertext folds inline during `lex`, markdown/errorlist define none), and
the cost of re-lexing a five-line window from a mid-document line boundary
with the style of the preceding character — the incremental work an edit
triggers. Baseline from a Linux x64 CI-class virtualised runner (medians of
5 batches; absolute numbers vary by machine, the harness is the
reproducible part). When comparing two CI artifacts, remember that hosted
runners swing widely on identical code: measured across consecutive runs
of unchanged lexer code, per-case lex throughput moved between −7% and
+49% (median +33%) purely from runner variance, so treat cross-run deltas
inside that band as noise and compare within a run for signal:

| Case | Bytes | Lex whole | Fold whole | Re-lex 5 lines | vs full |
| --- | ---: | ---: | ---: | ---: | ---: |
| bash/199Numbers.bsh | 2,635 | 27.0 µs · 93 MB/s | 14.7 µs · 171 MB/s | 2.0 µs | 7.5% |
| cpp/AllStyles.cxx | 2,072 | 32.6 µs · 61 MB/s | 13.2 µs · 150 MB/s | 1.2 µs | 3.7% |
| errorlist/AllStyles.err | 2,970 | 18.3 µs · 155 MB/s | — | 0.5 µs | 2.6% |
| fortran/test_fortran_folding.f90 | 805 | 14.2 µs · 54 MB/s | 10.4 µs · 74 MB/s | 2.3 µs | 16.2% |
| hypertext/mako.html | 2,486 | 56.3 µs · 42 MB/s | — | 2.9 µs | 5.1% |
| markdown/AllStyles.md | 514 | 6.1 µs · 80 MB/s | — | 1.0 µs | 17.0% |
| perl/perl-test-sub-prototypes.pl | 8,865 | 115.3 µs · 73 MB/s | 73.4 µs · 115 MB/s | 2.8 µs | 2.4% |
| python/AllStyles.py | 692 | 9.7 µs · 68 MB/s | 1.7 µs · 390 MB/s | 0.9 µs | 9.5% |
| raku/x.p6 | 1,072 | 36.2 µs · 28 MB/s | 7.5 µs · 136 MB/s | 2.9 µs | 7.9% |
| rust/Issue268.rs | 777 | 7.4 µs · 100 MB/s | 5.0 µs · 151 MB/s | 1.4 µs | 18.3% |
| sql/AllStyles.sql | 701 | 6.2 µs · 108 MB/s | 5.5 µs · 122 MB/s | 0.9 µs | 14.1% |
| vb/AllStyles.vb | 533 | 4.7 µs · 108 MB/s | 2.2 µs · 234 MB/s | 0.5 µs | 9.7% |
| yaml/x.yaml | 227 | 1.2 µs · 177 MB/s | 0.6 µs · 394 MB/s | 0.4 µs | 28.8% |
| bash/199Numbers.bsh@1m | 1,048,730 | 10.6 ms · 95 MB/s | 5.8 ms · 174 MB/s | 1.0 µs | 0.0% |
| cpp/AllStyles.cxx@1m | 1,050,504 | 16.5 ms · 61 MB/s | 6.5 ms · 154 MB/s | 65 µs | 0.4% |
| hypertext/mako.html@1m | 1,049,092 | 27.9 ms · 36 MB/s | — | 2.4 µs | 0.0% |
| python/AllStyles.py@1m | 1,049,072 | 19.6 ms · 51 MB/s | 2.4 ms · 439 MB/s | 1.3 µs | 0.0% |

Aggregate whole-document lexing across the cases: ~54 MB/s. Two behaviours
worth knowing when reading the numbers:

- Re-lexing five lines mid-document costs 1–3 µs on a 1 MiB document —
  two to three orders of magnitude below the full pass — which is the
  incremental-processing path an editor takes after a keystroke.
- The cpp restart cost includes rebuilding the preprocessor define table
  from the define history below the restart line, exactly as the reference
  lexer does; the tiled `AllStyles.cxx` (one `#define` repeated every ~200
  lines) accumulates thousands of history entries and pays ~65 µs, while
  ordinary documents with a handful of defines restart in ~1 µs.

## Repository layout

```
crates/syntax/           the lexer library
  src/constants.rs       SCLEX_*/SCE_* protocol constants
  src/document.rs        Document trait (the host side of the interface)
  src/lex_accessor.rs    buffered document access, styling, IndentAmount
  src/style_context.rs   the per-character lexer state machine context
  src/word_list.rs       sorted keyword lists (^ prefixes, ~ abbreviations)
  src/lexers/            the language lexers
  src/edit_adapter/      Edit integration behind the `edit` feature
  benches/lexing.rs      dependency-free throughput benchmarks
  tests/fixtures/        differential fixtures from the C++ reference
  tests/differential.rs  byte-for-byte comparison against those fixtures
  tests/edit_integration.rs  Edit-driven lexing parity (`edit` feature)
crates/syntax-cabi/      Lexilla.h compatible C ABI (Lexilla.dll)
  host/host_roundtrip.cxx  C++ host round-trip against the built library
tools/                   fixture and table generators
```

## Regenerating the differential fixtures

Maintainers with a checkout of the bundled C++ reference sources can
regenerate the expected outputs:

```sh
python3 tools/generate_fixtures.py <lexilla-cxx> <scintilla-include> <repo-root>
```

Committing the regenerated fixtures keeps the CI verification reproducible
without a C++ toolchain.

## Project relationship

Syntax is a first-party, independently developed engine of the notepadrust
ecosystem, designed to work with Edit. Behavioural parity with the classic
lexer-library conventions is verified by differential testing; the repository
is affiliated with no other project. The upstream Lexilla sources are
Copyright 1998-2021 by Neil Hodgson and distributed under their own license;
the vendored black-box regression corpus under
`crates/syntax/tests/upstream-examples/` carries that license
(`LICENSE-upstream.txt` alongside it).

## License

Original code is licensed under your choice of
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE). The vendored
reference corpus under `crates/syntax/tests/upstream-examples/`
carries its upstream licence (`LICENSE-upstream.txt`); the full
provenance record is [PROVENANCE.md](PROVENANCE.md).
