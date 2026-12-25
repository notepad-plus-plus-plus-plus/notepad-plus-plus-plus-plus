// Window-restart probe: does the REFERENCE lexer reproduce its whole-file
// styles for a bounded [start, end) re-lex seeded like a host does
// (styles/levels/line states copied from the whole-file run, initial
// style taken from the byte before the window)?
//
// Usage: probe_window <lexer> <start> <end> <text-file>
//               [kw0 kw1 kw2 kw3 kw4 kw5 kw6 kw7 kw8 props]
//   (set `fold=1`; the optional word-list/property tail mirrors
//   `probe_per_line`'s configuration so campaign cases with filled
//   word lists can be probed exactly; `-` leaves a slot unset;
//   `@<path>` loads a word list or props from a file)

#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"


static bool props_has_fold(const char *arg) {
        return arg && strstr(arg, "fold=");
}

// Resolve a configuration argument: '@<path>' loads the file, anything
// else is the literal value (mirrors `probe_per_line`).
static std::string resolve_arg(const char *arg) {
        if (arg[0] == '@') {
                std::ifstream f(arg + 1, std::ios::binary);
                std::stringstream ss;
                ss << f.rdbuf();
                return ss.str();
        }
        return arg;
}

static void apply_config(ILexer5 *plexer, char **argv, int &i, int last) {
        for (int wl = 0; wl < 9; wl++) {
                if (i > last) {
                        i++;
                        continue;
                }
                if (strcmp(argv[i], "-") != 0) {
                        plexer->WordListSet(wl, resolve_arg(argv[i]).c_str());
                }
                i++;
        }
        if (i <= last && strcmp(argv[i], "-") != 0) {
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

int main(int argc, char *argv[]) {
        if (argc != 5 && argc != 15) {
                fprintf(stderr, "usage: %s <lexer> <start> <end> <text-file> "
                        "[kw0 kw1 kw2 kw3 kw4 kw5 kw6 kw7 kw8 props]\n", argv[0]);
                return 1;
        }
        std::ifstream f(argv[4], std::ios::binary);
        std::stringstream ss;
        ss << f.rdbuf();
        const std::string text = ss.str();
        const Sci_Position start = atoll(argv[2]);
        const Sci_Position end = atoll(argv[3]);
        const bool configured = argc == 15;

        // Whole-file run for the baseline.
        ILexer5 *whole = CreateLexer(argv[1]);
        if (!props_has_fold(argv[argc - 2])) { whole->PropertySet("fold", "1"); }
        if (configured) {
                int i = 5;
                apply_config(whole, argv, i, argc - 1);
        }
        TestDocument docWhole;
        docWhole.Set(text);
        whole->Lex(0, text.size(), 0, &docWhole);
        whole->Fold(0, text.size(), 0, &docWhole);
        const Sci_Position lines = docWhole.LineFromPosition(text.size());

        // Seeded doc: styles, line states and levels copied from the run.
        ILexer5 *win = CreateLexer(argv[1]);
        if (!props_has_fold(argv[argc - 2])) { win->PropertySet("fold", "1"); }
        if (configured) {
                int i = 5;
                apply_config(win, argv, i, argc - 1);
        }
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
        int firstLevelDiff = -1;
        const Sci_Position startLine = docWhole.LineFromPosition(start);
        const Sci_Position endLine = docWhole.LineFromPosition(end);
        for (Sci_Position line = startLine; line < endLine; line++) {
                if (docWin.GetLevel(line) != docWhole.GetLevel(line)) {
                        levelDiffs++;
                        if (firstLevelDiff < 0) {
                                firstLevelDiff = line;
                        }
                }
        }
        int stateDiffs = 0;
        for (Sci_Position line = startLine; line < endLine; line++) {
                if (docWin.GetLineState(line) != docWhole.GetLineState(line)) {
                        stateDiffs++;
                }
        }
        printf("%s window [%lld, %lld): %d style diffs (first at %lld), %d level diffs (first line %lld), %d state diffs\n",
               argv[1], static_cast<long long>(start), static_cast<long long>(end),
               styleDiffs, static_cast<long long>(firstDiff), levelDiffs,
               static_cast<long long>(firstLevelDiff), stateDiffs);
        return 0;
}
