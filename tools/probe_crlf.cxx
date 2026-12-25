// CRLF probe: does the REFERENCE lexer style the `\r` of every `\r\n`
// pair the same as its `\n`? The campaign's `crlf-r-n-style` check,
// applied to the reference directly (classification oracle).
//
// Usage: probe_crlf <lexer> <kw0>..<kwN|-> <props> <text-file>
// (the text file should already be the CRLF twin)
#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"

// Resolve a configuration argument: '@<path>' loads the file, anything
// else is the literal value (mirrored in probe_per_line.cxx,
// probe_window.cxx and reference_dump.cpp) — the campaign keyword lists
// are longer than some shells will pass as one argument.
static std::string resolve_arg(const char *arg) {
        if (arg[0] == '@') {
                std::ifstream f(arg + 1, std::ios::binary);
                std::stringstream ss;
                ss << f.rdbuf();
                return ss.str();
        }
        return arg;
}

static void apply_config(ILexer5 *plexer, char **argv, int &i, int nwl) {
        for (int wl = 0; wl < nwl; wl++) {
                if (strcmp(argv[i], "-") != 0) {
                        plexer->WordListSet(wl, resolve_arg(argv[i]).c_str());
                }
                i++;
        }
        if (strcmp(argv[i], "-") != 0) {
                std::string props = argv[i];
                size_t pos = 0;
                while (pos < props.size()) {
                        size_t semi = props.find(';', pos);
                        std::string pair = props.substr(pos, semi == std::string::npos ? std::string::npos : semi - pos);
                        pos = (semi == std::string::npos) ? props.size() : semi + 1;
                        size_t eq = pair.find('=');
                        if (eq != std::string::npos) {
                                plexer->PropertySet(pair.substr(0, eq).c_str(), pair.substr(eq + 1).c_str());
                        }
                }
        }
        i++;
}

int main(int argc, char *argv[]) {
        if (argc < 5) {
                fprintf(stderr, "usage: %s <lexer> <kw0>..<kwN|-> <props> <text-file>\n", argv[0]);
                return 1;
        }
        const int nwl = argc - 4;
        std::ifstream f(argv[argc - 1], std::ios::binary);
        std::stringstream ss;
        ss << f.rdbuf();
        const std::string text = ss.str();

        ILexer5 *lexer = CreateLexer(argv[1]);
        {
                int i = 2;
                apply_config(lexer, argv, i, nwl);
        }
        TestDocument doc;
        doc.Set(text);
        lexer->Lex(0, text.size(), 0, &doc);

        int splits = 0;
        int pairs = 0;
        int firstSplit = -1;
        int prevStyle = -1;
        for (Sci_PositionU pos = 0; pos < text.size(); pos++) {
                const int style = static_cast<unsigned char>(doc.StyleAt(pos));
                const char ch = text[pos];
                if (ch == '\n') {
                        pairs++;
                        if (style != prevStyle) {
                                if (firstSplit < 0) {
                                        firstSplit = static_cast<int>(pos);
                                }
                                splits++;
                        }
                }
                prevStyle = style;
        }
        printf("%s: %d crlf pairs, %d \\r/\\n style splits", argv[1], pairs, splits);
        if (firstSplit >= 0) {
                printf(" (first at byte %d: %d then %d)", firstSplit,
                       static_cast<unsigned char>(doc.StyleAt(firstSplit - 1)),
                       static_cast<unsigned char>(doc.StyleAt(firstSplit)));
        }
        printf("\n");
        return 0;
}
