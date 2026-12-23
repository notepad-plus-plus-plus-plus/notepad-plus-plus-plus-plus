// Window-restart probe: does the REFERENCE lexer reproduce its whole-file
// styles for a bounded [start, end) re-lex seeded like a host does
// (styles/levels/line states copied from the whole-file run, initial
// style taken from the byte before the window)?
//
// Usage: probe_window <lexer> <start> <end> <text-file>
//   (no keyword lists; set `fold=1`)

#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"

int main(int argc, char *argv[]) {
        if (argc != 5) {
                fprintf(stderr, "usage: %s <lexer> <start> <end> <text-file>\n", argv[0]);
                return 1;
        }
        std::ifstream f(argv[4], std::ios::binary);
        std::stringstream ss;
        ss << f.rdbuf();
        const std::string text = ss.str();
        const Sci_Position start = atoll(argv[2]);
        const Sci_Position end = atoll(argv[3]);

        // Whole-file run for the baseline.
        ILexer5 *whole = CreateLexer(argv[1]);
        whole->PropertySet("fold", "1");
        TestDocument docWhole;
        docWhole.Set(text);
        whole->Lex(0, text.size(), 0, &docWhole);
        whole->Fold(0, text.size(), 0, &docWhole);
        const Sci_Position lines = docWhole.LineFromPosition(text.size());

        // Seeded doc: styles, line states and levels copied from the run.
        ILexer5 *win = CreateLexer(argv[1]);
        win->PropertySet("fold", "1");
        TestDocument docWin;
        docWin.Set(text);
        for (Sci_PositionU pos = 0; pos < text.size(); pos++) {
                docWin.SetStyleFor(pos, docWhole.StyleAt(pos));
        }
        for (Sci_Position line = 0; line <= lines; line++) {
                docWin.SetLevel(line, docWhole.GetLevel(line));
                docWin.SetLineState(line, docWhole.GetLineState(line));
        }
        const int initStyle = docWhole.StyleAt(start - 1);
        win->Lex(start, end - start, initStyle, &docWin);
        win->Fold(start, end - start, initStyle, &docWin);

        int styleDiffs = 0;
        int firstDiff = -1;
        for (Sci_Position pos = start; pos < end; pos++) {
                if (docWin.StyleAt(pos) != docWhole.StyleAt(pos)) {
                        styleDiffs++;
                        if (firstDiff < 0) {
                                firstDiff = pos;
                        }
                }
        }
        int levelDiffs = 0;
        const Sci_Position startLine = docWhole.LineFromPosition(start);
        const Sci_Position endLine = docWhole.LineFromPosition(end);
        for (Sci_Position line = startLine; line < endLine; line++) {
                if (docWin.GetLevel(line) != docWhole.GetLevel(line)) {
                        levelDiffs++;
                }
        }
        printf("%s window [%lld, %lld): %d style diffs (first at %lld), %d level diffs\n",
               argv[1], static_cast<long long>(start), static_cast<long long>(end),
               styleDiffs, static_cast<long long>(firstDiff), levelDiffs);
        return 0;
}
