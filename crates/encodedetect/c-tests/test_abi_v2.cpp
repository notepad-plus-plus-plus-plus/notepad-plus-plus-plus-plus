/*
 * test_abi_v2.cpp — C++ consumer test for the ABI v2 surface.
 *
 * Verifies that the v2 declarations in the published header work
 * unchanged from C++ (extern "C", the result struct is a plain C
 * struct usable in containers) and behave correctly through
 * idiomatic C++ (std::vector, std::string).
 *
 * Build & run (Linux):
 *   g++ -O2 -I include -I c-tests c-tests/test_abi_v2.cpp \
 *       c-tests/samples.c c-tests/samples_table.c \
 *       -o test_abi_v2_cpp -L <libdir> -ltextdetect
 *   LD_LIBRARY_PATH=<libdir> ./test_abi_v2_cpp
 */
#include "textdetect.h"
#include "samples.h"

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

namespace {

int checks = 0;
int failures = 0;

void check(bool cond, const char *what, int line)
{
    checks++;
    if (!cond) {
        failures++;
        std::fprintf(stderr, "FAIL test_abi_v2.cpp:%d: %s\n", line, what);
    }
}

#define CHECK(cond) check((cond), #cond, __LINE__)

/* The v2 one-shot through a std::vector, the idiomatic C++ pattern. */
std::vector<textdetect2_result_t> detect_all(const unsigned char *data,
                                             size_t len,
                                             unsigned int flags)
{
    int count = textdetect2_detect(data, len, flags, NULL, 0);
    if (count <= 0)
        return {};
    std::vector<textdetect2_result_t> rows((size_t)count);
    int got = textdetect2_detect(data, len, flags, rows.data(), rows.size());
    if (got != count)
        return {};
    return rows;
}

} // namespace

int main()
{
    CHECK(textdetect2_abi_version() == 2);
    CHECK(std::string(textdetect2_id_name(1)) == "UTF-8");
    CHECK(textdetect2_name_id("KOI8-R") == 30);

    /* Compat one-shot over the sample battery, vectorized. */
    for (size_t k = 0; k < SAMPLE_TABLE_LEN; k++) {
        std::vector<textdetect2_result_t> rows =
            detect_all(SAMPLE_TABLE[k].data, SAMPLE_TABLE[k].len, 0);
        if (std::strcmp(SAMPLE_TABLE[k].name, "koi8r_ru") == 0) {
            CHECK(!rows.empty());
            CHECK(std::string(textdetect2_id_name(rows[0].encoding))
                      == "KOI8-R");
            CHECK(rows[0].language && std::string(rows[0].language) == "ru");
            CHECK(rows[0].method == TEXTDETECT2_METHOD_STATISTICAL);
        }
        if (std::strcmp(SAMPLE_TABLE[k].name, "utf8_ru") == 0) {
            CHECK(!rows.empty());
            CHECK(rows[0].encoding == 1);
        }
    }

    /* Modern mode through the same pattern; UTF-8 validated. */
    {
        std::vector<textdetect2_result_t> rows =
            detect_all(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                       TEXTDETECT2_FLAG_MODE_MODERN);
        CHECK(!rows.empty());
        CHECK(rows[0].encoding == 1);
        CHECK(rows[0].method == TEXTDETECT2_METHOD_VALIDATED_UTF8);
    }

    /* The struct copies and reorders like any value type. (The clean
     * single-byte sample carries exactly one compat row — the
     * differential suite pins that — so the copy/reorder check is
     * written to hold for any count.) */
    {
        std::vector<textdetect2_result_t> rows =
            detect_all(SAMPLE_koi8r_ru, sizeof(SAMPLE_koi8r_ru), 0);
        CHECK(!rows.empty());
        std::vector<textdetect2_result_t> copy = rows;
        std::reverse(copy.begin(), copy.end());
        CHECK(copy.back().encoding == rows.front().encoding);
        CHECK(copy.back().confidence == rows.front().confidence);
    }

    std::printf("test_abi_v2_cpp: %d checks, %d failures\n", checks,
                failures);
    return failures == 0 ? 0 : 1;
}
