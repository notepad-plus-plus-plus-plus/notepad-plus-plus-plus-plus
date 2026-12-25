/*
 * Minimal C host for the Lexilla-compatible C ABI (roadmap Phase 8).
 *
 * Load, create, lex, release — the whole drop-in usage story in one
 * file, with no Lexilla headers: the two vtables are declared here in
 * the exact Scintilla 5.x ILexer.h order the library dispatches
 * through (the same order as crates/syntax-cabi's adapters).
 *
 *   cc -o c_host_example examples/c-host/main.c -ldl
 *   ./c_host_example target/debug/libLexilla.so cpp sample.c
 *
 * Windows (MSVC):
 *   cl /nologo examples\c-host\main.c
 *   c_host_example.exe target\debug\Lexilla.dll cpp sample.c
 */

#ifdef _WIN32
#  include <windows.h>
#else
#  include <dlfcn.h>
#endif

#include <stdbool.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Sci_Position / Sci_PositionU (Scintilla 5.x: pointer-sized) */
typedef ptrdiff_t Sci_Position;
typedef size_t Sci_PositionU;

/* ------------------------------------------------------------------ */
/* The 8 Lexilla protocol symbols                                      */
/* ------------------------------------------------------------------ */

typedef void *(*CreateLexerFn)(const char *name);
typedef int (*GetLexerCountFn)(void);
typedef int (*GetLexerNameFn)(unsigned int index, char *name, int buflength);
typedef void *(*GetLexerFactoryFn)(unsigned int index);
typedef const char *(*LexerNameFromIDFn)(int identifier);
typedef const char *(*GetLibraryPropertyNamesFn)(void);
typedef intptr_t (*SetLibraryPropertyFn)(const char *key, const char *value);
typedef const char *(*GetNameSpaceFn)(void);

static CreateLexerFn pCreateLexer;
static GetLexerCountFn pGetLexerCount;
static GetLexerNameFn pGetLexerName;
static LexerNameFromIDFn pLexerNameFromID;
static GetLibraryPropertyNamesFn pGetLibraryPropertyNames;
static SetLibraryPropertyFn pSetLibraryProperty;
static GetNameSpaceFn pGetNameSpace;

/* ------------------------------------------------------------------ */
/* IDocument: the vtable the HOST provides (24 slots, ILexer.h order)  */
/* ------------------------------------------------------------------ */

typedef int (*fn_int_c)(const void *);
typedef void (*fn_void_ci)(void *, int);
typedef Sci_Position (*fn_pos_c)(const void *);
typedef void (*fn_void_cpsp)(const void *, char *, Sci_Position, Sci_Position);
typedef char (*fn_char_cp)(const void *, Sci_Position);
typedef Sci_Position (*fn_pos_p)(const void *, Sci_Position);
typedef int (*fn_int_pl)(const void *, Sci_Position);
typedef int (*fn_int_pil)(void *, Sci_Position, int);
typedef void (*fn_void_p)(void *, Sci_Position);
typedef bool (*fn_bool_plc)(void *, Sci_Position, char);
typedef bool (*fn_bool_pls)(void *, Sci_Position, const char *);
typedef void (*fn_void_pi)(void *, int);
typedef void (*fn_void_piii)(void *, Sci_Position, int, Sci_Position);
typedef void (*fn_void_pp)(void *, Sci_Position, Sci_Position);
typedef int (*fn_int_p)(void *, Sci_Position);
typedef const char *(*fn_cstr_p)(void *);
typedef int (*fn_int_cl)(const void *, Sci_Position);
typedef Sci_Position (*fn_pos_cpp)(const void *, Sci_Position, Sci_Position);

typedef struct IDocumentVTable {
    fn_int_c Version;
    fn_void_ci SetErrorStatus;
    fn_pos_c Length;
    fn_void_cpsp GetCharRange;
    fn_char_cp StyleAt;
    fn_pos_p LineFromPosition;
    fn_pos_p LineStart;
    fn_int_pl GetLevel;
    fn_int_pil SetLevel;
    fn_int_cl GetLineState;
    fn_int_pil SetLineState;
    fn_void_p StartStyling;
    fn_bool_plc SetStyleFor;
    fn_bool_pls SetStyles;
    fn_void_pi DecorationSetCurrentIndicator;
    fn_void_piii DecorationFillRange;
    fn_void_pp ChangeLexerState;
    fn_int_c CodePage;
    bool (*IsDBCSLeadByte)(const void *, char);
    fn_cstr_p BufferPointer;
    fn_int_p GetLineIndentation;
    fn_pos_p LineEnd;
    fn_pos_cpp GetRelativePosition;
    int (*GetCharacterAndWidth)(const void *, Sci_Position, Sci_Position *);
} IDocumentVTable;

/* The host document: vtable first (C++ object layout), then state. */
typedef struct HostDocument {
    const IDocumentVTable *vt;
    char *text;
    Sci_Position len;
    unsigned char *styles;
    int *levels;
    int *line_states;
    Sci_Position *line_starts;
    size_t line_count;
    Sci_Position style_pos;
} HostDocument;

/* ---- host method implementations (defensive, never crash) ---- */

static int doc_Version(const void *self) { (void) self; return 2; }
static void doc_SetErrorStatus(void *self, int status) {
    (void) self;
    fprintf(stderr, "lexer error status: %d\n", status);
}
static Sci_Position doc_Length(const void *self) {
    return ((const HostDocument *) self)->len;
}
static void doc_GetCharRange(const void *self, char *buf,
                              Sci_Position pos, Sci_Position n) {
    const HostDocument *d = self;
    if (pos < 0) pos = 0;
    if (pos > d->len) pos = d->len;
    Sci_Position take = d->len - pos;
    if (take > n) take = n;
    if (take > 0) memcpy(buf, d->text + pos, (size_t) take);
    for (Sci_Position i = take; i < n; i++) buf[i] = 0;
}
static char doc_StyleAt(const void *self, Sci_Position pos) {
    const HostDocument *d = self;
    if (pos >= 0 && pos < d->len) return (char) d->styles[pos];
    return 0;
}
static Sci_Position doc_LineFromPosition(const void *self, Sci_Position pos) {
    const HostDocument *d = self;
    if (pos < 0) return 0;
    size_t line = 0;
    while (line + 1 < d->line_count
           && d->line_starts[line + 1] <= pos) {
        line++;
    }
    return (Sci_Position) line;
}
static Sci_Position doc_LineStart(const void *self, Sci_Position line) {
    const HostDocument *d = self;
    if (line < 0) return 0;
    if ((size_t) line >= d->line_count) return d->len;
    return d->line_starts[line];
}
static int doc_GetLevel(const void *self, Sci_Position line) {
    const HostDocument *d = self;
    if (line >= 0 && (size_t) line < d->line_count)
        return d->levels[line];
    return 0x400; /* SC_FOLDLEVELBASE */
}
static int doc_SetLevel(void *self, Sci_Position line, int level) {
    HostDocument *d = self;
    if (line >= 0 && (size_t) line < d->line_count) {
        int prev = d->levels[line];
        d->levels[line] = level;
        return prev;
    }
    return 0x400;
}
static int doc_GetLineState(const void *self, Sci_Position line) {
    const HostDocument *d = self;
    if (line >= 0 && (size_t) line < d->line_count)
        return d->line_states[line];
    return 0;
}
static int doc_SetLineState(void *self, Sci_Position line, int state) {
    HostDocument *d = self;
    if (line >= 0 && (size_t) line < d->line_count) {
        int prev = d->line_states[line];
        d->line_states[line] = state;
        return prev;
    }
    return 0;
}
static void doc_StartStyling(void *self, Sci_Position pos) {
    HostDocument *d = self;
    d->style_pos = pos < 0 ? 0 : (pos > d->len ? d->len : pos);
}
static bool doc_SetStyleFor(void *self, Sci_Position n, char style) {
    HostDocument *d = self;
    if (n < 0) return false;
    Sci_Position end = d->style_pos + n;
    if (end > d->len) end = d->len;
    if (end < d->style_pos) return false;
    memset(d->styles + d->style_pos, (unsigned char) style,
           (size_t) (end - d->style_pos));
    d->style_pos = end;
    return true;
}
static bool doc_SetStyles(void *self, Sci_Position n, const char *styles) {
    HostDocument *d = self;
    if (n < 0) return false;
    if (n > d->len - d->style_pos) n = d->len - d->style_pos;
    if (n < 0) return false;
    memcpy(d->styles + d->style_pos, styles, (size_t) n);
    d->style_pos += n;
    return true;
}
static void doc_DecorationSetCurrentIndicator(void *self, int i) { (void) self; (void) i; }
static void doc_DecorationFillRange(void *self, Sci_Position p, int v, Sci_Position n) {
    (void) self; (void) p; (void) v; (void) n;
}
static void doc_ChangeLexerState(void *self, Sci_Position s, Sci_Position e) {
    (void) self; (void) s; (void) e;
}
static int doc_CodePage(const void *self) { (void) self; return 65001; }
static bool doc_IsDBCSLeadByte(const void *self, char ch) { (void) self; (void) ch; return false; }
static const char *doc_BufferPointer(void *self) { return ((HostDocument *) self)->text; }
static Sci_Position doc_LineEnd(const void *self, Sci_Position line);

static int doc_GetLineIndentation(void *self, Sci_Position line) {
    HostDocument *d = self;
    int indent = 0;
    Sci_Position start = doc_LineStart(self, line);
    Sci_Position end = doc_LineEnd(self, line);
    for (Sci_Position i = start; i < end; i++) {
        if (d->text[i] == ' ') indent += 1;
        else if (d->text[i] == '\t') indent += 4;
        else break;
    }
    return indent;
}
static Sci_Position doc_LineEnd(const void *self, Sci_Position line) {
    const HostDocument *d = self;
    if (line < 0) return 0;
    if ((size_t) line + 1 >= d->line_count) return d->len;
    Sci_Position end = d->line_starts[line + 1];
    while (end > 0 && (d->text[end - 1] == '\n' || d->text[end - 1] == '\r'))
        end--;
    return end;
}
static Sci_Position doc_GetRelativePosition(const void *self,
                                             Sci_Position pos,
                                             Sci_Position offset) {
    const HostDocument *d = self;
    /* single-byte walk; a UTF-8 host walks code points instead */
    if (pos < 0) pos = 0;
    if (pos > d->len) pos = d->len;
    if (offset < 0 && pos + offset < 0) return -1;
    if (offset > 0 && pos + offset > d->len) return -1;
    return pos + offset;
}
static int doc_GetCharacterAndWidth(const void *self, Sci_Position pos,
                                    Sci_Position *width) {
    const HostDocument *d = self;
    if (width) *width = 1;
    if (pos < 0 || pos >= d->len) return 0;
    return (unsigned char) d->text[pos];
}

static const IDocumentVTable kDocVTable = {
    doc_Version, doc_SetErrorStatus, doc_Length, doc_GetCharRange,
    doc_StyleAt, doc_LineFromPosition, doc_LineStart, doc_GetLevel,
    doc_SetLevel, doc_GetLineState, doc_SetLineState, doc_StartStyling,
    doc_SetStyleFor, doc_SetStyles, doc_DecorationSetCurrentIndicator,
    doc_DecorationFillRange, doc_ChangeLexerState, doc_CodePage,
    doc_IsDBCSLeadByte, doc_BufferPointer, doc_GetLineIndentation,
    doc_LineEnd, doc_GetRelativePosition, doc_GetCharacterAndWidth,
};

/* ------------------------------------------------------------------ */
/* ILexer5: the vtable the LEXER provides (28 slots, ILexer.h order)   */
/* ------------------------------------------------------------------ */

typedef int (*lex_int)(void *);
typedef void (*lex_void)(void *);
typedef const char *(*lex_cstr)(void *);
typedef int (*lex_int_s)(void *, const char *);
typedef int (*lex_int_i)(void *, int);
typedef const char *(*lex_cstr_s)(void *, const char *);
typedef Sci_Position (*lex_pos_ss)(void *, const char *, const char *);
typedef Sci_Position (*lex_pos_is)(void *, int, const char *);
typedef void (*lex_lexfn)(void *, Sci_PositionU, Sci_Position, int, void *);
typedef void *(*lex_pcall)(void *, int, void *);
typedef int (*lex_int_ii)(void *, int, int);
typedef void (*lex_void_is)(void *, int, const char *);
typedef const char *(*lex_cstr_i)(void *, int);

typedef struct ILexer5VTable {
    /* ILexer4 (26 slots) */
    int (*Version)(void *);
    void (*Release)(void *);
    lex_cstr PropertyNames;
    lex_int_s PropertyType;
    lex_cstr DescribeProperty;
    lex_pos_ss PropertySet;
    lex_cstr DescribeWordListSets;
    lex_pos_is WordListSet;
    lex_lexfn Lex;
    lex_lexfn Fold;
    lex_pcall PrivateCall;
    lex_int LineEndTypesSupported;
    lex_int_ii AllocateSubStyles;
    lex_int_i SubStylesStart;
    lex_int_i SubStylesLength;
    lex_int_i StyleFromSubStyle;
    lex_int_i PrimaryStyleFromStyle;
    lex_void FreeSubStyles;
    lex_void_is SetIdentifiers;
    lex_int DistanceToSecondaryStyles;
    lex_cstr GetSubStyleBases;
    lex_int NamedStyles;
    lex_cstr_i NameOfStyle;
    lex_cstr_i TagsOfStyle;
    lex_cstr_i DescriptionOfStyle;
    /* ILexer5 (3 more) */
    lex_cstr GetName;
    lex_int GetIdentifier;
    lex_cstr_s PropertyGet;
} ILexer5VTable;

/* ------------------------------------------------------------------ */

static char *read_file(const char *path, Sci_Position *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    fseek(f, 0, SEEK_END);
    long n = ftell(f);
    fseek(f, 0, SEEK_SET);
    char *buf = malloc((size_t) n + 1);
    if (fread(buf, 1, (size_t) n, f) != (size_t) n) { free(buf); fclose(f); return NULL; }
    fclose(f);
    buf[n] = 0;
    *out_len = (Sci_Position) n;
    return buf;
}

int main(int argc, char **argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: %s <libLexilla|Lexilla.dll> [lexer [file]]\n",
                argv[0]);
        return 2;
    }
    const char *lexer_name = argc > 2 ? argv[2] : "cpp";
    const char *file = argc > 3 ? argv[3] : NULL;

    /* -- load the library and resolve the 8 protocol symbols -- */
#ifdef _WIN32
    HMODULE lib = LoadLibraryA(argv[1]);
    if (!lib) {
        fprintf(stderr, "cannot load %s\n", argv[1]);
        return 1;
    }
    pCreateLexer = (CreateLexerFn) GetProcAddress(lib, "CreateLexer");
    pGetLexerCount = (GetLexerCountFn) GetProcAddress(lib, "GetLexerCount");
    pGetLexerName = (GetLexerNameFn) GetProcAddress(lib, "GetLexerName");
    pLexerNameFromID = (LexerNameFromIDFn) GetProcAddress(lib, "LexerNameFromID");
    pGetLibraryPropertyNames =
        (GetLibraryPropertyNamesFn) GetProcAddress(lib, "GetLibraryPropertyNames");
    pSetLibraryProperty = (SetLibraryPropertyFn) GetProcAddress(lib, "SetLibraryProperty");
    pGetNameSpace = (GetNameSpaceFn) GetProcAddress(lib, "GetNameSpace");
#else
    void *lib = dlopen(argv[1], RTLD_NOW);
    if (!lib) {
        fprintf(stderr, "cannot load %s: %s\n", argv[1], dlerror());
        return 1;
    }
    pCreateLexer = (CreateLexerFn) dlsym(lib, "CreateLexer");
    pGetLexerCount = (GetLexerCountFn) dlsym(lib, "GetLexerCount");
    pGetLexerName = (GetLexerNameFn) dlsym(lib, "GetLexerName");
    pLexerNameFromID = (LexerNameFromIDFn) dlsym(lib, "LexerNameFromID");
    pGetLibraryPropertyNames =
        (GetLibraryPropertyNamesFn) dlsym(lib, "GetLibraryPropertyNames");
    pSetLibraryProperty = (SetLibraryPropertyFn) dlsym(lib, "SetLibraryProperty");
    pGetNameSpace = (GetNameSpaceFn) dlsym(lib, "GetNameSpace");
#endif
    if (!pCreateLexer || !pGetLexerCount || !pGetLexerName) {
        fprintf(stderr, "not a Lexilla-compatible library\n");
        return 1;
    }

    printf("catalogue: %d lexers, namespace \"%s\"\n",
           pGetLexerCount(), pGetNameSpace ? pGetNameSpace() : "");
    char namebuf[64];
    if (pGetLexerName(0, namebuf, sizeof namebuf) && namebuf[0])
        printf("first entry: %s\n", namebuf);

    /* -- create, configure -- */
    void *lexer = pCreateLexer(lexer_name);
    if (!lexer) {
        fprintf(stderr, "no lexer named %s\n", lexer_name);
        return 1;
    }
    ILexer5VTable *vt = *(ILexer5VTable **)lexer;
    (void) vt->Version(lexer);

    Sci_Position rc = vt->WordListSet(lexer, 0, "int return void char if else");
    printf("lexer: %s, id %d (word list set: %ld)\n",
           vt->GetName(lexer), vt->GetIdentifier(lexer), (long) rc);
    vt->PropertySet(lexer, "fold", "1");
    (void) pSetLibraryProperty; (void) pGetLibraryPropertyNames; (void) pGetLexerName; (void) pLexerNameFromID;

    /* -- a document to style -- */
    static const char sample[] =
        "int main() {\n    // a comment\n    return 0;\n}\n";
    char *text = (char *) sample;
    Sci_Position len = (Sci_Position) sizeof sample - 1;
    if (file) {
        text = read_file(file, &len);
        if (!text) {
            fprintf(stderr, "cannot read %s\n", file);
            return 1;
        }
    }

    size_t max_lines = 1;
    for (Sci_Position i = 0; i < len; i++)
        if (text[i] == '\n') max_lines++;
    HostDocument doc;
    doc.vt = &kDocVTable;
    doc.text = text;
    doc.len = len;
    doc.styles = calloc((size_t) len + 1, 1);
    doc.levels = calloc(max_lines + 1, sizeof(int));
    doc.line_states = calloc(max_lines + 1, sizeof(int));
    doc.line_starts = calloc(max_lines + 2, sizeof(Sci_Position));
    doc.line_count = 1;
    doc.line_starts[0] = 0;
    for (Sci_Position i = 0; i < len; i++)
        if (text[i] == '\n')
            doc.line_starts[doc.line_count++] = i + 1;
    if (doc.line_starts[doc.line_count - 1] != len)
        doc.line_starts[doc.line_count++] = len;
    doc.style_pos = 0;

    /* -- style and fold the whole document -- */
    vt->Lex(lexer, 0, len, 0, &doc);
    vt->Fold(lexer, 0, len, 0, &doc);

    for (size_t line = 0; line < doc.line_count; line++) {
        Sci_Position start = doc.line_starts[line];
        Sci_Position end = line + 1 < doc.line_count
                               ? doc.line_starts[line + 1]
                               : len;
        printf("line %zu: state=%d level=%#010x | ", line,
               doc.line_states[line], doc.levels[line]);
        Sci_Position pos = start;
        while (pos < end) {
            int style = doc.styles[pos];
            Sci_Position run = pos;
            while (run < end && doc.styles[run] == style) run++;
            const char *nm = vt->NameOfStyle(lexer, style);
            printf("%s\"%.*s\" ", nm ? nm : "?", (int) (run - pos),
                   text + pos);
            pos = run;
        }
        printf("\n");
    }

    vt->Release(lexer);
    return 0;
}
