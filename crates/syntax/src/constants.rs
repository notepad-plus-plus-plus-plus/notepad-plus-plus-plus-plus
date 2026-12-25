//! Scintilla/Lexilla interface constants.
//!
//! Values are fixed by the Scintilla/Lexilla protocol and must not change:
//! the Notepad++++ application and any Notepad++-compatible host configure
//! lexers through these numeric identifiers.

/// Lexer interface version returned by [`crate::lexer_module::Lexer5::version`]
/// (`Scintilla::lvRelease5`).
pub const LV_RELEASE_5: i32 = 3;

/// Document interface version used by hosts of `IDocument` (`Scintilla::dvRelease4`).
pub const DV_RELEASE_4: i32 = 2;

/// Sentinel lexer identifier: container-managed styling (`SCLEX_CONTAINER`).
pub const SCLEX_CONTAINER: i32 = 0;
/// Sentinel lexer identifier: no lexer (`SCLEX_NULL`).
pub const SCLEX_NULL: i32 = 1;
/// First automatic (dynamic) lexer identifier (`SCLEX_AUTOMATIC`).
pub const SCLEX_AUTOMATIC: i32 = 1000;

// SCLEX identifiers for the lexers implemented in this crate.
// The remaining upstream SCLEX_* identifiers are added as their lexers are ported.

/// `SCLEX_CPP` — C, C++, C#, Java, JavaScript, IDL.
pub const SCLEX_CPP: i32 = 3;
/// `SCLEX_CPPNOCASE` — case insensitive variant of [`SCLEX_CPP`].
pub const SCLEX_CPPNOCASE: i32 = 35;
/// `SCLEX_PYTHON` — Python.
pub const SCLEX_PYTHON: i32 = 2;
/// `SCLEX_JSON` — JSON and JSON-LD.
pub const SCLEX_JSON: i32 = 120;

// ---------------------------------------------------------------------------
// Property types (`SC_TYPE_*`)
// ---------------------------------------------------------------------------

/// Property type: boolean (`SC_TYPE_BOOLEAN`).
pub const SC_TYPE_BOOLEAN: i32 = 0;
/// Property type: integer (`SC_TYPE_INTEGER`).
pub const SC_TYPE_INTEGER: i32 = 1;
/// Property type: string (`SC_TYPE_STRING`).
pub const SC_TYPE_STRING: i32 = 2;

// ---------------------------------------------------------------------------
// Folding levels (`SC_FOLDLEVEL*`)
// ---------------------------------------------------------------------------

/// Base folding level (`SC_FOLDLEVELBASE`).
pub const SC_FOLDLEVELBASE: i32 = 0x400;
/// Fold level flag marking whitespace-only lines (`SC_FOLDLEVELWHITEFLAG`).
pub const SC_FOLDLEVELWHITEFLAG: i32 = 0x1000;
/// Fold level flag marking header lines (`SC_FOLDLEVELHEADERFLAG`).
pub const SC_FOLDLEVELHEADERFLAG: i32 = 0x2000;
/// Mask extracting the numeric fold level (`SC_FOLDLEVELNUMBERMASK`).
pub const SC_FOLDLEVELNUMBERMASK: i32 = 0x0FFF;
/// Fold level meaning "no fold level recorded" (`SC_FOLDLEVELNONE`).
pub const SC_FOLDLEVELNONE: i32 = 0x0;

// ---------------------------------------------------------------------------
// Line end types (`SC_LINE_END_TYPE*`)
// ---------------------------------------------------------------------------

/// Only CRLF, CR and LF treated as line ends (`SC_LINE_END_TYPE_DEFAULT`).
pub const SC_LINE_END_TYPE_DEFAULT: i32 = 0;
/// Unicode line ends such as NEL, LS and PS also treated as line ends
/// (`SC_LINE_END_TYPE_UNICODE`).
pub const SC_LINE_END_TYPE_UNICODE: i32 = 1;

// ---------------------------------------------------------------------------
// C++ lexer styles (`SCE_C_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_C_DEFAULT: i32 = 0;
/// Comment: `/* */`.
pub const SCE_C_COMMENT: i32 = 1;
/// Line comment: `//`.
pub const SCE_C_COMMENTLINE: i32 = 2;
/// Doc comment: block comments beginning with `/**` or `/*!`.
pub const SCE_C_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_C_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_C_WORD: i32 = 5;
/// Double quoted string.
pub const SCE_C_STRING: i32 = 6;
/// Single quoted string.
pub const SCE_C_CHARACTER: i32 = 7;
/// UUIDs (only in IDL).
pub const SCE_C_UUID: i32 = 8;
/// Preprocessor.
pub const SCE_C_PREPROCESSOR: i32 = 9;
/// Operators.
pub const SCE_C_OPERATOR: i32 = 10;
/// Identifiers.
pub const SCE_C_IDENTIFIER: i32 = 11;
/// End of line where string is not closed.
pub const SCE_C_STRINGEOL: i32 = 12;
/// Verbatim strings for C#.
pub const SCE_C_VERBATIM: i32 = 13;
/// Regular expressions for JavaScript.
pub const SCE_C_REGEX: i32 = 14;
/// Doc comment line: line comments beginning with `///` or `//!`.
pub const SCE_C_COMMENTLINEDOC: i32 = 15;
/// Keywords2.
pub const SCE_C_WORD2: i32 = 16;
/// Comment keyword.
pub const SCE_C_COMMENTDOCKEYWORD: i32 = 17;
/// Comment keyword error.
pub const SCE_C_COMMENTDOCKEYWORDERROR: i32 = 18;
/// Global class.
pub const SCE_C_GLOBALCLASS: i32 = 19;
/// Raw strings for C++0x.
pub const SCE_C_STRINGRAW: i32 = 20;
/// Triple-quoted strings for Vala.
pub const SCE_C_TRIPLEVERBATIM: i32 = 21;
/// Hash-quoted strings for Pike.
pub const SCE_C_HASHQUOTEDSTRING: i32 = 22;
/// Preprocessor stream comment.
pub const SCE_C_PREPROCESSORCOMMENT: i32 = 23;
/// Preprocessor stream doc comment.
pub const SCE_C_PREPROCESSORCOMMENTDOC: i32 = 24;
/// User defined literals.
pub const SCE_C_USERLITERAL: i32 = 25;
/// Task marker.
pub const SCE_C_TASKMARKER: i32 = 26;
/// Escape sequence.
pub const SCE_C_ESCAPESEQUENCE: i32 = 27;

// ---------------------------------------------------------------------------
// Python lexer styles (`SCE_P_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_P_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_P_COMMENTLINE: i32 = 1;
/// Number.
pub const SCE_P_NUMBER: i32 = 2;
/// String.
pub const SCE_P_STRING: i32 = 3;
/// Single quoted string.
pub const SCE_P_CHARACTER: i32 = 4;
/// Keyword.
pub const SCE_P_WORD: i32 = 5;
/// Triple quotes.
pub const SCE_P_TRIPLE: i32 = 6;
/// Triple double quotes.
pub const SCE_P_TRIPLEDOUBLE: i32 = 7;
/// Class name definition.
pub const SCE_P_CLASSNAME: i32 = 8;
/// Function or method name definition.
pub const SCE_P_DEFNAME: i32 = 9;
/// Operators.
pub const SCE_P_OPERATOR: i32 = 10;
/// Identifiers.
pub const SCE_P_IDENTIFIER: i32 = 11;
/// Comment-blocks.
pub const SCE_P_COMMENTBLOCK: i32 = 12;
/// End of line where string is not closed.
pub const SCE_P_STRINGEOL: i32 = 13;
/// Highlighted identifiers.
pub const SCE_P_WORD2: i32 = 14;
/// Decorators.
pub const SCE_P_DECORATOR: i32 = 15;
/// F-string.
pub const SCE_P_FSTRING: i32 = 16;
/// Single quoted f-string.
pub const SCE_P_FCHARACTER: i32 = 17;
/// Triple quoted f-string.
pub const SCE_P_FTRIPLE: i32 = 18;
/// Triple double quoted f-string.
pub const SCE_P_FTRIPLEDOUBLE: i32 = 19;
/// Attribute of identifier.
pub const SCE_P_ATTRIBUTE: i32 = 20;

// ---------------------------------------------------------------------------
// JSON lexer styles (`SCE_JSON_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_JSON_DEFAULT: i32 = 0;
/// Number.
pub const SCE_JSON_NUMBER: i32 = 1;
/// String.
pub const SCE_JSON_STRING: i32 = 2;
/// End of line where string is not closed.
pub const SCE_JSON_STRINGEOL: i32 = 3;
/// Property name.
pub const SCE_JSON_PROPERTYNAME: i32 = 4;
/// Escape sequence.
pub const SCE_JSON_ESCAPESEQUENCE: i32 = 5;
/// Line comment.
pub const SCE_JSON_LINECOMMENT: i32 = 6;
/// Block comment.
pub const SCE_JSON_BLOCKCOMMENT: i32 = 7;
/// Operator.
pub const SCE_JSON_OPERATOR: i32 = 8;
/// URI.
pub const SCE_JSON_URI: i32 = 9;
/// Compact IRI.
pub const SCE_JSON_COMPACTIRI: i32 = 10;
/// JSON keyword.
pub const SCE_JSON_KEYWORD: i32 = 11;
/// JSON-LD keyword.
pub const SCE_JSON_LDKEYWORD: i32 = 12;
/// Error.
pub const SCE_JSON_ERROR: i32 = 13;

// ---------------------------------------------------------------------------
// diff lexer styles (`SCE_DIFF_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_DIFF_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_DIFF_COMMENT: i32 = 1;
/// Command (`diff`, `Index:`).
pub const SCE_DIFF_COMMAND: i32 = 2;
/// Source and destination file.
pub const SCE_DIFF_HEADER: i32 = 3;
/// Position setting (`@@`).
pub const SCE_DIFF_POSITION: i32 = 4;
/// Line removal.
pub const SCE_DIFF_DELETED: i32 = 5;
/// Line addition.
pub const SCE_DIFF_ADDED: i32 = 6;
/// Line changed.
pub const SCE_DIFF_CHANGED: i32 = 7;
/// Patch add.
pub const SCE_DIFF_PATCH_ADD: i32 = 8;
/// Patch delete.
pub const SCE_DIFF_PATCH_DELETE: i32 = 9;
/// Removed patch add.
pub const SCE_DIFF_REMOVED_PATCH_ADD: i32 = 10;
/// Removed patch delete.
pub const SCE_DIFF_REMOVED_PATCH_DELETE: i32 = 11;

/// `SCLEX_DIFF` — diff and patch output.
pub const SCLEX_DIFF: i32 = 16;

// ---------------------------------------------------------------------------
// properties lexer styles (`SCE_PROPS_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_PROPS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_PROPS_COMMENT: i32 = 1;
/// Section.
pub const SCE_PROPS_SECTION: i32 = 2;
/// Assignment operator.
pub const SCE_PROPS_ASSIGNMENT: i32 = 3;
/// Default value (`@`).
pub const SCE_PROPS_DEFVAL: i32 = 4;
/// Key.
pub const SCE_PROPS_KEY: i32 = 5;

/// `SCLEX_PROPERTIES` — properties and INI files.
pub const SCLEX_PROPERTIES: i32 = 9;

// ---------------------------------------------------------------------------
// makefile lexer styles (`SCE_MAKE_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_MAKE_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MAKE_COMMENT: i32 = 1;
/// Preprocessor.
pub const SCE_MAKE_PREPROCESSOR: i32 = 2;
/// Identifiers (variable references).
pub const SCE_MAKE_IDENTIFIER: i32 = 3;
/// Operator.
pub const SCE_MAKE_OPERATOR: i32 = 4;
/// Identifiers (targets).
pub const SCE_MAKE_TARGET: i32 = 5;
/// Incomplete identifier reference.
pub const SCE_MAKE_IDEOL: i32 = 9;

/// `SCLEX_MAKEFILE` — make files.
pub const SCLEX_MAKEFILE: i32 = 11;

// ---------------------------------------------------------------------------
// yaml lexer styles (`SCE_YAML_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_YAML_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_YAML_COMMENT: i32 = 1;
/// Identifier.
pub const SCE_YAML_IDENTIFIER: i32 = 2;
/// Keyword.
pub const SCE_YAML_KEYWORD: i32 = 3;
/// Number.
pub const SCE_YAML_NUMBER: i32 = 4;
/// Reference/repeating value.
pub const SCE_YAML_REFERENCE: i32 = 5;
/// Document delimiting line.
pub const SCE_YAML_DOCUMENT: i32 = 6;
/// Text.
pub const SCE_YAML_TEXT: i32 = 7;
/// Error.
pub const SCE_YAML_ERROR: i32 = 8;
/// Operator.
pub const SCE_YAML_OPERATOR: i32 = 9;

/// `SCLEX_YAML` — YAML.
pub const SCLEX_YAML: i32 = 48;

// ---------------------------------------------------------------------------
// markdown lexer styles (`SCE_MARKDOWN_*`)
// ---------------------------------------------------------------------------

/// Regular text.
pub const SCE_MARKDOWN_DEFAULT: i32 = 0;
/// Special.
pub const SCE_MARKDOWN_LINE_BEGIN: i32 = 1;
/// Strong emphasis (bold).
pub const SCE_MARKDOWN_STRONG1: i32 = 2;
/// Strong emphasis (bold).
pub const SCE_MARKDOWN_STRONG2: i32 = 3;
/// Emphasis (italic).
pub const SCE_MARKDOWN_EM1: i32 = 4;
/// Emphasis (italic).
pub const SCE_MARKDOWN_EM2: i32 = 5;
/// Level-one header.
pub const SCE_MARKDOWN_HEADER1: i32 = 6;
/// Level-two header.
pub const SCE_MARKDOWN_HEADER2: i32 = 7;
/// Level-three header.
pub const SCE_MARKDOWN_HEADER3: i32 = 8;
/// Level-four header.
pub const SCE_MARKDOWN_HEADER4: i32 = 9;
/// Level-five header.
pub const SCE_MARKDOWN_HEADER5: i32 = 10;
/// Level-six header.
pub const SCE_MARKDOWN_HEADER6: i32 = 11;
/// Prechar (up to three indent spaces).
pub const SCE_MARKDOWN_PRECHAR: i32 = 12;
/// Unordered list item.
pub const SCE_MARKDOWN_ULIST_ITEM: i32 = 13;
/// Ordered list item.
pub const SCE_MARKDOWN_OLIST_ITEM: i32 = 14;
/// Block quote.
pub const SCE_MARKDOWN_BLOCKQUOTE: i32 = 15;
/// Strikeout.
pub const SCE_MARKDOWN_STRIKEOUT: i32 = 16;
/// Horizontal rule.
pub const SCE_MARKDOWN_HRULE: i32 = 17;
/// Link or image.
pub const SCE_MARKDOWN_LINK: i32 = 18;
/// Inline code.
pub const SCE_MARKDOWN_CODE: i32 = 19;
/// Inline code (quotes code containing a single backtick).
pub const SCE_MARKDOWN_CODE2: i32 = 20;
/// Code block.
pub const SCE_MARKDOWN_CODEBK: i32 = 21;
/// Front matter marker.
pub const SCE_MARKDOWN_FRONT_MARK: i32 = 22;
/// Front matter.
pub const SCE_MARKDOWN_FRONT: i32 = 23;
/// Front matter key.
pub const SCE_MARKDOWN_FRONT_KEY: i32 = 24;

/// `SCLEX_MARKDOWN` — Markdown.
pub const SCLEX_MARKDOWN: i32 = 98;

// ---------------------------------------------------------------------------
// CSS lexer styles (`SCE_CSS_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_CSS_DEFAULT: i32 = 0;
/// Tag selectors.
pub const SCE_CSS_TAG: i32 = 1;
/// Class selectors.
pub const SCE_CSS_CLASS: i32 = 2;
/// Pseudo-classes.
pub const SCE_CSS_PSEUDOCLASS: i32 = 3;
/// Unknown pseudo-classes.
pub const SCE_CSS_UNKNOWN_PSEUDOCLASS: i32 = 4;
/// Operators.
pub const SCE_CSS_OPERATOR: i32 = 5;
/// CSS1 properties.
pub const SCE_CSS_IDENTIFIER: i32 = 6;
/// Unknown properties.
pub const SCE_CSS_UNKNOWN_IDENTIFIER: i32 = 7;
/// Values.
pub const SCE_CSS_VALUE: i32 = 8;
/// Comments.
pub const SCE_CSS_COMMENT: i32 = 9;
/// ID selectors.
pub const SCE_CSS_ID: i32 = 10;
/// `!important`.
pub const SCE_CSS_IMPORTANT: i32 = 11;
/// At-rules.
pub const SCE_CSS_DIRECTIVE: i32 = 12;
/// Double quoted strings.
pub const SCE_CSS_DOUBLESTRING: i32 = 13;
/// Single quoted strings.
pub const SCE_CSS_SINGLESTRING: i32 = 14;
/// CSS2 properties.
pub const SCE_CSS_IDENTIFIER2: i32 = 15;
/// Attribute selectors.
pub const SCE_CSS_ATTRIBUTE: i32 = 16;
/// CSS3 properties.
pub const SCE_CSS_IDENTIFIER3: i32 = 17;
/// Pseudo-elements.
pub const SCE_CSS_PSEUDOELEMENT: i32 = 18;
/// Browser-specific identifiers.
pub const SCE_CSS_EXTENDED_IDENTIFIER: i32 = 19;
/// Browser-specific pseudo-classes.
pub const SCE_CSS_EXTENDED_PSEUDOCLASS: i32 = 20;
/// Browser-specific pseudo-elements.
pub const SCE_CSS_EXTENDED_PSEUDOELEMENT: i32 = 21;
/// At-rule group (`@media` and similar).
pub const SCE_CSS_GROUP_RULE: i32 = 22;
/// SCSS/LESS/HSS variables.
pub const SCE_CSS_VARIABLE: i32 = 23;

/// `SCLEX_CSS` — Cascading Style Sheets (plus SCSS/LESS/HSS modes).
pub const SCLEX_CSS: i32 = 38;

// ---------------------------------------------------------------------------
// Lua lexer styles (`SCE_LUA_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_LUA_DEFAULT: i32 = 0;
/// Block comment (Lua 5.0).
pub const SCE_LUA_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_LUA_COMMENTLINE: i32 = 2;
/// Doc comment.
pub const SCE_LUA_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_LUA_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_LUA_WORD: i32 = 5;
/// (Double quoted) string.
pub const SCE_LUA_STRING: i32 = 6;
/// Character (single quoted string).
pub const SCE_LUA_CHARACTER: i32 = 7;
/// Literal string.
pub const SCE_LUA_LITERALSTRING: i32 = 8;
/// Preprocessor (obsolete in Lua 4.0 and up).
pub const SCE_LUA_PREPROCESSOR: i32 = 9;
/// Operators.
pub const SCE_LUA_OPERATOR: i32 = 10;
/// Identifier (everything else).
pub const SCE_LUA_IDENTIFIER: i32 = 11;
/// End of line where string is not closed.
pub const SCE_LUA_STRINGEOL: i32 = 12;
/// Other keywords (basic functions).
pub const SCE_LUA_WORD2: i32 = 13;
/// Other keywords (string/table/math functions).
pub const SCE_LUA_WORD3: i32 = 14;
/// Other keywords ((coroutines), I/O and system facilities).
pub const SCE_LUA_WORD4: i32 = 15;
/// Other keywords (user list 5).
pub const SCE_LUA_WORD5: i32 = 16;
/// Other keywords (user list 6).
pub const SCE_LUA_WORD6: i32 = 17;
/// Other keywords (user list 7).
pub const SCE_LUA_WORD7: i32 = 18;
/// Other keywords (user list 8).
pub const SCE_LUA_WORD8: i32 = 19;
/// Labels (`::name::`).
pub const SCE_LUA_LABEL: i32 = 20;

/// `SCLEX_LUA` — Lua.
pub const SCLEX_LUA: i32 = 15;

// ---------------------------------------------------------------------------
// batch lexer styles (`SCE_BAT_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_BAT_DEFAULT: i32 = 0;
/// Line comment.
pub const SCE_BAT_COMMENT: i32 = 1;
/// Keyword.
pub const SCE_BAT_WORD: i32 = 2;
/// Label.
pub const SCE_BAT_LABEL: i32 = 3;
/// Hide line `@`.
pub const SCE_BAT_HIDE: i32 = 4;
/// Command.
pub const SCE_BAT_COMMAND: i32 = 5;
/// Identifier.
pub const SCE_BAT_IDENTIFIER: i32 = 6;
/// Operator.
pub const SCE_BAT_OPERATOR: i32 = 7;
/// After label.
pub const SCE_BAT_AFTER_LABEL: i32 = 8;

/// `SCLEX_BATCH` — batch files.
pub const SCLEX_BATCH: i32 = 12;

/// `SCLEX_BIBTEX` — BibTeX database files.
pub const SCLEX_BIBTEX: i32 = 116;

// ---------------------------------------------------------------------------
// bibtex lexer styles (`SCE_BIBTEX_*`)
// ---------------------------------------------------------------------------

/// Default (`SCE_BIBTEX_DEFAULT`).
pub const SCE_BIBTEX_DEFAULT: i32 = 0;
/// Known entry type such as `article` (`SCE_BIBTEX_ENTRY`).
pub const SCE_BIBTEX_ENTRY: i32 = 1;
/// Unknown entry type (`SCE_BIBTEX_UNKNOWN_ENTRY`).
pub const SCE_BIBTEX_UNKNOWN_ENTRY: i32 = 2;
/// Entry key such as `knuth1984` (`SCE_BIBTEX_KEY`).
pub const SCE_BIBTEX_KEY: i32 = 3;
/// Parameter such as `author` (`SCE_BIBTEX_PARAMETER`).
pub const SCE_BIBTEX_PARAMETER: i32 = 4;
/// Parameter value (`SCE_BIBTEX_VALUE`).
pub const SCE_BIBTEX_VALUE: i32 = 5;
/// `%` comment to end of line (`SCE_BIBTEX_COMMENT`).
pub const SCE_BIBTEX_COMMENT: i32 = 6;

// ---------------------------------------------------------------------------
// sql lexer styles (`SCE_SQL_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_SQL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_SQL_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_SQL_COMMENTLINE: i32 = 2;
/// C style comment in Doc type.
pub const SCE_SQL_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_SQL_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_SQL_WORD: i32 = 5;
/// Double quoted string.
pub const SCE_SQL_STRING: i32 = 6;
/// Single quoted string.
pub const SCE_SQL_CHARACTER: i32 = 7;
/// SQL*Plus.
pub const SCE_SQL_SQLPLUS: i32 = 8;
/// SQL*Plus prompt.
pub const SCE_SQL_SQLPLUS_PROMPT: i32 = 9;
/// Operator.
pub const SCE_SQL_OPERATOR: i32 = 10;
/// Identifier.
pub const SCE_SQL_IDENTIFIER: i32 = 11;
/// SQL*Plus comment.
pub const SCE_SQL_SQLPLUS_COMMENT: i32 = 13;
/// Line comment in Doc type.
pub const SCE_SQL_COMMENTLINEDOC: i32 = 15;
/// Keyword 2.
pub const SCE_SQL_WORD2: i32 = 16;
/// Comment Doc keyword.
pub const SCE_SQL_COMMENTDOCKEYWORD: i32 = 17;
/// Comment Doc keyword error.
pub const SCE_SQL_COMMENTDOCKEYWORDERROR: i32 = 18;
/// User keywords 1.
pub const SCE_SQL_USER1: i32 = 19;
/// User keywords 2.
pub const SCE_SQL_USER2: i32 = 20;
/// User keywords 3.
pub const SCE_SQL_USER3: i32 = 21;
/// User keywords 4.
pub const SCE_SQL_USER4: i32 = 22;
/// Quoted identifier.
pub const SCE_SQL_QUOTEDIDENTIFIER: i32 = 23;
/// Q operator.
pub const SCE_SQL_QOPERATOR: i32 = 24;

/// `SCLEX_SQL` — SQL, including PL/SQL and SQL*Plus.
pub const SCLEX_SQL: i32 = 7;

// ---------------------------------------------------------------------------
// bash lexer styles (`SCE_SH_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_SH_DEFAULT: i32 = 0;
/// Error.
pub const SCE_SH_ERROR: i32 = 1;
/// Line comment: `#`.
pub const SCE_SH_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_SH_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_SH_WORD: i32 = 4;
/// String.
pub const SCE_SH_STRING: i32 = 5;
/// Single quoted string.
pub const SCE_SH_CHARACTER: i32 = 6;
/// Operators.
pub const SCE_SH_OPERATOR: i32 = 7;
/// Identifiers.
pub const SCE_SH_IDENTIFIER: i32 = 8;
/// Scalar variable.
pub const SCE_SH_SCALAR: i32 = 9;
/// Parameter.
pub const SCE_SH_PARAM: i32 = 10;
/// Backtick quoted command.
pub const SCE_SH_BACKTICKS: i32 = 11;
/// Heredoc delimiter.
pub const SCE_SH_HERE_DELIM: i32 = 12;
/// Heredoc quoted string.
pub const SCE_SH_HERE_Q: i32 = 13;

/// `SCLEX_BASH` — Bash.
pub const SCLEX_BASH: i32 = 62;

// ---------------------------------------------------------------------------
// pascal lexer styles (`SCE_PAS_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_PAS_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_PAS_IDENTIFIER: i32 = 1;
/// Comment: `{ ... }`.
pub const SCE_PAS_COMMENT: i32 = 2;
/// Comment: `(* ... *)`.
pub const SCE_PAS_COMMENT2: i32 = 3;
/// Line comment: `// ...`.
pub const SCE_PAS_COMMENTLINE: i32 = 4;
/// Preprocessor: `{$ ... }`.
pub const SCE_PAS_PREPROCESSOR: i32 = 5;
/// Preprocessor: `(*$ ... *)`.
pub const SCE_PAS_PREPROCESSOR2: i32 = 6;
/// Number.
pub const SCE_PAS_NUMBER: i32 = 7;
/// Hex Number.
pub const SCE_PAS_HEXNUMBER: i32 = 8;
/// Keyword.
pub const SCE_PAS_WORD: i32 = 9;
/// Single quoted string.
pub const SCE_PAS_STRING: i32 = 10;
/// End of line where string is not closed.
pub const SCE_PAS_STRINGEOL: i32 = 11;
/// Character.
pub const SCE_PAS_CHARACTER: i32 = 12;
/// Operator.
pub const SCE_PAS_OPERATOR: i32 = 13;
/// Inline Assembler.
pub const SCE_PAS_ASM: i32 = 14;
/// Triple quoted multiline string.
pub const SCE_PAS_MULTILINESTRING: i32 = 15;

/// `SCLEX_PASCAL` — Pascal.
pub const SCLEX_PASCAL: i32 = 18;

// ---------------------------------------------------------------------------
// vb / vbscript lexer styles (`SCE_B_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_B_DEFAULT: i32 = 0;
/// Comment: `'`.
pub const SCE_B_COMMENT: i32 = 1;
/// Number.
pub const SCE_B_NUMBER: i32 = 2;
/// Keyword.
pub const SCE_B_KEYWORD: i32 = 3;
/// Double quoted string.
pub const SCE_B_STRING: i32 = 4;
/// Preprocessor.
pub const SCE_B_PREPROCESSOR: i32 = 5;
/// Operators.
pub const SCE_B_OPERATOR: i32 = 6;
/// Identifiers.
pub const SCE_B_IDENTIFIER: i32 = 7;
/// Date.
pub const SCE_B_DATE: i32 = 8;
/// End of line where string is not closed.
pub const SCE_B_STRINGEOL: i32 = 9;
/// Keywords2.
pub const SCE_B_KEYWORD2: i32 = 10;
/// Keywords3.
pub const SCE_B_KEYWORD3: i32 = 11;
/// Keywords4.
pub const SCE_B_KEYWORD4: i32 = 12;
/// Constant.
pub const SCE_B_CONSTANT: i32 = 13;
/// Asm.
pub const SCE_B_ASM: i32 = 14;
/// Label.
pub const SCE_B_LABEL: i32 = 15;
/// Error.
pub const SCE_B_ERROR: i32 = 16;
/// Hexadecimal number.
pub const SCE_B_HEXNUMBER: i32 = 17;
/// Binary number.
pub const SCE_B_BINNUMBER: i32 = 18;
/// Comment block.
pub const SCE_B_COMMENTBLOCK: i32 = 19;
/// Doc line.
pub const SCE_B_DOCLINE: i32 = 20;
/// Doc block.
pub const SCE_B_DOCBLOCK: i32 = 21;
/// Doc keyword.
pub const SCE_B_DOCKEYWORD: i32 = 22;

/// Internal state, highlighted as number (`SCE_B_FILENUMBER`).
pub const SCE_B_FILENUMBER: i32 = SCE_B_DEFAULT + 100;

/// `SCLEX_VB` — Visual Basic.
pub const SCLEX_VB: i32 = 8;
/// `SCLEX_VBSCRIPT` — VBScript.
pub const SCLEX_VBSCRIPT: i32 = 28;

// ---------------------------------------------------------------------------
// powershell lexer styles (`SCE_POWERSHELL_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_POWERSHELL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_POWERSHELL_COMMENT: i32 = 1;
/// String.
pub const SCE_POWERSHELL_STRING: i32 = 2;
/// Character.
pub const SCE_POWERSHELL_CHARACTER: i32 = 3;
/// Number.
pub const SCE_POWERSHELL_NUMBER: i32 = 4;
/// Variable.
pub const SCE_POWERSHELL_VARIABLE: i32 = 5;
/// Operator.
pub const SCE_POWERSHELL_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_POWERSHELL_IDENTIFIER: i32 = 7;
/// Keyword.
pub const SCE_POWERSHELL_KEYWORD: i32 = 8;
/// Cmdlet.
pub const SCE_POWERSHELL_CMDLET: i32 = 9;
/// Alias.
pub const SCE_POWERSHELL_ALIAS: i32 = 10;
/// Function.
pub const SCE_POWERSHELL_FUNCTION: i32 = 11;
/// User keywords 1.
pub const SCE_POWERSHELL_USER1: i32 = 12;
/// Stream comment.
pub const SCE_POWERSHELL_COMMENTSTREAM: i32 = 13;
/// Here string.
pub const SCE_POWERSHELL_HERE_STRING: i32 = 14;
/// Here character.
pub const SCE_POWERSHELL_HERE_CHARACTER: i32 = 15;
/// Comment doc keyword.
pub const SCE_POWERSHELL_COMMENTDOCKEYWORD: i32 = 16;

/// `SCLEX_POWERSHELL` — PowerShell.
pub const SCLEX_POWERSHELL: i32 = 88;

/// `SCLEX_TOML` — TOML configuration files.
pub const SCLEX_TOML: i32 = 136;

// toml lexer styles (`SCE_TOML_*`)

/// Default.
pub const SCE_TOML_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_TOML_COMMENT: i32 = 1;
/// Bare identifier that is not a keyword or key (inside inline tables etc.).
pub const SCE_TOML_IDENTIFIER: i32 = 2;
/// Keyword from the keyword list.
pub const SCE_TOML_KEYWORD: i32 = 3;
/// Number.
pub const SCE_TOML_NUMBER: i32 = 4;
/// Table header `[table]` / array-of-tables `[[table]]`.
pub const SCE_TOML_TABLE: i32 = 5;
/// Key.
pub const SCE_TOML_KEY: i32 = 6;
/// Text that cannot be part of a valid `key = value` line.
pub const SCE_TOML_ERROR: i32 = 7;
/// Operator.
pub const SCE_TOML_OPERATOR: i32 = 8;
/// Literal (single-quoted) string.
pub const SCE_TOML_STRING_SQ: i32 = 9;
/// Basic (double-quoted) string.
pub const SCE_TOML_STRING_DQ: i32 = 10;
/// Multi-line literal string.
pub const SCE_TOML_TRIPLE_STRING_SQ: i32 = 11;
/// Multi-line basic string.
pub const SCE_TOML_TRIPLE_STRING_DQ: i32 = 12;
/// Escape sequence.
pub const SCE_TOML_ESCAPECHAR: i32 = 13;
/// Date/time value.
pub const SCE_TOML_DATETIME: i32 = 14;
/// Unterminated single-line string.
pub const SCE_TOML_STRINGEOL: i32 = 15;

// ---------------------------------------------------------------------------
// hypertext (HTML/XML/PHP) lexer styles (`SCE_H_*`, `SCE_HJ_*`, `SCE_HJA_*`,
// `SCE_HB_*`, `SCE_HBA_*`, `SCE_HP_*`, `SCE_HPA_*`, `SCE_HPHP_*`)
// ---------------------------------------------------------------------------

/// Text.
pub const SCE_H_DEFAULT: i32 = 0;
/// Tags.
pub const SCE_H_TAG: i32 = 1;
/// Unknown Tags.
pub const SCE_H_TAGUNKNOWN: i32 = 2;
/// Attributes.
pub const SCE_H_ATTRIBUTE: i32 = 3;
/// Unknown Attributes.
pub const SCE_H_ATTRIBUTEUNKNOWN: i32 = 4;
/// Numbers.
pub const SCE_H_NUMBER: i32 = 5;
/// Double quoted strings.
pub const SCE_H_DOUBLESTRING: i32 = 6;
/// Single quoted strings.
pub const SCE_H_SINGLESTRING: i32 = 7;
/// Other inside tag, including space and '='.
pub const SCE_H_OTHER: i32 = 8;
/// Comment.
pub const SCE_H_COMMENT: i32 = 9;
/// Entities.
pub const SCE_H_ENTITY: i32 = 10;
/// XML style tag ends '/>'.
pub const SCE_H_TAGEND: i32 = 11;
/// XML identifier start '<?'.
pub const SCE_H_XMLSTART: i32 = 12;
/// XML identifier end '?>'.
pub const SCE_H_XMLEND: i32 = 13;
/// Internal state which should never be visible.
pub const SCE_H_SCRIPT: i32 = 14;
/// ASP `<% ... %>`.
pub const SCE_H_ASP: i32 = 15;
/// ASP `<%@ ... %>`.
pub const SCE_H_ASPAT: i32 = 16;
/// CDATA.
pub const SCE_H_CDATA: i32 = 17;
/// PHP.
pub const SCE_H_QUESTION: i32 = 18;
/// Unquoted values.
pub const SCE_H_VALUE: i32 = 19;
/// ASP.NET, JSP Comment `<%-- ... --%>`.
pub const SCE_H_XCCOMMENT: i32 = 20;
/// SGML tags `<! ... >`.
pub const SCE_H_SGML_DEFAULT: i32 = 21;
/// SGML command.
pub const SCE_H_SGML_COMMAND: i32 = 22;
/// SGML 1st param.
pub const SCE_H_SGML_1ST_PARAM: i32 = 23;
/// SGML double string.
pub const SCE_H_SGML_DOUBLESTRING: i32 = 24;
/// SGML single string.
pub const SCE_H_SGML_SIMPLESTRING: i32 = 25;
/// SGML error.
pub const SCE_H_SGML_ERROR: i32 = 26;
/// SGML special (#XXXX type).
pub const SCE_H_SGML_SPECIAL: i32 = 27;
/// SGML entity.
pub const SCE_H_SGML_ENTITY: i32 = 28;
/// SGML comment.
pub const SCE_H_SGML_COMMENT: i32 = 29;
/// SGML first parameter - lexer internal. It is an error if any text is in this style.
pub const SCE_H_SGML_1ST_PARAM_COMMENT: i32 = 30;
/// SGML block.
pub const SCE_H_SGML_BLOCK_DEFAULT: i32 = 31;
/// JS Start - allows eol filled background to not start on same line as SCRIPT tag.
pub const SCE_HJ_START: i32 = 40;
/// JS Default.
pub const SCE_HJ_DEFAULT: i32 = 41;
/// JS Comment.
pub const SCE_HJ_COMMENT: i32 = 42;
/// JS Line Comment.
pub const SCE_HJ_COMMENTLINE: i32 = 43;
/// JS Doc comment.
pub const SCE_HJ_COMMENTDOC: i32 = 44;
/// JS Number.
pub const SCE_HJ_NUMBER: i32 = 45;
/// JS Word.
pub const SCE_HJ_WORD: i32 = 46;
/// JS Keyword.
pub const SCE_HJ_KEYWORD: i32 = 47;
/// JS Double quoted string.
pub const SCE_HJ_DOUBLESTRING: i32 = 48;
/// JS Single quoted string.
pub const SCE_HJ_SINGLESTRING: i32 = 49;
/// JS Symbols.
pub const SCE_HJ_SYMBOLS: i32 = 50;
/// JavaScript EOL.
pub const SCE_HJ_STRINGEOL: i32 = 51;
/// JavaScript RegEx.
pub const SCE_HJ_REGEX: i32 = 52;
/// JS Template Literal.
pub const SCE_HJ_TEMPLATELITERAL: i32 = 53;
/// JS Start (ASP).
pub const SCE_HJA_START: i32 = 55;
/// JS Default (ASP).
pub const SCE_HJA_DEFAULT: i32 = 56;
/// JS Comment (ASP).
pub const SCE_HJA_COMMENT: i32 = 57;
/// JS Line Comment (ASP).
pub const SCE_HJA_COMMENTLINE: i32 = 58;
/// JS Doc comment (ASP).
pub const SCE_HJA_COMMENTDOC: i32 = 59;
/// JS Number (ASP).
pub const SCE_HJA_NUMBER: i32 = 60;
/// JS Word (ASP).
pub const SCE_HJA_WORD: i32 = 61;
/// JS Keyword (ASP).
pub const SCE_HJA_KEYWORD: i32 = 62;
/// JS Double quoted string (ASP).
pub const SCE_HJA_DOUBLESTRING: i32 = 63;
/// JS Single quoted string (ASP).
pub const SCE_HJA_SINGLESTRING: i32 = 64;
/// JS Symbols (ASP).
pub const SCE_HJA_SYMBOLS: i32 = 65;
/// JavaScript EOL (ASP).
pub const SCE_HJA_STRINGEOL: i32 = 66;
/// JavaScript RegEx (ASP).
pub const SCE_HJA_REGEX: i32 = 67;
/// JS Template Literal (ASP).
pub const SCE_HJA_TEMPLATELITERAL: i32 = 68;
/// Start (VB).
pub const SCE_HB_START: i32 = 70;
/// Default (VB).
pub const SCE_HB_DEFAULT: i32 = 71;
/// Comment (VB).
pub const SCE_HB_COMMENTLINE: i32 = 72;
/// Number (VB).
pub const SCE_HB_NUMBER: i32 = 73;
/// KeyWord (VB).
pub const SCE_HB_WORD: i32 = 74;
/// String (VB).
pub const SCE_HB_STRING: i32 = 75;
/// Identifier (VB).
pub const SCE_HB_IDENTIFIER: i32 = 76;
/// Unterminated string (VB).
pub const SCE_HB_STRINGEOL: i32 = 77;
/// Start (ASP VB).
pub const SCE_HBA_START: i32 = 80;
/// Default (ASP VB).
pub const SCE_HBA_DEFAULT: i32 = 81;
/// Comment (ASP VB).
pub const SCE_HBA_COMMENTLINE: i32 = 82;
/// Number (ASP VB).
pub const SCE_HBA_NUMBER: i32 = 83;
/// KeyWord (ASP VB).
pub const SCE_HBA_WORD: i32 = 84;
/// String (ASP VB).
pub const SCE_HBA_STRING: i32 = 85;
/// Identifier (ASP VB).
pub const SCE_HBA_IDENTIFIER: i32 = 86;
/// Unterminated string (ASP VB).
pub const SCE_HBA_STRINGEOL: i32 = 87;
/// Embedded Python start.
pub const SCE_HP_START: i32 = 90;
/// Embedded Python default.
pub const SCE_HP_DEFAULT: i32 = 91;
/// Comment (embedded Python).
pub const SCE_HP_COMMENTLINE: i32 = 92;
/// Number (embedded Python).
pub const SCE_HP_NUMBER: i32 = 93;
/// String (embedded Python).
pub const SCE_HP_STRING: i32 = 94;
/// Single quoted string (embedded Python).
pub const SCE_HP_CHARACTER: i32 = 95;
/// Keyword (embedded Python).
pub const SCE_HP_WORD: i32 = 96;
/// Triple quotes (embedded Python).
pub const SCE_HP_TRIPLE: i32 = 97;
/// Triple double quotes (embedded Python).
pub const SCE_HP_TRIPLEDOUBLE: i32 = 98;
/// Class name definition (embedded Python).
pub const SCE_HP_CLASSNAME: i32 = 99;
/// Function or method name definition (embedded Python).
pub const SCE_HP_DEFNAME: i32 = 100;
/// Operators (embedded Python).
pub const SCE_HP_OPERATOR: i32 = 101;
/// Identifiers (embedded Python).
pub const SCE_HP_IDENTIFIER: i32 = 102;
/// PHP complex variable.
pub const SCE_HPHP_COMPLEX_VARIABLE: i32 = 104;
/// ASP Python start.
pub const SCE_HPA_START: i32 = 105;
/// ASP Python default.
pub const SCE_HPA_DEFAULT: i32 = 106;
/// Comment (ASP Python).
pub const SCE_HPA_COMMENTLINE: i32 = 107;
/// Number (ASP Python).
pub const SCE_HPA_NUMBER: i32 = 108;
/// String (ASP Python).
pub const SCE_HPA_STRING: i32 = 109;
/// Single quoted string (ASP Python).
pub const SCE_HPA_CHARACTER: i32 = 110;
/// Keyword (ASP Python).
pub const SCE_HPA_WORD: i32 = 111;
/// Triple quotes (ASP Python).
pub const SCE_HPA_TRIPLE: i32 = 112;
/// Triple double quotes (ASP Python).
pub const SCE_HPA_TRIPLEDOUBLE: i32 = 113;
/// Class name definition (ASP Python).
pub const SCE_HPA_CLASSNAME: i32 = 114;
/// Function or method name definition (ASP Python).
pub const SCE_HPA_DEFNAME: i32 = 115;
/// Operators (ASP Python).
pub const SCE_HPA_OPERATOR: i32 = 116;
/// Identifiers (ASP Python).
pub const SCE_HPA_IDENTIFIER: i32 = 117;
/// PHP default.
pub const SCE_HPHP_DEFAULT: i32 = 118;
/// PHP double quoted String.
pub const SCE_HPHP_HSTRING: i32 = 119;
/// PHP single quoted string.
pub const SCE_HPHP_SIMPLESTRING: i32 = 120;
/// PHP keyword.
pub const SCE_HPHP_WORD: i32 = 121;
/// PHP number.
pub const SCE_HPHP_NUMBER: i32 = 122;
/// PHP variable.
pub const SCE_HPHP_VARIABLE: i32 = 123;
/// PHP comment.
pub const SCE_HPHP_COMMENT: i32 = 124;
/// PHP one line comment.
pub const SCE_HPHP_COMMENTLINE: i32 = 125;
/// PHP variable in double quoted string.
pub const SCE_HPHP_HSTRING_VARIABLE: i32 = 126;
/// PHP operator.
pub const SCE_HPHP_OPERATOR: i32 = 127;

/// `SCLEX_HTML` — HTML.
pub const SCLEX_HTML: i32 = 4;
/// `SCLEX_XML` — XML.
pub const SCLEX_XML: i32 = 5;
/// `SCLEX_PHPSCRIPT` — plain PHP file.
pub const SCLEX_PHPSCRIPT: i32 = 69;

// ---------------------------------------------------------------------------
// perl lexer styles (`SCE_PL_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_PL_DEFAULT: i32 = 0;
/// Error.
pub const SCE_PL_ERROR: i32 = 1;
/// Comment.
pub const SCE_PL_COMMENTLINE: i32 = 2;
/// POD: `=` at beginning of line.
pub const SCE_PL_POD: i32 = 3;
/// Number.
pub const SCE_PL_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_PL_WORD: i32 = 5;
/// Double quoted string.
pub const SCE_PL_STRING: i32 = 6;
/// Single quoted string.
pub const SCE_PL_CHARACTER: i32 = 7;
/// Symbols / punctuation. currently not used.
pub const SCE_PL_PUNCTUATION: i32 = 8;
/// Preprocessor. currently not used.
pub const SCE_PL_PREPROCESSOR: i32 = 9;
/// Operators.
pub const SCE_PL_OPERATOR: i32 = 10;
/// Identifiers (functions, etc.).
pub const SCE_PL_IDENTIFIER: i32 = 11;
/// Scalars: `$var`.
pub const SCE_PL_SCALAR: i32 = 12;
/// Array: `@var`.
pub const SCE_PL_ARRAY: i32 = 13;
/// Hash: `%var`.
pub const SCE_PL_HASH: i32 = 14;
/// Symbol table: `*var`.
pub const SCE_PL_SYMBOLTABLE: i32 = 15;
/// `sce_pl_variable_indexer` allocated but unused.
pub const SCE_PL_VARIABLE_INDEXER: i32 = 16;
/// Regex: `/re/` or `m{re}`.
pub const SCE_PL_REGEX: i32 = 17;
/// Substitution: `s/re/ore/`.
pub const SCE_PL_REGSUBST: i32 = 18;
/// Long quote (qq, qr, qw, qx) -- obsolete: replaced by qq, qx, qr, qw.
pub const SCE_PL_LONGQUOTE: i32 = 19;
/// Back ticks.
pub const SCE_PL_BACKTICKS: i32 = 20;
/// Data section: `__data__` or `__end__` at beginning of line.
pub const SCE_PL_DATASECTION: i32 = 21;
/// Here-doc (delimiter).
pub const SCE_PL_HERE_DELIM: i32 = 22;
/// Here-doc (single quoted, q).
pub const SCE_PL_HERE_Q: i32 = 23;
/// Here-doc (double quoted, qq).
pub const SCE_PL_HERE_QQ: i32 = 24;
/// Here-doc (back ticks, qx).
pub const SCE_PL_HERE_QX: i32 = 25;
/// Single quoted string, generic.
pub const SCE_PL_STRING_Q: i32 = 26;
/// qq = double quoted string.
pub const SCE_PL_STRING_QQ: i32 = 27;
/// qx = back ticks.
pub const SCE_PL_STRING_QX: i32 = 28;
/// qr = regex.
pub const SCE_PL_STRING_QR: i32 = 29;
/// qw = array.
pub const SCE_PL_STRING_QW: i32 = 30;
/// POD: verbatim paragraphs.
pub const SCE_PL_POD_VERB: i32 = 31;
/// Subroutine prototype.
pub const SCE_PL_SUB_PROTOTYPE: i32 = 40;
/// Format identifier.
pub const SCE_PL_FORMAT_IDENT: i32 = 41;
/// Format body.
pub const SCE_PL_FORMAT: i32 = 42;
/// Double quoted string (interpolated variable).
pub const SCE_PL_STRING_VAR: i32 = 43;
/// Translation: `tr{}{}` `y{}{}`.
pub const SCE_PL_XLAT: i32 = 44;
/// Regex: `/re/` or `m{re}` (interpolated variable).
pub const SCE_PL_REGEX_VAR: i32 = 54;
/// Substitution: `s/re/ore/` (interpolated variable).
pub const SCE_PL_REGSUBST_VAR: i32 = 55;
/// Back ticks (interpolated variable).
pub const SCE_PL_BACKTICKS_VAR: i32 = 57;
/// Here-doc (double quoted, qq) (interpolated variable).
pub const SCE_PL_HERE_QQ_VAR: i32 = 61;
/// Here-doc (back ticks, qx) (interpolated variable).
pub const SCE_PL_HERE_QX_VAR: i32 = 62;
/// qq = double quoted string (interpolated variable).
pub const SCE_PL_STRING_QQ_VAR: i32 = 64;
/// qx = back ticks (interpolated variable).
pub const SCE_PL_STRING_QX_VAR: i32 = 65;
/// qr = regex (interpolated variable).
pub const SCE_PL_STRING_QR_VAR: i32 = 66;

/// `SCLEX_PERL` — Perl.
pub const SCLEX_PERL: i32 = 6;

// ---------------------------------------------------------------------------
// rust lexer styles (`SCE_RUST_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_RUST_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_RUST_COMMENTBLOCK: i32 = 1;
/// Line comment.
pub const SCE_RUST_COMMENTLINE: i32 = 2;
/// Doc comment.
pub const SCE_RUST_COMMENTBLOCKDOC: i32 = 3;
/// Doc comment line.
pub const SCE_RUST_COMMENTLINEDOC: i32 = 4;
/// Number.
pub const SCE_RUST_NUMBER: i32 = 5;
/// Keywords.
pub const SCE_RUST_WORD: i32 = 6;
/// Keywords 2.
pub const SCE_RUST_WORD2: i32 = 7;
/// Keywords 3.
pub const SCE_RUST_WORD3: i32 = 8;
/// Keywords 4.
pub const SCE_RUST_WORD4: i32 = 9;
/// Keywords 5.
pub const SCE_RUST_WORD5: i32 = 10;
/// Keywords 6.
pub const SCE_RUST_WORD6: i32 = 11;
/// Keywords 7.
pub const SCE_RUST_WORD7: i32 = 12;
/// Regular string.
pub const SCE_RUST_STRING: i32 = 13;
/// Raw string.
pub const SCE_RUST_STRINGR: i32 = 14;
/// Character.
pub const SCE_RUST_CHARACTER: i32 = 15;
/// Operator.
pub const SCE_RUST_OPERATOR: i32 = 16;
/// Identifier.
pub const SCE_RUST_IDENTIFIER: i32 = 17;
/// Lifetime.
pub const SCE_RUST_LIFETIME: i32 = 18;
/// Macro.
pub const SCE_RUST_MACRO: i32 = 19;
/// Lexical error.
pub const SCE_RUST_LEXERROR: i32 = 20;
/// Byte string.
pub const SCE_RUST_BYTESTRING: i32 = 21;
/// Raw byte string.
pub const SCE_RUST_BYTESTRINGR: i32 = 22;
/// Byte character.
pub const SCE_RUST_BYTECHARACTER: i32 = 23;
/// C string.
pub const SCE_RUST_CSTRING: i32 = 24;
/// Raw C string.
pub const SCE_RUST_CSTRINGR: i32 = 25;

/// `SCLEX_RUST` — Rust.
pub const SCLEX_RUST: i32 = 111;

// ---------------------------------------------------------------------------
// cmake lexer styles (`SCE_CMAKE_*`)
// ---------------------------------------------------------------------------

/// Default.
pub const SCE_CMAKE_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_CMAKE_COMMENT: i32 = 1;
/// Double quoted string.
pub const SCE_CMAKE_STRINGDQ: i32 = 2;
/// Backtick quoted string.
pub const SCE_CMAKE_STRINGLQ: i32 = 3;
/// Single quoted string.
pub const SCE_CMAKE_STRINGRQ: i32 = 4;
/// Command.
pub const SCE_CMAKE_COMMANDS: i32 = 5;
/// Parameter.
pub const SCE_CMAKE_PARAMETERS: i32 = 6;
/// Variable.
pub const SCE_CMAKE_VARIABLE: i32 = 7;
/// User defined.
pub const SCE_CMAKE_USERDEFINED: i32 = 8;
/// while definition.
pub const SCE_CMAKE_WHILEDEF: i32 = 9;
/// foreach definition.
pub const SCE_CMAKE_FOREACHDEF: i32 = 10;
/// if/define definition.
pub const SCE_CMAKE_IFDEFINEDEF: i32 = 11;
/// macro definition.
pub const SCE_CMAKE_MACRODEF: i32 = 12;
/// String variable.
pub const SCE_CMAKE_STRINGVAR: i32 = 13;
/// Number.
pub const SCE_CMAKE_NUMBER: i32 = 14;

/// `SCLEX_CMAKE` — CMake.
pub const SCLEX_CMAKE: i32 = 80;

// ---------------------------------------------------------------------------
// ruby lexer styles (`SCE_RB_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_RB_DEFAULT: i32 = 0;
/// Error.
pub const SCE_RB_ERROR: i32 = 1;
/// Comment.
pub const SCE_RB_COMMENTLINE: i32 = 2;
/// POD.
pub const SCE_RB_POD: i32 = 3;
/// Number.
pub const SCE_RB_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_RB_WORD: i32 = 5;
/// Quoted string.
pub const SCE_RB_STRING: i32 = 6;
/// Quoted string.
pub const SCE_RB_CHARACTER: i32 = 7;
/// Class name definition.
pub const SCE_RB_CLASSNAME: i32 = 8;
/// Function or method name definition.
pub const SCE_RB_DEFNAME: i32 = 9;
/// Operator.
pub const SCE_RB_OPERATOR: i32 = 10;
/// Identifiers.
pub const SCE_RB_IDENTIFIER: i32 = 11;
/// RegEx.
pub const SCE_RB_REGEX: i32 = 12;
/// Global.
pub const SCE_RB_GLOBAL: i32 = 13;
/// Symbol.
pub const SCE_RB_SYMBOL: i32 = 14;
/// Module name.
pub const SCE_RB_MODULE_NAME: i32 = 15;
/// Instance variable.
pub const SCE_RB_INSTANCE_VAR: i32 = 16;
/// Class variable.
pub const SCE_RB_CLASS_VAR: i32 = 17;
/// Back ticks.
pub const SCE_RB_BACKTICKS: i32 = 18;
/// Data section.
pub const SCE_RB_DATASECTION: i32 = 19;
/// Here-doc (delimiter).
pub const SCE_RB_HERE_DELIM: i32 = 20;
/// Here-doc (single quoted, q).
pub const SCE_RB_HERE_Q: i32 = 21;
/// Here-doc (double quoted, qq).
pub const SCE_RB_HERE_QQ: i32 = 22;
/// Here-doc (back ticks, qx).
pub const SCE_RB_HERE_QX: i32 = 23;
/// Single quoted string, generic.
pub const SCE_RB_STRING_Q: i32 = 24;
/// qq = double quoted string.
pub const SCE_RB_STRING_QQ: i32 = 25;
/// qx = back ticks.
pub const SCE_RB_STRING_QX: i32 = 26;
/// qr = regex.
pub const SCE_RB_STRING_QR: i32 = 27;
/// qw = array.
pub const SCE_RB_STRING_QW: i32 = 28;
/// Keyword demoted.
pub const SCE_RB_WORD_DEMOTED: i32 = 29;
/// Standard input stream.
pub const SCE_RB_STDIN: i32 = 30;
/// Standard output stream.
pub const SCE_RB_STDOUT: i32 = 31;
/// Standard error stream.
pub const SCE_RB_STDERR: i32 = 40;
/// String array.
pub const SCE_RB_STRING_W: i32 = 41;
/// Symbol array.
pub const SCE_RB_STRING_I: i32 = 42;
/// Interpolable symbol array.
pub const SCE_RB_STRING_QI: i32 = 43;
/// Symbol.
pub const SCE_RB_STRING_QS: i32 = 44;
/// Upper bound of Ruby styles.
pub const SCE_RB_UPPER_BOUND: i32 = 45;

/// `SCLEX_RUBY` — Ruby.
pub const SCLEX_RUBY: i32 = 22;
/// `SCLEX_ADA` — Ada.
pub const SCLEX_ADA: i32 = 20;

// ---------------------------------------------------------------------------
// ada lexer styles (`SCE_ADA_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_ADA_DEFAULT: i32 = 0;
/// Keyword.
pub const SCE_ADA_WORD: i32 = 1;
/// Identifiers.
pub const SCE_ADA_IDENTIFIER: i32 = 2;
/// Numbers.
pub const SCE_ADA_NUMBER: i32 = 3;
/// Delimiters.
pub const SCE_ADA_DELIMITER: i32 = 4;
/// Character literal.
pub const SCE_ADA_CHARACTER: i32 = 5;
/// Character literal unterminated at end of line.
pub const SCE_ADA_CHARACTEREOL: i32 = 6;
/// String literal.
pub const SCE_ADA_STRING: i32 = 7;
/// String literal unterminated at end of line.
pub const SCE_ADA_STRINGEOL: i32 = 8;
/// Label.
pub const SCE_ADA_LABEL: i32 = 9;
/// Comment.
pub const SCE_ADA_COMMENTLINE: i32 = 10;
/// Illegal token.
pub const SCE_ADA_ILLEGAL: i32 = 11;

// ---------------------------------------------------------------------------
// vhdl lexer styles (`SCE_VHDL_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_VHDL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_VHDL_COMMENT: i32 = 1;
/// Bang comment (`--!`).
pub const SCE_VHDL_COMMENTLINEBANG: i32 = 2;
/// Number.
pub const SCE_VHDL_NUMBER: i32 = 3;
/// String.
pub const SCE_VHDL_STRING: i32 = 4;
/// Operator.
pub const SCE_VHDL_OPERATOR: i32 = 5;
/// Identifier.
pub const SCE_VHDL_IDENTIFIER: i32 = 6;
/// String unterminated at end of line.
pub const SCE_VHDL_STRINGEOL: i32 = 7;
/// Keyword.
pub const SCE_VHDL_KEYWORD: i32 = 8;
/// Standard operator.
pub const SCE_VHDL_STDOPERATOR: i32 = 9;
/// Attribute.
pub const SCE_VHDL_ATTRIBUTE: i32 = 10;
/// Standard function.
pub const SCE_VHDL_STDFUNCTION: i32 = 11;
/// Standard package.
pub const SCE_VHDL_STDPACKAGE: i32 = 12;
/// Standard type.
pub const SCE_VHDL_STDTYPE: i32 = 13;
/// User-defined word.
pub const SCE_VHDL_USERWORD: i32 = 14;
/// Block comment.
pub const SCE_VHDL_BLOCK_COMMENT: i32 = 15;

/// `SCLEX_VHDL` — VHDL.
pub const SCLEX_VHDL: i32 = 64;

// ---------------------------------------------------------------------------
// matlab lexer styles (`SCE_MATLAB_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_MATLAB_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MATLAB_COMMENT: i32 = 1;
/// Shell command.
pub const SCE_MATLAB_COMMAND: i32 = 2;
/// Number.
pub const SCE_MATLAB_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_MATLAB_KEYWORD: i32 = 4;
/// Single quoted string.
pub const SCE_MATLAB_STRING: i32 = 5;
/// Operator.
pub const SCE_MATLAB_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_MATLAB_IDENTIFIER: i32 = 7;
/// Double quoted string.
pub const SCE_MATLAB_DOUBLEQUOTESTRING: i32 = 8;

/// `SCLEX_MATLAB` — Matlab.
pub const SCLEX_MATLAB: i32 = 32;
/// `SCLEX_OCTAVE` — Octave.
pub const SCLEX_OCTAVE: i32 = 54;

// ---------------------------------------------------------------------------
// forth lexer styles (`SCE_FORTH_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_FORTH_DEFAULT: i32 = 0;
/// Line comment.
pub const SCE_FORTH_COMMENT: i32 = 1;
/// Multiline comment.
pub const SCE_FORTH_COMMENT_ML: i32 = 2;
/// Identifier.
pub const SCE_FORTH_IDENTIFIER: i32 = 3;
/// Control keyword.
pub const SCE_FORTH_CONTROL: i32 = 4;
/// Keyword.
pub const SCE_FORTH_KEYWORD: i32 = 5;
/// Definition word.
pub const SCE_FORTH_DEFWORD: i32 = 6;
/// Preword with one argument.
pub const SCE_FORTH_PREWORD1: i32 = 7;
/// Preword with two arguments.
pub const SCE_FORTH_PREWORD2: i32 = 8;
/// Number.
pub const SCE_FORTH_NUMBER: i32 = 9;
/// String.
pub const SCE_FORTH_STRING: i32 = 10;
/// Locale block.
pub const SCE_FORTH_LOCALE: i32 = 11;

/// `SCLEX_FORTH` — Forth.
pub const SCLEX_FORTH: i32 = 52;

// ---------------------------------------------------------------------------
// lisp lexer styles (`SCE_LISP_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_LISP_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_LISP_COMMENT: i32 = 1;
/// Number.
pub const SCE_LISP_NUMBER: i32 = 2;
/// Keyword (functions and special operators).
pub const SCE_LISP_KEYWORD: i32 = 3;
/// Keyword (keywords).
pub const SCE_LISP_KEYWORD_KW: i32 = 4;
/// Symbol.
pub const SCE_LISP_SYMBOL: i32 = 5;
/// String.
pub const SCE_LISP_STRING: i32 = 6;
/// String unterminated at end of file (reserved).
pub const SCE_LISP_STRINGEOL: i32 = 8;
/// Identifier.
pub const SCE_LISP_IDENTIFIER: i32 = 9;
/// Operator.
pub const SCE_LISP_OPERATOR: i32 = 10;
/// Special variable or macro result.
pub const SCE_LISP_SPECIAL: i32 = 11;
/// Multi-line comment (`#| ... |#`).
pub const SCE_LISP_MULTI_COMMENT: i32 = 12;

/// `SCLEX_LISP` — Lisp.
pub const SCLEX_LISP: i32 = 21;

// ---------------------------------------------------------------------------
// tcl lexer styles (`SCE_TCL_*`)
// ---------------------------------------------------------------------------

/// White space.
pub const SCE_TCL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_TCL_COMMENT: i32 = 1;
/// Comment line.
pub const SCE_TCL_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_TCL_NUMBER: i32 = 3;
/// Word in quote.
pub const SCE_TCL_WORD_IN_QUOTE: i32 = 4;
/// In quote.
pub const SCE_TCL_IN_QUOTE: i32 = 5;
/// Operator.
pub const SCE_TCL_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_TCL_IDENTIFIER: i32 = 7;
/// Substitution.
pub const SCE_TCL_SUBSTITUTION: i32 = 8;
/// Substitution brace (`${...}`).
pub const SCE_TCL_SUB_BRACE: i32 = 9;
/// Modifier.
pub const SCE_TCL_MODIFIER: i32 = 10;
/// `{keyword}` expand word.
pub const SCE_TCL_EXPAND: i32 = 11;
/// Keyword set 1.
pub const SCE_TCL_WORD: i32 = 12;
/// Keyword set 2.
pub const SCE_TCL_WORD2: i32 = 13;
/// Keyword set 3.
pub const SCE_TCL_WORD3: i32 = 14;
/// Keyword set 4.
pub const SCE_TCL_WORD4: i32 = 15;
/// Keyword set 5.
pub const SCE_TCL_WORD5: i32 = 16;
/// Keyword set 6.
pub const SCE_TCL_WORD6: i32 = 17;
/// Keyword set 7.
pub const SCE_TCL_WORD7: i32 = 18;
/// Keyword set 8.
pub const SCE_TCL_WORD8: i32 = 19;
/// Comment box.
pub const SCE_TCL_COMMENT_BOX: i32 = 20;
/// Block comment (`#~`).
pub const SCE_TCL_BLOCK_COMMENT: i32 = 21;

/// `SCLEX_TCL` — Tcl.
pub const SCLEX_TCL: i32 = 25;

/// `SCLEX_R` — R, S, SPlus statistics program.
pub const SCLEX_R: i32 = 86;
/// White space.
pub const SCE_R_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_R_COMMENT: i32 = 1;
/// Keywords.
pub const SCE_R_KWORD: i32 = 2;
/// Keywords 2 (base-priority packages).
pub const SCE_R_BASEKWORD: i32 = 3;
/// Keywords 3 (recommended-priority packages).
pub const SCE_R_OTHERKWORD: i32 = 4;
/// Number.
pub const SCE_R_NUMBER: i32 = 5;
/// Double quoted string.
pub const SCE_R_STRING: i32 = 6;
/// Single quoted string.
pub const SCE_R_STRING2: i32 = 7;
/// Operator.
pub const SCE_R_OPERATOR: i32 = 8;
/// Identifier.
pub const SCE_R_IDENTIFIER: i32 = 9;
/// Infix operator.
pub const SCE_R_INFIX: i32 = 10;
/// End of line where infix operator is not closed.
pub const SCE_R_INFIXEOL: i32 = 11;
/// Backticks.
pub const SCE_R_BACKTICKS: i32 = 12;
/// Double quoted raw string.
pub const SCE_R_RAWSTRING: i32 = 13;
/// Single quoted raw string.
pub const SCE_R_RAWSTRING2: i32 = 14;
/// Escape sequence.
pub const SCE_R_ESCAPESEQUENCE: i32 = 15;

/// `SCLEX_PS` — PostScript.
pub const SCLEX_PS: i32 = 42;
/// White space.
pub const SCE_PS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_PS_COMMENT: i32 = 1;
/// DSC comment.
pub const SCE_PS_DSC_COMMENT: i32 = 2;
/// DSC comment value.
pub const SCE_PS_DSC_VALUE: i32 = 3;
/// Number.
pub const SCE_PS_NUMBER: i32 = 4;
/// Name.
pub const SCE_PS_NAME: i32 = 5;
/// Keyword.
pub const SCE_PS_KEYWORD: i32 = 6;
/// Literal.
pub const SCE_PS_LITERAL: i32 = 7;
/// Immediately evaluated literal.
pub const SCE_PS_IMMEVAL: i32 = 8;
/// Array parenthesis.
pub const SCE_PS_PAREN_ARRAY: i32 = 9;
/// Dictionary parenthesis.
pub const SCE_PS_PAREN_DICT: i32 = 10;
/// Procedure parenthesis.
pub const SCE_PS_PAREN_PROC: i32 = 11;
/// Text.
pub const SCE_PS_TEXT: i32 = 12;
/// Hexadecimal string.
pub const SCE_PS_HEXSTRING: i32 = 13;
/// Base85 string.
pub const SCE_PS_BASE85STRING: i32 = 14;
/// Bad string character.
pub const SCE_PS_BADSTRINGCHAR: i32 = 15;

/// `SCLEX_TEX` — TeX / ConTeXt.
pub const SCLEX_TEX: i32 = 49;
/// Default.
pub const SCE_TEX_DEFAULT: i32 = 0;
/// Special.
pub const SCE_TEX_SPECIAL: i32 = 1;
/// Group.
pub const SCE_TEX_GROUP: i32 = 2;
/// Symbol.
pub const SCE_TEX_SYMBOL: i32 = 3;
/// Command.
pub const SCE_TEX_COMMAND: i32 = 4;
/// Text.
pub const SCE_TEX_TEXT: i32 = 5;

/// `SCLEX_SMALLTALK` — Smalltalk.
pub const SCLEX_SMALLTALK: i32 = 72;
/// Default.
pub const SCE_ST_DEFAULT: i32 = 0;
/// String.
pub const SCE_ST_STRING: i32 = 1;
/// Number.
pub const SCE_ST_NUMBER: i32 = 2;
/// Comment.
pub const SCE_ST_COMMENT: i32 = 3;
/// Symbol.
pub const SCE_ST_SYMBOL: i32 = 4;
/// Binary selector.
pub const SCE_ST_BINARY: i32 = 5;
/// Bool.
pub const SCE_ST_BOOL: i32 = 6;
/// Self.
pub const SCE_ST_SELF: i32 = 7;
/// Super.
pub const SCE_ST_SUPER: i32 = 8;
/// Nil.
pub const SCE_ST_NIL: i32 = 9;
/// Global.
pub const SCE_ST_GLOBAL: i32 = 10;
/// Return.
pub const SCE_ST_RETURN: i32 = 11;
/// Special.
pub const SCE_ST_SPECIAL: i32 = 12;
/// Keyword send.
pub const SCE_ST_KWSEND: i32 = 13;
/// Assign.
pub const SCE_ST_ASSIGN: i32 = 14;
/// Character.
pub const SCE_ST_CHARACTER: i32 = 15;
/// Special selector.
pub const SCE_ST_SPEC_SEL: i32 = 16;

/// `SCLEX_NSIS` — NSIS.
pub const SCLEX_NSIS: i32 = 43;
/// Default.
pub const SCE_NSIS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_NSIS_COMMENT: i32 = 1;
/// String double quoted.
pub const SCE_NSIS_STRINGDQ: i32 = 2;
/// String left quoted.
pub const SCE_NSIS_STRINGLQ: i32 = 3;
/// String right quoted.
pub const SCE_NSIS_STRINGRQ: i32 = 4;
/// Function.
pub const SCE_NSIS_FUNCTION: i32 = 5;
/// Variable.
pub const SCE_NSIS_VARIABLE: i32 = 6;
/// Label.
pub const SCE_NSIS_LABEL: i32 = 7;
/// User defined.
pub const SCE_NSIS_USERDEFINED: i32 = 8;
/// Section.
pub const SCE_NSIS_SECTIONDEF: i32 = 9;
/// Sub section.
pub const SCE_NSIS_SUBSECTIONDEF: i32 = 10;
/// If define.
pub const SCE_NSIS_IFDEFINEDEF: i32 = 11;
/// Macro.
pub const SCE_NSIS_MACRODEF: i32 = 12;
/// String variable.
pub const SCE_NSIS_STRINGVAR: i32 = 13;
/// Number.
pub const SCE_NSIS_NUMBER: i32 = 14;
/// Section group.
pub const SCE_NSIS_SECTIONGROUP: i32 = 15;
/// PageEx.
pub const SCE_NSIS_PAGEEX: i32 = 16;
/// Function definition.
pub const SCE_NSIS_FUNCTIONDEF: i32 = 17;
/// Comment box.
pub const SCE_NSIS_COMMENTBOX: i32 = 18;

/// `SCLEX_INNOSETUP` — Inno Setup scripts.
pub const SCLEX_INNOSETUP: i32 = 76;
/// Default.
pub const SCE_INNO_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_INNO_COMMENT: i32 = 1;
/// Keyword.
pub const SCE_INNO_KEYWORD: i32 = 2;
/// Parameter.
pub const SCE_INNO_PARAMETER: i32 = 3;
/// Section.
pub const SCE_INNO_SECTION: i32 = 4;
/// Preprocessor.
pub const SCE_INNO_PREPROC: i32 = 5;
/// Inline expansion.
pub const SCE_INNO_INLINE_EXPANSION: i32 = 6;
/// Comment (Pascal).
pub const SCE_INNO_COMMENT_PASCAL: i32 = 7;
/// Keyword (Pascal).
pub const SCE_INNO_KEYWORD_PASCAL: i32 = 8;
/// Keyword (user).
pub const SCE_INNO_KEYWORD_USER: i32 = 9;
/// Double quoted string.
pub const SCE_INNO_STRING_DOUBLE: i32 = 10;
/// Single quoted string.
pub const SCE_INNO_STRING_SINGLE: i32 = 11;
/// Identifier.
pub const SCE_INNO_IDENTIFIER: i32 = 12;

/// `SCLEX_ERLANG` — Erlang.
pub const SCLEX_ERLANG: i32 = 53;
/// Default.
pub const SCE_ERLANG_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ERLANG_COMMENT: i32 = 1;
/// Variable.
pub const SCE_ERLANG_VARIABLE: i32 = 2;
/// Number.
pub const SCE_ERLANG_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_ERLANG_KEYWORD: i32 = 4;
/// String.
pub const SCE_ERLANG_STRING: i32 = 5;
/// Operator.
pub const SCE_ERLANG_OPERATOR: i32 = 6;
/// Atom.
pub const SCE_ERLANG_ATOM: i32 = 7;
/// Function name.
pub const SCE_ERLANG_FUNCTION_NAME: i32 = 8;
/// Character.
pub const SCE_ERLANG_CHARACTER: i32 = 9;
/// Macro.
pub const SCE_ERLANG_MACRO: i32 = 10;
/// Record.
pub const SCE_ERLANG_RECORD: i32 = 11;
/// Preprocessor.
pub const SCE_ERLANG_PREPROC: i32 = 12;
/// Node name.
pub const SCE_ERLANG_NODE_NAME: i32 = 13;
/// Comment (function).
pub const SCE_ERLANG_COMMENT_FUNCTION: i32 = 14;
/// Comment (module).
pub const SCE_ERLANG_COMMENT_MODULE: i32 = 15;
/// Comment (documentation).
pub const SCE_ERLANG_COMMENT_DOC: i32 = 16;
/// Comment (macro documentation).
pub const SCE_ERLANG_COMMENT_DOC_MACRO: i32 = 17;
/// Atom (quoted).
pub const SCE_ERLANG_ATOM_QUOTED: i32 = 18;
/// Macro (quoted).
pub const SCE_ERLANG_MACRO_QUOTED: i32 = 19;
/// Record (quoted).
pub const SCE_ERLANG_RECORD_QUOTED: i32 = 20;
/// Node name (quoted).
pub const SCE_ERLANG_NODE_NAME_QUOTED: i32 = 21;
/// BIFs.
pub const SCE_ERLANG_BIFS: i32 = 22;
/// Modules.
pub const SCE_ERLANG_MODULES: i32 = 23;
/// Modules attributes.
pub const SCE_ERLANG_MODULES_ATT: i32 = 24;
/// Unknown.
pub const SCE_ERLANG_UNKNOWN: i32 = 31;

/// `SCLEX_COBOL` — COBOL.
pub const SCLEX_COBOL: i32 = 92;
/// Default.
pub const SCE_COBOL_DEFAULT: i32 = 0;
/// Comment (block).
pub const SCE_COBOL_COMMENT: i32 = 1;
/// Comment line.
pub const SCE_COBOL_COMMENTLINE: i32 = 2;
/// Comment documentation.
pub const SCE_COBOL_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_COBOL_NUMBER: i32 = 4;
/// A keyword.
pub const SCE_COBOL_WORD: i32 = 5;
/// String.
pub const SCE_COBOL_STRING: i32 = 6;
/// Character.
pub const SCE_COBOL_CHARACTER: i32 = 7;
/// Extended keyword.
pub const SCE_COBOL_WORD3: i32 = 8;
/// Preprocessor.
pub const SCE_COBOL_PREPROCESSOR: i32 = 9;
/// Operator.
pub const SCE_COBOL_OPERATOR: i32 = 10;
/// Identifier.
pub const SCE_COBOL_IDENTIFIER: i32 = 11;
/// B keyword.
pub const SCE_COBOL_WORD2: i32 = 16;

/// `SCLEX_VERILOG` — Verilog / SystemVerilog.
pub const SCLEX_VERILOG: i32 = 56;
/// Default.
pub const SCE_V_DEFAULT: i32 = 0;
/// Comment (block).
pub const SCE_V_COMMENT: i32 = 1;
/// Comment line.
pub const SCE_V_COMMENTLINE: i32 = 2;
/// Comment line (bang).
pub const SCE_V_COMMENTLINEBANG: i32 = 3;
/// Number.
pub const SCE_V_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_V_WORD: i32 = 5;
/// String.
pub const SCE_V_STRING: i32 = 6;
/// Keyword (secondary).
pub const SCE_V_WORD2: i32 = 7;
/// Keyword (system task).
pub const SCE_V_WORD3: i32 = 8;
/// Preprocessor.
pub const SCE_V_PREPROCESSOR: i32 = 9;
/// Operator.
pub const SCE_V_OPERATOR: i32 = 10;
/// Identifier.
pub const SCE_V_IDENTIFIER: i32 = 11;
/// String (end of line).
pub const SCE_V_STRINGEOL: i32 = 12;
/// User defined tasks and identifiers.
pub const SCE_V_USER: i32 = 19;
/// Documentation comment keyword.
pub const SCE_V_COMMENT_WORD: i32 = 20;
/// Input port.
pub const SCE_V_INPUT: i32 = 21;
/// Output port.
pub const SCE_V_OUTPUT: i32 = 22;
/// Input/Output port.
pub const SCE_V_INOUT: i32 = 23;
/// Port connect.
pub const SCE_V_PORT_CONNECT: i32 = 24;

/// `SCLEX_GAP` — GAP.
pub const SCLEX_GAP: i32 = 81;
/// Default.
pub const SCE_GAP_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_GAP_IDENTIFIER: i32 = 1;
/// Keyword.
pub const SCE_GAP_KEYWORD: i32 = 2;
/// Keyword 2.
pub const SCE_GAP_KEYWORD2: i32 = 3;
/// Keyword 3 (unused).
pub const SCE_GAP_KEYWORD3: i32 = 4;
/// Keyword 4 (unused).
pub const SCE_GAP_KEYWORD4: i32 = 5;
/// String.
pub const SCE_GAP_STRING: i32 = 6;
/// Char.
pub const SCE_GAP_CHAR: i32 = 7;
/// Operator.
pub const SCE_GAP_OPERATOR: i32 = 8;
/// Comment.
pub const SCE_GAP_COMMENT: i32 = 9;
/// Number.
pub const SCE_GAP_NUMBER: i32 = 10;
/// String (end of line).
pub const SCE_GAP_STRINGEOL: i32 = 11;

/// `SCLEX_SML` — Standard ML.
pub const SCLEX_SML: i32 = 97;
/// Default.
pub const SCE_SML_DEFAULT: i32 = 0;
/// Identifiers.
pub const SCE_SML_IDENTIFIER: i32 = 1;
/// Tag names.
pub const SCE_SML_TAGNAME: i32 = 2;
/// Keywords.
pub const SCE_SML_KEYWORD: i32 = 3;
/// Keywords2.
pub const SCE_SML_KEYWORD2: i32 = 4;
/// Keywords3.
pub const SCE_SML_KEYWORD3: i32 = 5;
/// Line numbers.
pub const SCE_SML_LINENUM: i32 = 6;
/// Operators.
pub const SCE_SML_OPERATOR: i32 = 7;
/// Numbers.
pub const SCE_SML_NUMBER: i32 = 8;
/// Characters.
pub const SCE_SML_CHAR: i32 = 9;
/// Strings.
pub const SCE_SML_STRING: i32 = 11;
/// Comments.
pub const SCE_SML_COMMENT: i32 = 12;
/// Comments level 1.
pub const SCE_SML_COMMENT1: i32 = 13;
/// Comments level 2.
pub const SCE_SML_COMMENT2: i32 = 14;
/// Comments level 3.
pub const SCE_SML_COMMENT3: i32 = 15;

/// `SCLEX_METAPOST` — MetaPost / MetaFun.
pub const SCLEX_METAPOST: i32 = 50;
/// Default.
pub const SCE_METAPOST_DEFAULT: i32 = 0;
/// Special.
pub const SCE_METAPOST_SPECIAL: i32 = 1;
/// Group.
pub const SCE_METAPOST_GROUP: i32 = 2;
/// Symbol.
pub const SCE_METAPOST_SYMBOL: i32 = 3;
/// Command.
pub const SCE_METAPOST_COMMAND: i32 = 4;
/// Text.
pub const SCE_METAPOST_TEXT: i32 = 5;
/// Extra.
pub const SCE_METAPOST_EXTRA: i32 = 6;

/// `SCLEX_FORTRAN` — Fortran (free format).
pub const SCLEX_FORTRAN: i32 = 36;
/// `SCLEX_F77` — Fortran (fixed format, FORTRAN 77).
pub const SCLEX_F77: i32 = 37;
/// Default.
pub const SCE_F_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_F_COMMENT: i32 = 1;
/// Number.
pub const SCE_F_NUMBER: i32 = 2;
/// Single quoted string.
pub const SCE_F_STRING1: i32 = 3;
/// Double quoted string.
pub const SCE_F_STRING2: i32 = 4;
/// String end-of-line error.
pub const SCE_F_STRINGEOL: i32 = 5;
/// Operator.
pub const SCE_F_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_F_IDENTIFIER: i32 = 7;
/// Keyword (primary).
pub const SCE_F_WORD: i32 = 8;
/// Keyword 2 (intrinsic functions).
pub const SCE_F_WORD2: i32 = 9;
/// Keyword 3 (extended and user defined functions).
pub const SCE_F_WORD3: i32 = 10;
/// Preprocessor.
pub const SCE_F_PREPROCESSOR: i32 = 11;
/// Operator 2 (`.eq.` style operators).
pub const SCE_F_OPERATOR2: i32 = 12;
/// Label.
pub const SCE_F_LABEL: i32 = 13;
/// Continuation.
pub const SCE_F_CONTINUATION: i32 = 14;

/// `SCLEX_ASM` — Assembler (MASM/NASM style).
pub const SCLEX_ASM: i32 = 34;
/// `SCLEX_AS` — GNU Assembler.
pub const SCLEX_AS: i32 = 113;
/// Default.
pub const SCE_ASM_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ASM_COMMENT: i32 = 1;
/// Number.
pub const SCE_ASM_NUMBER: i32 = 2;
/// String.
pub const SCE_ASM_STRING: i32 = 3;
/// Operator.
pub const SCE_ASM_OPERATOR: i32 = 4;
/// Identifier.
pub const SCE_ASM_IDENTIFIER: i32 = 5;
/// CPU instruction.
pub const SCE_ASM_CPUINSTRUCTION: i32 = 6;
/// FPU instruction.
pub const SCE_ASM_MATHINSTRUCTION: i32 = 7;
/// Register.
pub const SCE_ASM_REGISTER: i32 = 8;
/// Directive.
pub const SCE_ASM_DIRECTIVE: i32 = 9;
/// Directive operand.
pub const SCE_ASM_DIRECTIVEOPERAND: i32 = 10;
/// Comment block.
pub const SCE_ASM_COMMENTBLOCK: i32 = 11;
/// Single quoted string.
pub const SCE_ASM_CHARACTER: i32 = 12;
/// End of line where string is not closed.
pub const SCE_ASM_STRINGEOL: i32 = 13;
/// Extended instruction.
pub const SCE_ASM_EXTINSTRUCTION: i32 = 14;
/// Directive comment.
pub const SCE_ASM_COMMENTDIRECTIVE: i32 = 15;
/// Back quoted string.
pub const SCE_ASM_STRINGBACKQUOTE: i32 = 16;

/// `SCLEX_D` — D.
pub const SCLEX_D: i32 = 79;
/// Default.
pub const SCE_D_DEFAULT: i32 = 0;
/// Block comment.
pub const SCE_D_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_D_COMMENTLINE: i32 = 2;
/// Documentation comment.
pub const SCE_D_COMMENTDOC: i32 = 3;
/// Nested comment.
pub const SCE_D_COMMENTNESTED: i32 = 4;
/// Number.
pub const SCE_D_NUMBER: i32 = 5;
/// Keyword.
pub const SCE_D_WORD: i32 = 6;
/// Secondary keyword.
pub const SCE_D_WORD2: i32 = 7;
/// Documentation comment keyword.
pub const SCE_D_WORD3: i32 = 8;
/// Type definition.
pub const SCE_D_TYPEDEF: i32 = 9;
/// String.
pub const SCE_D_STRING: i32 = 10;
/// End of line where string is not closed.
pub const SCE_D_STRINGEOL: i32 = 11;
/// Character.
pub const SCE_D_CHARACTER: i32 = 12;
/// Operator.
pub const SCE_D_OPERATOR: i32 = 13;
/// Identifier.
pub const SCE_D_IDENTIFIER: i32 = 14;
/// Documentation line comment.
pub const SCE_D_COMMENTLINEDOC: i32 = 15;
/// Documentation keyword in comment.
pub const SCE_D_COMMENTDOCKEYWORD: i32 = 16;
/// Documentation keyword error in comment.
pub const SCE_D_COMMENTDOCKEYWORDERROR: i32 = 17;
/// Back quoted string.
pub const SCE_D_STRINGB: i32 = 18;
/// Raw string.
pub const SCE_D_STRINGR: i32 = 19;
/// Keyword 5.
pub const SCE_D_WORD5: i32 = 20;
/// Keyword 6.
pub const SCE_D_WORD6: i32 = 21;
/// Keyword 7.
pub const SCE_D_WORD7: i32 = 22;

/// `SCLEX_SAS` — SAS.
pub const SCLEX_SAS: i32 = 125;
/// Default.
pub const SCE_SAS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_SAS_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_SAS_COMMENTLINE: i32 = 2;
/// Comment block.
pub const SCE_SAS_COMMENTBLOCK: i32 = 3;
/// Number.
pub const SCE_SAS_NUMBER: i32 = 4;
/// Operator.
pub const SCE_SAS_OPERATOR: i32 = 5;
/// Identifier.
pub const SCE_SAS_IDENTIFIER: i32 = 6;
/// String.
pub const SCE_SAS_STRING: i32 = 7;
/// Type.
pub const SCE_SAS_TYPE: i32 = 8;
/// Keyword.
pub const SCE_SAS_WORD: i32 = 9;
/// Global macro.
pub const SCE_SAS_GLOBAL_MACRO: i32 = 10;
/// Macro.
pub const SCE_SAS_MACRO: i32 = 11;
/// Macro keyword.
pub const SCE_SAS_MACRO_KEYWORD: i32 = 12;
/// Block keyword.
pub const SCE_SAS_BLOCK_KEYWORD: i32 = 13;
/// Macro function.
pub const SCE_SAS_MACRO_FUNCTION: i32 = 14;
/// Statement.
pub const SCE_SAS_STATEMENT: i32 = 15;

/// `SCLEX_CSOUND` — Csound.
pub const SCLEX_CSOUND: i32 = 74;
/// Default.
pub const SCE_CSOUND_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_CSOUND_COMMENT: i32 = 1;
/// Number.
pub const SCE_CSOUND_NUMBER: i32 = 2;
/// Operator.
pub const SCE_CSOUND_OPERATOR: i32 = 3;
/// Instrument.
pub const SCE_CSOUND_INSTR: i32 = 4;
/// Identifier.
pub const SCE_CSOUND_IDENTIFIER: i32 = 5;
/// Opcode.
pub const SCE_CSOUND_OPCODE: i32 = 6;
/// Header statement.
pub const SCE_CSOUND_HEADERSTMT: i32 = 7;
/// User keyword.
pub const SCE_CSOUND_USERKEYWORD: i32 = 8;
/// Comment block.
pub const SCE_CSOUND_COMMENTBLOCK: i32 = 9;
/// Parameter.
pub const SCE_CSOUND_PARAM: i32 = 10;
/// A-rate variable.
pub const SCE_CSOUND_ARATE_VAR: i32 = 11;
/// K-rate variable.
pub const SCE_CSOUND_KRATE_VAR: i32 = 12;
/// I-rate variable.
pub const SCE_CSOUND_IRATE_VAR: i32 = 13;
/// Global variable.
pub const SCE_CSOUND_GLOBAL_VAR: i32 = 14;
/// End of line where string is not closed.
pub const SCE_CSOUND_STRINGEOL: i32 = 15;

/// `SCLEX_ASN1` — ASN.1.
pub const SCLEX_ASN1: i32 = 63;
/// Default.
pub const SCE_ASN1_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ASN1_COMMENT: i32 = 1;
/// Identifier.
pub const SCE_ASN1_IDENTIFIER: i32 = 2;
/// String.
pub const SCE_ASN1_STRING: i32 = 3;
/// OID.
pub const SCE_ASN1_OID: i32 = 4;
/// Scalar.
pub const SCE_ASN1_SCALAR: i32 = 5;
/// Keyword.
pub const SCE_ASN1_KEYWORD: i32 = 6;
/// Attribute.
pub const SCE_ASN1_ATTRIBUTE: i32 = 7;
/// Descriptor.
pub const SCE_ASN1_DESCRIPTOR: i32 = 8;
/// Type.
pub const SCE_ASN1_TYPE: i32 = 9;
/// Operator.
pub const SCE_ASN1_OPERATOR: i32 = 10;

/// `SCLEX_SPICE` — Spice.
pub const SCLEX_SPICE: i32 = 78;
/// Default.
pub const SCE_SPICE_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_SPICE_IDENTIFIER: i32 = 1;
/// Keyword.
pub const SCE_SPICE_KEYWORD: i32 = 2;
/// Keyword2.
pub const SCE_SPICE_KEYWORD2: i32 = 3;
/// Keyword3.
pub const SCE_SPICE_KEYWORD3: i32 = 4;
/// Number.
pub const SCE_SPICE_NUMBER: i32 = 5;
/// Delimiter.
pub const SCE_SPICE_DELIMITER: i32 = 6;
/// Value.
pub const SCE_SPICE_VALUE: i32 = 7;
/// Comment.
pub const SCE_SPICE_COMMENTLINE: i32 = 8;

/// `SCLEX_MMIXAL` — MMIX Assembler.
pub const SCLEX_MMIXAL: i32 = 44;
/// Leading whitespace.
pub const SCE_MMIXAL_LEADWS: i32 = 0;
/// Comment.
pub const SCE_MMIXAL_COMMENT: i32 = 1;
/// Label.
pub const SCE_MMIXAL_LABEL: i32 = 2;
/// Opcode pre.
pub const SCE_MMIXAL_OPCODE: i32 = 3;
/// Opcode pre.
pub const SCE_MMIXAL_OPCODE_PRE: i32 = 4;
/// Valid opcode.
pub const SCE_MMIXAL_OPCODE_VALID: i32 = 5;
/// Unknown opcode.
pub const SCE_MMIXAL_OPCODE_UNKNOWN: i32 = 6;
/// Opcode post.
pub const SCE_MMIXAL_OPCODE_POST: i32 = 7;
/// Operands.
pub const SCE_MMIXAL_OPERANDS: i32 = 8;
/// Number.
pub const SCE_MMIXAL_NUMBER: i32 = 9;
/// Reference.
pub const SCE_MMIXAL_REF: i32 = 10;
/// Character.
pub const SCE_MMIXAL_CHAR: i32 = 11;
/// String.
pub const SCE_MMIXAL_STRING: i32 = 12;
/// Register.
pub const SCE_MMIXAL_REGISTER: i32 = 13;
/// Hex.
pub const SCE_MMIXAL_HEX: i32 = 14;
/// Operator.
pub const SCE_MMIXAL_OPERATOR: i32 = 15;
/// Symbol.
pub const SCE_MMIXAL_SYMBOL: i32 = 16;
/// Include.
pub const SCE_MMIXAL_INCLUDE: i32 = 17;

/// `SCLEX_KIX` — KiXtart.
pub const SCLEX_KIX: i32 = 57;
/// Default.
pub const SCE_KIX_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_KIX_COMMENT: i32 = 1;
/// String1.
pub const SCE_KIX_STRING1: i32 = 2;
/// String2.
pub const SCE_KIX_STRING2: i32 = 3;
/// Number.
pub const SCE_KIX_NUMBER: i32 = 4;
/// Var.
pub const SCE_KIX_VAR: i32 = 5;
/// Macro.
pub const SCE_KIX_MACRO: i32 = 6;
/// Keyword.
pub const SCE_KIX_KEYWORD: i32 = 7;
/// Functions.
pub const SCE_KIX_FUNCTIONS: i32 = 8;
/// Operator.
pub const SCE_KIX_OPERATOR: i32 = 9;
/// Comment stream.
pub const SCE_KIX_COMMENTSTREAM: i32 = 10;
/// Identifier.
pub const SCE_KIX_IDENTIFIER: i32 = 31;

/// `SCLEX_NNCRONTAB` — nnCrontab.
pub const SCLEX_NNCRONTAB: i32 = 26;
/// Default.
pub const SCE_NNCRONTAB_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_NNCRONTAB_COMMENT: i32 = 1;
/// Task.
pub const SCE_NNCRONTAB_TASK: i32 = 2;
/// Section.
pub const SCE_NNCRONTAB_SECTION: i32 = 3;
/// Keyword.
pub const SCE_NNCRONTAB_KEYWORD: i32 = 4;
/// Modifier.
pub const SCE_NNCRONTAB_MODIFIER: i32 = 5;
/// Asterisk.
pub const SCE_NNCRONTAB_ASTERISK: i32 = 6;
/// Number.
pub const SCE_NNCRONTAB_NUMBER: i32 = 7;
/// String.
pub const SCE_NNCRONTAB_STRING: i32 = 8;
/// Environment.
pub const SCE_NNCRONTAB_ENVIRONMENT: i32 = 9;
/// Identifier.
pub const SCE_NNCRONTAB_IDENTIFIER: i32 = 10;

/// `SCLEX_AVS` — AviSynth.
pub const SCLEX_AVS: i32 = 104;
/// Default.
pub const SCE_AVS_DEFAULT: i32 = 0;
/// Comment block.
pub const SCE_AVS_COMMENTBLOCK: i32 = 1;
/// Nested comment block.
pub const SCE_AVS_COMMENTBLOCKN: i32 = 2;
/// Comment line.
pub const SCE_AVS_COMMENTLINE: i32 = 3;
/// Number.
pub const SCE_AVS_NUMBER: i32 = 4;
/// Operator.
pub const SCE_AVS_OPERATOR: i32 = 5;
/// Identifier.
pub const SCE_AVS_IDENTIFIER: i32 = 6;
/// String.
pub const SCE_AVS_STRING: i32 = 7;
/// Triple-quoted string.
pub const SCE_AVS_TRIPLESTRING: i32 = 8;
/// Keyword.
pub const SCE_AVS_KEYWORD: i32 = 9;
/// Filter.
pub const SCE_AVS_FILTER: i32 = 10;
/// Plugin.
pub const SCE_AVS_PLUGIN: i32 = 11;
/// Function.
pub const SCE_AVS_FUNCTION: i32 = 12;
/// Clip property.
pub const SCE_AVS_CLIPPROP: i32 = 13;
/// User-defined function.
pub const SCE_AVS_USERDFN: i32 = 14;

/// `SCLEX_EIFFEL` — Eiffel (indentation folding).
pub const SCLEX_EIFFEL: i32 = 23;
/// `SCLEX_EIFFELKW` — Eiffel (keyword folding).
pub const SCLEX_EIFFELKW: i32 = 24;
/// Default.
pub const SCE_EIFFEL_DEFAULT: i32 = 0;
/// Comment line.
pub const SCE_EIFFEL_COMMENTLINE: i32 = 1;
/// Number.
pub const SCE_EIFFEL_NUMBER: i32 = 2;
/// Keyword.
pub const SCE_EIFFEL_WORD: i32 = 3;
/// String.
pub const SCE_EIFFEL_STRING: i32 = 4;
/// Character.
pub const SCE_EIFFEL_CHARACTER: i32 = 5;
/// Operator.
pub const SCE_EIFFEL_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_EIFFEL_IDENTIFIER: i32 = 7;
/// End-of-line string error.
pub const SCE_EIFFEL_STRINGEOL: i32 = 8;

/// `SCLEX_CAML` — Objective Caml.
pub const SCLEX_CAML: i32 = 65;
/// Default.
pub const SCE_CAML_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_CAML_IDENTIFIER: i32 = 1;
/// Tag name.
pub const SCE_CAML_TAGNAME: i32 = 2;
/// Keyword.
pub const SCE_CAML_KEYWORD: i32 = 3;
/// Keyword2.
pub const SCE_CAML_KEYWORD2: i32 = 4;
/// Keyword3.
pub const SCE_CAML_KEYWORD3: i32 = 5;
/// Linenum directive.
pub const SCE_CAML_LINENUM: i32 = 6;
/// Operator.
pub const SCE_CAML_OPERATOR: i32 = 7;
/// Number.
pub const SCE_CAML_NUMBER: i32 = 8;
/// Char literal.
pub const SCE_CAML_CHAR: i32 = 9;
/// White (SML embedded whitespace).
pub const SCE_CAML_WHITE: i32 = 10;
/// String literal.
pub const SCE_CAML_STRING: i32 = 11;
/// Comment.
pub const SCE_CAML_COMMENT: i32 = 12;
/// Comment 1.
pub const SCE_CAML_COMMENT1: i32 = 13;
/// Comment 2.
pub const SCE_CAML_COMMENT2: i32 = 14;
/// Comment 3.
pub const SCE_CAML_COMMENT3: i32 = 15;

/// `SCLEX_POV` — POV-Ray SDL.
pub const SCLEX_POV: i32 = 39;
/// Default.
pub const SCE_POV_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_POV_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_POV_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_POV_NUMBER: i32 = 3;
/// Operator.
pub const SCE_POV_OPERATOR: i32 = 4;
/// Identifier.
pub const SCE_POV_IDENTIFIER: i32 = 5;
/// String.
pub const SCE_POV_STRING: i32 = 6;
/// String end-of-line error.
pub const SCE_POV_STRINGEOL: i32 = 7;
/// Directive.
pub const SCE_POV_DIRECTIVE: i32 = 8;
/// Bad directive.
pub const SCE_POV_BADDIRECTIVE: i32 = 9;
/// Word 2.
pub const SCE_POV_WORD2: i32 = 10;
/// Word 3.
pub const SCE_POV_WORD3: i32 = 11;
/// Word 4.
pub const SCE_POV_WORD4: i32 = 12;
/// Word 5.
pub const SCE_POV_WORD5: i32 = 13;
/// Word 6.
pub const SCE_POV_WORD6: i32 = 14;
/// Word 7.
pub const SCE_POV_WORD7: i32 = 15;
/// Word 8.
pub const SCE_POV_WORD8: i32 = 16;

/// `SCLEX_BLITZBASIC` — BlitzBasic.
pub const SCLEX_BLITZBASIC: i32 = 66;
/// `SCLEX_PUREBASIC` — PureBasic.
pub const SCLEX_PUREBASIC: i32 = 67;
/// `SCLEX_FREEBASIC` — FreeBasic.
pub const SCLEX_FREEBASIC: i32 = 75;

/// `SCLEX_CONF` — Apache-style configuration.
pub const SCLEX_CONF: i32 = 17;
/// Default.
pub const SCE_CONF_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_CONF_COMMENT: i32 = 1;
/// Number.
pub const SCE_CONF_NUMBER: i32 = 2;
/// Identifier.
pub const SCE_CONF_IDENTIFIER: i32 = 3;
/// Extension.
pub const SCE_CONF_EXTENSION: i32 = 4;
/// Parameter.
pub const SCE_CONF_PARAMETER: i32 = 5;
/// String.
pub const SCE_CONF_STRING: i32 = 6;
/// Operator.
pub const SCE_CONF_OPERATOR: i32 = 7;
/// IP address.
pub const SCE_CONF_IP: i32 = 8;
/// Directive.
pub const SCE_CONF_DIRECTIVE: i32 = 9;

/// `SCLEX_INDENT` — indentation folding of plain files.
pub const SCLEX_INDENT: i32 = 122;

/// `SCLEX_MAXIMA` — Maxima.
pub const SCLEX_MAXIMA: i32 = 123;
/// Operator.
pub const SCE_MAXIMA_OPERATOR: i32 = 0;
/// Command ending.
pub const SCE_MAXIMA_COMMANDENDING: i32 = 1;
/// Comment.
pub const SCE_MAXIMA_COMMENT: i32 = 2;
/// Number.
pub const SCE_MAXIMA_NUMBER: i32 = 3;
/// String.
pub const SCE_MAXIMA_STRING: i32 = 4;
/// Command.
pub const SCE_MAXIMA_COMMAND: i32 = 5;
/// Variable.
pub const SCE_MAXIMA_VARIABLE: i32 = 6;
/// Unknown.
pub const SCE_MAXIMA_UNKNOWN: i32 = 7;

/// `SCLEX_PO` — Gettext PO.
pub const SCLEX_PO: i32 = 90;
/// Default.
pub const SCE_PO_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_PO_COMMENT: i32 = 1;
/// msgid.
pub const SCE_PO_MSGID: i32 = 2;
/// msgid text.
pub const SCE_PO_MSGID_TEXT: i32 = 3;
/// msgstr.
pub const SCE_PO_MSGSTR: i32 = 4;
/// msgstr text.
pub const SCE_PO_MSGSTR_TEXT: i32 = 5;
/// msgctxt.
pub const SCE_PO_MSGCTXT: i32 = 6;
/// msgctxt text.
pub const SCE_PO_MSGCTXT_TEXT: i32 = 7;
/// Fuzzy flag.
pub const SCE_PO_FUZZY: i32 = 8;
/// Programmer comment.
pub const SCE_PO_PROGRAMMER_COMMENT: i32 = 9;
/// Reference.
pub const SCE_PO_REFERENCE: i32 = 10;
/// Flags.
pub const SCE_PO_FLAGS: i32 = 11;
/// msgid text end-of-line.
pub const SCE_PO_MSGID_TEXT_EOL: i32 = 12;
/// msgstr text end-of-line.
pub const SCE_PO_MSGSTR_TEXT_EOL: i32 = 13;
/// msgctxt text end-of-line.
pub const SCE_PO_MSGCTXT_TEXT_EOL: i32 = 14;
/// Error.
pub const SCE_PO_ERROR: i32 = 15;

/// `SCLEX_LOUT` — Lout.
pub const SCLEX_LOUT: i32 = 40;
/// Default.
pub const SCE_LOUT_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_LOUT_COMMENT: i32 = 1;
/// Number.
pub const SCE_LOUT_NUMBER: i32 = 2;
/// Keyword.
pub const SCE_LOUT_WORD: i32 = 3;
/// Keyword 2.
pub const SCE_LOUT_WORD2: i32 = 4;
/// Keyword 3.
pub const SCE_LOUT_WORD3: i32 = 5;
/// Keyword 4.
pub const SCE_LOUT_WORD4: i32 = 6;
/// String.
pub const SCE_LOUT_STRING: i32 = 7;
/// Operator.
pub const SCE_LOUT_OPERATOR: i32 = 8;
/// Identifier.
pub const SCE_LOUT_IDENTIFIER: i32 = 9;
/// String end-of-line error.
pub const SCE_LOUT_STRINGEOL: i32 = 10;

/// `SCLEX_PLM` — PL/M.
pub const SCLEX_PLM: i32 = 82;
/// Default.
pub const SCE_PLM_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_PLM_COMMENT: i32 = 1;
/// String.
pub const SCE_PLM_STRING: i32 = 2;
/// Number.
pub const SCE_PLM_NUMBER: i32 = 3;
/// Identifier.
pub const SCE_PLM_IDENTIFIER: i32 = 4;
/// Operator.
pub const SCE_PLM_OPERATOR: i32 = 5;
/// Control sequence.
pub const SCE_PLM_CONTROL: i32 = 6;
/// Keyword.
pub const SCE_PLM_KEYWORD: i32 = 7;

/// `SCLEX_STATA` — Stata.
pub const SCLEX_STATA: i32 = 124;
/// Default.
pub const SCE_STATA_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_STATA_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_STATA_COMMENTLINE: i32 = 2;
/// Block comment.
pub const SCE_STATA_COMMENTBLOCK: i32 = 3;
/// Number.
pub const SCE_STATA_NUMBER: i32 = 4;
/// Operator.
pub const SCE_STATA_OPERATOR: i32 = 5;
/// Identifier.
pub const SCE_STATA_IDENTIFIER: i32 = 6;
/// String.
pub const SCE_STATA_STRING: i32 = 7;
/// Type.
pub const SCE_STATA_TYPE: i32 = 8;
/// Keyword.
pub const SCE_STATA_WORD: i32 = 9;
/// Global macro.
pub const SCE_STATA_GLOBAL_MACRO: i32 = 10;
/// Macro.
pub const SCE_STATA_MACRO: i32 = 11;

/// `SCLEX_DMAP` — MSC Nastran DMAP.
pub const SCLEX_DMAP: i32 = 112;
/// Default.
pub const SCE_DMAP_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_DMAP_COMMENT: i32 = 1;
/// Number.
pub const SCE_DMAP_NUMBER: i32 = 2;
/// Single-quoted string.
pub const SCE_DMAP_STRING1: i32 = 3;
/// Double-quoted string.
pub const SCE_DMAP_STRING2: i32 = 4;
/// String end-of-line error.
pub const SCE_DMAP_STRINGEOL: i32 = 5;
/// Operator.
pub const SCE_DMAP_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_DMAP_IDENTIFIER: i32 = 7;
/// Keyword.
pub const SCE_DMAP_WORD: i32 = 8;
/// Keyword 2.
pub const SCE_DMAP_WORD2: i32 = 9;
/// Keyword 3.
pub const SCE_DMAP_WORD3: i32 = 10;

/// `SCLEX_AVE` — Avenue.
pub const SCLEX_AVE: i32 = 19;
/// Default.
pub const SCE_AVE_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_AVE_COMMENT: i32 = 1;
/// Number.
pub const SCE_AVE_NUMBER: i32 = 2;
/// Keyword.
pub const SCE_AVE_WORD: i32 = 3;
/// String.
pub const SCE_AVE_STRING: i32 = 6;
/// Enumeration.
pub const SCE_AVE_ENUM: i32 = 7;
/// String end-of-line error.
pub const SCE_AVE_STRINGEOL: i32 = 8;
/// Identifier.
pub const SCE_AVE_IDENTIFIER: i32 = 9;
/// Operator.
pub const SCE_AVE_OPERATOR: i32 = 10;
/// Keyword 1.
pub const SCE_AVE_WORD1: i32 = 11;
/// Keyword 2.
pub const SCE_AVE_WORD2: i32 = 12;
/// Keyword 3.
pub const SCE_AVE_WORD3: i32 = 13;
/// Keyword 4.
pub const SCE_AVE_WORD4: i32 = 14;
/// Keyword 5.
pub const SCE_AVE_WORD5: i32 = 15;
/// Keyword 6.
pub const SCE_AVE_WORD6: i32 = 16;

/// `SCLEX_BULLANT` — Bullant.
pub const SCLEX_BULLANT: i32 = 27;

/// `SCLEX_ESCRIPT` — ESCRIPT.
pub const SCLEX_ESCRIPT: i32 = 41;
/// Default.
pub const SCE_ESCRIPT_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ESCRIPT_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_ESCRIPT_COMMENTLINE: i32 = 2;
/// Doc comment.
pub const SCE_ESCRIPT_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_ESCRIPT_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_ESCRIPT_WORD: i32 = 5;
/// String.
pub const SCE_ESCRIPT_STRING: i32 = 6;
/// Operator.
pub const SCE_ESCRIPT_OPERATOR: i32 = 7;
/// Identifier.
pub const SCE_ESCRIPT_IDENTIFIER: i32 = 8;
/// Brace.
pub const SCE_ESCRIPT_BRACE: i32 = 9;
/// Keyword 2.
pub const SCE_ESCRIPT_WORD2: i32 = 10;
/// Keyword 3.
pub const SCE_ESCRIPT_WORD3: i32 = 11;

/// `SCLEX_APDL` — APDL.
pub const SCLEX_APDL: i32 = 61;
/// Default.
pub const SCE_APDL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_APDL_COMMENT: i32 = 1;
/// Block comment.
pub const SCE_APDL_COMMENTBLOCK: i32 = 2;
/// Number.
pub const SCE_APDL_NUMBER: i32 = 3;
/// String.
pub const SCE_APDL_STRING: i32 = 4;
/// Operator.
pub const SCE_APDL_OPERATOR: i32 = 5;
/// Word.
pub const SCE_APDL_WORD: i32 = 6;
/// Processor.
pub const SCE_APDL_PROCESSOR: i32 = 7;
/// Command.
pub const SCE_APDL_COMMAND: i32 = 8;
/// Slash command.
pub const SCE_APDL_SLASHCOMMAND: i32 = 9;
/// Star command.
pub const SCE_APDL_STARCOMMAND: i32 = 10;
/// Argument.
pub const SCE_APDL_ARGUMENT: i32 = 11;
/// Function.
pub const SCE_APDL_FUNCTION: i32 = 12;

/// `SCLEX_ASYMPTOTE` — Asymptote.
pub const SCLEX_ASYMPTOTE: i32 = 85;
/// Default.
pub const SCE_ASY_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ASY_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_ASY_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_ASY_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_ASY_WORD: i32 = 4;
/// String.
pub const SCE_ASY_STRING: i32 = 5;
/// Character.
pub const SCE_ASY_CHARACTER: i32 = 6;
/// Operator.
pub const SCE_ASY_OPERATOR: i32 = 7;
/// Identifier.
pub const SCE_ASY_IDENTIFIER: i32 = 8;
/// String end-of-line error.
pub const SCE_ASY_STRINGEOL: i32 = 9;
/// Doc line comment.
pub const SCE_ASY_COMMENTLINEDOC: i32 = 10;
/// Keyword 2.
pub const SCE_ASY_WORD2: i32 = 11;

/// `SCLEX_SREC` — Motorola S-Record.
pub const SCLEX_SREC: i32 = 117;
/// `SCLEX_IHEX` — Intel HEX.
pub const SCLEX_IHEX: i32 = 118;
/// `SCLEX_TEHEX` — Tektronix extended HEX.
pub const SCLEX_TEHEX: i32 = 119;
/// Default.
pub const SCE_HEX_DEFAULT: i32 = 0;
/// Record start.
pub const SCE_HEX_RECSTART: i32 = 1;
/// Record type.
pub const SCE_HEX_RECTYPE: i32 = 2;
/// Unknown record type.
pub const SCE_HEX_RECTYPE_UNKNOWN: i32 = 3;
/// Byte count.
pub const SCE_HEX_BYTECOUNT: i32 = 4;
/// Wrong byte count.
pub const SCE_HEX_BYTECOUNT_WRONG: i32 = 5;
/// No address.
pub const SCE_HEX_NOADDRESS: i32 = 6;
/// Data address.
pub const SCE_HEX_DATAADDRESS: i32 = 7;
/// Record count.
pub const SCE_HEX_RECCOUNT: i32 = 8;
/// Start address.
pub const SCE_HEX_STARTADDRESS: i32 = 9;
/// Unknown address field.
pub const SCE_HEX_ADDRESSFIELD_UNKNOWN: i32 = 10;
/// Extended address.
pub const SCE_HEX_EXTENDEDADDRESS: i32 = 11;
/// Odd data.
pub const SCE_HEX_DATA_ODD: i32 = 12;
/// Even data.
pub const SCE_HEX_DATA_EVEN: i32 = 13;
/// Unknown data.
pub const SCE_HEX_DATA_UNKNOWN: i32 = 14;
/// Empty data.
pub const SCE_HEX_DATA_EMPTY: i32 = 15;
/// Checksum.
pub const SCE_HEX_CHECKSUM: i32 = 16;
/// Wrong checksum.
pub const SCE_HEX_CHECKSUM_WRONG: i32 = 17;
/// Garbage after record end.
pub const SCE_HEX_GARBAGE: i32 = 18;

/// `SCLEX_REGISTRY` — Windows Registry.
pub const SCLEX_REGISTRY: i32 = 115;
/// Default.
pub const SCE_REG_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_REG_COMMENT: i32 = 1;
/// Value name.
pub const SCE_REG_VALUENAME: i32 = 2;
/// String.
pub const SCE_REG_STRING: i32 = 3;
/// Hex digit.
pub const SCE_REG_HEXDIGIT: i32 = 4;
/// Value type.
pub const SCE_REG_VALUETYPE: i32 = 5;
/// Added key.
pub const SCE_REG_ADDEDKEY: i32 = 6;
/// Deleted key.
pub const SCE_REG_DELETEDKEY: i32 = 7;
/// Escaped.
pub const SCE_REG_ESCAPED: i32 = 8;
/// Key path GUID.
pub const SCE_REG_KEYPATH_GUID: i32 = 9;
/// String GUID.
pub const SCE_REG_STRING_GUID: i32 = 10;
/// Parameter.
pub const SCE_REG_PARAMETER: i32 = 11;
/// Operator.
pub const SCE_REG_OPERATOR: i32 = 12;

/// `SCLEX_SINEX` — SINEX.
pub const SCLEX_SINEX: i32 = 141;
/// Default.
pub const SCE_SINEX_DEFAULT: i32 = 0;
/// Comment line.
pub const SCE_SINEX_COMMENTLINE: i32 = 1;
/// Block start.
pub const SCE_SINEX_BLOCK_START: i32 = 2;
/// Block end.
pub const SCE_SINEX_BLOCK_END: i32 = 3;
/// Date.
pub const SCE_SINEX_DATE: i32 = 4;
/// Number.
pub const SCE_SINEX_NUMBER: i32 = 5;

/// `SCLEX_SPECMAN` — Specman E.
pub const SCLEX_SPECMAN: i32 = 59;
/// Default.
pub const SCE_SN_DEFAULT: i32 = 0;
/// Code.
pub const SCE_SN_CODE: i32 = 1;
/// Line comment.
pub const SCE_SN_COMMENTLINE: i32 = 2;
/// Bang line comment.
pub const SCE_SN_COMMENTLINEBANG: i32 = 3;
/// Number.
pub const SCE_SN_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_SN_WORD: i32 = 5;
/// String.
pub const SCE_SN_STRING: i32 = 6;
/// Keyword 2.
pub const SCE_SN_WORD2: i32 = 7;
/// Keyword 3.
pub const SCE_SN_WORD3: i32 = 8;
/// Preprocessor.
pub const SCE_SN_PREPROCESSOR: i32 = 9;
/// Operator.
pub const SCE_SN_OPERATOR: i32 = 10;
/// Identifier.
pub const SCE_SN_IDENTIFIER: i32 = 11;
/// String end-of-line error.
pub const SCE_SN_STRINGEOL: i32 = 12;
/// Regular expression tag.
pub const SCE_SN_REGEXTAG: i32 = 13;
/// Signal.
pub const SCE_SN_SIGNAL: i32 = 14;
/// User keyword.
pub const SCE_SN_USER: i32 = 19;

/// `SCLEX_GUI4CLI` — Gui4Cli.
pub const SCLEX_GUI4CLI: i32 = 58;
/// Default.
pub const SCE_GC_DEFAULT: i32 = 0;
/// Line comment.
pub const SCE_GC_COMMENTLINE: i32 = 1;
/// Block comment.
pub const SCE_GC_COMMENTBLOCK: i32 = 2;
/// Global.
pub const SCE_GC_GLOBAL: i32 = 3;
/// Event.
pub const SCE_GC_EVENT: i32 = 4;
/// Attribute.
pub const SCE_GC_ATTRIBUTE: i32 = 5;
/// Control.
pub const SCE_GC_CONTROL: i32 = 6;
/// Command.
pub const SCE_GC_COMMAND: i32 = 7;
/// String.
pub const SCE_GC_STRING: i32 = 8;
/// Operator.
pub const SCE_GC_OPERATOR: i32 = 9;

/// `SCLEX_A68K` — 68k Assembly.
pub const SCLEX_A68K: i32 = 100;
/// Default.
pub const SCE_A68K_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_A68K_COMMENT: i32 = 1;
/// Decimal number.
pub const SCE_A68K_NUMBER_DEC: i32 = 2;
/// Binary number.
pub const SCE_A68K_NUMBER_BIN: i32 = 3;
/// Hexadecimal number.
pub const SCE_A68K_NUMBER_HEX: i32 = 4;
/// Single-quoted string.
pub const SCE_A68K_STRING1: i32 = 5;
/// Operator.
pub const SCE_A68K_OPERATOR: i32 = 6;
/// CPU instruction.
pub const SCE_A68K_CPUINSTRUCTION: i32 = 7;
/// Extended instruction.
pub const SCE_A68K_EXTINSTRUCTION: i32 = 8;
/// Register.
pub const SCE_A68K_REGISTER: i32 = 9;
/// Directive.
pub const SCE_A68K_DIRECTIVE: i32 = 10;
/// Macro argument.
pub const SCE_A68K_MACRO_ARG: i32 = 11;
/// Label.
pub const SCE_A68K_LABEL: i32 = 12;
/// Double-quoted string.
pub const SCE_A68K_STRING2: i32 = 13;
/// Identifier.
pub const SCE_A68K_IDENTIFIER: i32 = 14;
/// Macro declaration.
pub const SCE_A68K_MACRO_DECLARATION: i32 = 15;
/// Comment word.
pub const SCE_A68K_COMMENT_WORD: i32 = 16;
/// Special comment.
pub const SCE_A68K_COMMENT_SPECIAL: i32 = 17;
/// Doxygen comment.
pub const SCE_A68K_COMMENT_DOXYGEN: i32 = 18;

/// `SCLEX_SORCUS` — SORCUS installation.
pub const SCLEX_SORCUS: i32 = 94;
/// Default.
pub const SCE_SORCUS_DEFAULT: i32 = 0;
/// Command.
pub const SCE_SORCUS_COMMAND: i32 = 1;
/// Parameter.
pub const SCE_SORCUS_PARAMETER: i32 = 2;
/// Line comment.
pub const SCE_SORCUS_COMMENTLINE: i32 = 3;
/// String.
pub const SCE_SORCUS_STRING: i32 = 4;
/// String end-of-line error.
pub const SCE_SORCUS_STRINGEOL: i32 = 5;
/// Identifier.
pub const SCE_SORCUS_IDENTIFIER: i32 = 6;
/// Operator.
pub const SCE_SORCUS_OPERATOR: i32 = 7;
/// Number.
pub const SCE_SORCUS_NUMBER: i32 = 8;
/// Constant.
pub const SCE_SORCUS_CONSTANT: i32 = 9;

/// `SCLEX_FLAGSHIP` — FlagShip / Harbour.
pub const SCLEX_FLAGSHIP: i32 = 73;
/// Default.
pub const SCE_FS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_FS_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_FS_COMMENTLINE: i32 = 2;
/// Doc comment.
pub const SCE_FS_COMMENTDOC: i32 = 3;
/// Doc line comment.
pub const SCE_FS_COMMENTLINEDOC: i32 = 4;
/// Comment doc keyword.
pub const SCE_FS_COMMENTDOCKEYWORD: i32 = 5;
/// Comment doc keyword error.
pub const SCE_FS_COMMENTDOCKEYWORDERROR: i32 = 6;
/// Keyword.
pub const SCE_FS_KEYWORD: i32 = 7;
/// Keyword 2.
pub const SCE_FS_KEYWORD2: i32 = 8;
/// Keyword 3.
pub const SCE_FS_KEYWORD3: i32 = 9;
/// Keyword 4.
pub const SCE_FS_KEYWORD4: i32 = 10;
/// Number.
pub const SCE_FS_NUMBER: i32 = 11;
/// String.
pub const SCE_FS_STRING: i32 = 12;
/// Preprocessor.
pub const SCE_FS_PREPROCESSOR: i32 = 13;
/// Operator.
pub const SCE_FS_OPERATOR: i32 = 14;
/// Identifier.
pub const SCE_FS_IDENTIFIER: i32 = 15;
/// Date.
pub const SCE_FS_DATE: i32 = 16;
/// String end-of-line error.
pub const SCE_FS_STRINGEOL: i32 = 17;
/// Constant.
pub const SCE_FS_CONSTANT: i32 = 18;
/// Word operator.
pub const SCE_FS_WORDOPERATOR: i32 = 19;
/// Disabled code.
pub const SCE_FS_DISABLEDCODE: i32 = 20;
/// Default (inactive).
pub const SCE_FS_DEFAULT_C: i32 = 21;
/// Doc comment (inactive).
pub const SCE_FS_COMMENTDOC_C: i32 = 22;
/// Doc line comment (inactive).
pub const SCE_FS_COMMENTLINEDOC_C: i32 = 23;
/// Keyword (inactive).
pub const SCE_FS_KEYWORD_C: i32 = 24;
/// Keyword 2 (inactive).
pub const SCE_FS_KEYWORD2_C: i32 = 25;
/// Number (inactive).
pub const SCE_FS_NUMBER_C: i32 = 26;
/// String (inactive).
pub const SCE_FS_STRING_C: i32 = 27;
/// Preprocessor (inactive).
pub const SCE_FS_PREPROCESSOR_C: i32 = 28;
/// Operator (inactive).
pub const SCE_FS_OPERATOR_C: i32 = 29;
/// Identifier (inactive).
pub const SCE_FS_IDENTIFIER_C: i32 = 30;
/// String end-of-line error (inactive).
pub const SCE_FS_STRINGEOL_C: i32 = 31;

/// `SCLEX_POWERBASIC` — PowerBasic.
pub const SCLEX_POWERBASIC: i32 = 51;

/// `SCLEX_DMIS` — DMIS.
pub const SCLEX_DMIS: i32 = 114;
/// Default.
pub const SCE_DMIS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_DMIS_COMMENT: i32 = 1;
/// String.
pub const SCE_DMIS_STRING: i32 = 2;
/// Number.
pub const SCE_DMIS_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_DMIS_KEYWORD: i32 = 4;
/// Major word.
pub const SCE_DMIS_MAJORWORD: i32 = 5;
/// Minor word.
pub const SCE_DMIS_MINORWORD: i32 = 6;
/// Unsupported major.
pub const SCE_DMIS_UNSUPPORTED_MAJOR: i32 = 7;
/// Unsupported minor.
pub const SCE_DMIS_UNSUPPORTED_MINOR: i32 = 8;
/// Label.
pub const SCE_DMIS_LABEL: i32 = 9;

/// `SCLEX_TAL` — TAL.
pub const SCLEX_TAL: i32 = 91;
/// `SCLEX_TACL` — TACL.
pub const SCLEX_TACL: i32 = 93;
/// `SCLEX_STTXT` — Structured Text.
pub const SCLEX_STTXT: i32 = 109;
/// Default.
pub const SCE_STTXT_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_STTXT_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_STTXT_COMMENTLINE: i32 = 2;
/// Keyword.
pub const SCE_STTXT_KEYWORD: i32 = 3;
/// Type.
pub const SCE_STTXT_TYPE: i32 = 4;
/// Function.
pub const SCE_STTXT_FUNCTION: i32 = 5;
/// Function block.
pub const SCE_STTXT_FB: i32 = 6;
/// Number.
pub const SCE_STTXT_NUMBER: i32 = 7;
/// Hex number.
pub const SCE_STTXT_HEXNUMBER: i32 = 8;
/// Pragma.
pub const SCE_STTXT_PRAGMA: i32 = 9;
/// Operator.
pub const SCE_STTXT_OPERATOR: i32 = 10;
/// Character.
pub const SCE_STTXT_CHARACTER: i32 = 11;
/// Single-quoted string.
pub const SCE_STTXT_STRING1: i32 = 12;
/// Double-quoted string.
pub const SCE_STTXT_STRING2: i32 = 13;
/// String end-of-line error.
pub const SCE_STTXT_STRINGEOL: i32 = 14;
/// Identifier.
pub const SCE_STTXT_IDENTIFIER: i32 = 15;
/// Date/time.
pub const SCE_STTXT_DATETIME: i32 = 16;
/// Variables.
pub const SCE_STTXT_VARS: i32 = 17;
/// Pragmas.
pub const SCE_STTXT_PRAGMAS: i32 = 18;

/// `SCLEX_EDIFACT` — EDIFACT.
pub const SCLEX_EDIFACT: i32 = 121;
/// Default.
pub const SCE_EDI_DEFAULT: i32 = 0;
/// Segment start.
pub const SCE_EDI_SEGMENTSTART: i32 = 1;
/// Segment end.
pub const SCE_EDI_SEGMENTEND: i32 = 2;
/// Element separator.
pub const SCE_EDI_SEP_ELEMENT: i32 = 3;
/// Composite separator.
pub const SCE_EDI_SEP_COMPOSITE: i32 = 4;
/// Release separator.
pub const SCE_EDI_SEP_RELEASE: i32 = 5;
/// UNA header.
pub const SCE_EDI_UNA: i32 = 6;
/// UNH header.
pub const SCE_EDI_UNH: i32 = 7;
/// Bad segment.
pub const SCE_EDI_BADSEGMENT: i32 = 8;

/// `SCLEX_CIL` — CIL / MSIL.
pub const SCLEX_CIL: i32 = 127;
/// Default.
pub const SCE_CIL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_CIL_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_CIL_COMMENTLINE: i32 = 2;
/// Keyword.
pub const SCE_CIL_WORD: i32 = 3;
/// Keyword 2.
pub const SCE_CIL_WORD2: i32 = 4;
/// Keyword 3.
pub const SCE_CIL_WORD3: i32 = 5;
/// String.
pub const SCE_CIL_STRING: i32 = 6;
/// Label.
pub const SCE_CIL_LABEL: i32 = 7;
/// Operator.
pub const SCE_CIL_OPERATOR: i32 = 8;
/// Identifier.
pub const SCE_CIL_IDENTIFIER: i32 = 9;
/// String end-of-line error.
pub const SCE_CIL_STRINGEOL: i32 = 10;

/// `SCLEX_X12` — X12.
pub const SCLEX_X12: i32 = 128;
/// Default.
pub const SCE_X12_DEFAULT: i32 = 0;
/// Bad.
pub const SCE_X12_BAD: i32 = 1;
/// Envelope.
pub const SCE_X12_ENVELOPE: i32 = 2;
/// Function group.
pub const SCE_X12_FUNCTIONGROUP: i32 = 3;
/// Transaction set.
pub const SCE_X12_TRANSACTIONSET: i32 = 4;
/// Segment header.
pub const SCE_X12_SEGMENTHEADER: i32 = 5;
/// Segment end.
pub const SCE_X12_SEGMENTEND: i32 = 6;
/// Element separator.
pub const SCE_X12_SEP_ELEMENT: i32 = 7;
/// Sub-element separator.
pub const SCE_X12_SEP_SUBELEMENT: i32 = 8;

/// `SCLEX_LOT` — MPT LOT.
pub const SCLEX_LOT: i32 = 47;
/// Default.
pub const SCE_LOT_DEFAULT: i32 = 0;
/// Header.
pub const SCE_LOT_HEADER: i32 = 1;
/// Break.
pub const SCE_LOT_BREAK: i32 = 2;
/// Set.
pub const SCE_LOT_SET: i32 = 3;
/// Pass.
pub const SCE_LOT_PASS: i32 = 4;
/// Fail.
pub const SCE_LOT_FAIL: i32 = 5;
/// Abort.
pub const SCE_LOT_ABORT: i32 = 6;

/// `SCLEX_SCRIPTOL` — Scriptol.
pub const SCLEX_SCRIPTOL: i32 = 33;
/// Default.
pub const SCE_SCRIPTOL_DEFAULT: i32 = 0;
/// White space.
pub const SCE_SCRIPTOL_WHITE: i32 = 1;
/// Comment line.
pub const SCE_SCRIPTOL_COMMENTLINE: i32 = 2;
/// Persistent comment.
pub const SCE_SCRIPTOL_PERSISTENT: i32 = 3;
/// C style comment.
pub const SCE_SCRIPTOL_CSTYLE: i32 = 4;
/// Comment block.
pub const SCE_SCRIPTOL_COMMENTBLOCK: i32 = 5;
/// Number.
pub const SCE_SCRIPTOL_NUMBER: i32 = 6;
/// String.
pub const SCE_SCRIPTOL_STRING: i32 = 7;
/// Character.
pub const SCE_SCRIPTOL_CHARACTER: i32 = 8;
/// String EOL.
pub const SCE_SCRIPTOL_STRINGEOL: i32 = 9;
/// Keyword.
pub const SCE_SCRIPTOL_KEYWORD: i32 = 10;
/// Operator.
pub const SCE_SCRIPTOL_OPERATOR: i32 = 11;
/// Identifier.
pub const SCE_SCRIPTOL_IDENTIFIER: i32 = 12;
/// Triple-quoted string.
pub const SCE_SCRIPTOL_TRIPLE: i32 = 13;
/// Class name.
pub const SCE_SCRIPTOL_CLASSNAME: i32 = 14;
/// Preprocessor.
pub const SCE_SCRIPTOL_PREPROCESSOR: i32 = 15;

/// `SCLEX_MSSQL` — MSSQL.
pub const SCLEX_MSSQL: i32 = 55;
/// Default.
pub const SCE_MSSQL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MSSQL_COMMENT: i32 = 1;
/// Line Comment.
pub const SCE_MSSQL_LINE_COMMENT: i32 = 2;
/// Number.
pub const SCE_MSSQL_NUMBER: i32 = 3;
/// String.
pub const SCE_MSSQL_STRING: i32 = 4;
/// Operator.
pub const SCE_MSSQL_OPERATOR: i32 = 5;
/// Identifier.
pub const SCE_MSSQL_IDENTIFIER: i32 = 6;
/// Variable.
pub const SCE_MSSQL_VARIABLE: i32 = 7;
/// Column Name.
pub const SCE_MSSQL_COLUMN_NAME: i32 = 8;
/// Statement.
pub const SCE_MSSQL_STATEMENT: i32 = 9;
/// Data Type.
pub const SCE_MSSQL_DATATYPE: i32 = 10;
/// System Table.
pub const SCE_MSSQL_SYSTABLE: i32 = 11;
/// Global Variable.
pub const SCE_MSSQL_GLOBAL_VARIABLE: i32 = 12;
/// Function.
pub const SCE_MSSQL_FUNCTION: i32 = 13;
/// Stored Procedure.
pub const SCE_MSSQL_STORED_PROCEDURE: i32 = 14;
/// Default pref datatype.
pub const SCE_MSSQL_DEFAULT_PREF_DATATYPE: i32 = 15;
/// Column Name 2.
pub const SCE_MSSQL_COLUMN_NAME_2: i32 = 16;

/// `SCLEX_REBOL` — REBOL.
pub const SCLEX_REBOL: i32 = 71;
/// Default.
pub const SCE_REBOL_DEFAULT: i32 = 0;
/// Comment line.
pub const SCE_REBOL_COMMENTLINE: i32 = 1;
/// Comment block.
pub const SCE_REBOL_COMMENTBLOCK: i32 = 2;
/// Preface.
pub const SCE_REBOL_PREFACE: i32 = 3;
/// Operator.
pub const SCE_REBOL_OPERATOR: i32 = 4;
/// Character.
pub const SCE_REBOL_CHARACTER: i32 = 5;
/// Quoted string.
pub const SCE_REBOL_QUOTEDSTRING: i32 = 6;
/// Braced string.
pub const SCE_REBOL_BRACEDSTRING: i32 = 7;
/// Number.
pub const SCE_REBOL_NUMBER: i32 = 8;
/// Pair.
pub const SCE_REBOL_PAIR: i32 = 9;
/// Tuple.
pub const SCE_REBOL_TUPLE: i32 = 10;
/// Binary.
pub const SCE_REBOL_BINARY: i32 = 11;
/// Money.
pub const SCE_REBOL_MONEY: i32 = 12;
/// Issue.
pub const SCE_REBOL_ISSUE: i32 = 13;
/// Tag.
pub const SCE_REBOL_TAG: i32 = 14;
/// File.
pub const SCE_REBOL_FILE: i32 = 15;
/// Email.
pub const SCE_REBOL_EMAIL: i32 = 16;
/// URL.
pub const SCE_REBOL_URL: i32 = 17;
/// Date.
pub const SCE_REBOL_DATE: i32 = 18;
/// Time.
pub const SCE_REBOL_TIME: i32 = 19;
/// Identifier.
pub const SCE_REBOL_IDENTIFIER: i32 = 20;
/// Keyword.
pub const SCE_REBOL_WORD: i32 = 21;
/// Keyword 2.
pub const SCE_REBOL_WORD2: i32 = 22;
/// Keyword 3.
pub const SCE_REBOL_WORD3: i32 = 23;
/// Keyword 4.
pub const SCE_REBOL_WORD4: i32 = 24;
/// Keyword 5.
pub const SCE_REBOL_WORD5: i32 = 25;
/// Keyword 6.
pub const SCE_REBOL_WORD6: i32 = 26;
/// Keyword 7.
pub const SCE_REBOL_WORD7: i32 = 27;
/// Keyword 8.
pub const SCE_REBOL_WORD8: i32 = 28;

/// `SCLEX_ASCIIDOC` — Asciidoc.
pub const SCLEX_ASCIIDOC: i32 = 134;
/// Default.
pub const SCE_ASCIIDOC_DEFAULT: i32 = 0;
/// Strong emphasis (single).
pub const SCE_ASCIIDOC_STRONG1: i32 = 1;
/// Strong emphasis.
pub const SCE_ASCIIDOC_STRONG2: i32 = 2;
/// Emphasis (single).
pub const SCE_ASCIIDOC_EM1: i32 = 3;
/// Emphasis.
pub const SCE_ASCIIDOC_EM2: i32 = 4;
/// Header level 1.
pub const SCE_ASCIIDOC_HEADER1: i32 = 5;
/// Header level 2.
pub const SCE_ASCIIDOC_HEADER2: i32 = 6;
/// Header level 3.
pub const SCE_ASCIIDOC_HEADER3: i32 = 7;
/// Header level 4.
pub const SCE_ASCIIDOC_HEADER4: i32 = 8;
/// Header level 5.
pub const SCE_ASCIIDOC_HEADER5: i32 = 9;
/// Header level 6.
pub const SCE_ASCIIDOC_HEADER6: i32 = 10;
/// Unordered list item.
pub const SCE_ASCIIDOC_ULIST_ITEM: i32 = 11;
/// Ordered list item.
pub const SCE_ASCIIDOC_OLIST_ITEM: i32 = 12;
/// Blockquote.
pub const SCE_ASCIIDOC_BLOCKQUOTE: i32 = 13;
/// Link.
pub const SCE_ASCIIDOC_LINK: i32 = 14;
/// Code block.
pub const SCE_ASCIIDOC_CODEBK: i32 = 15;
/// Passthrough block.
pub const SCE_ASCIIDOC_PASSBK: i32 = 16;
/// Comment.
pub const SCE_ASCIIDOC_COMMENT: i32 = 17;
/// Comment block.
pub const SCE_ASCIIDOC_COMMENTBK: i32 = 18;
/// Literal.
pub const SCE_ASCIIDOC_LITERAL: i32 = 19;
/// Literal block.
pub const SCE_ASCIIDOC_LITERALBK: i32 = 20;
/// Attribute.
pub const SCE_ASCIIDOC_ATTRIB: i32 = 21;
/// Attribute value.
pub const SCE_ASCIIDOC_ATTRIBVAL: i32 = 22;
/// Macro.
pub const SCE_ASCIIDOC_MACRO: i32 = 23;

/// `SCLEX_ESCSEQ` — terminal escape sequences.
pub const SCLEX_ESCSEQ: i32 = 142;
/// Default.
pub const SCE_ESCSEQ_DEFAULT: i32 = 0;
/// Black Default.
pub const SCE_ESCSEQ_BLACK_DEFAULT: i32 = 1;
/// Red Default.
pub const SCE_ESCSEQ_RED_DEFAULT: i32 = 2;
/// Green Default.
pub const SCE_ESCSEQ_GREEN_DEFAULT: i32 = 3;
/// Yellow Default.
pub const SCE_ESCSEQ_YELLOW_DEFAULT: i32 = 4;
/// Blue Default.
pub const SCE_ESCSEQ_BLUE_DEFAULT: i32 = 5;
/// Magenta Default.
pub const SCE_ESCSEQ_MAGENTA_DEFAULT: i32 = 6;
/// Cyan Default.
pub const SCE_ESCSEQ_CYAN_DEFAULT: i32 = 7;
/// White Default.
pub const SCE_ESCSEQ_WHITE_DEFAULT: i32 = 8;
/// Default Black.
pub const SCE_ESCSEQ_DEFAULT_BLACK: i32 = 9;
/// Black Black.
pub const SCE_ESCSEQ_BLACK_BLACK: i32 = 10;
/// Red Black.
pub const SCE_ESCSEQ_RED_BLACK: i32 = 11;
/// Green Black.
pub const SCE_ESCSEQ_GREEN_BLACK: i32 = 12;
/// Yellow Black.
pub const SCE_ESCSEQ_YELLOW_BLACK: i32 = 13;
/// Blue Black.
pub const SCE_ESCSEQ_BLUE_BLACK: i32 = 14;
/// Magenta Black.
pub const SCE_ESCSEQ_MAGENTA_BLACK: i32 = 15;
/// Cyan Black.
pub const SCE_ESCSEQ_CYAN_BLACK: i32 = 16;
/// White Black.
pub const SCE_ESCSEQ_WHITE_BLACK: i32 = 17;
/// Default Red.
pub const SCE_ESCSEQ_DEFAULT_RED: i32 = 18;
/// Black Red.
pub const SCE_ESCSEQ_BLACK_RED: i32 = 19;
/// Red Red.
pub const SCE_ESCSEQ_RED_RED: i32 = 20;
/// Green Red.
pub const SCE_ESCSEQ_GREEN_RED: i32 = 21;
/// Yellow Red.
pub const SCE_ESCSEQ_YELLOW_RED: i32 = 22;
/// Blue Red.
pub const SCE_ESCSEQ_BLUE_RED: i32 = 23;
/// Magenta Red.
pub const SCE_ESCSEQ_MAGENTA_RED: i32 = 24;
/// Cyan Red.
pub const SCE_ESCSEQ_CYAN_RED: i32 = 25;
/// White Red.
pub const SCE_ESCSEQ_WHITE_RED: i32 = 26;
/// Default Green.
pub const SCE_ESCSEQ_DEFAULT_GREEN: i32 = 27;
/// Black Green.
pub const SCE_ESCSEQ_BLACK_GREEN: i32 = 28;
/// Red Green.
pub const SCE_ESCSEQ_RED_GREEN: i32 = 29;
/// Green Green.
pub const SCE_ESCSEQ_GREEN_GREEN: i32 = 30;
/// Yellow Green.
pub const SCE_ESCSEQ_YELLOW_GREEN: i32 = 40;
/// Blue Green.
pub const SCE_ESCSEQ_BLUE_GREEN: i32 = 41;
/// Magenta Green.
pub const SCE_ESCSEQ_MAGENTA_GREEN: i32 = 42;
/// Cyan Green.
pub const SCE_ESCSEQ_CYAN_GREEN: i32 = 43;
/// White Green.
pub const SCE_ESCSEQ_WHITE_GREEN: i32 = 44;
/// Default Yellow.
pub const SCE_ESCSEQ_DEFAULT_YELLOW: i32 = 45;
/// Black Yellow.
pub const SCE_ESCSEQ_BLACK_YELLOW: i32 = 46;
/// Red Yellow.
pub const SCE_ESCSEQ_RED_YELLOW: i32 = 47;
/// Green Yellow.
pub const SCE_ESCSEQ_GREEN_YELLOW: i32 = 48;
/// Yellow Yellow.
pub const SCE_ESCSEQ_YELLOW_YELLOW: i32 = 49;
/// Blue Yellow.
pub const SCE_ESCSEQ_BLUE_YELLOW: i32 = 50;
/// Magenta Yellow.
pub const SCE_ESCSEQ_MAGENTA_YELLOW: i32 = 51;
/// Cyan Yellow.
pub const SCE_ESCSEQ_CYAN_YELLOW: i32 = 52;
/// White Yellow.
pub const SCE_ESCSEQ_WHITE_YELLOW: i32 = 53;
/// Default Blue.
pub const SCE_ESCSEQ_DEFAULT_BLUE: i32 = 54;
/// Black Blue.
pub const SCE_ESCSEQ_BLACK_BLUE: i32 = 55;
/// Red Blue.
pub const SCE_ESCSEQ_RED_BLUE: i32 = 56;
/// Green Blue.
pub const SCE_ESCSEQ_GREEN_BLUE: i32 = 57;
/// Yellow Blue.
pub const SCE_ESCSEQ_YELLOW_BLUE: i32 = 58;
/// Blue Blue.
pub const SCE_ESCSEQ_BLUE_BLUE: i32 = 59;
/// Magenta Blue.
pub const SCE_ESCSEQ_MAGENTA_BLUE: i32 = 60;
/// Cyan Blue.
pub const SCE_ESCSEQ_CYAN_BLUE: i32 = 61;
/// White Blue.
pub const SCE_ESCSEQ_WHITE_BLUE: i32 = 62;
/// Default Magenta.
pub const SCE_ESCSEQ_DEFAULT_MAGENTA: i32 = 63;
/// Black Magenta.
pub const SCE_ESCSEQ_BLACK_MAGENTA: i32 = 64;
/// Red Magenta.
pub const SCE_ESCSEQ_RED_MAGENTA: i32 = 65;
/// Green Magenta.
pub const SCE_ESCSEQ_GREEN_MAGENTA: i32 = 66;
/// Yellow Magenta.
pub const SCE_ESCSEQ_YELLOW_MAGENTA: i32 = 67;
/// Blue Magenta.
pub const SCE_ESCSEQ_BLUE_MAGENTA: i32 = 68;
/// Magenta Magenta.
pub const SCE_ESCSEQ_MAGENTA_MAGENTA: i32 = 69;
/// Cyan Magenta.
pub const SCE_ESCSEQ_CYAN_MAGENTA: i32 = 70;
/// White Magenta.
pub const SCE_ESCSEQ_WHITE_MAGENTA: i32 = 71;
/// Default Cyan.
pub const SCE_ESCSEQ_DEFAULT_CYAN: i32 = 72;
/// Black Cyan.
pub const SCE_ESCSEQ_BLACK_CYAN: i32 = 73;
/// Red Cyan.
pub const SCE_ESCSEQ_RED_CYAN: i32 = 74;
/// Green Cyan.
pub const SCE_ESCSEQ_GREEN_CYAN: i32 = 75;
/// Yellow Cyan.
pub const SCE_ESCSEQ_YELLOW_CYAN: i32 = 76;
/// Blue Cyan.
pub const SCE_ESCSEQ_BLUE_CYAN: i32 = 77;
/// Magenta Cyan.
pub const SCE_ESCSEQ_MAGENTA_CYAN: i32 = 78;
/// Cyan Cyan.
pub const SCE_ESCSEQ_CYAN_CYAN: i32 = 79;
/// White Cyan.
pub const SCE_ESCSEQ_WHITE_CYAN: i32 = 80;
/// Default White.
pub const SCE_ESCSEQ_DEFAULT_WHITE: i32 = 81;
/// Black White.
pub const SCE_ESCSEQ_BLACK_WHITE: i32 = 82;
/// Red White.
pub const SCE_ESCSEQ_RED_WHITE: i32 = 83;
/// Green White.
pub const SCE_ESCSEQ_GREEN_WHITE: i32 = 84;
/// Yellow White.
pub const SCE_ESCSEQ_YELLOW_WHITE: i32 = 85;
/// Blue White.
pub const SCE_ESCSEQ_BLUE_WHITE: i32 = 86;
/// Magenta White.
pub const SCE_ESCSEQ_MAGENTA_WHITE: i32 = 87;
/// Cyan White.
pub const SCE_ESCSEQ_CYAN_WHITE: i32 = 88;
/// White White.
pub const SCE_ESCSEQ_WHITE_WHITE: i32 = 89;
/// Bold Default.
pub const SCE_ESCSEQ_BOLD_DEFAULT: i32 = 90;
/// Bold Black Default.
pub const SCE_ESCSEQ_BOLD_BLACK_DEFAULT: i32 = 91;
/// Bold Red Default.
pub const SCE_ESCSEQ_BOLD_RED_DEFAULT: i32 = 92;
/// Bold Green Default.
pub const SCE_ESCSEQ_BOLD_GREEN_DEFAULT: i32 = 93;
/// Bold Yellow Default.
pub const SCE_ESCSEQ_BOLD_YELLOW_DEFAULT: i32 = 94;
/// Bold Blue Default.
pub const SCE_ESCSEQ_BOLD_BLUE_DEFAULT: i32 = 95;
/// Bold Magenta Default.
pub const SCE_ESCSEQ_BOLD_MAGENTA_DEFAULT: i32 = 96;
/// Bold Cyan Default.
pub const SCE_ESCSEQ_BOLD_CYAN_DEFAULT: i32 = 97;
/// Bold White Default.
pub const SCE_ESCSEQ_BOLD_WHITE_DEFAULT: i32 = 98;
/// Bold Default Black.
pub const SCE_ESCSEQ_BOLD_DEFAULT_BLACK: i32 = 99;
/// Bold Black Black.
pub const SCE_ESCSEQ_BOLD_BLACK_BLACK: i32 = 100;
/// Bold Red Black.
pub const SCE_ESCSEQ_BOLD_RED_BLACK: i32 = 101;
/// Bold Green Black.
pub const SCE_ESCSEQ_BOLD_GREEN_BLACK: i32 = 102;
/// Bold Yellow Black.
pub const SCE_ESCSEQ_BOLD_YELLOW_BLACK: i32 = 103;
/// Bold Blue Black.
pub const SCE_ESCSEQ_BOLD_BLUE_BLACK: i32 = 104;
/// Bold Magenta Black.
pub const SCE_ESCSEQ_BOLD_MAGENTA_BLACK: i32 = 105;
/// Bold Cyan Black.
pub const SCE_ESCSEQ_BOLD_CYAN_BLACK: i32 = 106;
/// Bold White Black.
pub const SCE_ESCSEQ_BOLD_WHITE_BLACK: i32 = 107;
/// Bold Default Red.
pub const SCE_ESCSEQ_BOLD_DEFAULT_RED: i32 = 108;
/// Bold Black Red.
pub const SCE_ESCSEQ_BOLD_BLACK_RED: i32 = 109;
/// Bold Red Red.
pub const SCE_ESCSEQ_BOLD_RED_RED: i32 = 110;
/// Bold Green Red.
pub const SCE_ESCSEQ_BOLD_GREEN_RED: i32 = 111;
/// Bold Yellow Red.
pub const SCE_ESCSEQ_BOLD_YELLOW_RED: i32 = 112;
/// Bold Blue Red.
pub const SCE_ESCSEQ_BOLD_BLUE_RED: i32 = 113;
/// Bold Magenta Red.
pub const SCE_ESCSEQ_BOLD_MAGENTA_RED: i32 = 114;
/// Bold Cyan Red.
pub const SCE_ESCSEQ_BOLD_CYAN_RED: i32 = 115;
/// Bold White Red.
pub const SCE_ESCSEQ_BOLD_WHITE_RED: i32 = 116;
/// Bold Default Green.
pub const SCE_ESCSEQ_BOLD_DEFAULT_GREEN: i32 = 117;
/// Bold Black Green.
pub const SCE_ESCSEQ_BOLD_BLACK_GREEN: i32 = 118;
/// Bold Red Green.
pub const SCE_ESCSEQ_BOLD_RED_GREEN: i32 = 119;
/// Bold Green Green.
pub const SCE_ESCSEQ_BOLD_GREEN_GREEN: i32 = 120;
/// Bold Yellow Green.
pub const SCE_ESCSEQ_BOLD_YELLOW_GREEN: i32 = 121;
/// Bold Blue Green.
pub const SCE_ESCSEQ_BOLD_BLUE_GREEN: i32 = 122;
/// Bold Magenta Green.
pub const SCE_ESCSEQ_BOLD_MAGENTA_GREEN: i32 = 123;
/// Bold Cyan Green.
pub const SCE_ESCSEQ_BOLD_CYAN_GREEN: i32 = 124;
/// Bold White Green.
pub const SCE_ESCSEQ_BOLD_WHITE_GREEN: i32 = 125;
/// Bold Default Yellow.
pub const SCE_ESCSEQ_BOLD_DEFAULT_YELLOW: i32 = 126;
/// Bold Black Yellow.
pub const SCE_ESCSEQ_BOLD_BLACK_YELLOW: i32 = 127;
/// Bold Red Yellow.
pub const SCE_ESCSEQ_BOLD_RED_YELLOW: i32 = 128;
/// Bold Green Yellow.
pub const SCE_ESCSEQ_BOLD_GREEN_YELLOW: i32 = 129;
/// Bold Yellow Yellow.
pub const SCE_ESCSEQ_BOLD_YELLOW_YELLOW: i32 = 130;
/// Bold Blue Yellow.
pub const SCE_ESCSEQ_BOLD_BLUE_YELLOW: i32 = 131;
/// Bold Magenta Yellow.
pub const SCE_ESCSEQ_BOLD_MAGENTA_YELLOW: i32 = 132;
/// Bold Cyan Yellow.
pub const SCE_ESCSEQ_BOLD_CYAN_YELLOW: i32 = 133;
/// Bold White Yellow.
pub const SCE_ESCSEQ_BOLD_WHITE_YELLOW: i32 = 134;
/// Bold Default Blue.
pub const SCE_ESCSEQ_BOLD_DEFAULT_BLUE: i32 = 135;
/// Bold Black Blue.
pub const SCE_ESCSEQ_BOLD_BLACK_BLUE: i32 = 136;
/// Bold Red Blue.
pub const SCE_ESCSEQ_BOLD_RED_BLUE: i32 = 137;
/// Bold Green Blue.
pub const SCE_ESCSEQ_BOLD_GREEN_BLUE: i32 = 138;
/// Bold Yellow Blue.
pub const SCE_ESCSEQ_BOLD_YELLOW_BLUE: i32 = 139;
/// Bold Blue Blue.
pub const SCE_ESCSEQ_BOLD_BLUE_BLUE: i32 = 140;
/// Bold Magenta Blue.
pub const SCE_ESCSEQ_BOLD_MAGENTA_BLUE: i32 = 141;
/// Bold Cyan Blue.
pub const SCE_ESCSEQ_BOLD_CYAN_BLUE: i32 = 142;
/// Bold White Blue.
pub const SCE_ESCSEQ_BOLD_WHITE_BLUE: i32 = 143;
/// Bold Default Magenta.
pub const SCE_ESCSEQ_BOLD_DEFAULT_MAGENTA: i32 = 144;
/// Bold Black Magenta.
pub const SCE_ESCSEQ_BOLD_BLACK_MAGENTA: i32 = 145;
/// Bold Red Magenta.
pub const SCE_ESCSEQ_BOLD_RED_MAGENTA: i32 = 146;
/// Bold Green Magenta.
pub const SCE_ESCSEQ_BOLD_GREEN_MAGENTA: i32 = 147;
/// Bold Yellow Magenta.
pub const SCE_ESCSEQ_BOLD_YELLOW_MAGENTA: i32 = 148;
/// Bold Blue Magenta.
pub const SCE_ESCSEQ_BOLD_BLUE_MAGENTA: i32 = 149;
/// Bold Magenta Magenta.
pub const SCE_ESCSEQ_BOLD_MAGENTA_MAGENTA: i32 = 150;
/// Bold Cyan Magenta.
pub const SCE_ESCSEQ_BOLD_CYAN_MAGENTA: i32 = 151;
/// Bold White Magenta.
pub const SCE_ESCSEQ_BOLD_WHITE_MAGENTA: i32 = 152;
/// Bold Default Cyan.
pub const SCE_ESCSEQ_BOLD_DEFAULT_CYAN: i32 = 153;
/// Bold Black Cyan.
pub const SCE_ESCSEQ_BOLD_BLACK_CYAN: i32 = 154;
/// Bold Red Cyan.
pub const SCE_ESCSEQ_BOLD_RED_CYAN: i32 = 155;
/// Bold Green Cyan.
pub const SCE_ESCSEQ_BOLD_GREEN_CYAN: i32 = 156;
/// Bold Yellow Cyan.
pub const SCE_ESCSEQ_BOLD_YELLOW_CYAN: i32 = 157;
/// Bold Blue Cyan.
pub const SCE_ESCSEQ_BOLD_BLUE_CYAN: i32 = 158;
/// Bold Magenta Cyan.
pub const SCE_ESCSEQ_BOLD_MAGENTA_CYAN: i32 = 159;
/// Bold Cyan Cyan.
pub const SCE_ESCSEQ_BOLD_CYAN_CYAN: i32 = 160;
/// Bold White Cyan.
pub const SCE_ESCSEQ_BOLD_WHITE_CYAN: i32 = 161;
/// Bold Default White.
pub const SCE_ESCSEQ_BOLD_DEFAULT_WHITE: i32 = 162;
/// Bold Black White.
pub const SCE_ESCSEQ_BOLD_BLACK_WHITE: i32 = 163;
/// Bold Red White.
pub const SCE_ESCSEQ_BOLD_RED_WHITE: i32 = 164;
/// Bold Green White.
pub const SCE_ESCSEQ_BOLD_GREEN_WHITE: i32 = 165;
/// Bold Yellow White.
pub const SCE_ESCSEQ_BOLD_YELLOW_WHITE: i32 = 166;
/// Bold Blue White.
pub const SCE_ESCSEQ_BOLD_BLUE_WHITE: i32 = 167;
/// Bold Magenta White.
pub const SCE_ESCSEQ_BOLD_MAGENTA_WHITE: i32 = 168;
/// Bold Cyan White.
pub const SCE_ESCSEQ_BOLD_CYAN_WHITE: i32 = 169;
/// Bold White White.
pub const SCE_ESCSEQ_BOLD_WHITE_WHITE: i32 = 170;
/// Sequence Identifier.
pub const SCE_ESCSEQ_IDENTIFIER: i32 = 171;
/// Sequence Unknown.
pub const SCE_ESCSEQ_UNKNOWN: i32 = 172;

/// `SCLEX_MAGIK` — GE Smallworld MagikSF.
pub const SCLEX_MAGIK: i32 = 87;
/// Default.
pub const SCE_MAGIK_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MAGIK_COMMENT: i32 = 1;
/// String.
pub const SCE_MAGIK_STRING: i32 = 2;
/// Character.
pub const SCE_MAGIK_CHARACTER: i32 = 3;
/// Number.
pub const SCE_MAGIK_NUMBER: i32 = 4;
/// Identifier.
pub const SCE_MAGIK_IDENTIFIER: i32 = 5;
/// Operator.
pub const SCE_MAGIK_OPERATOR: i32 = 6;
/// Flow keyword.
pub const SCE_MAGIK_FLOW: i32 = 7;
/// Container keyword.
pub const SCE_MAGIK_CONTAINER: i32 = 8;
/// Bracket block.
pub const SCE_MAGIK_BRACKET_BLOCK: i32 = 9;
/// Brace block.
pub const SCE_MAGIK_BRACE_BLOCK: i32 = 10;
/// Square bracket block.
pub const SCE_MAGIK_SQBRACKET_BLOCK: i32 = 11;
/// Unknown keyword.
pub const SCE_MAGIK_UNKNOWN_KEYWORD: i32 = 12;
/// Keyword.
pub const SCE_MAGIK_KEYWORD: i32 = 13;
/// Pragma.
pub const SCE_MAGIK_PRAGMA: i32 = 14;
/// Symbol.
pub const SCE_MAGIK_SYMBOL: i32 = 15;
/// Hyper comment.
pub const SCE_MAGIK_HYPER_COMMENT: i32 = 16;

/// `SCLEX_TXT2TAGS` — Txt2tags.
pub const SCLEX_TXT2TAGS: i32 = 99;
/// Default.
pub const SCE_TXT2TAGS_DEFAULT: i32 = 0;
/// Line begin.
pub const SCE_TXT2TAGS_LINE_BEGIN: i32 = 1;
/// Strong emphasis (single).
pub const SCE_TXT2TAGS_STRONG1: i32 = 2;
/// Strong emphasis.
pub const SCE_TXT2TAGS_STRONG2: i32 = 3;
/// Emphasis (single).
pub const SCE_TXT2TAGS_EM1: i32 = 4;
/// Emphasis.
pub const SCE_TXT2TAGS_EM2: i32 = 5;
/// Header level 1.
pub const SCE_TXT2TAGS_HEADER1: i32 = 6;
/// Header level 2.
pub const SCE_TXT2TAGS_HEADER2: i32 = 7;
/// Header level 3.
pub const SCE_TXT2TAGS_HEADER3: i32 = 8;
/// Header level 4.
pub const SCE_TXT2TAGS_HEADER4: i32 = 9;
/// Header level 5.
pub const SCE_TXT2TAGS_HEADER5: i32 = 10;
/// Header level 6.
pub const SCE_TXT2TAGS_HEADER6: i32 = 11;
/// Pre-char.
pub const SCE_TXT2TAGS_PRECHAR: i32 = 12;
/// Unordered list item.
pub const SCE_TXT2TAGS_ULIST_ITEM: i32 = 13;
/// Ordered list item.
pub const SCE_TXT2TAGS_OLIST_ITEM: i32 = 14;
/// Block quote.
pub const SCE_TXT2TAGS_BLOCKQUOTE: i32 = 15;
/// Strikeout.
pub const SCE_TXT2TAGS_STRIKEOUT: i32 = 16;
/// Horizontal rule.
pub const SCE_TXT2TAGS_HRULE: i32 = 17;
/// Link.
pub const SCE_TXT2TAGS_LINK: i32 = 18;
/// Code (table).
pub const SCE_TXT2TAGS_CODE: i32 = 19;
/// Code (inline).
pub const SCE_TXT2TAGS_CODE2: i32 = 20;
/// Code block.
pub const SCE_TXT2TAGS_CODEBK: i32 = 21;
/// Comment.
pub const SCE_TXT2TAGS_COMMENT: i32 = 22;
/// Option.
pub const SCE_TXT2TAGS_OPTION: i32 = 23;
/// Preproc.
pub const SCE_TXT2TAGS_PREPROC: i32 = 24;
/// Postproc.
pub const SCE_TXT2TAGS_POSTPROC: i32 = 25;

/// `SCLEX_COFFEESCRIPT` — CoffeeScript.
pub const SCLEX_COFFEESCRIPT: i32 = 102;
/// Default.
pub const SCE_COFFEESCRIPT_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_COFFEESCRIPT_COMMENT: i32 = 1;
/// Line comment.
pub const SCE_COFFEESCRIPT_COMMENTLINE: i32 = 2;
/// Doc comment.
pub const SCE_COFFEESCRIPT_COMMENTDOC: i32 = 3;
/// Number.
pub const SCE_COFFEESCRIPT_NUMBER: i32 = 4;
/// Keyword.
pub const SCE_COFFEESCRIPT_WORD: i32 = 5;
/// String.
pub const SCE_COFFEESCRIPT_STRING: i32 = 6;
/// Character.
pub const SCE_COFFEESCRIPT_CHARACTER: i32 = 7;
/// UUID.
pub const SCE_COFFEESCRIPT_UUID: i32 = 8;
/// Preprocessor.
pub const SCE_COFFEESCRIPT_PREPROCESSOR: i32 = 9;
/// Operator.
pub const SCE_COFFEESCRIPT_OPERATOR: i32 = 10;
/// Identifier.
pub const SCE_COFFEESCRIPT_IDENTIFIER: i32 = 11;
/// String end-of-line error.
pub const SCE_COFFEESCRIPT_STRINGEOL: i32 = 12;
/// Verbatim string.
pub const SCE_COFFEESCRIPT_VERBATIM: i32 = 13;
/// Regular expression.
pub const SCE_COFFEESCRIPT_REGEX: i32 = 14;
/// Doc comment line.
pub const SCE_COFFEESCRIPT_COMMENTLINEDOC: i32 = 15;
/// Keyword 2.
pub const SCE_COFFEESCRIPT_WORD2: i32 = 16;
/// Doc comment keyword.
pub const SCE_COFFEESCRIPT_COMMENTDOCKEYWORD: i32 = 17;
/// Doc comment keyword error.
pub const SCE_COFFEESCRIPT_COMMENTDOCKEYWORDERROR: i32 = 18;
/// Global class.
pub const SCE_COFFEESCRIPT_GLOBALCLASS: i32 = 19;
/// Raw string.
pub const SCE_COFFEESCRIPT_STRINGRAW: i32 = 20;
/// Triple-quoted verbatim string.
pub const SCE_COFFEESCRIPT_TRIPLEVERBATIM: i32 = 21;
/// Block comment.
pub const SCE_COFFEESCRIPT_COMMENTBLOCK: i32 = 22;
/// Verbose regular expression.
pub const SCE_COFFEESCRIPT_VERBOSE_REGEX: i32 = 23;
/// Verbose regular expression comment.
pub const SCE_COFFEESCRIPT_VERBOSE_REGEX_COMMENT: i32 = 24;
/// Instance property.
pub const SCE_COFFEESCRIPT_INSTANCEPROPERTY: i32 = 25;

/// `SCLEX_KVIRC` — KVIrc script.
pub const SCLEX_KVIRC: i32 = 110;
/// Default.
pub const SCE_KVIRC_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_KVIRC_COMMENT: i32 = 1;
/// Comment block.
pub const SCE_KVIRC_COMMENTBLOCK: i32 = 2;
/// String.
pub const SCE_KVIRC_STRING: i32 = 3;
/// Word.
pub const SCE_KVIRC_WORD: i32 = 4;
/// Keyword.
pub const SCE_KVIRC_KEYWORD: i32 = 5;
/// Function keyword.
pub const SCE_KVIRC_FUNCTION_KEYWORD: i32 = 6;
/// Function.
pub const SCE_KVIRC_FUNCTION: i32 = 7;
/// Variable.
pub const SCE_KVIRC_VARIABLE: i32 = 8;
/// Number.
pub const SCE_KVIRC_NUMBER: i32 = 9;
/// Operator.
pub const SCE_KVIRC_OPERATOR: i32 = 10;
/// String function.
pub const SCE_KVIRC_STRING_FUNCTION: i32 = 11;
/// String variable.
pub const SCE_KVIRC_STRING_VARIABLE: i32 = 12;

/// `SCLEX_ZIG` — Zig.
pub const SCLEX_ZIG: i32 = 139;
/// White space.
pub const SCE_ZIG_DEFAULT: i32 = 0;
/// Comment: //.
pub const SCE_ZIG_COMMENTLINE: i32 = 1;
/// Comment: ///.
pub const SCE_ZIG_COMMENTLINEDOC: i32 = 2;
/// Comment: //!.
pub const SCE_ZIG_COMMENTLINETOP: i32 = 3;
/// Number.
pub const SCE_ZIG_NUMBER: i32 = 4;
/// Operator.
pub const SCE_ZIG_OPERATOR: i32 = 5;
/// Single quoted string.
pub const SCE_ZIG_CHARACTER: i32 = 6;
/// Double quoted string.
pub const SCE_ZIG_STRING: i32 = 7;
/// Multiline string introduced by two backslashes.
pub const SCE_ZIG_MULTISTRING: i32 = 8;
/// Escape sequence.
pub const SCE_ZIG_ESCAPECHAR: i32 = 9;
/// Identifier.
pub const SCE_ZIG_IDENTIFIER: i32 = 10;
/// Function definition.
pub const SCE_ZIG_FUNCTION: i32 = 11;
/// Builtin function.
pub const SCE_ZIG_BUILTIN_FUNCTION: i32 = 12;
/// Primary keywords.
pub const SCE_ZIG_KW_PRIMARY: i32 = 13;
/// Secondary keywords.
pub const SCE_ZIG_KW_SECONDARY: i32 = 14;
/// Tertiary keywords.
pub const SCE_ZIG_KW_TERTIARY: i32 = 15;
/// Global types.
pub const SCE_ZIG_KW_TYPE: i32 = 16;
/// Identifier using @"" syntax.
pub const SCE_ZIG_IDENTIFIER_STRING: i32 = 17;
/// End of line where string is not closed.
pub const SCE_ZIG_STRINGEOL: i32 = 18;

/// `SCLEX_TCMD` — Take Command / TCC batch scripts.
pub const SCLEX_TCMD: i32 = 103;
/// White space.
pub const SCE_TCMD_DEFAULT: i32 = 0;
/// Comment: :: or REM.
pub const SCE_TCMD_COMMENT: i32 = 1;
/// Internal command.
pub const SCE_TCMD_WORD: i32 = 2;
/// Label line.
pub const SCE_TCMD_LABEL: i32 = 3;
/// Hide command (@).
pub const SCE_TCMD_HIDE: i32 = 4;
/// External command / program (unused).
pub const SCE_TCMD_COMMAND: i32 = 5;
/// Argument, modifier or local variable.
pub const SCE_TCMD_IDENTIFIER: i32 = 6;
/// Operator.
pub const SCE_TCMD_OPERATOR: i32 = 7;
/// Environment variable.
pub const SCE_TCMD_ENVIRONMENT: i32 = 8;
/// Delayed expansion variable.
pub const SCE_TCMD_EXPANSION: i32 = 9;
/// Label in text.
pub const SCE_TCMD_CLABEL: i32 = 10;

/// `SCLEX_HOLLYWOOD` — Hollywood.
pub const SCLEX_HOLLYWOOD: i32 = 130;
/// White space.
pub const SCE_HOLLYWOOD_DEFAULT: i32 = 0;
/// Comment: ;.
pub const SCE_HOLLYWOOD_COMMENT: i32 = 1;
/// Comment block (`/* ... */`).
pub const SCE_HOLLYWOOD_COMMENTBLOCK: i32 = 2;
/// Number.
pub const SCE_HOLLYWOOD_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_HOLLYWOOD_KEYWORD: i32 = 4;
/// Standard API function.
pub const SCE_HOLLYWOOD_STDAPI: i32 = 5;
/// Plugin API function.
pub const SCE_HOLLYWOOD_PLUGINAPI: i32 = 6;
/// Plugin method.
pub const SCE_HOLLYWOOD_PLUGINMETHOD: i32 = 7;
/// Double quoted string.
pub const SCE_HOLLYWOOD_STRING: i32 = 8;
/// String block ([[...]]).
pub const SCE_HOLLYWOOD_STRINGBLOCK: i32 = 9;
/// Preprocessor (@).
pub const SCE_HOLLYWOOD_PREPROCESSOR: i32 = 10;
/// Operator.
pub const SCE_HOLLYWOOD_OPERATOR: i32 = 11;
/// Identifier.
pub const SCE_HOLLYWOOD_IDENTIFIER: i32 = 12;
/// Constant (#).
pub const SCE_HOLLYWOOD_CONSTANT: i32 = 13;
/// Hexadecimal number ($ or 0x).
pub const SCE_HOLLYWOOD_HEXNUMBER: i32 = 14;

/// `SCLEX_RAKU` — Raku.
pub const SCLEX_RAKU: i32 = 131;
/// White space.
pub const SCE_RAKU_DEFAULT: i32 = 0;
/// Error.
pub const SCE_RAKU_ERROR: i32 = 1;
/// Line comment.
pub const SCE_RAKU_COMMENTLINE: i32 = 2;
/// Embedded comment (`#`(` … `)`).
pub const SCE_RAKU_COMMENTEMBED: i32 = 3;
/// POD block.
pub const SCE_RAKU_POD: i32 = 4;
/// Character.
pub const SCE_RAKU_CHARACTER: i32 = 5;
/// Heredoc (q).
pub const SCE_RAKU_HEREDOC_Q: i32 = 6;
/// Heredoc (qq).
pub const SCE_RAKU_HEREDOC_QQ: i32 = 7;
/// String.
pub const SCE_RAKU_STRING: i32 = 8;
/// String (q).
pub const SCE_RAKU_STRING_Q: i32 = 9;
/// String (qq).
pub const SCE_RAKU_STRING_QQ: i32 = 10;
/// String (Q lang).
pub const SCE_RAKU_STRING_Q_LANG: i32 = 11;
/// String variable.
pub const SCE_RAKU_STRING_VAR: i32 = 12;
/// Regex.
pub const SCE_RAKU_REGEX: i32 = 13;
/// Regex variable.
pub const SCE_RAKU_REGEX_VAR: i32 = 14;
/// Adverb.
pub const SCE_RAKU_ADVERB: i32 = 15;
/// Number.
pub const SCE_RAKU_NUMBER: i32 = 16;
/// Preprocessor.
pub const SCE_RAKU_PREPROCESSOR: i32 = 17;
/// Operator.
pub const SCE_RAKU_OPERATOR: i32 = 18;
/// Keyword.
pub const SCE_RAKU_WORD: i32 = 19;
/// Function.
pub const SCE_RAKU_FUNCTION: i32 = 20;
/// Identifier.
pub const SCE_RAKU_IDENTIFIER: i32 = 21;
/// Type definition.
pub const SCE_RAKU_TYPEDEF: i32 = 22;
/// Mu variable (scalar `$`).
pub const SCE_RAKU_MU: i32 = 23;
/// Positional variable (array `@`).
pub const SCE_RAKU_POSITIONAL: i32 = 24;
/// Associative variable (hash `%`).
pub const SCE_RAKU_ASSOCIATIVE: i32 = 25;
/// Callable variable (`&`).
pub const SCE_RAKU_CALLABLE: i32 = 26;
/// Grammar name.
pub const SCE_RAKU_GRAMMAR: i32 = 27;
/// Class name.
pub const SCE_RAKU_CLASS: i32 = 28;

/// `SCLEX_ECL` — ECL.
pub const SCLEX_ECL: i32 = 105;
/// White space.
pub const SCE_ECL_DEFAULT: i32 = 0;
/// Comment: /* */.
pub const SCE_ECL_COMMENT: i32 = 1;
/// Comment: //.
pub const SCE_ECL_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_ECL_NUMBER: i32 = 3;
/// Double quoted string.
pub const SCE_ECL_STRING: i32 = 4;
/// Keyword list 0.
pub const SCE_ECL_WORD0: i32 = 5;
/// Operator.
pub const SCE_ECL_OPERATOR: i32 = 6;
/// Single quoted character.
pub const SCE_ECL_CHARACTER: i32 = 7;
/// UUID (after uuid keyword).
pub const SCE_ECL_UUID: i32 = 8;
/// Preprocessor (#).
pub const SCE_ECL_PREPROCESSOR: i32 = 9;
/// Unknown style (unused).
pub const SCE_ECL_UNKNOWN: i32 = 10;
/// Identifier.
pub const SCE_ECL_IDENTIFIER: i32 = 11;
/// End of line where string is not closed.
pub const SCE_ECL_STRINGEOL: i32 = 12;
/// Verbatim string (@"").
pub const SCE_ECL_VERBATIM: i32 = 13;
/// Regular expression.
pub const SCE_ECL_REGEX: i32 = 14;
/// Comment: ///.
pub const SCE_ECL_COMMENTLINEDOC: i32 = 15;
/// Keyword list 1.
pub const SCE_ECL_WORD1: i32 = 16;
/// Comment keyword (@keyword in doc comment).
pub const SCE_ECL_COMMENTDOCKEYWORD: i32 = 17;
/// Comment keyword in wrong place.
pub const SCE_ECL_COMMENTDOCKEYWORDERROR: i32 = 18;
/// Keyword list 2.
pub const SCE_ECL_WORD2: i32 = 19;
/// Keyword list 3 (value types).
pub const SCE_ECL_WORD3: i32 = 20;
/// Keyword list 4.
pub const SCE_ECL_WORD4: i32 = 21;
/// Keyword list 5.
pub const SCE_ECL_WORD5: i32 = 22;
/// Doc comment: /**.
pub const SCE_ECL_COMMENTDOC: i32 = 23;
/// Line added to change set.
pub const SCE_ECL_ADDED: i32 = 24;
/// Line deleted from change set.
pub const SCE_ECL_DELETED: i32 = 25;
/// Line changed in change set.
pub const SCE_ECL_CHANGED: i32 = 26;
/// Line moved in change set.
pub const SCE_ECL_MOVED: i32 = 27;

/// `SCLEX_OPAL` — OPAL.
pub const SCLEX_OPAL: i32 = 77;
/// White space.
pub const SCE_OPAL_SPACE: i32 = 0;
/// Comment block: /* */.
pub const SCE_OPAL_COMMENT_BLOCK: i32 = 1;
/// Comment line: --.
pub const SCE_OPAL_COMMENT_LINE: i32 = 2;
/// Integer.
pub const SCE_OPAL_INTEGER: i32 = 3;
/// Keyword.
pub const SCE_OPAL_KEYWORD: i32 = 4;
/// Sort.
pub const SCE_OPAL_SORT: i32 = 5;
/// String.
pub const SCE_OPAL_STRING: i32 = 6;
/// Parenthesis.
pub const SCE_OPAL_PAR: i32 = 7;
/// Boolean constant (true/false).
pub const SCE_OPAL_BOOL_CONST: i32 = 8;
/// Default style (value 32).
pub const SCE_OPAL_DEFAULT: i32 = 32;

/// `SCLEX_NIX` — Nix.
pub const SCLEX_NIX: i32 = 140;
/// White space.
pub const SCE_NIX_DEFAULT: i32 = 0;
/// Comment: #.
pub const SCE_NIX_COMMENTLINE: i32 = 1;
/// Comment: /* */.
pub const SCE_NIX_COMMENTBLOCK: i32 = 2;
/// Double quoted string.
pub const SCE_NIX_STRING: i32 = 3;
/// Single quoted multiline string.
pub const SCE_NIX_STRING_MULTILINE: i32 = 4;
/// Escape sequence.
pub const SCE_NIX_ESCAPECHAR: i32 = 5;
/// Identifier.
pub const SCE_NIX_IDENTIFIER: i32 = 6;
/// Operator.
pub const SCE_NIX_OPERATOR: i32 = 7;
/// Braces following $ inside string.
pub const SCE_NIX_OPERATOR_STRING: i32 = 8;
/// Number.
pub const SCE_NIX_NUMBER: i32 = 9;
/// Keys preceding '='.
pub const SCE_NIX_KEY: i32 = 10;
/// Path literal.
pub const SCE_NIX_PATH: i32 = 11;
/// Primary keywords.
pub const SCE_NIX_KEYWORD1: i32 = 12;
/// Keywords 2.
pub const SCE_NIX_KEYWORD2: i32 = 13;
/// Keywords 3.
pub const SCE_NIX_KEYWORD3: i32 = 14;
/// Keywords 4.
pub const SCE_NIX_KEYWORD4: i32 = 15;
/// End of line where string is not closed.
pub const SCE_NIX_STRINGEOL: i32 = 16;

/// `SCLEX_ABAQUS` — ABAQUS.
pub const SCLEX_ABAQUS: i32 = 84;
/// White space.
pub const SCE_ABAQUS_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_ABAQUS_COMMENT: i32 = 1;
/// Comment block.
pub const SCE_ABAQUS_COMMENTBLOCK: i32 = 2;
/// Number.
pub const SCE_ABAQUS_NUMBER: i32 = 3;
/// String with apostrophe or double quotes.
pub const SCE_ABAQUS_STRING: i32 = 4;
/// Operators.
pub const SCE_ABAQUS_OPERATOR: i32 = 5;
/// Keyword.
pub const SCE_ABAQUS_WORD: i32 = 6;
/// Processor.
pub const SCE_ABAQUS_PROCESSOR: i32 = 7;
/// Command.
pub const SCE_ABAQUS_COMMAND: i32 = 8;
/// Slashcommand.
pub const SCE_ABAQUS_SLASHCOMMAND: i32 = 9;
/// Star command.
pub const SCE_ABAQUS_STARCOMMAND: i32 = 10;
/// Argument.
pub const SCE_ABAQUS_ARGUMENT: i32 = 11;
/// Function.
pub const SCE_ABAQUS_FUNCTION: i32 = 12;

/// `SCLEX_ERRORLIST` — Error list.
pub const SCLEX_ERRORLIST: i32 = 10;
/// Default.
pub const SCE_ERR_DEFAULT: i32 = 0;
/// Python error.
pub const SCE_ERR_PYTHON: i32 = 1;
/// GCC error.
pub const SCE_ERR_GCC: i32 = 2;
/// Microsoft error.
pub const SCE_ERR_MS: i32 = 3;
/// Command or return status.
pub const SCE_ERR_CMD: i32 = 4;
/// Borland error and warning messages.
pub const SCE_ERR_BORLAND: i32 = 5;
/// Perl error and warning messages.
pub const SCE_ERR_PERL: i32 = 6;
/// .NET traceback.
pub const SCE_ERR_NET: i32 = 7;
/// Lua error and warning messages.
pub const SCE_ERR_LUA: i32 = 8;
/// ctags.
pub const SCE_ERR_CTAG: i32 = 9;
/// Diff changed.
pub const SCE_ERR_DIFF_CHANGED: i32 = 10;
/// Diff addition.
pub const SCE_ERR_DIFF_ADDITION: i32 = 11;
/// Diff deletion.
pub const SCE_ERR_DIFF_DELETION: i32 = 12;
/// Diff message.
pub const SCE_ERR_DIFF_MESSAGE: i32 = 13;
/// PHP error.
pub const SCE_ERR_PHP: i32 = 14;
/// Essential Lahey Fortran 90 error.
pub const SCE_ERR_ELF: i32 = 15;
/// Intel Fortran Compiler error.
pub const SCE_ERR_IFC: i32 = 16;
/// Intel Fortran Compiler v8.0 error/warning.
pub const SCE_ERR_IFORT: i32 = 17;
/// Absoft Pro Fortran 90/95 v8.2 error or warning.
pub const SCE_ERR_ABSF: i32 = 18;
/// HTML Tidy.
pub const SCE_ERR_TIDY: i32 = 19;
/// Java runtime stack trace.
pub const SCE_ERR_JAVA_STACK: i32 = 20;
/// Text matched with find in files and message part of GCC errors.
pub const SCE_ERR_VALUE: i32 = 21;
/// GCC showing include path to following error.
pub const SCE_ERR_GCC_INCLUDED_FROM: i32 = 22;
/// Escape sequence.
pub const SCE_ERR_ESCSEQ: i32 = 23;
/// Unknown escape sequence.
pub const SCE_ERR_ESCSEQ_UNKNOWN: i32 = 24;
/// GCC showing excerpt of code with pointer.
pub const SCE_ERR_GCC_EXCERPT: i32 = 25;
/// Bash diagnostic.
pub const SCE_ERR_BASH: i32 = 26;
/// GCC-style escape sequence styling: black.
pub const SCE_ERR_ES_BLACK: i32 = 40;
/// Red.
pub const SCE_ERR_ES_RED: i32 = 41;
/// Green.
pub const SCE_ERR_ES_GREEN: i32 = 42;
/// Brown.
pub const SCE_ERR_ES_BROWN: i32 = 43;
/// Blue.
pub const SCE_ERR_ES_BLUE: i32 = 44;
/// Magenta.
pub const SCE_ERR_ES_MAGENTA: i32 = 45;
/// Cyan.
pub const SCE_ERR_ES_CYAN: i32 = 46;
/// Gray.
pub const SCE_ERR_ES_GRAY: i32 = 47;
/// Dark gray.
pub const SCE_ERR_ES_DARK_GRAY: i32 = 48;
/// Bright red.
pub const SCE_ERR_ES_BRIGHT_RED: i32 = 49;
/// Bright green.
pub const SCE_ERR_ES_BRIGHT_GREEN: i32 = 50;
/// Yellow.
pub const SCE_ERR_ES_YELLOW: i32 = 51;
/// Bright blue.
pub const SCE_ERR_ES_BRIGHT_BLUE: i32 = 52;
/// Bright magenta.
pub const SCE_ERR_ES_BRIGHT_MAGENTA: i32 = 53;
/// Bright cyan.
pub const SCE_ERR_ES_BRIGHT_CYAN: i32 = 54;
/// White.
pub const SCE_ERR_ES_WHITE: i32 = 55;

/// `SCLEX_LATEX` — LaTeX.
pub const SCLEX_LATEX: i32 = 14;
/// White space.
pub const SCE_L_DEFAULT: i32 = 0;
/// Command.
pub const SCE_L_COMMAND: i32 = 1;
/// Tag.
pub const SCE_L_TAG: i32 = 2;
/// Math.
pub const SCE_L_MATH: i32 = 3;
/// Comment.
pub const SCE_L_COMMENT: i32 = 4;
/// Closing tag.
pub const SCE_L_TAG2: i32 = 5;
/// Math block.
pub const SCE_L_MATH2: i32 = 6;
/// Comment block.
pub const SCE_L_COMMENT2: i32 = 7;
/// Verbatim block.
pub const SCE_L_VERBATIM: i32 = 8;
/// Short command.
pub const SCE_L_SHORTCMD: i32 = 9;
/// Special.
pub const SCE_L_SPECIAL: i32 = 10;
/// Command optional argument.
pub const SCE_L_CMDOPT: i32 = 11;
/// Error.
pub const SCE_L_ERROR: i32 = 12;

/// `SCLEX_MYSQL` — MySQL.
pub const SCLEX_MYSQL: i32 = 89;
/// White space.
pub const SCE_MYSQL_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MYSQL_COMMENT: i32 = 1;
/// Line Comment.
pub const SCE_MYSQL_COMMENTLINE: i32 = 2;
/// User variable @name.
pub const SCE_MYSQL_VARIABLE: i32 = 3;
/// System variable @@name.
pub const SCE_MYSQL_SYSTEMVARIABLE: i32 = 4;
/// Known system variable.
pub const SCE_MYSQL_KNOWNSYSTEMVARIABLE: i32 = 5;
/// Number.
pub const SCE_MYSQL_NUMBER: i32 = 6;
/// Major keywords.
pub const SCE_MYSQL_MAJORKEYWORD: i32 = 7;
/// Minor keywords.
pub const SCE_MYSQL_KEYWORD: i32 = 8;
/// Database objects.
pub const SCE_MYSQL_DATABASEOBJECT: i32 = 9;
/// Procedure keywords.
pub const SCE_MYSQL_PROCEDUREKEYWORD: i32 = 10;
/// String.
pub const SCE_MYSQL_STRING: i32 = 11;
/// Single quoted string.
pub const SCE_MYSQL_SQSTRING: i32 = 12;
/// Double quoted string.
pub const SCE_MYSQL_DQSTRING: i32 = 13;
/// Operators.
pub const SCE_MYSQL_OPERATOR: i32 = 14;
/// Functions.
pub const SCE_MYSQL_FUNCTION: i32 = 15;
/// Identifier.
pub const SCE_MYSQL_IDENTIFIER: i32 = 16;
/// Quoted identifier.
pub const SCE_MYSQL_QUOTEDIDENTIFIER: i32 = 17;
/// User keywords 1.
pub const SCE_MYSQL_USER1: i32 = 18;
/// User keywords 2.
pub const SCE_MYSQL_USER2: i32 = 19;
/// User keywords 3.
pub const SCE_MYSQL_USER3: i32 = 20;
/// Hidden command.
pub const SCE_MYSQL_HIDDENCOMMAND: i32 = 21;
/// Placeholder.
pub const SCE_MYSQL_PLACEHOLDER: i32 = 22;

/// `SCLEX_OSCRIPT` — OScript.
pub const SCLEX_OSCRIPT: i32 = 106;
/// White space.
pub const SCE_OSCRIPT_DEFAULT: i32 = 0;
/// Line comment.
pub const SCE_OSCRIPT_LINE_COMMENT: i32 = 1;
/// Block comment.
pub const SCE_OSCRIPT_BLOCK_COMMENT: i32 = 2;
/// Doc comment.
pub const SCE_OSCRIPT_DOC_COMMENT: i32 = 3;
/// Preprocessor.
pub const SCE_OSCRIPT_PREPROCESSOR: i32 = 4;
/// Number.
pub const SCE_OSCRIPT_NUMBER: i32 = 5;
/// Single-quoted string.
pub const SCE_OSCRIPT_SINGLEQUOTE_STRING: i32 = 6;
/// Double-quoted string.
pub const SCE_OSCRIPT_DOUBLEQUOTE_STRING: i32 = 7;
/// Literal constant.
pub const SCE_OSCRIPT_CONSTANT: i32 = 8;
/// Identifier.
pub const SCE_OSCRIPT_IDENTIFIER: i32 = 9;
/// Global.
pub const SCE_OSCRIPT_GLOBAL: i32 = 10;
/// Keyword.
pub const SCE_OSCRIPT_KEYWORD: i32 = 11;
/// Operator.
pub const SCE_OSCRIPT_OPERATOR: i32 = 12;
/// Label.
pub const SCE_OSCRIPT_LABEL: i32 = 13;
/// Value type.
pub const SCE_OSCRIPT_TYPE: i32 = 14;
/// Function.
pub const SCE_OSCRIPT_FUNCTION: i32 = 15;
/// Object.
pub const SCE_OSCRIPT_OBJECT: i32 = 16;
/// Property.
pub const SCE_OSCRIPT_PROPERTY: i32 = 17;
/// Method.
pub const SCE_OSCRIPT_METHOD: i32 = 18;

/// `SCLEX_DATAFLEX` — DataFlex.
pub const SCLEX_DATAFLEX: i32 = 129;
/// White space.
pub const SCE_DF_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_DF_IDENTIFIER: i32 = 1;
/// Metatags { ... }.
pub const SCE_DF_METATAG: i32 = 2;
/// Image.
pub const SCE_DF_IMAGE: i32 = 3;
/// Comments.
pub const SCE_DF_COMMENTLINE: i32 = 4;
/// Preprocessor.
pub const SCE_DF_PREPROCESSOR: i32 = 5;
/// Preprocessor 2.
pub const SCE_DF_PREPROCESSOR2: i32 = 6;
/// Numbers.
pub const SCE_DF_NUMBER: i32 = 7;
/// Hex numbers.
pub const SCE_DF_HEXNUMBER: i32 = 8;
/// Keyword.
pub const SCE_DF_WORD: i32 = 9;
/// String.
pub const SCE_DF_STRING: i32 = 10;
/// End of line where string is not closed.
pub const SCE_DF_STRINGEOL: i32 = 11;
/// Scope keyword.
pub const SCE_DF_SCOPEWORD: i32 = 12;
/// Operators.
pub const SCE_DF_OPERATOR: i32 = 13;
/// iCode.
pub const SCE_DF_ICODE: i32 = 14;

/// `SCLEX_PROGRESS` — Progress 4GL (language name `abl`).
pub const SCLEX_PROGRESS: i32 = 83;
/// White space.
pub const SCE_ABL_DEFAULT: i32 = 0;
/// Number.
pub const SCE_ABL_NUMBER: i32 = 1;
/// Keyword.
pub const SCE_ABL_WORD: i32 = 2;
/// String.
pub const SCE_ABL_STRING: i32 = 3;
/// Character.
pub const SCE_ABL_CHARACTER: i32 = 4;
/// Preprocessor.
pub const SCE_ABL_PREPROCESSOR: i32 = 5;
/// Operator.
pub const SCE_ABL_OPERATOR: i32 = 6;
/// Identifier.
pub const SCE_ABL_IDENTIFIER: i32 = 7;
/// Block begin.
pub const SCE_ABL_BLOCK: i32 = 8;
/// Block end.
pub const SCE_ABL_END: i32 = 9;
/// Comment.
pub const SCE_ABL_COMMENT: i32 = 10;
/// Task marker.
pub const SCE_ABL_TASKMARKER: i32 = 11;
/// Line comment.
pub const SCE_ABL_LINECOMMENT: i32 = 12;
/// Annotation.
pub const SCE_ABL_ANNOTATION: i32 = 13;
/// Typed annotation.
pub const SCE_ABL_TYPEDANNOTATION: i32 = 14;

/// `SCLEX_POWERPRO` — PowerPro.
pub const SCLEX_POWERPRO: i32 = 95;
/// White space.
pub const SCE_POWERPRO_DEFAULT: i32 = 0;
/// Comment block.
pub const SCE_POWERPRO_COMMENTBLOCK: i32 = 1;
/// Comment line.
pub const SCE_POWERPRO_COMMENTLINE: i32 = 2;
/// Number.
pub const SCE_POWERPRO_NUMBER: i32 = 3;
/// Keyword list 1.
pub const SCE_POWERPRO_WORD: i32 = 4;
/// Keyword list 2.
pub const SCE_POWERPRO_WORD2: i32 = 5;
/// Keyword list 3.
pub const SCE_POWERPRO_WORD3: i32 = 6;
/// Keyword list 4.
pub const SCE_POWERPRO_WORD4: i32 = 7;
/// Double quoted string.
pub const SCE_POWERPRO_DOUBLEQUOTEDSTRING: i32 = 8;
/// Single quoted string.
pub const SCE_POWERPRO_SINGLEQUOTEDSTRING: i32 = 9;
/// Line continuation.
pub const SCE_POWERPRO_LINECONTINUE: i32 = 10;
/// Operator.
pub const SCE_POWERPRO_OPERATOR: i32 = 11;
/// Identifier.
pub const SCE_POWERPRO_IDENTIFIER: i32 = 12;
/// End of line where string is not closed.
pub const SCE_POWERPRO_STRINGEOL: i32 = 13;
/// Verbatim string.
pub const SCE_POWERPRO_VERBATIM: i32 = 14;
/// Alternate quote string.
pub const SCE_POWERPRO_ALTQUOTE: i32 = 15;
/// Function.
pub const SCE_POWERPRO_FUNCTION: i32 = 16;

/// `SCLEX_CLW` — Clarion (case sensitive).
pub const SCLEX_CLW: i32 = 45;
/// `SCLEX_CLWNOCASE` — Clarion (case insensitive).
pub const SCLEX_CLWNOCASE: i32 = 46;
/// White space.
pub const SCE_CLW_DEFAULT: i32 = 0;
/// Label.
pub const SCE_CLW_LABEL: i32 = 1;
/// Comment.
pub const SCE_CLW_COMMENT: i32 = 2;
/// String.
pub const SCE_CLW_STRING: i32 = 3;
/// User identifier.
pub const SCE_CLW_USER_IDENTIFIER: i32 = 4;
/// Integer constant.
pub const SCE_CLW_INTEGER_CONSTANT: i32 = 5;
/// Real constant.
pub const SCE_CLW_REAL_CONSTANT: i32 = 6;
/// Picture string.
pub const SCE_CLW_PICTURE_STRING: i32 = 7;
/// Keyword.
pub const SCE_CLW_KEYWORD: i32 = 8;
/// Compiler directive.
pub const SCE_CLW_COMPILER_DIRECTIVE: i32 = 9;
/// Runtime expressions.
pub const SCE_CLW_RUNTIME_EXPRESSIONS: i32 = 10;
/// Built-in procedures and functions.
pub const SCE_CLW_BUILTIN_PROCEDURES_FUNCTION: i32 = 11;
/// Structure and data types.
pub const SCE_CLW_STRUCTURE_DATA_TYPE: i32 = 12;
/// Attribute.
pub const SCE_CLW_ATTRIBUTE: i32 = 13;
/// Standard equate.
pub const SCE_CLW_STANDARD_EQUATE: i32 = 14;
/// Error.
pub const SCE_CLW_ERROR: i32 = 15;
/// Deprecated keyword.
pub const SCE_CLW_DEPRECATED: i32 = 16;

/// `SCLEX_VISUALPROLOG` — Visual Prolog.
pub const SCLEX_VISUALPROLOG: i32 = 107;
/// White space.
pub const SCE_VISUALPROLOG_DEFAULT: i32 = 0;
/// Major keyword.
pub const SCE_VISUALPROLOG_KEY_MAJOR: i32 = 1;
/// Minor keyword.
pub const SCE_VISUALPROLOG_KEY_MINOR: i32 = 2;
/// Directive keyword.
pub const SCE_VISUALPROLOG_KEY_DIRECTIVE: i32 = 3;
/// Multiline comment `/* */`.
pub const SCE_VISUALPROLOG_COMMENT_BLOCK: i32 = 4;
/// Line comment `% ...`.
pub const SCE_VISUALPROLOG_COMMENT_LINE: i32 = 5;
/// Doc keyword in comment `% @short ...`.
pub const SCE_VISUALPROLOG_COMMENT_KEY: i32 = 6;
/// A non-recognized doc keyword `% @qqq ...`.
pub const SCE_VISUALPROLOG_COMMENT_KEY_ERROR: i32 = 7;
/// Identifier.
pub const SCE_VISUALPROLOG_IDENTIFIER: i32 = 8;
/// Variable.
pub const SCE_VISUALPROLOG_VARIABLE: i32 = 9;
/// Anonymous variable `_XXX`.
pub const SCE_VISUALPROLOG_ANONYMOUS: i32 = 10;
/// Number.
pub const SCE_VISUALPROLOG_NUMBER: i32 = 11;
/// Operator.
pub const SCE_VISUALPROLOG_OPERATOR: i32 = 12;
/// Unused.
pub const SCE_VISUALPROLOG_UNUSED1: i32 = 13;
/// Unused.
pub const SCE_VISUALPROLOG_UNUSED2: i32 = 14;
/// Unused.
pub const SCE_VISUALPROLOG_UNUSED3: i32 = 15;
/// Quotes surrounding string literals.
pub const SCE_VISUALPROLOG_STRING_QUOTE: i32 = 16;
/// Escape sequence in string literal.
pub const SCE_VISUALPROLOG_STRING_ESCAPE: i32 = 17;
/// Error in escape sequence in string literal.
pub const SCE_VISUALPROLOG_STRING_ESCAPE_ERROR: i32 = 18;
/// Unused.
pub const SCE_VISUALPROLOG_UNUSED4: i32 = 19;
/// String literal.
pub const SCE_VISUALPROLOG_STRING: i32 = 20;
/// Unused.
pub const SCE_VISUALPROLOG_UNUSED5: i32 = 21;
/// Verbatim/multiline string literal EOL.
pub const SCE_VISUALPROLOG_STRING_EOL: i32 = 22;
/// Embedded syntax `[| ... |]`.
pub const SCE_VISUALPROLOG_EMBEDDED: i32 = 23;
/// Syntax place holder `{| ... |}:ident` in embedded syntax.
pub const SCE_VISUALPROLOG_PLACEHOLDER: i32 = 24;

/// `SCLEX_DART` — Dart.
pub const SCLEX_DART: i32 = 138;
/// White space.
pub const SCE_DART_DEFAULT: i32 = 0;
/// Comment `//`.
pub const SCE_DART_COMMENTLINE: i32 = 1;
/// Comment `///`.
pub const SCE_DART_COMMENTLINEDOC: i32 = 2;
/// Comment `/* */`.
pub const SCE_DART_COMMENTBLOCK: i32 = 3;
/// Comment `/** */`.
pub const SCE_DART_COMMENTBLOCKDOC: i32 = 4;
/// Single quoted string.
pub const SCE_DART_STRING_SQ: i32 = 5;
/// Double quoted string.
pub const SCE_DART_STRING_DQ: i32 = 6;
/// Single quoted multiline string.
pub const SCE_DART_TRIPLE_STRING_SQ: i32 = 7;
/// Double quoted multiline string.
pub const SCE_DART_TRIPLE_STRING_DQ: i32 = 8;
/// Single quoted raw string.
pub const SCE_DART_RAWSTRING_SQ: i32 = 9;
/// Double quoted raw string.
pub const SCE_DART_RAWSTRING_DQ: i32 = 10;
/// Single quoted multiline raw string.
pub const SCE_DART_TRIPLE_RAWSTRING_SQ: i32 = 11;
/// Double quoted multiline raw string.
pub const SCE_DART_TRIPLE_RAWSTRING_DQ: i32 = 12;
/// Escape sequence.
pub const SCE_DART_ESCAPECHAR: i32 = 13;
/// Identifier.
pub const SCE_DART_IDENTIFIER: i32 = 14;
/// Identifier following `$` inside strings.
pub const SCE_DART_IDENTIFIER_STRING: i32 = 15;
/// Operator.
pub const SCE_DART_OPERATOR: i32 = 16;
/// Braces following `$` inside string.
pub const SCE_DART_OPERATOR_STRING: i32 = 17;
/// Symbol name introduced by `#`.
pub const SCE_DART_SYMBOL_IDENTIFIER: i32 = 18;
/// Operator introduced by `#`.
pub const SCE_DART_SYMBOL_OPERATOR: i32 = 19;
/// Number.
pub const SCE_DART_NUMBER: i32 = 20;
/// Keys preceding `:` and named parameters.
pub const SCE_DART_KEY: i32 = 21;
/// Metadata introduced by `@`.
pub const SCE_DART_METADATA: i32 = 22;
/// Primary keywords.
pub const SCE_DART_KW_PRIMARY: i32 = 23;
/// Secondary keywords.
pub const SCE_DART_KW_SECONDARY: i32 = 24;
/// Tertiary keywords.
pub const SCE_DART_KW_TERTIARY: i32 = 25;
/// Global types.
pub const SCE_DART_KW_TYPE: i32 = 26;
/// End of line where string is not closed.
pub const SCE_DART_STRINGEOL: i32 = 27;

/// `SCLEX_MODULA` — Modula-2/3.
pub const SCLEX_MODULA: i32 = 101;
/// White space.
pub const SCE_MODULA_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_MODULA_COMMENT: i32 = 1;
/// Doxygen comment.
pub const SCE_MODULA_DOXYCOMM: i32 = 2;
/// Doxygen keyword.
pub const SCE_MODULA_DOXYKEY: i32 = 3;
/// Keyword.
pub const SCE_MODULA_KEYWORD: i32 = 4;
/// Reserved keyword.
pub const SCE_MODULA_RESERVED: i32 = 5;
/// Number.
pub const SCE_MODULA_NUMBER: i32 = 6;
/// Based number.
pub const SCE_MODULA_BASENUM: i32 = 7;
/// Float.
pub const SCE_MODULA_FLOAT: i32 = 8;
/// String.
pub const SCE_MODULA_STRING: i32 = 9;
/// String special character.
pub const SCE_MODULA_STRSPEC: i32 = 10;
/// Character.
pub const SCE_MODULA_CHAR: i32 = 11;
/// Character special.
pub const SCE_MODULA_CHARSPEC: i32 = 12;
/// Procedure.
pub const SCE_MODULA_PROC: i32 = 13;
/// Pragma.
pub const SCE_MODULA_PRAGMA: i32 = 14;
/// Pragma keyword.
pub const SCE_MODULA_PRGKEY: i32 = 15;
/// Operator.
pub const SCE_MODULA_OPERATOR: i32 = 16;
/// Bad string.
pub const SCE_MODULA_BADSTR: i32 = 17;

/// `SCLEX_FSHARP` — F#.
pub const SCLEX_FSHARP: i32 = 132;
/// White space.
pub const SCE_FSHARP_DEFAULT: i32 = 0;
/// Keyword.
pub const SCE_FSHARP_KEYWORD: i32 = 1;
/// Keyword 2.
pub const SCE_FSHARP_KEYWORD2: i32 = 2;
/// Keyword 3.
pub const SCE_FSHARP_KEYWORD3: i32 = 3;
/// Keyword 4.
pub const SCE_FSHARP_KEYWORD4: i32 = 4;
/// Keyword 5.
pub const SCE_FSHARP_KEYWORD5: i32 = 5;
/// Identifier.
pub const SCE_FSHARP_IDENTIFIER: i32 = 6;
/// Quoted identifier.
pub const SCE_FSHARP_QUOT_IDENTIFIER: i32 = 7;
/// Comment.
pub const SCE_FSHARP_COMMENT: i32 = 8;
/// Line comment.
pub const SCE_FSHARP_COMMENTLINE: i32 = 9;
/// Preprocessor.
pub const SCE_FSHARP_PREPROCESSOR: i32 = 10;
/// Line number directive.
pub const SCE_FSHARP_LINENUM: i32 = 11;
/// Operator.
pub const SCE_FSHARP_OPERATOR: i32 = 12;
/// Number.
pub const SCE_FSHARP_NUMBER: i32 = 13;
/// Character.
pub const SCE_FSHARP_CHARACTER: i32 = 14;
/// String.
pub const SCE_FSHARP_STRING: i32 = 15;
/// Verbatim string.
pub const SCE_FSHARP_VERBATIM: i32 = 16;
/// Quotation.
pub const SCE_FSHARP_QUOTATION: i32 = 17;
/// Attribute.
pub const SCE_FSHARP_ATTRIBUTE: i32 = 18;
/// Format specifier.
pub const SCE_FSHARP_FORMAT_SPEC: i32 = 19;

/// `SCLEX_JULIA` — Julia.
pub const SCLEX_JULIA: i32 = 133;
/// White space.
pub const SCE_JULIA_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_JULIA_COMMENT: i32 = 1;
/// Number.
pub const SCE_JULIA_NUMBER: i32 = 2;
/// Reserved keywords.
pub const SCE_JULIA_KEYWORD1: i32 = 3;
/// Builtin type names.
pub const SCE_JULIA_KEYWORD2: i32 = 4;
/// Constants.
pub const SCE_JULIA_KEYWORD3: i32 = 5;
/// Single quoted string.
pub const SCE_JULIA_CHAR: i32 = 6;
/// Operator.
pub const SCE_JULIA_OPERATOR: i32 = 7;
/// Bracket operator.
pub const SCE_JULIA_BRACKET: i32 = 8;
/// Identifier.
pub const SCE_JULIA_IDENTIFIER: i32 = 9;
/// Double quoted String.
pub const SCE_JULIA_STRING: i32 = 10;
/// Symbol.
pub const SCE_JULIA_SYMBOL: i32 = 11;
/// Macro.
pub const SCE_JULIA_MACRO: i32 = 12;
/// String interpolation.
pub const SCE_JULIA_STRINGINTERP: i32 = 13;
/// Docstring.
pub const SCE_JULIA_DOCSTRING: i32 = 14;
/// String literal prefix.
pub const SCE_JULIA_STRINGLITERAL: i32 = 15;
/// Command.
pub const SCE_JULIA_COMMAND: i32 = 16;
/// Command literal prefix.
pub const SCE_JULIA_COMMANDLITERAL: i32 = 17;
/// Type annotation identifier.
pub const SCE_JULIA_TYPEANNOT: i32 = 18;
/// Lexing error.
pub const SCE_JULIA_LEXERROR: i32 = 19;
/// Builtin function names.
pub const SCE_JULIA_KEYWORD4: i32 = 20;
/// Type annotation operator.
pub const SCE_JULIA_TYPEOPERATOR: i32 = 21;

/// `SCLEX_NIM` — Nim.
pub const SCLEX_NIM: i32 = 126;
/// White space.
pub const SCE_NIM_DEFAULT: i32 = 0;
/// Block comment.
pub const SCE_NIM_COMMENT: i32 = 1;
/// Block doc comment.
pub const SCE_NIM_COMMENTDOC: i32 = 2;
/// Line comment.
pub const SCE_NIM_COMMENTLINE: i32 = 3;
/// Line doc comment.
pub const SCE_NIM_COMMENTLINEDOC: i32 = 4;
/// Number.
pub const SCE_NIM_NUMBER: i32 = 5;
/// String.
pub const SCE_NIM_STRING: i32 = 6;
/// Single quoted string.
pub const SCE_NIM_CHARACTER: i32 = 7;
/// Keyword.
pub const SCE_NIM_WORD: i32 = 8;
/// Triple quotes.
pub const SCE_NIM_TRIPLE: i32 = 9;
/// Triple double quotes.
pub const SCE_NIM_TRIPLEDOUBLE: i32 = 10;
/// Operator definition (identifiers in backticks).
pub const SCE_NIM_BACKTICKS: i32 = 11;
/// Function name definition.
pub const SCE_NIM_FUNCNAME: i32 = 12;
/// String is not closed.
pub const SCE_NIM_STRINGEOL: i32 = 13;
/// Numeric format error.
pub const SCE_NIM_NUMERROR: i32 = 14;
/// Operators.
pub const SCE_NIM_OPERATOR: i32 = 15;
/// Identifiers.
pub const SCE_NIM_IDENTIFIER: i32 = 16;

/// `SCLEX_NIMROD` — Nimrod (superseded by the `nim` lexer).
///
/// The Nimrod lexer reuses the Python styles (`SCE_P_*`) plus
/// `SCE_C_COMMENTLINEDOC` for doc comments; upstream defines no separate
/// `SCE_NIMROD_*` constants.
pub const SCLEX_NIMROD: i32 = 96;

/// `SCLEX_GDSCRIPT` — GDScript.
pub const SCLEX_GDSCRIPT: i32 = 135;
/// White space.
pub const SCE_GD_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_GD_COMMENTLINE: i32 = 1;
/// Number.
pub const SCE_GD_NUMBER: i32 = 2;
/// String.
pub const SCE_GD_STRING: i32 = 3;
/// Single quoted string.
pub const SCE_GD_CHARACTER: i32 = 4;
/// Keyword.
pub const SCE_GD_WORD: i32 = 5;
/// Triple quotes.
pub const SCE_GD_TRIPLE: i32 = 6;
/// Triple double quotes.
pub const SCE_GD_TRIPLEDOUBLE: i32 = 7;
/// Class name definition.
pub const SCE_GD_CLASSNAME: i32 = 8;
/// Function or method name definition.
pub const SCE_GD_FUNCNAME: i32 = 9;
/// Operators.
pub const SCE_GD_OPERATOR: i32 = 10;
/// Identifiers.
pub const SCE_GD_IDENTIFIER: i32 = 11;
/// Comment-blocks.
pub const SCE_GD_COMMENTBLOCK: i32 = 12;
/// End of line where string is not closed.
pub const SCE_GD_STRINGEOL: i32 = 13;
/// Highlighted identifiers.
pub const SCE_GD_WORD2: i32 = 14;
/// Annotations.
pub const SCE_GD_ANNOTATION: i32 = 15;
/// Node path.
pub const SCE_GD_NODEPATH: i32 = 16;

/// `SCLEX_TADS3` — TADS3.
pub const SCLEX_TADS3: i32 = 70;
/// White space.
pub const SCE_T3_DEFAULT: i32 = 0;
/// Default in an interpolated expression.
pub const SCE_T3_X_DEFAULT: i32 = 1;
/// Preprocessor.
pub const SCE_T3_PREPROCESSOR: i32 = 2;
/// Block comment.
pub const SCE_T3_BLOCK_COMMENT: i32 = 3;
/// Line comment.
pub const SCE_T3_LINE_COMMENT: i32 = 4;
/// Operator.
pub const SCE_T3_OPERATOR: i32 = 5;
/// Keyword.
pub const SCE_T3_KEYWORD: i32 = 6;
/// Number.
pub const SCE_T3_NUMBER: i32 = 7;
/// Identifier.
pub const SCE_T3_IDENTIFIER: i32 = 8;
/// Single quoted string.
pub const SCE_T3_S_STRING: i32 = 9;
/// Double quoted string.
pub const SCE_T3_D_STRING: i32 = 10;
/// String in an interpolated expression.
pub const SCE_T3_X_STRING: i32 = 11;
/// Library directive (`<.directive>`).
pub const SCE_T3_LIB_DIRECTIVE: i32 = 12;
/// Message parameter (`{The doctor's/his}`).
pub const SCE_T3_MSG_PARAM: i32 = 13;
/// HTML tag.
pub const SCE_T3_HTML_TAG: i32 = 14;
/// Default in an HTML tag.
pub const SCE_T3_HTML_DEFAULT: i32 = 15;
/// String inside an HTML tag.
pub const SCE_T3_HTML_STRING: i32 = 16;
/// User defined 1.
pub const SCE_T3_USER1: i32 = 17;
/// User defined 2.
pub const SCE_T3_USER2: i32 = 18;
/// User defined 3.
pub const SCE_T3_USER3: i32 = 19;
/// Brace.
pub const SCE_T3_BRACE: i32 = 20;

/// `SCLEX_TROFF` — Troff.
pub const SCLEX_TROFF: i32 = 137;
/// White space.
pub const SCE_TROFF_DEFAULT: i32 = 0;
/// Request.
pub const SCE_TROFF_REQUEST: i32 = 1;
/// Command.
pub const SCE_TROFF_COMMAND: i32 = 2;
/// Number.
pub const SCE_TROFF_NUMBER: i32 = 3;
/// Operator.
pub const SCE_TROFF_OPERATOR: i32 = 4;
/// String.
pub const SCE_TROFF_STRING: i32 = 5;
/// Comment.
pub const SCE_TROFF_COMMENT: i32 = 6;
/// Ignored line (inside an ignore block).
pub const SCE_TROFF_IGNORE: i32 = 7;
/// String register escape.
pub const SCE_TROFF_ESCAPE_STRING: i32 = 8;
/// Macro parameter escape.
pub const SCE_TROFF_ESCAPE_MACRO: i32 = 9;
/// Font change escape.
pub const SCE_TROFF_ESCAPE_FONT: i32 = 10;
/// Number register escape.
pub const SCE_TROFF_ESCAPE_NUMBER: i32 = 11;
/// Colour change escape.
pub const SCE_TROFF_ESCAPE_COLOUR: i32 = 12;
/// Glyph escape.
pub const SCE_TROFF_ESCAPE_GLYPH: i32 = 13;
/// Environment variable escape.
pub const SCE_TROFF_ESCAPE_ENV: i32 = 14;
/// Nested suppression escape.
pub const SCE_TROFF_ESCAPE_SUPPRESSION: i32 = 15;
/// Type size escape.
pub const SCE_TROFF_ESCAPE_SIZE: i32 = 16;
/// Transparent embed escape.
pub const SCE_TROFF_ESCAPE_TRANSPARENT: i32 = 17;
/// Valid identifier/register test escape.
pub const SCE_TROFF_ESCAPE_ISVALID: i32 = 18;
/// Drawing command escape.
pub const SCE_TROFF_ESCAPE_DRAW: i32 = 19;
/// Movement escape.
pub const SCE_TROFF_ESCAPE_MOVE: i32 = 20;
/// Font height escape.
pub const SCE_TROFF_ESCAPE_HEIGHT: i32 = 21;
/// Overstrike escape.
pub const SCE_TROFF_ESCAPE_OVERSTRIKE: i32 = 22;
/// Slant escape.
pub const SCE_TROFF_ESCAPE_SLANT: i32 = 23;
/// Width escape.
pub const SCE_TROFF_ESCAPE_WIDTH: i32 = 24;
/// Vertical spacing escape.
pub const SCE_TROFF_ESCAPE_VSPACING: i32 = 25;
/// Device control escape.
pub const SCE_TROFF_ESCAPE_DEVICE: i32 = 26;
/// Format without movement escape.
pub const SCE_TROFF_ESCAPE_NOMOVE: i32 = 27;

/// `SCLEX_AU3` — AutoIt.
pub const SCLEX_AU3: i32 = 60;
/// Default.
pub const SCE_AU3_DEFAULT: i32 = 0;
/// Line comment.
pub const SCE_AU3_COMMENT: i32 = 1;
/// Block comment.
pub const SCE_AU3_COMMENTBLOCK: i32 = 2;
/// Number.
pub const SCE_AU3_NUMBER: i32 = 3;
/// Function.
pub const SCE_AU3_FUNCTION: i32 = 4;
/// Keyword.
pub const SCE_AU3_KEYWORD: i32 = 5;
/// Macro.
pub const SCE_AU3_MACRO: i32 = 6;
/// String.
pub const SCE_AU3_STRING: i32 = 7;
/// Operator.
pub const SCE_AU3_OPERATOR: i32 = 8;
/// Variable.
pub const SCE_AU3_VARIABLE: i32 = 9;
/// Send key in string.
pub const SCE_AU3_SENT: i32 = 10;
/// Preprocessor.
pub const SCE_AU3_PREPROCESSOR: i32 = 11;
/// Special.
pub const SCE_AU3_SPECIAL: i32 = 12;
/// Expandable abbreviation.
pub const SCE_AU3_EXPAND: i32 = 13;
/// COM object.
pub const SCE_AU3_COMOBJ: i32 = 14;
/// Standard UDF.
pub const SCE_AU3_UDF: i32 = 15;

/// `SCLEX_BAAN` — Baan.
pub const SCLEX_BAAN: i32 = 31;
/// Default.
pub const SCE_BAAN_DEFAULT: i32 = 0;
/// Comment.
pub const SCE_BAAN_COMMENT: i32 = 1;
/// Doc comment.
pub const SCE_BAAN_COMMENTDOC: i32 = 2;
/// Number.
pub const SCE_BAAN_NUMBER: i32 = 3;
/// Keyword.
pub const SCE_BAAN_WORD: i32 = 4;
/// String.
pub const SCE_BAAN_STRING: i32 = 5;
/// Preprocessor.
pub const SCE_BAAN_PREPROCESSOR: i32 = 6;
/// Operator.
pub const SCE_BAAN_OPERATOR: i32 = 7;
/// Identifier.
pub const SCE_BAAN_IDENTIFIER: i32 = 8;
/// End-of-line string error.
pub const SCE_BAAN_STRINGEOL: i32 = 9;
/// Keyword 2.
pub const SCE_BAAN_WORD2: i32 = 10;
/// Keyword 3.
pub const SCE_BAAN_WORD3: i32 = 11;
/// Keyword 4.
pub const SCE_BAAN_WORD4: i32 = 12;
/// Keyword 5.
pub const SCE_BAAN_WORD5: i32 = 13;
/// Keyword 6.
pub const SCE_BAAN_WORD6: i32 = 14;
/// Keyword 7.
pub const SCE_BAAN_WORD7: i32 = 15;
/// Keyword 8.
pub const SCE_BAAN_WORD8: i32 = 16;
/// Keyword 9.
pub const SCE_BAAN_WORD9: i32 = 17;
/// Table definition.
pub const SCE_BAAN_TABLEDEF: i32 = 18;
/// SQL table field.
pub const SCE_BAAN_TABLESQL: i32 = 19;
/// Library function.
pub const SCE_BAAN_FUNCTION: i32 = 20;
/// Domain definition.
pub const SCE_BAAN_DOMDEF: i32 = 21;
/// Function definition.
pub const SCE_BAAN_FUNCDEF: i32 = 22;
/// Object definition.
pub const SCE_BAAN_OBJECTDEF: i32 = 23;
/// Define definition.
pub const SCE_BAAN_DEFINEDEF: i32 = 24;

/// `SCLEX_HASKELL` — Haskell.
pub const SCLEX_HASKELL: i32 = 68;
/// `SCLEX_LITERATEHASKELL` — Literate Haskell.
pub const SCLEX_LITERATEHASKELL: i32 = 108;
/// Default.
pub const SCE_HA_DEFAULT: i32 = 0;
/// Identifier.
pub const SCE_HA_IDENTIFIER: i32 = 1;
/// Keyword.
pub const SCE_HA_KEYWORD: i32 = 2;
/// Number.
pub const SCE_HA_NUMBER: i32 = 3;
/// String.
pub const SCE_HA_STRING: i32 = 4;
/// Character.
pub const SCE_HA_CHARACTER: i32 = 5;
/// Class.
pub const SCE_HA_CLASS: i32 = 6;
/// Module.
pub const SCE_HA_MODULE: i32 = 7;
/// Capital (constructor / qualified name).
pub const SCE_HA_CAPITAL: i32 = 8;
/// Data.
pub const SCE_HA_DATA: i32 = 9;
/// Import.
pub const SCE_HA_IMPORT: i32 = 10;
/// Operator.
pub const SCE_HA_OPERATOR: i32 = 11;
/// Instance.
pub const SCE_HA_INSTANCE: i32 = 12;
/// Line comment.
pub const SCE_HA_COMMENTLINE: i32 = 13;
/// Block comment (nesting level 0).
pub const SCE_HA_COMMENTBLOCK: i32 = 14;
/// Block comment (nesting level 1).
pub const SCE_HA_COMMENTBLOCK2: i32 = 15;
/// Block comment (nesting level 2).
pub const SCE_HA_COMMENTBLOCK3: i32 = 16;
/// Pragma.
pub const SCE_HA_PRAGMA: i32 = 17;
/// Preprocessor.
pub const SCE_HA_PREPROCESSOR: i32 = 18;
/// String end-of-line error.
pub const SCE_HA_STRINGEOL: i32 = 19;
/// Reserved operator.
pub const SCE_HA_RESERVED_OPERATOR: i32 = 20;
/// Literate comment.
pub const SCE_HA_LITERATE_COMMENT: i32 = 21;
/// Literate code delimiter.
pub const SCE_HA_LITERATE_CODEDELIM: i32 = 22;

// ---------------------------------------------------------------------------
// First-party styles beyond the reference catalogue (Phase 5, `extended`)
// ---------------------------------------------------------------------------
//
// ID allocation policy (roadmap Phase 5): the reference's highest
// `SCLEX_*` value is 142; first-party lexers are allocated from 200
// upward, each documented here and owned by its own style byte space.

/// `SCLEX_DOCKERFILE` — Dockerfile (first-party, Phase 5; not in the
/// reference catalogue — the observable C ABI catalogue stays frozen
/// at the reference's 139).
pub const SCLEX_DOCKERFILE: i32 = 200;

/// `SCE_DOCKERFILE_DEFAULT` — Dockerfile white space.
pub const SCE_DOCKERFILE_DEFAULT: i32 = 0;
/// `SCE_DOCKERFILE_COMMENT` — Dockerfile comment (`# ...` at a logical
/// line start; mid-line `#` is literal, matching Docker's own parser).
pub const SCE_DOCKERFILE_COMMENT: i32 = 1;
/// `SCE_DOCKERFILE_INSTRUCTION` — Dockerfile build instruction
/// (`FROM`, `RUN`, `COPY`, ...; case-insensitive).
pub const SCE_DOCKERFILE_INSTRUCTION: i32 = 2;
/// `SCE_DOCKERFILE_PARAMETER` — Dockerfile parameter (`AS` stage alias
/// in `FROM ... AS ...`, and `--flags` on `RUN --mount=...`).
pub const SCE_DOCKERFILE_PARAMETER: i32 = 3;
/// `SCE_DOCKERFILE_VARIABLE` — Dockerfile variable substitution
/// (`$name`, `${name}`, `${name:-default}`, `${name:+alt}`).
pub const SCE_DOCKERFILE_VARIABLE: i32 = 4;
/// `SCE_DOCKERFILE_STRING` — Dockerfile quoted string (`"..."` with
/// `\` escapes, `'...'` literal).
pub const SCE_DOCKERFILE_STRING: i32 = 5;
/// `SCE_DOCKERFILE_NUMBER` — Dockerfile numeric value.
pub const SCE_DOCKERFILE_NUMBER: i32 = 6;
/// `SCE_DOCKERFILE_HEREDOC` — Dockerfile heredoc content
/// (`RUN <<EOF ... EOF`, including the terminator line).
pub const SCE_DOCKERFILE_HEREDOC: i32 = 7;

/// `SCLEX_HCL` — HashiCorp Configuration Language (Terraform)
/// (first-party, Phase 5; not in the reference catalogue).
///
/// The ID allocates from the first-party range documented at
/// [`SCLEX_DOCKERFILE`]: 200+.
pub const SCLEX_HCL: i32 = 201;

/// `SCE_HCL_DEFAULT` — HCL white space.
pub const SCE_HCL_DEFAULT: i32 = 0;
/// `SCE_HCL_COMMENT` — HCL comment (`# ...` and `// ...` to end of
/// line, `/* ... */` across lines).
pub const SCE_HCL_COMMENT: i32 = 1;
/// `SCE_HCL_IDENTIFIER` — HCL identifier or attribute name.
pub const SCE_HCL_IDENTIFIER: i32 = 2;
/// `SCE_HCL_BLOCK` — HCL block type keyword (word list 0:
/// `resource`, `variable`, `output`, `module`, `provider`, `data`,
/// `terraform`, `locals`).
pub const SCE_HCL_BLOCK: i32 = 3;
/// `SCE_HCL_KEYWORD` — HCL value keyword (word list 1: `true`,
/// `false`, `null`).
pub const SCE_HCL_KEYWORD: i32 = 4;
/// `SCE_HCL_STRING` — HCL quoted string (`"..."`, single-line by
/// spec, with `\"` escapes).
pub const SCE_HCL_STRING: i32 = 5;
/// `SCE_HCL_NUMBER` — HCL numeric literal.
pub const SCE_HCL_NUMBER: i32 = 6;
/// `SCE_HCL_OPERATOR` — HCL operator or delimiter (including the
/// `<<[-]DELIM` heredoc opener token).
pub const SCE_HCL_OPERATOR: i32 = 7;
/// `SCE_HCL_HEREDOC` — HCL heredoc content (`<<EOT ... EOT`,
/// including the terminator line).
pub const SCE_HCL_HEREDOC: i32 = 8;
/// `SCE_HCL_INTERPOLATION` — HCL interpolation (`${...}`) inside a
/// string or heredoc.
pub const SCE_HCL_INTERPOLATION: i32 = 9;

/// `SCLEX_SWIFT` — Swift (first-party, Phase 5; not in the reference
/// catalogue).
///
/// The ID allocates from the first-party range documented at
/// [`SCLEX_DOCKERFILE`]: 200+.
pub const SCLEX_SWIFT: i32 = 202;

/// `SCE_SWIFT_DEFAULT` — Swift white space.
pub const SCE_SWIFT_DEFAULT: i32 = 0;
/// `SCE_SWIFT_COMMENT` — Swift comment (`// ...` to end of line,
/// `/* ... */` across lines, NESTED per the Swift grammar; `#!`
/// shebang line at the document start).
pub const SCE_SWIFT_COMMENT: i32 = 1;
/// `SCE_SWIFT_KEYWORD` — Swift keyword (word list 0; a word directly
/// after `.` is a member name, never a keyword).
pub const SCE_SWIFT_KEYWORD: i32 = 2;
/// `SCE_SWIFT_IDENTIFIER` — Swift identifier (including backtick-
/// quoted form `` `if` ``).
pub const SCE_SWIFT_IDENTIFIER: i32 = 3;
/// `SCE_SWIFT_TYPE` — Swift type name (word list 1: the built-in and
/// common protocol types, a starter set, overridable).
pub const SCE_SWIFT_TYPE: i32 = 4;
/// `SCE_SWIFT_NUMBER` — Swift numeric literal (decimal, `0x`/`0o`/`0b`
/// prefixed, `_` separators, exponents).
pub const SCE_SWIFT_NUMBER: i32 = 5;
/// `SCE_SWIFT_STRING` — Swift string: single-line `"..."` with
/// escapes, raw `#"..."#`, and multi-line `""" ... """` content
/// (including the closing delimiter line).
pub const SCE_SWIFT_STRING: i32 = 6;
/// `SCE_SWIFT_OPERATOR` — Swift operator or delimiter (including the
/// multi-line string opener token `"""` — the hcl heredoc-opener
/// discipline, so restarts reconstruct by styled back-scan).
pub const SCE_SWIFT_OPERATOR: i32 = 7;
/// `SCE_SWIFT_INTERPOLATION` — Swift interpolation (`\( ... )`, raw
/// `\#( ... )`) inside a string; line-local, paren-depth aware.
pub const SCE_SWIFT_INTERPOLATION: i32 = 8;
/// `SCE_SWIFT_ATTRIBUTE` — Swift attribute (`@available`, `@objc`,
/// ...).
pub const SCE_SWIFT_ATTRIBUTE: i32 = 9;
/// `SCE_SWIFT_DIRECTIVE` — Swift compiler directive (`#if`,
/// `#selector(...)`, ...).
pub const SCE_SWIFT_DIRECTIVE: i32 = 10;

/// `SCLEX_KOTLIN` — Kotlin (first-party, Phase 5; not in the
/// reference catalogue).
///
/// The ID allocates from the first-party range documented at
/// [`SCLEX_DOCKERFILE`]: 200+.
pub const SCLEX_KOTLIN: i32 = 203;

/// `SCE_KOTLIN_DEFAULT` — Kotlin white space.
pub const SCE_KOTLIN_DEFAULT: i32 = 0;
/// `SCE_KOTLIN_COMMENT` — Kotlin comment (`// ...` to end of line,
/// `/* ... */` across lines, NESTED per the Kotlin grammar; `#!`
/// shebang line at the document start).
pub const SCE_KOTLIN_COMMENT: i32 = 1;
/// `SCE_KOTLIN_KEYWORD` — Kotlin hard keyword (word list 0; a word
/// directly after `.` is a member name, never a keyword).
pub const SCE_KOTLIN_KEYWORD: i32 = 2;
/// `SCE_KOTLIN_IDENTIFIER` — Kotlin identifier (including
/// backtick-quoted form `` `if` ``).
pub const SCE_KOTLIN_IDENTIFIER: i32 = 3;
/// `SCE_KOTLIN_SOFTKEYWORD` — Kotlin soft keyword or modifier
/// (word list 1: the contextual/modifier starter set, overridable).
pub const SCE_KOTLIN_SOFTKEYWORD: i32 = 4;
/// `SCE_KOTLIN_NUMBER` — Kotlin numeric literal (decimal, `0x`/`0b`
/// prefixed, `_` separators, exponents; no octal in the language).
pub const SCE_KOTLIN_NUMBER: i32 = 5;
/// `SCE_KOTLIN_STRING` — Kotlin string: escaped single-line `"..."`
/// and raw `""" ... """` content (including the closing `"""`).
pub const SCE_KOTLIN_STRING: i32 = 6;
/// `SCE_KOTLIN_OPERATOR` — Kotlin operator or delimiter (including
/// the raw-string opener token `"""` — the heredoc-opener
/// discipline, so restarts reconstruct by styled back-scan).
pub const SCE_KOTLIN_OPERATOR: i32 = 7;
/// `SCE_KOTLIN_INTERPOLATION` — Kotlin string template (`$name`,
/// `${ ... }`) inside a string; line-local.
pub const SCE_KOTLIN_INTERPOLATION: i32 = 8;
/// `SCE_KOTLIN_CHAR` — Kotlin character literal (`'c'`, `'\n'`,
/// `'\u0041'`).
pub const SCE_KOTLIN_CHAR: i32 = 9;
/// `SCE_KOTLIN_ATTRIBUTE` — Kotlin annotation or label reference
/// (`@Inject`, `break@loop`).
pub const SCE_KOTLIN_ATTRIBUTE: i32 = 10;

/// `SCLEX_GROOVY` — Groovy (first-party, Phase 5; not in the
/// reference catalogue; allocated from the first-party 200 block
/// behind the `extended` feature).
pub const SCLEX_GROOVY: i32 = 204;

/// `SCE_GROOVY_DEFAULT` — Groovy white space.
pub const SCE_GROOVY_DEFAULT: i32 = 0;
/// `SCE_GROOVY_COMMENT` — Groovy comment (`// ...` to end of line,
/// NESTED `/* ... */` block comments, `#!` shebang at the document
/// start).
pub const SCE_GROOVY_COMMENT: i32 = 1;
/// `SCE_GROOVY_KEYWORD` — Groovy hard keyword (word list 0;
/// case-sensitive, never directly after a `.`).
pub const SCE_GROOVY_KEYWORD: i32 = 2;
/// `SCE_GROOVY_IDENTIFIER` — Groovy identifier.
pub const SCE_GROOVY_IDENTIFIER: i32 = 3;
/// `SCE_GROOVY_SOFTKEYWORD` — Groovy modifier, primitive type or
/// soft keyword (word list 1: `public`, `static`, `int`, `it`, …).
pub const SCE_GROOVY_SOFTKEYWORD: i32 = 4;
/// `SCE_GROOVY_NUMBER` — Groovy numeric literal (decimal, `0x`/`0b`,
/// underscores, exponents, suffixes; the cpp convention).
pub const SCE_GROOVY_NUMBER: i32 = 5;
/// `SCE_GROOVY_STRING` — Groovy string: all five quoted forms —
/// single-line `'...'` and `"..."`, triple-quoted `'''...'''` and
/// `"""..."""` (content AND closer; the opener token styles
/// OPERATOR), and slashy `/.../` regex strings.
pub const SCE_GROOVY_STRING: i32 = 6;
/// `SCE_GROOVY_OPERATOR` — Groovy operator or delimiter (including
/// the `'''`/`"""` triple-string opener tokens — the heredoc-opener
/// discipline, so restarts reconstruct by styled back-scan).
pub const SCE_GROOVY_OPERATOR: i32 = 7;
/// `SCE_GROOVY_INTERPOLATION` — Groovy GString interpolation
/// (`$name` with dotted chains, `${ ... }`); active in `"..."`,
/// `"""..."""` and slashy strings, line-local.
pub const SCE_GROOVY_INTERPOLATION: i32 = 8;
/// `SCE_GROOVY_ATTRIBUTE` — Groovy annotation (`@SuppressWarnings`,
/// `@Indexed`).
pub const SCE_GROOVY_ATTRIBUTE: i32 = 9;
