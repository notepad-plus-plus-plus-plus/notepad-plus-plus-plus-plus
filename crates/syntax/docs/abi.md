# The C ABI (Lexilla-compatible)

The `notepadrust-syntax-cabi` crate builds the engine as a drop-in
replacement for the classic lexer library: the same eight protocol
symbols, the same `ILexer5` object protocol, the same module names and
`SCLEX_*` identifiers, the same style numbers. A host written against
the reference library loads ours instead — no recompilation, no code
changes. This is verified in CI on Linux, Windows and macOS by an
independent C++ host (`crates/syntax-cabi/host/host_roundtrip.cxx`)
and exercised from C by the example host
(`examples/c-host/main.c`, ~200 lines, no headers needed).

## Artifacts

| Platform | Dynamic | Static |
| --- | --- | --- |
| Linux | `libLexilla.so` | `libnotepadrust_syntax_cabi.a` |
| Windows | `Lexilla.dll` | `notepadrust_syntax_cabi.lib` |
| macOS | `libLexilla.dylib` | `libnotepadrust_syntax_cabi.a` |

`cargo build -p notepadrust-syntax-cabi` produces both (`cdylib` +
`staticlib` + `rlib` for Rust hosts). The library has no third-party
runtime dependencies; link it like the reference.

## The eight protocol symbols

```c
void *       CreateLexer(const char *name);          /* null when unknown */
int          GetLexerCount(void);                   /* 139: the frozen catalogue */
int          GetLexerName(unsigned int index,       /* writes name[0..buflength),
                      char *name, int buflength);       *name cleared first;
                                                        written only when
                                                        buflength > name length */
void *      (*GetLexerFactory(unsigned int index))(void);
const char  *LexerNameFromID(int identifier);       /* null when unknown */
const char  *GetLibraryPropertyNames(void);         /* "" — none defined */
intptr_t     SetLibraryProperty(const char *key, const char *value);
const char  *GetNameSpace(void);                    /* "lexilla" */
```

All symbols use the platform's default convention (`extern "system"`:
`stdcall` on 32-bit Windows, C elsewhere). `GetLexerFactory` returns a
zero-argument factory thunk per catalogue entry (unlike the reference,
whose `LexerSimple` modules carry none — an additive difference).

## The ILexer5 object protocol

`CreateLexer` returns an object whose first member is its vtable —
28 slots in the exact `ILexer.h` order. The full declaration is
transcribed in `examples/c-host/main.c`; the order:

| # | Method | # | Method |
| --- | --- | --- | --- |
| 0 | `Version` | 14 | `SubStylesLength` |
| 1 | `Release` | 15 | `StyleFromSubStyle` |
| 2 | `PropertyNames` | 16 | `PrimaryStyleFromStyle` |
| 3 | `PropertyType` | 17 | `FreeSubStyles` |
| 4 | `DescribeProperty` | 18 | `SetIdentifiers` |
| 5 | `PropertySet` | 19 | `DistanceToSecondaryStyles` |
| 6 | `DescribeWordListSets` | 20 | `GetSubStyleBases` |
| 7 | `WordListSet` | 21 | `NamedStyles` |
| 8 | `Lex` | 22 | `NameOfStyle` |
| 9 | `Fold` | 23 | `TagsOfStyle` |
| 10 | `PrivateCall` | 24 | `DescriptionOfStyle` |
| 11 | `LineEndTypesSupported` | 25 | `GetName` |
| 12 | `AllocateSubStyles` | 26 | `GetIdentifier` |
| 13 | `SubStylesStart` | 27 | `PropertyGet` |

Call `Release` exactly once when done (it frees the object). One
object per document; objects are not internally synchronised — share
across threads only with your own locking, like the reference.

`Lex(startPos, lengthDoc, initStyle, pdoc)` and `Fold(...)` take the
host document pointer (`pdoc`) — see below — and the init-style rule
for incremental restarts is exactly the one in
[integration.md](integration.md).

## The host document (IDocument)

The host implements the other side: a C++-shaped object whose first
member is a vtable of 24 function pointers in the `ILexer.h`
`IDocument` order (character/style access, line geometry, levels,
line states, styling writes, decorations, code page — full
declarations in `examples/c-host/main.c` and in the adapter contract
of `crates/syntax-cabi/src/lib.rs`). Every method receives the object
pointer as its first argument. The engine calls only these methods —
it never touches host memory directly, and it is
`#![forbid(unsafe_code)]` inside the boundary; the audited `unsafe`
glue in this crate is exactly the vtable dispatch.

## Buffer lifetimes

- **Caller buffers**: `GetLexerName` writes into `name` only when
  `buflength` is larger than the name; `*name` is cleared first (the
  reference behaviour exactly).
- **Library buffers**: `LexerNameFromID` returns a pointer into a
  library-owned buffer **valid until the next `LexerNameFromID`
  call**; the vtable's `PropertyGet`/`DescribeProperty`/
  `PropertyNames`/`NameOfStyle`/... returns are valid until the next
  call **on that object** (per-object scratch). Copy if you need them
  longer.
- **Input strings** (`name`, `key`, `val`, word-list strings,
  identifiers) are consumed during the call — copied before any
  callback can invalidate them. You may free them on return.

## Drop-in usage, start to finish

```c
/* Linux; on Windows: LoadLibraryA / GetProcAddress, Lexilla.dll */
void *lib = dlopen("libLexilla.so", RTLD_NOW);
CreateLexerFn CreateLexer = dlsym(lib, "CreateLexer");

void *lexer = CreateLexer("cpp");            /* 139 names, reference order */
ILexer5VTable *vt = *(ILexer5VTable **)lexer; /* 28-slot vtable, order above */
vt->WordListSet(lexer, 0, "int return void");
vt->PropertySet(lexer, "fold", "1");
vt->Lex(lexer, 0, len, 0, &myDocument);      /* your IDocument */
vt->Fold(lexer, 0, len, 0, &myDocument);
vt->Release(lexer);
```

Run the complete version: `examples/c-host/main.c` (load, create,
configure, lex, fold, style-name dump, release), compiled and executed
in CI on all three platforms.

## Compatibility notes

- **The enumerable catalogue is frozen at the reference's 139.**
  `GetLexerCount`, `GetLexerName`, `LexerNameFromID` and the factory
  table are pinned to the frozen reference catalogue regardless of
  build features — the `extended` feature's first-party Rust-side
  lexers (ids from 200 up) never widen the enumerable surface. Under a
  feature-unified `extended` build, `CreateLexer` *by name* does reach
  the first-party lexers — an additive, non-enumerating difference a
  host only sees by asking for the extra names explicitly. Widening
  the enumerable C surface is the deliberately-designed additive
  **ABI v2** — the triggers, constraints and frozen-suite discipline
  are recorded in [abi-v2-decision.md](abi-v2-decision.md).
- `SetLibraryProperty` returns 0 (no library-wide properties are
  defined), matching the reference.
- The behaviour contract (byte-exact styles and fold levels against
  the compiled reference over the whole verification corpus) is
  enforced in CI; the porting notes and the reference's own
  instabilities are in [compatibility.md](compatibility.md).
