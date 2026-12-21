/*
 * test_td.cpp — C++ consumer test for EncodeDetect's primary
 * textdetect_* C API.
 *
 * Verifies that the published header works unchanged from C++
 * (extern "C" wrapping, no C-only constructs) and that the library
 * behaves correctly through idiomatic C++ code (RAII, std::string,
 * exceptions).
 *
 * Build & run (Linux):
 *   g++ -O2 -I include -I c-tests c-tests/test_td.cpp \
 *       c-tests/samples.c c-tests/samples_table.c \
 *       -o test_td_cpp -L <libdir> -ltextdetect
 *   LD_LIBRARY_PATH=<libdir> ./test_td_cpp
 */
#include "textdetect.h"
#include "samples.h"

#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <vector>
#include <memory>

namespace {

int checks = 0;
int failures = 0;

void check(bool cond, const char *what, int line)
{
    checks++;
    if (!cond) {
        failures++;
        std::fprintf(stderr, "FAIL test_td.cpp:%d: %s\n", line, what);
    }
}

#define CHECK(cond) check((cond), #cond, __LINE__)

/* RAII guard — exercises typical C++ ownership patterns. The header's
 * opaque `struct textdetect` is incomplete here, which is exactly how
 * a C++ consumer sees it; the deleter closes over the C API. */
struct DetectorDeleter {
    void operator()(textdetect_t td) const { textdetect_free(td); }
};
using DetectorPtr = std::unique_ptr<textdetect, DetectorDeleter>;

DetectorPtr make_detector()
{
    return DetectorPtr(textdetect_new());
}

std::string detect_string(const unsigned char *data, size_t len)
{
    DetectorPtr td = make_detector();
    textdetect_feed(td.get(), data, len);
    textdetect_finish(td.get());
    const char *enc = textdetect_encoding(td.get(), 0);
    return enc ? std::string(enc) : std::string();
}

} // namespace

int main()
{
    /* The header must parse as C++ (it uses extern "C" internally). */
    {
        DetectorPtr td = make_detector();
        CHECK(td.get() != nullptr);
        CHECK(textdetect_num_candidates(td.get()) == 0);

        /* ASCII. */
        CHECK(textdetect_feed(td.get(), "plain ascii", 11) == 0);
        textdetect_finish(td.get());
        CHECK(std::string(textdetect_encoding(td.get(), 0)) == "ASCII");
        CHECK(textdetect_confidence(td.get(), 0) > 0.9f);

        /* Reset and reuse with a BOM (UTF-16). */
        textdetect_reset(td.get());
        CHECK(textdetect_feed(td.get(), "\xFF\xFEh\x00i\x00", 6) == 0);
        textdetect_finish(td.get());
        CHECK(std::string(textdetect_encoding(td.get(), 0)) == "UTF-16");

        /* Version is a usable string. */
        CHECK(std::string(textdetect_version()).size() >= 3);
    }

    /* std::string / std::vector interop over the whole sample battery. */
    {
        std::vector<std::string> results;
        size_t k;
        for (k = 0; k < SAMPLE_TABLE_LEN; k++)
            results.push_back(detect_string(SAMPLE_TABLE[k].data,
                                            SAMPLE_TABLE[k].len));
        /* Spot-check oracle-derived values. */
        for (k = 0; k < SAMPLE_TABLE_LEN; k++) {
            if (std::strcmp(SAMPLE_TABLE[k].name, "sjis_jp") == 0)
                CHECK(results[k] == "SHIFT_JIS");
            if (std::strcmp(SAMPLE_TABLE[k].name, "big5_tw") == 0)
                CHECK(results[k] == "BIG5");
            if (std::strcmp(SAMPLE_TABLE[k].name, "utf8_ru") == 0)
                CHECK(results[k] == "UTF-8");
            if (std::strcmp(SAMPLE_TABLE[k].name, "utf8_multi") == 0)
                CHECK(results[k] == std::string());
        }
    }

    /* Exceptions must be enabled and unaffected: throw/catch across
     * library usage. */
    {
        DetectorPtr td = make_detector();
        textdetect_feed(td.get(), "text", 4);
        try {
            throw std::runtime_error("cpp exception");
        } catch (const std::runtime_error &) {
            CHECK(true);
        }
        textdetect_finish(td.get());
        CHECK(std::string(textdetect_encoding(td.get(), 0)) == "ASCII");
    }

    /* Copying returned strings immediately (the documented pattern). */
    {
        DetectorPtr td = make_detector();
        textdetect_feed(td.get(), "\xEF\xBB\xBFhello", 8);
        textdetect_finish(td.get());
        std::string first(textdetect_encoding(td.get(), 0));
        textdetect_reset(td.get()); /* invalidates the raw pointer */
        CHECK(first == "UTF-8");
    }

    /* Weighting through the primary API. */
    {
        DetectorPtr td = make_detector();
        const char *ru =
            "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 \xD0\xBC\xD0\xB0"
            "\xD0\xBB\xD0\xB5\xD0\xBD\xD1\x8C\xD0\xBA\xD0\xBE\xD0\xBC";
        textdetect_feed(td.get(), ru, std::strlen(ru));
        textdetect_finish(td.get());
        textdetect_weigh_language(td.get(), "ru", 0.5f);
        CHECK(std::string(textdetect_encoding(td.get(), 0)) == "UTF-8");
        CHECK(std::string(textdetect_language(td.get(), 0)) != "ru");
    }

    std::printf("test_td_cpp: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
