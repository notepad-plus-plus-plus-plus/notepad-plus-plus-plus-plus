// notepadrust-syntax differential fixture harness.
//
// Drives the original C++ Lexilla lexers exactly like a Scintilla host:
// CreateLexer, WordListSet for slots 0..3, PropertySet, Lex, and Fold (when
// the `fold` property is set), then dumps the styled bytes and the fold
// levels of the document. tools/generate_fixtures.py compiles this file
// together with the reference lexlib and lexer sources and stores its output
// as the expected side of the differential fixtures.
//
// Usage: reference_dump <lexer> <kw0> <kw1> <kw2> <kw3> <props> <text-file>
// A word list or the property string may be "-" to leave it unset; the
// property string uses `key=value` pairs separated by `;`. A word list
// (or the props string) may also be '@<path>' to load a file's contents —
// the campaign keyword lists are longer than some shells will pass as
// one argument.

#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"

#include <stdexcept>

// Resolve a configuration argument: '@<path>' loads the file, anything
// else is the literal value (mirrors `probe_per_line`).
static std::string resolve_arg(const char *arg) {
        if (arg[0] == '@') {
                std::ifstream f(arg + 1, std::ios::binary);
                std::ostringstream buffer;
                buffer << f.rdbuf();
                return buffer.str();
        }
        return arg;
}

// Out-of-range fold-level accesses fall back to the base fold level, the
// same value `TestDocument::SetLevel` returns for its own out-of-range
// guard. Upstream lexers exercise these paths: the Lexilla 5.6.0 BibTeX
// colouriser reads one line past the document end, and the COBOL folder
// writes the level of `lineCurrent - 1` at the first line, where the
// reference `TestDocument` vectors would throw std::out_of_range and abort
// the harness before any output.
class BibTeXSafeTestDocument : public TestDocument {
public:
        int SCI_METHOD GetLevel(Sci_Position line) const override {
                try {
                        return TestDocument::GetLevel(line);
                } catch (const std::out_of_range&) {
                        return 0x400;
                }
        }
        int SCI_METHOD SetLevel(Sci_Position line, int level) override {
                try {
                        return TestDocument::SetLevel(line, level);
                } catch (const std::out_of_range&) {
                        return 0x400;
                }
        }
};

int main(int argc, char *argv[]) {
        if (argc != 8 && argc != 12) {
                fprintf(stderr, "usage: %s <lexer> <kw0> <kw1> <kw2> <kw3> <props> <text-file>\n", argv[0]);
                fprintf(stderr, "   or: %s <lexer> <kw0> ... <kw7> <props> <text-file>\n", argv[0]);
                return 1;
        }
        const int wordLists = (argc == 12) ? 8 : 4;

        Scintilla::ILexer5 *plexer = CreateLexer(argv[1]);
        if (!plexer) {
                fprintf(stderr, "no lexer named '%s'\n", argv[1]);
                return 1;
        }

        for (int wl = 0; wl < wordLists; wl++) {
                if (strcmp(argv[2 + wl], "-") != 0) {
                        plexer->WordListSet(wl, resolve_arg(argv[2 + wl]).c_str());
                }
        }

        const std::string props = resolve_arg(argv[2 + wordLists]);
        if (props != "-") {
                std::istringstream stream(props);
                std::string pair;
                while (std::getline(stream, pair, ';')) {
                        if (pair.empty()) {
                                continue;
                        }
                        const size_t equals = pair.find('=');
                        if (equals == std::string::npos) {
                                continue;
                        }
                        plexer->PropertySet(pair.substr(0, equals).c_str(), pair.substr(equals + 1).c_str());
                }
        }

        std::ifstream textFile(argv[3 + wordLists], std::ios::binary);
        std::ostringstream buffer;
        buffer << textFile.rdbuf();
        const std::string text = buffer.str();

        BibTeXSafeTestDocument document;
        document.Set(text);

        plexer->Lex(0, document.Length(), 0, &document);
        if (props.find("fold=1") != std::string::npos) {
                plexer->Fold(0, document.Length(), 0, &document);
        }

        printf("styles:%lld\n", static_cast<long long>(document.Length()));
        for (Sci_Position pos = 0; pos < document.Length(); pos++) {
                printf("%s%d", pos ? "," : "", static_cast<unsigned char>(document.StyleAt(pos)));
        }
        printf("\n");

        if (props.find("fold=1") != std::string::npos) {
                printf("levels:%lld\n", static_cast<long long>(document.MaxLine()));
                for (Sci_Position line = 0; line < document.MaxLine(); line++) {
                        printf("%s%d", line ? "," : "", document.GetLevel(line));
                }
                printf("\n");
        }

        plexer->Release();
        return 0;
}
