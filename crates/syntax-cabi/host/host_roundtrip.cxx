// C++ host round-trip for the Lexilla-compatible C ABI.
//
// A real C++ host loads the shared library produced by this crate
// (Lexilla.dll on Windows, liblexilla.so elsewhere), resolves the Lexilla
// entry points, and drives a lexer through the ILexer5 virtual interface
// over a host-implemented IDocument. This closes the "runtime verification
// against a C++ host" gap in the README: it proves the object layout, the
// vtable order and the calling convention under a real C++ compiler's
// virtual dispatch, on the delivery platform.
//
// The interface declarations below are transcribed verbatim from the
// bundled reference headers the ABI mirrors: Scintilla's Sci_Position.h and
// ILexer.h and Lexilla's Lexilla.h (Lexilla 5.6.0). Only the
// [[deprecated]] marker on LexerNameFromIDFn is dropped: this host tests
// that legacy entry point deliberately. The style and fold expectations are
// the byte-exact outputs the differential fixtures lock on the same texts.
//
// Build and run:
//
//   Linux:   g++ -std=c++17 -Wall -Wextra host_roundtrip.cxx -ldl -o host_roundtrip
//            ./host_roundtrip ../../../target/debug/libLexilla.so
//   Windows: cl /nologo /std:c++17 /EHsc /W4 host_roundtrip.cxx   (VS dev shell)
//            host_roundtrip.exe ..\..\..\target\debug\Lexilla.dll
//
// CI runs it on both platforms (see .github/workflows/ci.yml). Exit code 0
// is success; a failing check prints the failing expression and returns 1.

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <vector>

#if defined(_WIN32)
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
typedef HMODULE LibraryHandle;
static LibraryHandle OpenLibrary(const char *path) noexcept {
	return LoadLibraryA(path);
}
template <typename Fn>
static Fn LibrarySymbol(LibraryHandle lib, const char *name) noexcept {
	return reinterpret_cast<Fn>(reinterpret_cast<void *>(GetProcAddress(lib, name)));
}
#else
#include <dlfcn.h>
typedef void *LibraryHandle;
static LibraryHandle OpenLibrary(const char *path) noexcept {
	return dlopen(path, RTLD_NOW);
}
template <typename Fn>
static Fn LibrarySymbol(LibraryHandle lib, const char *name) noexcept {
	return reinterpret_cast<Fn>(dlsym(lib, name));
}
#endif

// ---------------------------------------------------------------------------
// Interface declarations (transcribed from Scintilla Sci_Position.h)
// ---------------------------------------------------------------------------

typedef ptrdiff_t Sci_Position;
typedef size_t Sci_PositionU;

#ifdef _WIN32
#define SCI_METHOD __stdcall
#else
#define SCI_METHOD
#endif

// ---------------------------------------------------------------------------
// Interface declarations (transcribed from Scintilla ILexer.h)
// ---------------------------------------------------------------------------

namespace Scintilla {

class IDocument {
public:
	virtual int SCI_METHOD Version() const = 0;
	virtual void SCI_METHOD SetErrorStatus(int status) = 0;
	virtual Sci_Position SCI_METHOD Length() const = 0;
	virtual void SCI_METHOD GetCharRange(char *buffer, Sci_Position position, Sci_Position lengthRetrieve) const = 0;
	virtual char SCI_METHOD StyleAt(Sci_Position position) const = 0;
	virtual Sci_Position SCI_METHOD LineFromPosition(Sci_Position position) const = 0;
	virtual Sci_Position SCI_METHOD LineStart(Sci_Position line) const = 0;
	virtual int SCI_METHOD GetLevel(Sci_Position line) const = 0;
	virtual int SCI_METHOD SetLevel(Sci_Position line, int level) = 0;
	virtual int SCI_METHOD GetLineState(Sci_Position line) const = 0;
	virtual int SCI_METHOD SetLineState(Sci_Position line, int state) = 0;
	virtual void SCI_METHOD StartStyling(Sci_Position position) = 0;
	virtual bool SCI_METHOD SetStyleFor(Sci_Position length, char style) = 0;
	virtual bool SCI_METHOD SetStyles(Sci_Position length, const char *styles) = 0;
	virtual void SCI_METHOD DecorationSetCurrentIndicator(int indicator) = 0;
	virtual void SCI_METHOD DecorationFillRange(Sci_Position position, int value, Sci_Position fillLength) = 0;
	virtual void SCI_METHOD ChangeLexerState(Sci_Position start, Sci_Position end) = 0;
	virtual int SCI_METHOD CodePage() const = 0;
	virtual bool SCI_METHOD IsDBCSLeadByte(char ch) const = 0;
	virtual const char * SCI_METHOD BufferPointer() = 0;
	virtual int SCI_METHOD GetLineIndentation(Sci_Position line) = 0;
	virtual Sci_Position SCI_METHOD LineEnd(Sci_Position line) const = 0;
	virtual Sci_Position SCI_METHOD GetRelativePosition(Sci_Position positionStart, Sci_Position characterOffset) const = 0;
	virtual int SCI_METHOD GetCharacterAndWidth(Sci_Position position, Sci_Position *pWidth) const = 0;
};

class ILexer4 {
public:
	virtual int SCI_METHOD Version() const = 0;
	virtual void SCI_METHOD Release() = 0;
	virtual const char * SCI_METHOD PropertyNames() = 0;
	virtual int SCI_METHOD PropertyType(const char *name) = 0;
	virtual const char * SCI_METHOD DescribeProperty(const char *name) = 0;
	virtual Sci_Position SCI_METHOD PropertySet(const char *key, const char *val) = 0;
	virtual const char * SCI_METHOD DescribeWordListSets() = 0;
	virtual Sci_Position SCI_METHOD WordListSet(int n, const char *wl) = 0;
	virtual void SCI_METHOD Lex(Sci_PositionU startPos, Sci_Position lengthDoc, int initStyle, IDocument *pAccess) = 0;
	virtual void SCI_METHOD Fold(Sci_PositionU startPos, Sci_Position lengthDoc, int initStyle, IDocument *pAccess) = 0;
	virtual void * SCI_METHOD PrivateCall(int operation, void *pointer) = 0;
	virtual int SCI_METHOD LineEndTypesSupported() = 0;
	virtual int SCI_METHOD AllocateSubStyles(int styleBase, int numberStyles) = 0;
	virtual int SCI_METHOD SubStylesStart(int styleBase) = 0;
	virtual int SCI_METHOD SubStylesLength(int styleBase) = 0;
	virtual int SCI_METHOD StyleFromSubStyle(int subStyle) = 0;
	virtual int SCI_METHOD PrimaryStyleFromStyle(int style) = 0;
	virtual void SCI_METHOD FreeSubStyles() = 0;
	virtual void SCI_METHOD SetIdentifiers(int style, const char *identifiers) = 0;
	virtual int SCI_METHOD DistanceToSecondaryStyles() = 0;
	virtual const char * SCI_METHOD GetSubStyleBases() = 0;
	virtual int SCI_METHOD NamedStyles() = 0;
	virtual const char * SCI_METHOD NameOfStyle(int style) = 0;
	virtual const char * SCI_METHOD TagsOfStyle(int style) = 0;
	virtual const char * SCI_METHOD DescriptionOfStyle(int style) = 0;
};

class ILexer5 : public ILexer4 {
public:
	virtual const char * SCI_METHOD GetName() = 0;
	virtual int SCI_METHOD  GetIdentifier() = 0;
	virtual const char * SCI_METHOD PropertyGet(const char *key) = 0;
};

}

// ---------------------------------------------------------------------------
// Entry point declarations (transcribed from Lexilla.h)
// ---------------------------------------------------------------------------

using Scintilla::ILexer5;

#ifdef _WIN32
#define LEXILLA_CALL __stdcall
#else
#define LEXILLA_CALL
#endif

typedef ILexer5 *(*LexerFactoryFunction)(void);

typedef int (LEXILLA_CALL *GetLexerCountFn)(void);
typedef void (LEXILLA_CALL *GetLexerNameFn)(unsigned int Index, char *name, int buflength);
typedef LexerFactoryFunction(LEXILLA_CALL *GetLexerFactoryFn)(unsigned int Index);
typedef ILexer5 *(LEXILLA_CALL *CreateLexerFn)(const char *name);
typedef const char *(LEXILLA_CALL *LexerNameFromIDFn)(int identifier);
typedef const char *(LEXILLA_CALL *GetLibraryPropertyNamesFn)(void);
typedef void (LEXILLA_CALL *SetLibraryPropertyFn)(const char *key, const char *value);
typedef const char *(LEXILLA_CALL *GetNameSpaceFn)(void);

// ---------------------------------------------------------------------------
// Host document
// ---------------------------------------------------------------------------

/// In-memory IDocument for the round trip, mirroring the reference
/// TestDocument.cxx model: text, a parallel style array, computed line
/// starts, and per-line state and level arrays (levels start at
/// SC_FOLDLEVELBASE). GetRelativePosition/GetCharacterAndWidth use byte
/// semantics, sufficient for the ASCII round-trip texts.
class HostDocument final : public Scintilla::IDocument {
	std::vector<char> text_;
	std::vector<char> styles_;
	std::vector<Sci_Position> lineStarts_;
	std::vector<int> lineStates_;
	std::vector<int> levels_;
	Sci_Position endStyled_ = 0;

public:
	explicit HostDocument(const char *text) {
		const size_t length = std::strlen(text);
		text_.assign(text, text + length);
		styles_.assign(length + 1, 0);
		lineStarts_.push_back(0);
		for (size_t pos = 0; pos < length; pos++) {
			if (text_[pos] == '\n') {
				lineStarts_.push_back(static_cast<Sci_Position>(pos) + 1);
			}
		}
		lineStates_.assign(lineStarts_.size(), 0);
		levels_.assign(lineStarts_.size(), 0x400); // SC_FOLDLEVELBASE
	}

	int SCI_METHOD Version() const override {
		return 2; // dvRelease4
	}
	void SCI_METHOD SetErrorStatus(int) override {
		// The round trip never expects an error status.
	}
	Sci_Position SCI_METHOD Length() const override {
		return static_cast<Sci_Position>(text_.size());
	}
	void SCI_METHOD GetCharRange(char *buffer, Sci_Position position, Sci_Position lengthRetrieve) const override {
		const Sci_Position start = position < 0 ? 0 : position;
		const Sci_Position available = Length() - start;
		const Sci_Position take = lengthRetrieve < available ? lengthRetrieve : available;
		if (take > 0) {
			std::memcpy(buffer, text_.data() + start, static_cast<size_t>(take));
		}
	}
	char SCI_METHOD StyleAt(Sci_Position position) const override {
		if (position < 0 || position >= Length()) {
			return 0;
		}
		return styles_[static_cast<size_t>(position)];
	}
	Sci_Position SCI_METHOD LineFromPosition(Sci_Position position) const override {
		if (position >= Length()) {
			return static_cast<Sci_Position>(lineStarts_.size()) - 1;
		}
		// First line start at or after the position, then step back onto the
		// line containing it (a position exactly at a line start belongs to
		// that line).
		const auto it = std::lower_bound(lineStarts_.begin(), lineStarts_.end(), position);
		Sci_Position line = it - lineStarts_.begin();
		if (*it > position) {
			line--;
		}
		return line;
	}
	Sci_Position SCI_METHOD LineStart(Sci_Position line) const override {
		if (line < 0) {
			return 0;
		}
		if (line >= static_cast<Sci_Position>(lineStarts_.size())) {
			return Length();
		}
		return lineStarts_[static_cast<size_t>(line)];
	}
	int SCI_METHOD GetLevel(Sci_Position line) const override {
		if (line < 0 || line >= static_cast<Sci_Position>(levels_.size())) {
			return 0x400;
		}
		return levels_[static_cast<size_t>(line)];
	}
	int SCI_METHOD SetLevel(Sci_Position line, int level) override {
		if (line >= 0 && line < static_cast<Sci_Position>(levels_.size())) {
			levels_[static_cast<size_t>(line)] = level;
		}
		return level;
	}
	int SCI_METHOD GetLineState(Sci_Position line) const override {
		if (line < 0 || line >= static_cast<Sci_Position>(lineStates_.size())) {
			return 0;
		}
		return lineStates_[static_cast<size_t>(line)];
	}
	int SCI_METHOD SetLineState(Sci_Position line, int state) override {
		if (line >= 0 && line < static_cast<Sci_Position>(lineStates_.size())) {
			lineStates_[static_cast<size_t>(line)] = state;
		}
		return state;
	}
	void SCI_METHOD StartStyling(Sci_Position position) override {
		endStyled_ = position;
	}
	bool SCI_METHOD SetStyleFor(Sci_Position length, char style) override {
		const size_t start = static_cast<size_t>(endStyled_);
		for (Sci_Position i = 0; i < length; i++) {
			styles_[start + static_cast<size_t>(i)] = style;
		}
		endStyled_ += length;
		return true;
	}
	bool SCI_METHOD SetStyles(Sci_Position length, const char *styles) override {
		const size_t start = static_cast<size_t>(endStyled_);
		std::memcpy(styles_.data() + start, styles, static_cast<size_t>(length));
		endStyled_ += length;
		return true;
	}
	void SCI_METHOD DecorationSetCurrentIndicator(int) override {
	}
	void SCI_METHOD DecorationFillRange(Sci_Position, int, Sci_Position) override {
	}
	void SCI_METHOD ChangeLexerState(Sci_Position, Sci_Position) override {
	}
	int SCI_METHOD CodePage() const override {
		return 65001;
	}
	bool SCI_METHOD IsDBCSLeadByte(char) const override {
		return false;
	}
	const char * SCI_METHOD BufferPointer() override {
		return text_.data();
	}
	int SCI_METHOD GetLineIndentation(Sci_Position line) override {
		const Sci_Position start = LineStart(line);
		const Sci_Position end = LineEnd(line);
		int indent = 0;
		for (Sci_Position i = start; i < end; i++) {
			const char ch = text_[static_cast<size_t>(i)];
			if (ch == ' ' || ch == '\t') {
				indent += ch == '\t' ? 8 : 1;
			} else {
				break;
			}
		}
		return indent;
	}
	Sci_Position SCI_METHOD LineEnd(Sci_Position line) const override {
		const Sci_Position maxLine = static_cast<Sci_Position>(lineStarts_.size()) - 1;
		if (line == maxLine || line == maxLine + 1) {
			return Length();
		}
		Sci_Position position = LineStart(line + 1) - 1;
		if (position > LineStart(line) && text_[static_cast<size_t>(position - 1)] == '\r') {
			position--;
		}
		return position;
	}
	Sci_Position SCI_METHOD GetRelativePosition(Sci_Position positionStart, Sci_Position characterOffset) const override {
		Sci_Position pos = positionStart;
		if (characterOffset < 0) {
			Sci_Position offset = characterOffset;
			while (offset < 0) {
				if (pos <= 0) {
					return -1;
				}
				pos--;
				offset++;
			}
			return pos;
		}
		Sci_Position offset = characterOffset;
		while (offset > 0 && pos < Length()) {
			pos++;
			offset--;
		}
		return pos;
	}
	int SCI_METHOD GetCharacterAndWidth(Sci_Position position, Sci_Position *pWidth) const override {
		if (position < 0 || position >= Length()) {
			if (pWidth) {
				*pWidth = 1;
			}
			return '\0';
		}
		if (pWidth) {
			*pWidth = 1;
		}
		return static_cast<unsigned char>(text_[static_cast<size_t>(position)]);
	}
};

// ---------------------------------------------------------------------------
// Checks
// ---------------------------------------------------------------------------

#define CHECK(cond)                                                            \
	do {                                                                  \
		if (!(cond)) {                                                 \
			std::fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__,     \
				     __LINE__, #cond);                         \
			return 1;                                              \
		}                                                             \
	} while (0)

static bool CheckStyles(const HostDocument &doc, const char *text,
			const signed char *expected, size_t length, const char *what) {
	for (size_t i = 0; i < length; i++) {
		const char actual = doc.StyleAt(static_cast<Sci_Position>(i));
		if (actual != expected[i]) {
			std::fprintf(stderr,
				     "FAIL %s: style at byte %zu ('%c') is %d, expected %d\n",
				     what, i, text[i], actual, expected[i]);
			return false;
		}
	}
	return true;
}

static bool CheckLevel(const HostDocument &doc, Sci_Position line, int expected,
		       const char *what) {
	const int actual = doc.GetLevel(line);
	if (actual != expected) {
		std::fprintf(stderr, "FAIL %s: level of line %lld is %#010x, expected %#010x\n",
			     what, static_cast<long long>(line), actual, expected);
		return false;
	}
	return true;
}

static bool RoundTripCpp(CreateLexerFn createLexer) {
	ILexer5 *const lexer = createLexer("cpp");
	if (lexer == nullptr) {
		std::fprintf(stderr, "FAIL cpp round trip: CreateLexer(\"cpp\") returned null\n");
		return false;
	}
	static const char text[] = "int main() {\n    return 0;\n}\n";
	static const signed char expected[] = {
		5, 5, 5, 0, 11, 11, 11, 11, 10, 10, 0, 10, 0,
		0, 0, 0, 0, 5, 5, 5, 5, 5, 5, 0, 4, 10, 0,
		10, 0,
	};
	HostDocument doc(text);
	if (lexer->WordListSet(0, "int return") != 0) {
		std::fprintf(stderr, "FAIL cpp round trip: WordListSet rejected\n");
		lexer->Release();
		return false;
	}
	if (lexer->PropertySet("fold", "1") != 0) {
		std::fprintf(stderr, "FAIL cpp round trip: PropertySet(fold) rejected\n");
		lexer->Release();
		return false;
	}
	lexer->Lex(0, doc.Length(), 0, &doc);
	const bool styles = CheckStyles(doc, text, expected, sizeof(text) - 1, "cpp round trip");
	lexer->Fold(0, doc.Length(), 0, &doc);
	const bool levels =
		CheckLevel(doc, 0, 0x04012400, "cpp round trip") &&
		CheckLevel(doc, 1, 0x04010401, "cpp round trip") &&
		CheckLevel(doc, 2, 0x04000401, "cpp round trip") &&
		CheckLevel(doc, 3, 0x04001400, "cpp round trip");
	lexer->Release();
	return styles && levels;
}

static bool RoundTripPython(CreateLexerFn createLexer) {
	ILexer5 *const lexer = createLexer("python");
	if (lexer == nullptr) {
		std::fprintf(stderr, "FAIL python round trip: CreateLexer(\"python\") returned null\n");
		return false;
	}
	static const char text[] = "def f(x):\n    return x + 1\n";
	static const signed char expected[] = {
		5, 5, 5, 0, 9, 10, 11, 10, 10, 0,
		0, 0, 0, 0, 5, 5, 5, 5, 5, 5, 0, 11, 0, 10, 0, 2, 0,
	};
	HostDocument doc(text);
	if (lexer->WordListSet(0, "def return") != 0) {
		std::fprintf(stderr, "FAIL python round trip: WordListSet rejected\n");
		lexer->Release();
		return false;
	}
	if (lexer->PropertySet("fold", "1") != 0) {
		std::fprintf(stderr, "FAIL python round trip: PropertySet(fold) rejected\n");
		lexer->Release();
		return false;
	}
	lexer->Lex(0, doc.Length(), 0, &doc);
	const bool styles = CheckStyles(doc, text, expected, sizeof(text) - 1, "python round trip");
	lexer->Fold(0, doc.Length(), 0, &doc);
	const bool levels =
		CheckLevel(doc, 0, 0x00002400, "python round trip") &&
		CheckLevel(doc, 1, 0x00000404, "python round trip") &&
		CheckLevel(doc, 2, 0x00000404, "python round trip");
	lexer->Release();
	return styles && levels;
}

int main(int argc, char **argv) {
	if (argc != 2) {
		std::fprintf(stderr, "usage: host_roundtrip <Lexilla shared library path>\n");
		return 2;
	}
	LibraryHandle lib = OpenLibrary(argv[1]);
	if (lib == nullptr) {
		std::fprintf(stderr, "FAIL: cannot load %s\n", argv[1]);
		return 1;
	}
	const GetLexerCountFn getLexerCount = LibrarySymbol<GetLexerCountFn>(lib, "GetLexerCount");
	const GetLexerNameFn getLexerName = LibrarySymbol<GetLexerNameFn>(lib, "GetLexerName");
	const GetLexerFactoryFn getLexerFactory = LibrarySymbol<GetLexerFactoryFn>(lib, "GetLexerFactory");
	const CreateLexerFn createLexer = LibrarySymbol<CreateLexerFn>(lib, "CreateLexer");
	const LexerNameFromIDFn lexerNameFromID = LibrarySymbol<LexerNameFromIDFn>(lib, "LexerNameFromID");
	const GetLibraryPropertyNamesFn getLibraryPropertyNames =
		LibrarySymbol<GetLibraryPropertyNamesFn>(lib, "GetLibraryPropertyNames");
	const SetLibraryPropertyFn setLibraryProperty =
		LibrarySymbol<SetLibraryPropertyFn>(lib, "SetLibraryProperty");
	const GetNameSpaceFn getNameSpace = LibrarySymbol<GetNameSpaceFn>(lib, "GetNameSpace");
	CHECK(getLexerCount && getLexerName && getLexerFactory && createLexer &&
	      lexerNameFromID && getLibraryPropertyNames && setLibraryProperty && getNameSpace);

	CHECK(std::strcmp(getNameSpace(), "lexilla") == 0);
	CHECK(getLibraryPropertyNames() != nullptr && getLibraryPropertyNames()[0] == '\0');
	setLibraryProperty("roundtrip", "1"); // no-op in the reference; must not crash

	const int count = getLexerCount();
	CHECK(count == 138); // the full upstream catalogue including aliases

	// CreateLexer by name for every catalogue entry, identity round trip.
	char name[64];
	for (int i = 0; i < count; i++) {
		getLexerName(static_cast<unsigned int>(i), name, static_cast<int>(sizeof(name)));
		CHECK(name[0] != '\0');
		ILexer5 *const lexer = createLexer(name);
		CHECK(lexer != nullptr);
		CHECK(lexer->Version() == 3); // lvRelease5
		CHECK(std::strcmp(lexer->GetName(), name) == 0);
		CHECK(lexer->GetIdentifier() > 0);
		lexer->Release();
	}

	// GetLexerFactory must cover every catalogue entry too (the regression
	// this host caught from C++: an 18-entry thunk table behind 138 slots).
	for (int i = 0; i < count; i++) {
		const LexerFactoryFunction factory = getLexerFactory(static_cast<unsigned int>(i));
		CHECK(factory != nullptr);
		ILexer5 *const lexer = factory();
		CHECK(lexer != nullptr);
		getLexerName(static_cast<unsigned int>(i), name, static_cast<int>(sizeof(name)));
		CHECK(std::strcmp(lexer->GetName(), name) == 0);
		lexer->Release();
	}
	CHECK(getLexerFactory(static_cast<unsigned int>(count)) == nullptr);

	CHECK(std::strcmp(lexerNameFromID(3), "cpp") == 0); // SCLEX_CPP
	CHECK(lexerNameFromID(9999) == nullptr);
	CHECK(createLexer("nosuchlexer") == nullptr);

	CHECK(RoundTripCpp(createLexer));
	CHECK(RoundTripPython(createLexer));

	std::printf("host round trip: OK (%d lexers, 8 entry points, "
		    "cpp + python styling and folding verified)\n",
		    count);
	return 0;
}
