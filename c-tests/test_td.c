/*
 * test_td.c — comprehensive C consumer test for EncodeDetect's primary
 * textdetect_* C API.
 *
 * Includes ONLY the published public header (<textdetect.h>) and links
 * against the real shared library. No Rust internals are visible.
 *
 * All expected encoding/language/confidence values below were derived
 * from the upstream uchardet reference library (pinned revision
 * 06029ec3340cdf6bf9a6a537dafb3f39eda0560e) — they are oracle values,
 * not wishes. The primary API is the same certified engine as the
 * uchardet compatibility API, so the oracle values carry over.
 *
 * Build & run (Linux):
 *   gcc -O2 -I include -I c-tests c-tests/test_td.c \
 *       c-tests/samples.c c-tests/samples_table.c \
 *       -o test_td -L <libdir> -ltextdetect
 *   LD_LIBRARY_PATH=<libdir> ./test_td
 */
#include "textdetect.h"
#include "samples.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#if defined(_WIN32)
#include <windows.h>
#else
#include <pthread.h>
#endif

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

#define CHECK_CONF(actual, expected)                                    \
    do {                                                                \
        float a_ = (actual);                                            \
        float e_ = (float)(expected);                                   \
        checks++;                                                       \
        if (!(fabsf(a_ - e_) < 1e-6f)) {                                \
            failures++;                                                 \
            fprintf(stderr, "FAIL %s:%d: expected %.9g, got %.9g\n",    \
                    __FILE__, __LINE__, (double)e_, (double)a_);        \
        }                                                               \
    } while (0)

/* ------------------------------------------------------------------ */
/* Section 1 — lifecycle, null handling, error returns, version        */
/* ------------------------------------------------------------------ */

static void test_null_safety(void)
{
    /* NULL handle: defined no-ops / empty results (documented in
     * textdetect.h). */
    CHECK(textdetect_num_candidates(NULL) == 0);
    CHECK(textdetect_confidence(NULL, 0) == 0.0f);
    CHECK(textdetect_encoding(NULL, 0) != NULL);
    CHECK_STR(textdetect_encoding(NULL, 0), "");
    CHECK(textdetect_language(NULL, 0) == NULL);
    /* Zero length never touches the handle or buffer. */
    CHECK(textdetect_feed(NULL, NULL, 0) == 0);
    /* NULL data with positive length is rejected safely. */
    CHECK(textdetect_feed(NULL, "abc", 3) != 0);
    textdetect_finish(NULL);
    textdetect_reset(NULL);
    textdetect_weigh_language(NULL, "ru", 1.0f);
    textdetect_set_default_weight(NULL, 1.0f);
    /* free(NULL) is a no-op. */
    textdetect_free(NULL);

    /* NULL language name is a no-op; NULL data is rejected without
     * disturbing the detector. */
    textdetect_t td = textdetect_new();
    CHECK(td != NULL);
    textdetect_weigh_language(td, NULL, 2.0f);
    CHECK(textdetect_feed(td, NULL, 5) != 0);
    textdetect_finish(td);
    CHECK(textdetect_num_candidates(td) == 0);
    textdetect_free(td);
}

static void test_version(void)
{
    const char *v = textdetect_version();
    CHECK(v != NULL);
    CHECK(v[0] >= '0' && v[0] <= '9'); /* starts with a digit */
    CHECK(strstr(v, ".") != NULL);     /* dotted version string */
}

static void test_empty_and_invalid_lifecycle(void)
{
    textdetect_t td = textdetect_new();

    /* Getters before any data: empty but valid. */
    CHECK(textdetect_num_candidates(td) == 0);
    CHECK_STR(textdetect_encoding(td, 0), "");
    CHECK(textdetect_confidence(td, 0) == 0.0f);
    CHECK(textdetect_language(td, 0) == NULL);

    /* finish with no data. */
    textdetect_finish(td);
    CHECK(textdetect_num_candidates(td) == 0);
    CHECK_STR(textdetect_encoding(td, 0), "");

    /* Zero-length feeds are no-ops; the BOM window stays armed. */
    CHECK(textdetect_feed(td, "", 0) == 0);
    CHECK(textdetect_feed(td, "\xEF\xBB\xBF", 3) == 0);
    CHECK(textdetect_feed(td, "", 0) == 0);
    CHECK(textdetect_feed(td, "hi", 2) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
    CHECK_CONF(textdetect_confidence(td, 0), 0.99);

    /* Out-of-range candidates. */
    CHECK_STR(textdetect_encoding(td, 1000), "");
    CHECK(textdetect_confidence(td, 1000) == 0.0f);
    CHECK(textdetect_language(td, 1000) == NULL);

    /* Double finish is idempotent. */
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "UTF-8");

    /* Feed after finish without reset (defined behaviour). */
    CHECK(textdetect_feed(td, "x", 1) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "UTF-8");

    /* Reset clears results. */
    textdetect_reset(td);
    CHECK(textdetect_num_candidates(td) == 0);
    CHECK_STR(textdetect_encoding(td, 0), "");
    textdetect_free(td);
}

/* ------------------------------------------------------------------ */
/* Section 2 — oracle-derived detection expectations                    */
/* ------------------------------------------------------------------ */

struct expect {
    const char *sample;   /* SAMPLE_TABLE[].name */
    const char *encoding; /* oracle value, whole input */
    const char *language; /* NULL if the oracle reports NULL */
    double confidence;    /* oracle value */
};

/* Values measured from the upstream oracle library (see file header). */
static const struct expect EXPECT[] = {
    {"sjis_jp", "SHIFT_JIS", "ja", 1.0},
    {"eucjp_jp", "EUC-JP", "ja", 1.0},
    {"iso2022jp_jp", "ISO-2022-JP", "ja", 0.99000001},
    {"big5_tw", "BIG5", "zh", 0.918918908},
    {"euctw_tw", "EUC-TW", "zh", 0.699999988},
    {"gb18030_cn", "GB18030", "zh", 0.699999988},
    {"euckr_kr", "UHC", "ko", 0.699999988},
    {"johab_kr", "Johab", "ko", 0.699999988},
    {"iso2022kr_kr", "ISO-2022-KR", "ko", 0.99000001},
    {"koi8r_ru", "KOI8-R", "ru", 0.832289279},
    {"cp1251_ru", "WINDOWS-1251", "ru", 0.832289279},
    {"iso88595_ru", "ISO-8859-5", "ru", 0.832289279},
    {"iso88597_gr", "ISO-8859-7", "el", 0.859550714},
    {"cp1253_gr", "ISO-8859-7", "el", 0.859550714},
    {"iso88598_iw", "WINDOWS-1255", "he", 0.820489466},
    {"cp1255_iw", "WINDOWS-1255", "he", 0.820489466},
    {"iso88596_ar", "ISO-8859-6", "ar", 0.817481101},
    {"cp1256_ar", "WINDOWS-1256", "ar", 0.817481101},
    {"iso88592_cs", "ISO-8859-2", "cs", 0.798173547},
    {"cp1250_cs", "WINDOWS-1250", "cs", 0.798173547},
    {"iso885913_lv", "ISO-8859-13", "lv", 0.884217262},
    {"cp1257_lv", "ISO-8859-13", "lv", 0.884217262},
    {"iso885911_th", "TIS-620", "th", 0.800797403},
    {"cp1252_de", "ISO-8859-1", "de", 0.802881062},
    /* Short ISO-8859-1 French is ambiguous upstream: UTF-8/sv. */
    {"iso88591_fr", "UTF-8", "sv", 0.498783052},
    {"iso88594_et", "WINDOWS-1252", "et", 0.824349105},
    /* Short Norwegian sample is genuinely ambiguous upstream. */
    {"iso885910_no", "IBM852", "sk", 0.489813805},
    {"cp1258_vi", "WINDOWS-1258", "vi", 0.644325316},
    /* KOI8-U content is reported as KOI8-R/ru, like upstream. */
    {"koi8u_uk", "KOI8-R", "ru", 0.792455673},
    /* Mixed short UTF-8: no candidate above threshold. */
    {"utf8_multi", "", NULL, 0.0},
    {"utf8_ru", "UTF-8", "ru", 0.969700396},
    {"iso2022cn_cn", "GB18030", "zh", 0.699999988},
    {"hzgb_cn", "GB18030", "zh", 0.699999988},
};

static void test_sample_detection(void)
{
    size_t i;
    for (i = 0; i < sizeof EXPECT / sizeof EXPECT[0]; i++) {
        const struct expect *e = &EXPECT[i];
        size_t k;
        const unsigned char *data = NULL;
        size_t len = 0;
        for (k = 0; k < SAMPLE_TABLE_LEN; k++) {
            if (strcmp(SAMPLE_TABLE[k].name, e->sample) == 0) {
                data = SAMPLE_TABLE[k].data;
                len = SAMPLE_TABLE[k].len;
                break;
            }
        }
        CHECK(data != NULL);
        if (!data) continue;

        textdetect_t td = textdetect_new();
        CHECK(td != NULL);
        CHECK(textdetect_feed(td, data, len) == 0);
        textdetect_finish(td);

        if (e->encoding[0] == '\0') {
            CHECK(textdetect_num_candidates(td) == 0);
            CHECK_STR(textdetect_encoding(td, 0), "");
        } else {
            CHECK(textdetect_num_candidates(td) >= 1);
            CHECK_STR(textdetect_encoding(td, 0), e->encoding);
            if (e->language) {
                CHECK(textdetect_language(td, 0) != NULL);
                if (textdetect_language(td, 0))
                    CHECK_STR(textdetect_language(td, 0), e->language);
            } else {
                CHECK(textdetect_language(td, 0) == NULL);
            }
            CHECK_CONF(textdetect_confidence(td, 0), e->confidence);

            /* Candidate list properties: descending order, bounded
             * confidences, consistent lengths. */
            {
                size_t n = textdetect_num_candidates(td);
                size_t j;
                float prev = 2.0f;
                for (j = 0; j < n; j++) {
                    float c = textdetect_confidence(td, j);
                    CHECK(c >= 0.0f && c <= 1.000001f);
                    CHECK(c <= prev);
                    prev = c;
                    CHECK(textdetect_encoding(td, j)[0] != '\0');
                }
            }
        }
        textdetect_free(td);
    }
}

/* ------------------------------------------------------------------ */
/* Section 3 — BOMs, ASCII, short and malformed inputs                  */
/* ------------------------------------------------------------------ */

static void test_bom_detection(void)
{
    struct { const char *bytes; size_t len; const char *enc; } cases[] = {
        {"\xEF\xBB\xBFhello", 8, "UTF-8"},
        {"\xFF\xFEh\x00i\x00", 6, "UTF-16"},
        {"\xFE\xFF\x00h\x00i", 6, "UTF-16"},
        {"\xFF\xFE\x00\x00h\x00\x00\x00", 8, "UTF-32"},
        {"\x00\x00\xFE\xFF\x00\x00\x00h", 8, "UTF-32"},
    };
    size_t i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        textdetect_t td = textdetect_new();
        CHECK(textdetect_feed(td, cases[i].bytes, cases[i].len) == 0);
        textdetect_finish(td);
        CHECK_STR(textdetect_encoding(td, 0), cases[i].enc);
        if (strcmp(cases[i].enc, "UTF-8") == 0)
            CHECK_CONF(textdetect_confidence(td, 0), 0.99);
        textdetect_free(td);
    }
}

static void test_ascii_and_nbsp(void)
{
    textdetect_t td = textdetect_new();
    CHECK(textdetect_feed(td, "plain ascii text", 16) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "ASCII");
    CHECK_CONF(textdetect_confidence(td, 0), 0.99);
    CHECK(textdetect_language(td, 0) == NULL);
    textdetect_free(td);

    td = textdetect_new();
    CHECK(textdetect_feed(td, "text with nbsp\xA0inside", 20) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "ISO-8859-1");
    textdetect_free(td);
}

static void test_short_inputs(void)
{
    struct { const char *bytes; size_t len; size_t n; const char *enc; } cases[] = {
        {"A", 1, 1, "ASCII"},
        {"\xEF\xBB", 2, 2, "ISO-8859-5"}, /* 2-byte BOM fragment: no shortcut */
        {"\xEF\xBB\xBF", 3, 1, "UTF-8"},
    };
    size_t i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        textdetect_t td = textdetect_new();
        CHECK(textdetect_feed(td, cases[i].bytes, cases[i].len) == 0);
        textdetect_finish(td);
        CHECK(textdetect_num_candidates(td) == cases[i].n);
        CHECK_STR(textdetect_encoding(td, 0), cases[i].enc);
        textdetect_free(td);
    }
}

static void test_malformed_utf8(void)
{
    struct { const char *bytes; size_t len; const char *enc; } cases[] = {
        {"\x80\x80\x80" "a", 4, ""},
        {"\xD0 a", 3, ""},
        {"\xE2\x82 ", 3, "MAC-CYRILLIC"},
        {"\xF0\x9F\x98 ", 4, "CP737"},
        {"\xC0\x80\xC1\xBF" "a", 6, "BIG5"},
        {"\xE0\x80\x80" "b", 4, "BIG5"},
        {"\xED\xA0\x80\xED\xB0\x80" "c", 8, "BIG5"},
        {"\xF4\x90\x80\x80" "d", 5, "BIG5"},
        {"\xD0\xBF\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82", 12, "UTF-8"},
    };
    size_t i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        textdetect_t td = textdetect_new();
        CHECK(textdetect_feed(td, cases[i].bytes, cases[i].len) == 0);
        textdetect_finish(td);
        CHECK_STR(textdetect_encoding(td, 0), cases[i].enc);
        textdetect_free(td);
    }
}

static void test_escape_detection(void)
{
    textdetect_t td = textdetect_new();
    const char *jp = "\x1B$B\x24\x22\x24\x24\x1B(B trailer";
    CHECK(textdetect_feed(td, jp, strlen(jp)) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "ISO-2022-JP");
    CHECK_STR(textdetect_language(td, 0), "ja");
    textdetect_free(td);

    td = textdetect_new();
    const char *kr = "\x1B$)C\x0E\x30\x21\x30\x22\x0F end";
    CHECK(textdetect_feed(td, kr, strlen(kr)) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "ISO-2022-KR");
    CHECK_STR(textdetect_language(td, 0), "ko");
    textdetect_free(td);
}

/* ------------------------------------------------------------------ */
/* Section 4 — incremental feeding                                     */
/* ------------------------------------------------------------------ */

static void test_incremental(void)
{
    /* Whole-input vs byte-by-byte vs interleaved-empty feeding.
     *
     * The top candidate legitimately depends on the chunking
     * (upstream's group probers see different segmentations). The
     * expectations below are the upstream oracle's values for the
     * byte-by-byte (fixed1) and interleaved-empty (altempty)
     * schedules — not copies of the whole-input results.
     */
    struct {
        const char *sample;
        const char *fixed1_enc;
        const char *fixed1_lang;
        const char *altempty_enc;
        const char *altempty_lang;
    } chunked[] = {
        {"sjis_jp", "SHIFT_JIS", "ja", "SHIFT_JIS", "ja"},
        {"eucjp_jp", "EUC-JP", "ja", "EUC-JP", "ja"},
        {"iso2022jp_jp", "ISO-2022-JP", "ja", "ISO-2022-JP", "ja"},
        {"big5_tw", "BIG5", "zh", "BIG5", "zh"},
        {"euctw_tw", "EUC-TW", "zh", "EUC-TW", "zh"},
        {"gb18030_cn", "GB18030", "zh", "GB18030", "zh"},
        {"euckr_kr", "UHC", "ko", "UHC", "ko"},
        {"johab_kr", "Johab", "ko", "Johab", "ko"},
        {"iso2022kr_kr", "ISO-2022-KR", "ko", "ISO-2022-KR", "ko"},
        {"koi8r_ru", "KOI8-R", "ru", "KOI8-R", "ru"},
        {"cp1251_ru", "WINDOWS-1251", "ru", "WINDOWS-1251", "ru"},
        {"iso88595_ru", "ISO-8859-5", "ru", "ISO-8859-5", "ru"},
        {"iso88597_gr", "ISO-8859-7", "el", "ISO-8859-7", "el"},
        {"cp1253_gr", "ISO-8859-7", "el", "ISO-8859-7", "el"},
        {"iso88598_iw", "WINDOWS-1255", "he", "WINDOWS-1255", "he"},
        {"cp1255_iw", "WINDOWS-1255", "he", "WINDOWS-1255", "he"},
        {"iso88596_ar", "ISO-8859-6", "ar", "ISO-8859-6", "ar"},
        {"cp1256_ar", "WINDOWS-1256", "ar", "WINDOWS-1256", "ar"},
        {"iso88592_cs", "UTF-8", "cs", "ISO-8859-2", "cs"},
        {"cp1250_cs", "UTF-8", "cs", "WINDOWS-1250", "cs"},
        {"iso885913_lv", "WINDOWS-1251", "ru", "ISO-8859-13", "lv"},
        {"cp1257_lv", "WINDOWS-1251", "ru", "ISO-8859-13", "lv"},
        {"iso885911_th", "TIS-620", "th", "TIS-620", "th"},
        {"cp1252_de", "WINDOWS-1251", "ru", "ISO-8859-1", "de"},
        {"iso88591_fr", "WINDOWS-1255", "he", "UTF-8", "sv"},
        {"iso88594_et", "KOI8-R", "ru", "WINDOWS-1252", "et"},
        {"iso885910_no", "KOI8-R", "ru", "UTF-8", "lv"},
        {"cp1258_vi", "WINDOWS-1251", "be", "WINDOWS-1258", "vi"},
        {"koi8u_uk", "KOI8-R", "ru", "KOI8-R", "ru"},
        {"utf8_multi", "ISO-8859-7", "el", "", NULL},
        {"utf8_ru", "UTF-8", "ru", "UTF-8", "ru"},
        {"iso2022cn_cn", "GB18030", "zh", "GB18030", "zh"},
        {"hzgb_cn", "GB18030", "zh", "GB18030", "zh"},
    };
    size_t k;
    for (k = 0; k < sizeof chunked / sizeof chunked[0]; k++) {
        const unsigned char *data = NULL;
        size_t len = 0;
        size_t i;
        textdetect_t incr, alt;
        size_t j;

        for (j = 0; j < SAMPLE_TABLE_LEN; j++) {
            if (strcmp(SAMPLE_TABLE[j].name, chunked[k].sample) == 0) {
                data = SAMPLE_TABLE[j].data;
                len = SAMPLE_TABLE[j].len;
                break;
            }
        }
        CHECK(data != NULL);
        if (!data) continue;

        /* Byte-by-byte. */
        incr = textdetect_new();
        for (i = 0; i < len; i++)
            CHECK(textdetect_feed(incr, data + i, 1) == 0);
        textdetect_finish(incr);
        CHECK_STR(textdetect_encoding(incr, 0), chunked[k].fixed1_enc);
        if (chunked[k].fixed1_lang)
            CHECK_STR(textdetect_language(incr, 0), chunked[k].fixed1_lang);
        else
            CHECK(textdetect_language(incr, 0) == NULL);
        textdetect_free(incr);

        /* Interleaved empty calls, 8-byte chunks. */
        alt = textdetect_new();
        for (i = 0; i < len; i += 8) {
            size_t n = len - i < 8 ? len - i : 8;
            CHECK(textdetect_feed(alt, "", 0) == 0);
            CHECK(textdetect_feed(alt, data + i, n) == 0);
        }
        textdetect_finish(alt);
        CHECK_STR(textdetect_encoding(alt, 0), chunked[k].altempty_enc);
        if (chunked[k].altempty_lang)
            CHECK_STR(textdetect_language(alt, 0), chunked[k].altempty_lang);
        else
            CHECK(textdetect_language(alt, 0) == NULL);
        textdetect_free(alt);
    }
}

/* ------------------------------------------------------------------ */
/* Section 5 — weighting, reset, independence, stress                   */
/* ------------------------------------------------------------------ */

static const char *RU_TEXT =
    "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 \xD0\xBC\xD0\xB0\xD0\xBB"
    "\xD0\xB5\xD0\xBD\xD1\x8C\xD0\xBA\xD0\xBE\xD0\xBC \xD0\xBF\xD0\xBE"
    "\xD1\x80\xD1\x82\xD0\xBE\xD0\xB2\xD0\xBE\xD0\xBC \xD0\xB3\xD0\xBE"
    "\xD1\x80\xD0\xBE\xD0\xB4\xD0\xB5 \xD0\xBD\xD0\xB0\xD1\x87\xD0\xB8"
    "\xD0\xBD\xD0\xB0\xD0\xBB\xD0\xBE\xD1\x81\xD1\x8C \xD1\x82\xD0\xB8"
    "\xD1\x85\xD0\xBE\x2E \xD0\xA0\xD1\x8B\xD0\xB1\xD0\xB0\xD0\xBA\xD0"
    "\xB8 \xD0\xBF\xD1\x80\xD0\xBE\xD0\xB2\xD0\xB5\xD1\x80\xD1\x8F\xD0"
    "\xBB\xD0\xB8 \xD1\x81\xD0\xB5\xD1\x82\xD0\xB8\x2C \xD1\x87\xD0\xB8"
    "\xD0\xBD\xD0\xB8\xD0\xBB\xD0\xB8 \xD0\xBB\xD0\xBE\xD0\xB4\xD0\xBA"
    "\xD0\xB8 \xD0\xB8 \xD1\x81\xD0\xBF\xD0\xBE\xD1\x80\xD0\xB8\xD0\xBB"
    "\xD0\xB8\x2E";

static void test_language_weighting(void)
{
    /* Plain: UTF-8/ru first (oracle 0.9721). Weigh ru at 0.5:
     * UTF-8/uk becomes first (oracle 0.9421). */
    textdetect_t td = textdetect_new();
    CHECK(textdetect_feed(td, RU_TEXT, strlen(RU_TEXT)) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
    CHECK_STR(textdetect_language(td, 0), "ru");
    CHECK_CONF(textdetect_confidence(td, 0), 0.972100198);

    textdetect_weigh_language(td, "ru", 0.5f);
    CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
    CHECK_STR(textdetect_language(td, 0), "uk");
    CHECK_CONF(textdetect_confidence(td, 0), 0.942080438);

    /* Post-hoc reweighing again: ru at 3.0 restores ru. */
    textdetect_weigh_language(td, "ru", 3.0f);
    CHECK_STR(textdetect_language(td, 0), "ru");
    textdetect_free(td);

    /* set_default_weight alone never activates the weighed list
     * (upstream quirk, preserved). */
    td = textdetect_new();
    textdetect_set_default_weight(td, 0.5f);
    CHECK(textdetect_feed(td, "\xEF\xBB\xBFhello", 8) == 0);
    textdetect_finish(td);
    CHECK_CONF(textdetect_confidence(td, 0), 0.99);
    textdetect_free(td);

    /* set_default_weight plus one weight applies the default to the
     * language-less candidates. */
    td = textdetect_new();
    textdetect_set_default_weight(td, 0.5f);
    textdetect_weigh_language(td, "en", 1.5f);
    CHECK(textdetect_feed(td, "\xEF\xBB\xBFhello", 8) == 0);
    textdetect_finish(td);
    CHECK_CONF(textdetect_confidence(td, 0), 0.495);
    textdetect_free(td);
}

static void test_reset_and_reuse(void)
{
    textdetect_t td = textdetect_new();
    int round;

    /* Weights survive reset (upstream behaviour). */
    textdetect_weigh_language(td, "ru", 0.5f);

    for (round = 0; round < 3; round++) {
        CHECK(textdetect_feed(td, RU_TEXT, strlen(RU_TEXT)) == 0);
        textdetect_finish(td);
        CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
        /* ru is down-weighted: uk leads. */
        CHECK_STR(textdetect_language(td, 0), "uk");
        textdetect_reset(td);
        CHECK(textdetect_num_candidates(td) == 0);
    }
    textdetect_free(td);
}

static void test_multiple_handles(void)
{
    textdetect_t a = textdetect_new();
    textdetect_t b = textdetect_new();
    textdetect_t c = textdetect_new();
    CHECK(textdetect_feed(a, "\xEF\xBB\xBFutf8 text", 13) == 0);
    CHECK(textdetect_feed(b, "plain ascii text", 16) == 0);
    CHECK(textdetect_feed(c, RU_TEXT, strlen(RU_TEXT)) == 0);
    /* Interleave finalization. */
    textdetect_finish(b);
    textdetect_finish(a);
    textdetect_finish(c);
    CHECK_STR(textdetect_encoding(a, 0), "UTF-8");
    CHECK_STR(textdetect_encoding(b, 0), "ASCII");
    CHECK_STR(textdetect_encoding(c, 0), "UTF-8");
    CHECK_STR(textdetect_language(c, 0), "ru");
    textdetect_free(b);
    CHECK_STR(textdetect_encoding(a, 0), "UTF-8"); /* a unaffected by b's death */
    textdetect_free(a);
    textdetect_free(c);
}

static void test_repeated_cycles(void)
{
    int i;
    for (i = 0; i < 5000; i++) {
        textdetect_t td = textdetect_new();
        CHECK(textdetect_feed(td, RU_TEXT, strlen(RU_TEXT)) == 0);
        textdetect_finish(td);
        CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
        textdetect_reset(td);
        CHECK(textdetect_feed(td, "\xEF\xBB\xBFx", 4) == 0);
        textdetect_finish(td);
        CHECK_STR(textdetect_encoding(td, 0), "UTF-8");
        textdetect_free(td);
    }
}

static void test_large_input(void)
{
    const size_t len = 10u * 1024 * 1024;
    char *buf = (char *)malloc(len);
    size_t i;
    textdetect_t td;
    CHECK(buf != NULL);
    if (!buf) return;
    for (i = 0; i < len; i++)
        buf[i] = (char)('a' + (i % 26));
    td = textdetect_new();
    CHECK(textdetect_feed(td, buf, len) == 0);
    textdetect_finish(td);
    CHECK_STR(textdetect_encoding(td, 0), "ASCII");
    textdetect_free(td);
    free(buf);
}

static void test_long_running(void)
{
    /* 2000 full detections over the sample battery. */
    int round;
    for (round = 0; round < 2000; round++) {
        size_t k = (size_t)round % SAMPLE_TABLE_LEN;
        textdetect_t td = textdetect_new();
        CHECK(textdetect_feed(td, SAMPLE_TABLE[k].data,
                              SAMPLE_TABLE[k].len) == 0);
        textdetect_finish(td);
        CHECK(textdetect_encoding(td, 0) != NULL);
        textdetect_free(td);
    }
}

/* ------------------------------------------------------------------ */
/* Section 6 — strings and pointers                                    */
/* ------------------------------------------------------------------ */

static void test_string_semantics(void)
{
    textdetect_t td = textdetect_new();
    const char *p1, *p2;
    CHECK(textdetect_feed(td, RU_TEXT, strlen(RU_TEXT)) == 0);
    textdetect_finish(td);

    /* Repeated queries return the same pointer (no per-call churn). */
    p1 = textdetect_encoding(td, 0);
    p2 = textdetect_encoding(td, 0);
    CHECK(p1 == p2);
    CHECK_STR(p1, "UTF-8");

    /* Strings stay valid across pure getter calls. */
    {
        size_t n = textdetect_num_candidates(td);
        size_t i;
        for (i = 0; i < n; i++) {
            CHECK(textdetect_encoding(td, i) != NULL);
            CHECK(textdetect_encoding(td, i)[0] != '\0');
        }
        CHECK_STR(p1, "UTF-8");
    }

    /* Empty-string results for missing encodings are stable pointers. */
    {
        textdetect_t fresh = textdetect_new();
        CHECK_STR(textdetect_encoding(fresh, 0), "");
        textdetect_free(fresh);
    }
    textdetect_free(td);
}

/* ------------------------------------------------------------------ */
/* Section 7 — threads: independent handles on separate threads        */
/* ------------------------------------------------------------------ */

struct thread_arg {
    int iterations;
    int failed;
};

#if defined(_WIN32)
static DWORD WINAPI thread_fn(LPVOID param)
#else
static void *thread_fn(void *param)
#endif
{
    struct thread_arg *ta = (struct thread_arg *)param;
    int i;
    for (i = 0; i < ta->iterations; i++) {
        textdetect_t td = textdetect_new();
        if (!td) { ta->failed++; break; }
        if (textdetect_feed(td, RU_TEXT, strlen(RU_TEXT)) != 0)
            ta->failed++;
        textdetect_finish(td);
        if (strcmp(textdetect_encoding(td, 0), "UTF-8") != 0)
            ta->failed++;
        textdetect_weigh_language(td, "ru", 0.5f);
        if (strcmp(textdetect_language(td, 0) ? textdetect_language(td, 0) : "",
                   "uk") != 0)
            ta->failed++;
        textdetect_reset(td);
        textdetect_free(td);
    }
#if defined(_WIN32)
    return 0;
#else
    return NULL;
#endif
}

static void test_threads(void)
{
    enum { NTHREADS = 4, ITERS = 200 };
    struct thread_arg args[NTHREADS];
#if defined(_WIN32)
    HANDLE threads[NTHREADS];
#else
    pthread_t threads[NTHREADS];
#endif
    int i;
    for (i = 0; i < NTHREADS; i++) {
        args[i].iterations = ITERS;
        args[i].failed = 0;
    }
    for (i = 0; i < NTHREADS; i++) {
#if defined(_WIN32)
        threads[i] = CreateThread(NULL, 0, thread_fn, &args[i], 0, NULL);
        CHECK(threads[i] != NULL);
#else
        CHECK(pthread_create(&threads[i], NULL, thread_fn, &args[i]) == 0);
#endif
    }
    for (i = 0; i < NTHREADS; i++) {
#if defined(_WIN32)
        WaitForSingleObject(threads[i], INFINITE);
        CloseHandle(threads[i]);
#else
        pthread_join(threads[i], NULL);
#endif
    }
    for (i = 0; i < NTHREADS; i++)
        CHECK(args[i].failed == 0);
}

/* ------------------------------------------------------------------ */

int main(void)
{
    test_null_safety();
    test_version();
    test_empty_and_invalid_lifecycle();
    test_sample_detection();
    test_bom_detection();
    test_ascii_and_nbsp();
    test_short_inputs();
    test_malformed_utf8();
    test_escape_detection();
    test_incremental();
    test_language_weighting();
    test_reset_and_reuse();
    test_multiple_handles();
    test_string_semantics();
    test_repeated_cycles();
    test_large_input();
    test_long_running();
    test_threads();

    printf("test_td: %d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
