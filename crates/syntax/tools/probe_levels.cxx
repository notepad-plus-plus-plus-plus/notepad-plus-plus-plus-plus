// Levels-only probe: run the reference lexer whole-file and per-line
// (TestLexers.cxx protocol), print BOTH fold-level arrays unconditionally.
// Usage: probe_levels <lexer> <kw0> ... <kw8> <props> <text-file>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"

static void apply_config(ILexer5 *plexer, char **argv, int &i) {
        for (int wl = 0; wl < 9; wl++) {
                if (strcmp(argv[i], "-") != 0)
                        plexer->WordListSet(wl, argv[i]);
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
                        if (eq != std::string::npos)
                                plexer->PropertySet(pair.substr(0, eq).c_str(), pair.substr(eq + 1).c_str());
                }
        }
        i++;
}

int main(int argc, char *argv[]) {
        if (argc != 13) {
                fprintf(stderr, "usage: %s <lexer> <kw0> ... <kw8> <props> <text-file>\n", argv[0]);
                return 1;
        }
        std::ifstream f(argv[12], std::ios::binary);
        std::stringstream ss;
        ss << f.rdbuf();
        const std::string text = ss.str();

        ILexer5 *whole = CreateLexer(argv[1]);
        {
                int i = 2;
                apply_config(whole, argv, i);
        }
        TestDocument docWhole;
        docWhole.Set(text);
        whole->Lex(0, text.size(), 0, &docWhole);
        whole->Fold(0, text.size(), 0, &docWhole);

        ILexer5 *perLine = CreateLexer(argv[1]);
        {
                int i = 2;
                apply_config(perLine, argv, i);
        }
        TestDocument docLines;
        docLines.Set(text);
        const Sci_Position lines = docLines.LineFromPosition(text.size());
        Sci_Position start = 0;
        for (Sci_Position line = 0; line <= lines; line++) {
                const Sci_Position end = docLines.LineStart(line + 1);
                int styleStart = 0;
                if (start > 0)
                        styleStart = docLines.StyleAt(start - 1);
                perLine->Lex(start, end - start, styleStart, &docLines);
                perLine->Fold(start, end - start, styleStart, &docLines);
                fprintf(stderr, "after fold of line %lld [%lld,%lld): levels:", (long long)line,
                        (long long)start, (long long)end);
                for (Sci_Position l = 0; l <= lines; l++)
                        fprintf(stderr, " %d", docLines.GetLevel(l));
                fprintf(stderr, "\n");
                start = end;
        }

        printf("whole  levels:");
        for (Sci_Position line = 0; line <= lines; line++)
                printf(" %d", docWhole.GetLevel(line));
        printf("\n");
        printf("perline levels:");
        for (Sci_Position line = 0; line <= lines; line++)
                printf(" %d", docLines.GetLevel(line));
        printf("\n");
        return 0;
}
