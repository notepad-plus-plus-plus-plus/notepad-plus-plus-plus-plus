// Per-line restart probe: does the REFERENCE lexer reproduce its
// whole-file line states under the per-line restart protocol?
//
// Drives the original C++ Lexilla lexer twice over a document: once
// whole-file, once line by line (the TestLexers.cxx protocol: each line
// re-lexed from its start with the initial style of the byte before it),
// then compares the resulting line-state and style arrays. Lexing IS
// deterministic, so any difference is the reference's own restart
// instability — the classification oracle for the property engine.
//
// Usage: probe_per_line <lexer> <kw0> <kw1> <kw2> <kw3> <props> <text-file>
// A word list (or the props string) may be '-' to leave it unset, a
// literal string, or '@<path>' to load a file's contents — the campaign
// keyword lists are longer than some shells will pass as one argument.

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
// else is the literal value. The caller passes argv[i][0] == '@' only for
// word lists and props; the text-file path is always literal.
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
                std::string props = resolve_arg(argv[i]);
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

// Whether the props argument carries a `fold=` assignment (the probe
// defaults the `fold` property to on when absent, so a document's fold
// machinery is exercised unless the caller opts out explicitly).
static bool props_has_fold(const char *arg) {
        return arg && strstr(arg, "fold=");
}

int main(int argc, char *argv[]) {
        // <lexer> <kw0>..<kwN> (or '-') <props> <text-file>
        if (argc < 5) {
                fprintf(stderr, "usage: %s <lexer> <kw0>..<kwN|-> <props> <text-file>\n", argv[0]);
                return 1;
        }
        const int nwl = argc - 4;
        std::ifstream f(argv[argc - 1], std::ios::binary);
        std::stringstream ss;
        ss << f.rdbuf();
        const std::string text = ss.str();

        // Whole-file run.
        ILexer5 *whole = CreateLexer(argv[1]);
        {
                int i = 2;
                apply_config(whole, argv, i, nwl);
        }
        TestDocument docWhole;
        docWhole.Set(text);
        whole->Lex(0, text.size(), 0, &docWhole);
        if (!props_has_fold(argv[argc - 2])) { whole->PropertySet("fold", "1"); }
        whole->Fold(0, text.size(), 0, &docWhole);

        // Per-line run (fresh document, fresh lexer).
        ILexer5 *perLine = CreateLexer(argv[1]);
        {
                int i = 2;
                apply_config(perLine, argv, i, nwl);
        }
        if (!props_has_fold(argv[argc - 2])) { perLine->PropertySet("fold", "1"); }
        TestDocument docLines;
        docLines.Set(text);
        const Sci_Position lines = docLines.LineFromPosition(text.size());
        Sci_Position start = 0;
        for (Sci_Position line = 0; line <= lines; line++) {
                const Sci_Position end = docLines.LineStart(line + 1);
                int styleStart = 0;
                if (start > 0) {
                        styleStart = docLines.StyleAt(start - 1);
                }
                perLine->Lex(start, end - start, styleStart, &docLines);
                perLine->Fold(start, end - start, styleStart, &docLines);
                start = end;
        }

        int stateDiffs = 0;
        int levelDiffs = 0;
        for (Sci_Position line = 0; line <= lines; line++) {
                if (docWhole.GetLevel(line) != docLines.GetLevel(line)) {
                        if (levelDiffs++ < 8) {
                                printf("fold level %lld: whole %#x vs per-line %#x\n",
                                       static_cast<long long>(line),
                                       docWhole.GetLevel(line), docLines.GetLevel(line));
                        }
                }
                if (docWhole.GetLineState(line) != docLines.GetLineState(line)) {
                        if (stateDiffs++ < 8) {
                                printf("line state %lld: whole %d vs per-line %d\n",
                                       static_cast<long long>(line),
                                       docWhole.GetLineState(line), docLines.GetLineState(line));
                        }
                }
        }
        int styleDiffs = 0;
        for (Sci_PositionU pos = 0; pos < text.size(); pos++) {
                if (docWhole.StyleAt(pos) != docLines.StyleAt(pos)) {
                        styleDiffs++;
                }
        }
        printf("%s: %d state diffs, %d level diffs, %d style diffs over %lld lines\n", argv[1],
               stateDiffs, levelDiffs, styleDiffs, static_cast<long long>(lines + 1));
        if (levelDiffs > 0 || stateDiffs > 0) {
                printf("levels whole: ");
                for (Sci_Position line = 0; line <= lines; line++) {
                        printf("%d ", docWhole.GetLevel(line));
                }
                printf("\nlevels per-line: ");
                for (Sci_Position line = 0; line <= lines; line++) {
                        printf("%d ", docLines.GetLevel(line));
                }
                printf("\n");
        }
        return 0;
}
