/*
 * test_abi.cpp — C++ consumer test for EncodeDetect's uchardet-compatible
 * C ABI.
 *
 * Verifies that the published header works unchanged from C++
 * (extern "C" wrapping, deprecated attribute, no C-only constructs)
 * and that the library behaves correctly through C++ code.
 *
 * Build & run (Linux):
 *   g++ -O2 -I include -I c-tests c-tests/test_abi.cpp \
 *       c-tests/samples.c c-tests/samples_table.c \
 *       -o test_abi_cpp -L <libdir> -luchardet
 *   LD_LIBRARY_PATH=<libdir> ./test_abi_cpp
 */
#include "uchardet.h"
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
        std::fprintf(stderr, "FAIL test_abi.cpp:%d: %s\n", line, what);
    }
}

#define CHECK(cond) check((cond), #cond, __LINE__)

/* RAII guard — exercises typical C++ ownership patterns. The header's
 * opaque `struct uchardet` is incomplete here, which is exactly how a
 * C consumer sees it; the deleter closes over the C API. */
struct DetectorDeleter {
    void operator()(uchardet_t ud) const { uchardet_delete(ud); }
};
using DetectorPtr = std::unique_ptr<uchardet, DetectorDeleter>;

DetectorPtr make_detector()
{
    return DetectorPtr(uchardet_new());
}

std::string detect_string(const unsigned char *data, size_t len)
{
    DetectorPtr ud = make_detector();
    uchardet_handle_data(ud.get(), reinterpret_cast<const char *>(data), len);
    uchardet_data_end(ud.get());
    const char *cs = uchardet_get_charset(ud.get());
    return cs ? std::string(cs) : std::string();
}

} // namespace

int main()
{
    /* The header must parse as C++ (it uses extern "C" internally)
     * and the deprecated uchardet_get_charset must still compile. */
    {
        DetectorPtr ud = make_detector();
        CHECK(ud.get() != nullptr);
        CHECK(uchardet_get_n_candidates(ud.get()) == 0);

        /* ASCII. */
        CHECK(uchardet_handle_data(ud.get(), "plain ascii", 11) == 0);
        uchardet_data_end(ud.get());
        CHECK(std::string(uchardet_get_charset(ud.get())) == "ASCII");

        /* Reset and reuse with a BOM (UTF-16). */
        uchardet_reset(ud.get());
        CHECK(uchardet_handle_data(ud.get(), "\xFF\xFEh\x00i\x00", 6) == 0);
        uchardet_data_end(ud.get());
        CHECK(std::string(uchardet_get_charset(ud.get())) == "UTF-16");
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
        DetectorPtr ud = make_detector();
        uchardet_handle_data(ud.get(), "text", 4);
        try {
            throw std::runtime_error("cpp exception");
        } catch (const std::runtime_error &) {
            CHECK(true);
        }
        uchardet_data_end(ud.get());
        CHECK(std::string(uchardet_get_charset(ud.get())) == "ASCII");
    }

    /* Copying returned strings immediately (the documented pattern). */
    {
        DetectorPtr ud = make_detector();
        uchardet_handle_data(ud.get(), "\xEF\xBB\xBFhello", 8);
        uchardet_data_end(ud.get());
        std::string first(uchardet_get_encoding(ud.get(), 0));
        uchardet_reset(ud.get()); /* invalidates the raw pointer */
        CHECK(first == "UTF-8");
    }

    std::printf("test_abi_cpp: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
