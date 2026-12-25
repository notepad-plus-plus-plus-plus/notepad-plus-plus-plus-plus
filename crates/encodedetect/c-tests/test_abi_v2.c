/*
 * test_abi_v2.c — C consumer test for the additive ABI v2 surface
 * (the textdetect2_* symbols of libtextdetect).
 *
 * Includes ONLY the published public header (<textdetect.h>) and links
 * against the real shared library. The v1 expectations reuse the
 * oracle-derived sample battery (samples.h); the v2-specific
 * expectations (ids, flags, methods) are pinned to the frozen v2
 * contract documented in the header.
 *
 * Build & run (Linux):
 *   gcc -O2 -I include -I c-tests c-tests/test_abi_v2.c \
 *       c-tests/samples.c c-tests/samples_table.c \
 *       -o test_abi_v2 -L <libdir> -ltextdetect
 *   LD_LIBRARY_PATH=<libdir> ./test_abi_v2
 */
#include "textdetect.h"
#include "samples.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int checks = 0;
static int failures = 0;

#define CHECK(cond)                                                     \
    do {                                                                \
        checks++;                                                       \
        if (!(cond)) {                                                  \
            failures++;                                                 \
            fprintf(stderr, "FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); \
        }                                                               \
    } while (0)

#define CHECK_STR(actual, expected)                                     \
    do {                                                                \
        const char *a_ = (actual);                                      \
        const char *e_ = (expected);                                    \
        checks++;                                                       \
        if (!a_ || strcmp(a_, e_) != 0) {                               \
            failures++;                                                 \
            fprintf(stderr, "FAIL %s:%d: expected \"%s\", got \"%s\"\n", \
                    __FILE__, __LINE__, e_, a_ ? a_ : "(null)");        \
        }                                                               \
    } while (0)

/* ------------------------------------------------------------------ */
/* Section 1 — version, id space, name/label lookups                   */
/* ------------------------------------------------------------------ */

static void test_id_space(void)
{
    unsigned int id;

    CHECK(textdetect2_abi_version() == TEXTDETECT2_ABI_VERSION);
    CHECK(textdetect2_abi_version() == 2);
    CHECK(textdetect2_id_count() == 54);

    /* Spot-pinned ids (the append-only contract). */
    CHECK_STR(textdetect2_id_name(0), "ASCII");
    CHECK_STR(textdetect2_id_name(1), "UTF-8");
    CHECK_STR(textdetect2_id_name(8), "BIG5");
    CHECK_STR(textdetect2_id_name(30), "KOI8-R");
    CHECK_STR(textdetect2_id_name(53), "GEORGIAN-PS");
    CHECK_STR(textdetect2_id_label(34), "windows-1252");
    CHECK_STR(textdetect2_id_label(48), "x-mac-cyrillic");
    CHECK_STR(textdetect2_id_label(49), "macintosh");
    CHECK_STR(textdetect2_id_label(7), "EUC-KR"); /* UHC's WHATWG label */

    /* Out of range is NULL, never a crash. */
    CHECK(textdetect2_id_name(54) == NULL);
    CHECK(textdetect2_id_name(TEXTDETECT2_ID_NONE) == NULL);
    CHECK(textdetect2_id_label(9999) == NULL);

    /* Name lookup is the exact engine spelling; the id space is
     * fully self-inverse. */
    for (id = 0; id < textdetect2_id_count(); id++) {
        const char *name = textdetect2_id_name(id);
        CHECK(name != NULL);
        if (!name)
            continue;
        CHECK(textdetect2_name_id(name) == id);
    }
    CHECK(textdetect2_name_id("KOI8-R") == 30);
    CHECK(textdetect2_name_id("SHIFT_JIS") == 4);
    /* Names are case-sensitive; labels fold. */
    CHECK(textdetect2_name_id("koi8-r") == TEXTDETECT2_ID_NONE);
    CHECK(textdetect2_label_id("koi8-r") == 30);
    CHECK(textdetect2_label_id("  Windows-1252 ") == 34);
    CHECK(textdetect2_label_id("x-sjis") == 4);
    CHECK(textdetect2_name_id(NULL) == TEXTDETECT2_ID_NONE);
    CHECK(textdetect2_label_id(NULL) == TEXTDETECT2_ID_NONE);
    CHECK(textdetect2_name_id("no such encoding") == TEXTDETECT2_ID_NONE);
    CHECK(textdetect2_label_id("no such label") == TEXTDETECT2_ID_NONE);
}

/* ------------------------------------------------------------------ */
/* Section 2 — the one-shot: compat equals the v1 handle API           */
/* ------------------------------------------------------------------ */

static void test_one_shot_compat_matches_v1(void)
{
    size_t i;
    for (i = 0; i < SAMPLE_TABLE_LEN; i++) {
        const unsigned char *data = SAMPLE_TABLE[i].data;
        size_t len = SAMPLE_TABLE[i].len;

        /* v1 handle API result. */
        textdetect_t td = textdetect_new();
        textdetect_feed(td, data, len);
        textdetect_finish(td);
        size_t v1n = textdetect_num_candidates(td);

        /* v2 one-shot size query + full fetch. */
        int count = textdetect2_detect(data, len, 0, NULL, 0);
        CHECK(count >= 0);
        CHECK((size_t)count == v1n);

        textdetect2_result_t rows[64];
        size_t cap = count > 0 && (size_t)count < 64 ? (size_t)count : 64;
        int got = textdetect2_detect(data, len, 0, rows, cap);
        CHECK(got == count);
        if (got > 0) {
            /* The best answer agrees row by row. */
            CHECK_STR(textdetect2_id_name(rows[0].encoding),
                      textdetect_encoding(td, 0));
            CHECK(fabsf(rows[0].confidence
                        - textdetect_confidence(td, 0)) < 1e-6f);
        }
        textdetect_free(td);
    }
}

/* ------------------------------------------------------------------ */
/* Section 3 — provenance methods and language rows                    */
/* ------------------------------------------------------------------ */

static void test_methods_and_languages(void)
{
    textdetect2_result_t rows[64];

    /* BOM hit: UTF-8 with method 0 and confidence 0.99. */
    int n = textdetect2_detect("\xEF\xBB\xBFhello world", 15, 0, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 1);
    CHECK_STR(textdetect2_id_name(rows[0].encoding), "UTF-8");
    CHECK(rows[0].method == TEXTDETECT2_METHOD_BOM);
    CHECK(fabsf(rows[0].confidence - 0.99f) < 1e-6f);
    CHECK(rows[0].language == NULL);

    /* Statistical compat answer: KOI8-R carries "ru". */
    n = textdetect2_detect(SAMPLE_koi8r_ru, sizeof(SAMPLE_koi8r_ru),
                            0, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 30);
    CHECK_STR(textdetect2_id_name(rows[0].encoding), "KOI8-R");
    CHECK(rows[0].method == TEXTDETECT2_METHOD_STATISTICAL);
    CHECK_STR(rows[0].language, "ru");

    /* ASCII content answers ASCII. */
    n = textdetect2_detect("plain ascii text", 16, 0, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 0);
    CHECK_STR(textdetect2_id_name(rows[0].encoding), "ASCII");
}

/* ------------------------------------------------------------------ */
/* Section 4 — Modern mode and the flag set                           */
/* ------------------------------------------------------------------ */

static void test_modern_flags(void)
{
    textdetect2_result_t rows[64];
    int n;

    /* Valid UTF-8 with ample non-ASCII evidence: Modern answers
     * UTF-8 via strict validation (method 1). */
    n = textdetect2_detect(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                            TEXTDETECT2_FLAG_MODE_MODERN, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 1);
    CHECK(rows[0].method == TEXTDETECT2_METHOD_VALIDATED_UTF8);

    /* UTF8_DENY forbids the UTF-8 answer (Modern only). */
    n = textdetect2_detect(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                            TEXTDETECT2_FLAG_MODE_MODERN
                                | TEXTDETECT2_FLAG_UTF8_DENY,
                            rows, 64);
    CHECK(n >= 1);
    {
        int i;
        for (i = 0; i < n; i++)
            CHECK(rows[i].encoding != 1);
    }

    /* Compat ignores the policy flag (frozen pipeline). */
    n = textdetect2_detect(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                            TEXTDETECT2_FLAG_UTF8_DENY, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 1);

    /* ISO-2022-JP: allowed by default, denied with the flag. */
    n = textdetect2_detect(SAMPLE_iso2022jp_jp,
                            sizeof(SAMPLE_iso2022jp_jp),
                            TEXTDETECT2_FLAG_MODE_MODERN, rows, 64);
    CHECK(n >= 1);
    CHECK(rows[0].encoding == 11);
    CHECK_STR(rows[0].language, "ja");
    n = textdetect2_detect(SAMPLE_iso2022jp_jp,
                            sizeof(SAMPLE_iso2022jp_jp),
                            TEXTDETECT2_FLAG_MODE_MODERN
                                | TEXTDETECT2_FLAG_ISO2022JP_DENY,
                            rows, 64);
    CHECK(n >= 0);
    {
        int i;
        for (i = 0; i < n; i++)
            CHECK(rows[i].encoding != 11);
    }

    /* BOM-less UTF-16LE heuristic: interleaved NULs, method 3. */
    {
        unsigned char le[24];
        size_t i;
        const char *text = "no BOM here";
        for (i = 0; text[i]; i++) {
            le[2 * i] = (unsigned char)text[i];
            le[2 * i + 1] = 0;
        }
        n = textdetect2_detect(le, 2 * strlen(text),
                                TEXTDETECT2_FLAG_MODE_MODERN
                                    | TEXTDETECT2_FLAG_BOMLESS_UTF16_32,
                                rows, 64);
        CHECK(n >= 1);
        CHECK(rows[0].encoding == 2);
        CHECK_STR(textdetect2_id_name(rows[0].encoding), "UTF-16");
        CHECK(rows[0].method == TEXTDETECT2_METHOD_HEURISTIC);
        /* Without the flag the same bytes never answer UTF-16. */
        n = textdetect2_detect(le, 2 * strlen(text),
                                TEXTDETECT2_FLAG_MODE_MODERN, rows, 64);
        {
            int i;
            for (i = 0; i < n; i++)
                CHECK(rows[i].encoding != 2);
        }
    }
}

/* ------------------------------------------------------------------ */
/* Section 5 — capacities, truncation, invalid arguments, stability   */
/* ------------------------------------------------------------------ */

static void test_capacity_and_errors(void)
{
    textdetect2_result_t rows[64];

    /* Truncation: full count returned, only cap rows written. */
    int full = textdetect2_detect(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                                   0, NULL, 0);
    CHECK(full >= 1);
    memset(rows, 0, sizeof(rows));
    int got = textdetect2_detect(SAMPLE_utf8_ru, sizeof(SAMPLE_utf8_ru),
                                  0, rows, 1);
    CHECK(got == full);
    CHECK(rows[0].encoding == 1);
    CHECK(rows[1].encoding == 0); /* untouched beyond capacity */

    /* Invalid arguments: -1, and nothing written. */
    CHECK(textdetect2_detect(NULL, 8, 0, rows, 4) == -1);
    CHECK(textdetect2_detect("data", 4, 0, NULL, 4) == -1);
    CHECK(textdetect2_detect(NULL, 0, 0, rows, 4) == 0);
    /* Capacity zero with a NULL out is the documented size query. */
    CHECK(textdetect2_detect("data", 4, 0, NULL, 0) >= 0);

    /* Language pointers are process-static: repeated one-shots hand
     * out the same pointer (no per-call interning). */
    {
        textdetect2_result_t a[1], b[1];
        int na, nb;
        na = textdetect2_detect(SAMPLE_koi8r_ru, sizeof(SAMPLE_koi8r_ru),
                                 0, a, 1);
        nb = textdetect2_detect(SAMPLE_koi8r_ru, sizeof(SAMPLE_koi8r_ru),
                                 0, b, 1);
        CHECK(na >= 1 && nb >= 1);
        CHECK(a[0].language != NULL);
        CHECK(a[0].language == b[0].language);
        CHECK_STR(a[0].language, "ru");
    }

    /* Huge out-of-range id in a result can never happen from the
     * library, but the lookup must still behave. */
    CHECK(textdetect2_id_name(0x7FFFFFFFu) == NULL);
}

int main(void)
{
    test_id_space();
    test_one_shot_compat_matches_v1();
    test_methods_and_languages();
    test_modern_flags();
    test_capacity_and_errors();

    printf("test_abi_v2: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
