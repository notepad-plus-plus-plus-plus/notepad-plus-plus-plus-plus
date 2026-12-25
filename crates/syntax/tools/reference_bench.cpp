// Head-to-head timing harness for notepadrust-syntax.
//
// Runs ONE case (lexer + word lists + properties + document) through the
// compiled C++ reference with the same methodology as the Rust bench
// (`crates/syntax/benches/lexing.rs`): a warm-state full pass first (the
// document has "been open for a while"), then adaptive warm-up, batched
// measurement and the median batch, for three metrics:
//
//   lex   whole-document Lex(0, len, 0)
//   fold  whole-document Fold(0, len, 0), with fold=1 applied
//   relex Lex of a 5-line mid-document window, initial style taken from
//         the byte before the window (null when the document is shorter
//         than 12 lines)
//
// One JSON object per line, matching the Rust bench schema:
//   {"case":"id","lexer":"cpp","bytes":123,"lex_ns":...,"lex_mbps":...,
//    "fold_ns":...,"fold_mbps":...,"relex_window_ns":...,"relex_share_pct":...}
// `fold_ns` is null when a Fold call measured under 100 ns (no folder).
//
// Usage:
//   reference_bench <lexer> <kw0> <kw1> <kw2> <kw3> <props> <text-file> [case-id]
//   reference_bench <lexer> <kw0> ... <kw7> <props> <text-file> [case-id]
// A word list or the property string may be "-" to leave it unset; the
// property string uses `key=value` pairs separated by `;`. `fold=1` is
// always applied in addition, like the Rust bench's setup. The optional
// trailing case-id labels the JSON record (defaults to the lexer name).
//
// Timing budget: HEAD_TO_HEAD_QUICK=1 selects the CI profile (300 us
// target, 3 batches); the default is the full profile (2 ms, 5 batches),
// the same values the Rust bench uses for `--quick` and full mode.

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

#include "ILexer.h"
#include "Lexilla.h"
#include "TestDocument.h"

namespace {

using Clock = std::chrono::steady_clock;

// Tolerant-host document: Lexilla's raw TestDocument throws
// std::out_of_range when a lexer writes a fold level for line -1
// (FoldCOBOLDoc does this on the first line of every fold, the same
// boundary bug class as the BibTeX fold over-read). The fixture
// generator clamps the same access (`BibTeXSafeTestDocument` in
// reference_dump.cpp) and the Rust TestDocument clamps it too, so the
// tolerant host is the pinned contract the head-to-head must measure.
class TolerantTestDocument : public TestDocument {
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

// Adapted from crates/syntax/benches/lexing.rs `measure_median_ns`:
// warm up until a quarter of the target (at most 32 runs), estimate the
// per-iteration cost, size the batch so one batch runs about `target`,
// then report the median batch.
double MeasureMedianNs(Clock::duration target, int batches,
                        void (*op)(void *), void *ctx) {
    Clock::duration warm = Clock::duration::zero();
    int runs = 0;
    while (warm < target / 4 && runs < 32) {
        const auto t0 = Clock::now();
        op(ctx);
        warm += Clock::now() - t0;
        runs++;
    }
    const double warmNs =
        std::chrono::duration_cast<std::chrono::nanoseconds>(warm).count();
    const double estimateNs = warmNs / (runs > 0 ? runs : 1);
    const double targetNs =
        static_cast<double>(
            std::chrono::duration_cast<std::chrono::nanoseconds>(target).count());
    int batch = static_cast<int>(targetNs / (estimateNs > 1.0 ? estimateNs : 1.0));
    if (batch < 1)
        batch = 1;
    if (batch > 20000)
        batch = 20000;

    std::vector<double> samples;
    samples.reserve(static_cast<size_t>(batches));
    for (int b = 0; b < batches; b++) {
        const auto t0 = Clock::now();
        for (int i = 0; i < batch; i++) {
            op(ctx);
        }
        samples.push_back(
            static_cast<double>(
                std::chrono::duration_cast<std::chrono::nanoseconds>(Clock::now() - t0)
                    .count()) /
            batch);
    }
    std::sort(samples.begin(), samples.end());
    return samples[static_cast<size_t>(samples.size() / 2)];
}

struct Harness {
    Scintilla::ILexer5 *lexer = nullptr;
    TestDocument *doc = nullptr;
    Sci_Position start = 0;
    Sci_Position len = 0;
    int initStyle = 0;
    bool doFold = false;

    void LexOp() { lexer->Lex(0, doc->Length(), 0, doc); }
    void FoldOp() { lexer->Fold(0, doc->Length(), 0, doc); }
    void WindowOp() { lexer->Lex(start, len, initStyle, doc); }

    static void LexTramp(void *h) { static_cast<Harness *>(h)->LexOp(); }
    static void FoldTramp(void *h) { static_cast<Harness *>(h)->FoldOp(); }
    static void WindowTramp(void *h) { static_cast<Harness *>(h)->WindowOp(); }
};

} // namespace

int main(int argc, char *argv[]) {
    // Argv shapes: prog lexer kw0..kw3 props file [case-id]        -> 8/9
    //              prog lexer kw0..kw7 props file [case-id]        -> 12/13
    if (argc != 8 && argc != 9 && argc != 12 && argc != 13) {
        fprintf(stderr, "usage: %s <lexer> <kw0..kw3> <props> <text-file> [case-id]\n",
                argv[0]);
        fprintf(stderr, "   or: %s <lexer> <kw0..kw7> <props> <text-file> [case-id]\n",
                argv[0]);
        return 1;
    }
    const int wordLists = (argc == 12 || argc == 13) ? 8 : 4;
    const bool hasCaseId = (argc == 9 || argc == 13);

    Scintilla::ILexer5 *plexer = CreateLexer(argv[1]);
    if (!plexer) {
        fprintf(stderr, "no lexer named '%s'\n", argv[1]);
        return 1;
    }

    for (int wl = 0; wl < wordLists; wl++) {
        if (strcmp(argv[2 + wl], "-") != 0) {
            plexer->WordListSet(wl, argv[2 + wl]);
        }
    }

    const std::string props = argv[2 + wordLists];
    {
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
            plexer->PropertySet(pair.substr(0, equals).c_str(),
                                pair.substr(equals + 1).c_str());
        }
    }
    // Fold like a host that turns folding on, exactly like the Rust bench's
    // setup; the fold metric must exercise the real folder.
    plexer->PropertySet("fold", "1");

    std::ifstream textFile(argv[3 + wordLists], std::ios::binary);
    std::ostringstream buffer;
    buffer << textFile.rdbuf();
    const std::string text = buffer.str();

    TolerantTestDocument document;
    document.Set(text);
    if (document.Length() == 0) {
        fprintf(stderr, "empty document\n");
        return 1;
    }

    Harness h;
    h.lexer = plexer;
    h.doc = &document;

    // Warm state: one full pass so line states and fold levels are
    // populated before any measurement.
    plexer->Lex(0, document.Length(), 0, &document);
    plexer->Fold(0, document.Length(), 0, &document);

    const char *quickEnv = getenv("HEAD_TO_HEAD_QUICK");
    const bool quick = quickEnv && strcmp(quickEnv, "1") == 0;
    const long targetMs = quick ? 0 : 2;
    const long targetUs = quick ? 300 : 2000;
    const int batches = quick ? 3 : 5;
    const Clock::duration target =
        quick ? std::chrono::microseconds(targetUs)
              : std::chrono::milliseconds(targetMs);

    const double lexNs = MeasureMedianNs(target, batches, &Harness::LexTramp, &h);
    const double foldNs = MeasureMedianNs(target, batches, &Harness::FoldTramp, &h);

    // Restart lexing mid-document like a host after an edit: from a line
    // boundary, with the style of the character before the window. Documents
    // shorter than 12 lines get no window (the Rust fixtures driver uses the
    // same rule) and report null.
    double windowNs = 0.0;
    bool hasWindow = false;
    const Sci_Position lastLine = document.LineFromPosition(document.Length() - 1);
    if (lastLine >= 11) {
        const Sci_Position windowLine = lastLine / 2;
        h.start = document.LineStart(windowLine);
        h.len = document.LineStart(windowLine + 5) - h.start;
        h.initStyle = h.start > 0 ? document.StyleAt(h.start - 1) : 0;
        hasWindow = h.start > 0 && h.len > 0;
        if (hasWindow) {
            windowNs = MeasureMedianNs(target, batches, &Harness::WindowTramp, &h);
        }
    }

    const double bytes = static_cast<double>(document.Length());
    const double lexMbps = bytes / 1048576.0 / (lexNs / 1e9);
    const bool folds = foldNs >= 100.0;
    const double foldMbps = folds ? bytes / 1048576.0 / (foldNs / 1e9) : 0.0;
    const double share = hasWindow ? 100.0 * windowNs / lexNs : 0.0;

    // Number-or-null fields, formatted like the Rust bench's `%.1f`.
    char foldNsField[32];
    char foldMbpsField[32];
    char windowField[32];
    char shareField[32];
    snprintf(foldNsField, sizeof(foldNsField), "%s", "null");
    snprintf(foldMbpsField, sizeof(foldMbpsField), "%s", "null");
    snprintf(windowField, sizeof(windowField), "%s", "null");
    snprintf(shareField, sizeof(shareField), "%s", "null");
    if (folds) {
        snprintf(foldNsField, sizeof(foldNsField), "%.1f", foldNs);
        snprintf(foldMbpsField, sizeof(foldMbpsField), "%.1f", foldMbps);
    }
    if (hasWindow) {
        snprintf(windowField, sizeof(windowField), "%.1f", windowNs);
        snprintf(shareField, sizeof(shareField), "%.2f", share);
    }

    printf("{\"case\":\"%s\",\"lexer\":\"%s\",\"bytes\":%lld,\"lex_ns\":%.1f,"
           "\"lex_mbps\":%.1f,\"fold_ns\":%s,\"fold_mbps\":%s,"
           "\"relex_window_ns\":%s,\"relex_share_pct\":%s}\n",
           hasCaseId ? argv[argc - 1] : argv[1], argv[1],
           static_cast<long long>(document.Length()), lexNs, lexMbps,
           foldNsField, foldMbpsField, windowField, shareField);
    plexer->Release();
    return 0;
}
