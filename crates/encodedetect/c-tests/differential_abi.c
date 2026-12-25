/*
 * differential_abi.c — ABI-level differential driver.
 *
 * The same source is compiled twice: once against upstream uchardet
 * (the pinned reference oracle) and once against EncodeDetect's
 * uchardet-compatible ABI. The two binaries must produce
 * byte-identical output for every scenario, wherever upstream
 * behaviour is defined.
 *
 * Usage:
 *   differential_abi --files F1 [F2 ...]   run the battery per file
 *   differential_abi --samples             run the battery on the
 *                                          embedded encoding samples
 *   differential_abi --synthetic           run adversarial inputs
 *
 * Output goes to stdout, one line per observation, fully
 * deterministic (fixed pseudo-random schedule seeds).
 */
#include "uchardet.h"
#include "samples.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ------------------------------------------------------------------ */
/* Deterministic pseudo-random chunk schedule (identical code on both */
/* sides, so the schedule itself cannot diverge).                     */
/* ------------------------------------------------------------------ */

static unsigned long long sched_state;

static void sched_seed(unsigned long long s) { sched_state = s; }

static size_t sched_next(void)
{
    /* xorshift64* — deterministic across platforms/toolchains. */
    sched_state ^= sched_state >> 12;
    sched_state ^= sched_state << 25;
    sched_state ^= sched_state >> 27;
    return (size_t)((sched_state * 0x2545F4914F6CDD1DULL) >> 33);
}

/* ------------------------------------------------------------------ */
/* Result printing                                                     */
/* ------------------------------------------------------------------ */

static void print_candidates(const char *tag, uchardet_t ud)
{
    size_t n = uchardet_get_n_candidates(ud);
    size_t i;
    printf("%s N=%lu\n", tag, (unsigned long)n);
    for (i = 0; i < n; i++) {
        const char *enc = uchardet_get_encoding(ud, i);
        const char *lang = uchardet_get_language(ud, i);
        float conf = uchardet_get_confidence(ud, i);
        printf("%s C%lu ENC=%s LANG=%s CONF=%.9g\n", tag, (unsigned long)i,
               enc ? enc : "(null)", lang ? lang : "NULL", (double)conf);
    }
}

/* ------------------------------------------------------------------ */
/* Feeding schedules                                                   */
/* ------------------------------------------------------------------ */

static int feed_whole(uchardet_t ud, const unsigned char *data, size_t len)
{
    return uchardet_handle_data(ud, (const char *)data, len);
}

static int feed_fixed(uchardet_t ud, const unsigned char *data, size_t len,
                      size_t chunk)
{
    size_t off;
    int rc = 0;
    for (off = 0; off < len; off += chunk) {
        size_t n = len - off < chunk ? len - off : chunk;
        rc |= uchardet_handle_data(ud, (const char *)(data + off), n);
    }
    return rc;
}

static int feed_alternating_empty(uchardet_t ud, const unsigned char *data,
                                  size_t len)
{
    size_t off;
    int rc = 0;
    /* empty, 8 bytes, empty, 8 bytes, ... */
    rc |= uchardet_handle_data(ud, (const char *)data, 0);
    for (off = 0; off < len; off += 8) {
        size_t n = len - off < 8 ? len - off : 8;
        rc |= uchardet_handle_data(ud, (const char *)(data + off), n);
        rc |= uchardet_handle_data(ud, (const char *)(data + off), 0);
    }
    return rc;
}

static int feed_random(uchardet_t ud, const unsigned char *data, size_t len,
                       unsigned long long seed)
{
    size_t off = 0;
    int rc = 0;
    sched_seed(seed);
    while (off < len) {
        size_t n = 1 + sched_next() % 97;
        if (n > len - off) n = len - off;
        rc |= uchardet_handle_data(ud, (const char *)(data + off), n);
        off += n;
    }
    return rc;
}

static int feed_split(uchardet_t ud, const unsigned char *data, size_t len,
                      size_t pos)
{
    int rc = 0;
    if (pos > len) pos = len;
    rc |= uchardet_handle_data(ud, (const char *)data, pos);
    rc |= uchardet_handle_data(ud, (const char *)(data + pos), len - pos);
    return rc;
}

/* ------------------------------------------------------------------ */
/* Scenario battery                                                    */
/* ------------------------------------------------------------------ */

static void battery(const char *name, const unsigned char *data, size_t len)
{
    uchardet_t ud;
    static const size_t fixed[] = {1, 2, 3, 7, 13, 64, 1024};
    size_t i;
    char tag[64];

    /* Plain schedules. */
    ud = uchardet_new();
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/whole", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    for (i = 0; i < sizeof fixed / sizeof fixed[0]; i++) {
        ud = uchardet_new();
        feed_fixed(ud, data, len, fixed[i]);
        uchardet_data_end(ud);
        snprintf(tag, sizeof tag, "%s/fixed%lu", name, (unsigned long)fixed[i]);
        print_candidates(tag, ud);
        uchardet_delete(ud);
    }

    ud = uchardet_new();
    feed_alternating_empty(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/altempty", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    ud = uchardet_new();
    feed_random(ud, data, len, 0x5EEDULL);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/rand", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Split every position in the first 64 bytes (and mid/end). */
    for (i = 0; i < len && i < 64; i++) {
        ud = uchardet_new();
        feed_split(ud, data, len, i);
        uchardet_data_end(ud);
        snprintf(tag, sizeof tag, "%s/split%lu", name, (unsigned long)i);
        print_candidates(tag, ud);
        uchardet_delete(ud);
    }
    if (len > 64) {
        size_t mid = len / 2;
        ud = uchardet_new();
        feed_split(ud, data, len, mid);
        uchardet_data_end(ud);
        snprintf(tag, sizeof tag, "%s/splitmid", name);
        print_candidates(tag, ud);
        uchardet_delete(ud);
    }

    /* Language weighting schedules (whole input). */
    ud = uchardet_new();
    uchardet_weigh_language(ud, "ru", 0.5f);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/w-ru05", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    ud = uchardet_new();
    uchardet_weigh_language(ud, "ru", 2.0f);
    uchardet_weigh_language(ud, "uk", 0.25f);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/w-ru2uk025", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    ud = uchardet_new();
    uchardet_set_default_weight(ud, 0.5f);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/w-def05", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    ud = uchardet_new();
    uchardet_set_default_weight(ud, 0.5f);
    uchardet_weigh_language(ud, "en", 1.5f);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/w-def05en15", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Post-hoc reweighing. */
    ud = uchardet_new();
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/post-plain", name);
    print_candidates(tag, ud);
    uchardet_weigh_language(ud, "ru", 0.5f);
    snprintf(tag, sizeof tag, "%s/post-ru05", name);
    print_candidates(tag, ud);
    uchardet_weigh_language(ud, "ru", 3.0f);
    snprintf(tag, sizeof tag, "%s/post-ru3", name);
    print_candidates(tag, ud);
    uchardet_set_default_weight(ud, 0.01f);
    snprintf(tag, sizeof tag, "%s/post-def001", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Lifecycle: reset and reuse (unweighted: fully defined). */
    ud = uchardet_new();
    feed_whole(ud, data, len > 1 ? len / 2 : len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/half", name);
    print_candidates(tag, ud);
    uchardet_reset(ud);
    snprintf(tag, sizeof tag, "%s/afterreset", name);
    print_candidates(tag, ud);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/reused", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Double data_end. */
    ud = uchardet_new();
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/doubleend", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Feed after data_end (no reset). */
    ud = uchardet_new();
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    uchardet_handle_data(ud, "x", 1);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/feedafterend", name);
    print_candidates(tag, ud);
    uchardet_delete(ud);

    /* Weighted reset: only n_candidates afterwards (string reads are
     * undefined behaviour in upstream — freed memory — and are
     * deliberately not compared). */
    ud = uchardet_new();
    uchardet_weigh_language(ud, "ru", 0.5f);
    feed_whole(ud, data, len);
    uchardet_data_end(ud);
    snprintf(tag, sizeof tag, "%s/wres-before", name);
    print_candidates(tag, ud);
    uchardet_reset(ud);
    snprintf(tag, sizeof tag, "%s/wres-after", name);
    printf("%s N=%lu\n", tag,
           (unsigned long)uchardet_get_n_candidates(ud));
    uchardet_delete(ud);
}

/* ------------------------------------------------------------------ */
/* File battery                                                        */
/* ------------------------------------------------------------------ */

static unsigned char *read_file(const char *path, size_t *out_len)
{
    FILE *f = fopen(path, "rb");
    unsigned char *buf;
    long sz;
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) { fclose(f); return NULL; }
    sz = ftell(f);
    if (sz < 0) { fclose(f); return NULL; }
    rewind(f);
    buf = (unsigned char *)malloc((size_t)sz ? (size_t)sz : 1);
    if (!buf) { fclose(f); return NULL; }
    if (sz > 0 && fread(buf, 1, (size_t)sz, f) != (size_t)sz) {
        fclose(f);
        free(buf);
        return NULL;
    }
    fclose(f);
    *out_len = (size_t)sz;
    return buf;
}

static void file_battery(const char *path)
{
    size_t len = 0;
    unsigned char *data = read_file(path, &len);
    if (!data) {
        printf("F %s READ-ERROR\n", path);
        return;
    }
    battery(path, data, len);
    free(data);
}

/* ------------------------------------------------------------------ */
/* Synthetic adversarial inputs                                        */
/* ------------------------------------------------------------------ */

/* MSVC's C mode rejects `= {}`; use a 1-byte array with explicit
 * length 0 (empty input is a no-op anyway). */
static const unsigned char SYN_EMPTY[] = {0};

static const unsigned char SYN_ONE[] = {'A'};
static const unsigned char SYN_TWO[] = {0xEF, 0xBB};
static const unsigned char SYN_THREE[] = {0xEF, 0xBB, 0xBF};
static const unsigned char SYN_BOM_ONLY_UTF8[] = {0xEF, 0xBB, 0xBF};
static const unsigned char SYN_BOM_UTF16LE[] = {0xFF, 0xFE, 'h', 0, 'i', 0};
static const unsigned char SYN_BOM_UTF16BE[] = {0xFE, 0xFF, 0, 'h', 0, 'i'};
static const unsigned char SYN_BOM_UTF32LE[] = {0xFF, 0xFE, 0, 0, 'h', 0, 0, 0};
static const unsigned char SYN_BOM_UTF32BE[] = {0, 0, 0xFE, 0xFF, 0, 0, 0, 'h'};
static const unsigned char SYN_BOM_TRUNC1[] = {0xEF};
static const unsigned char SYN_BOM_TRUNC2[] = {0xEF, 0xBB};
static const unsigned char SYN_BOM_TRUNC3[] = {0xFF, 0xFE};
static const unsigned char SYN_BOM_TRUNC4[] = {0, 0, 0xFE};
static const unsigned char SYN_BOM_LATE[] = {'h', 'i', 0xEF, 0xBB, 0xBF, 'x'};
static const unsigned char SYN_UTF8_VALID[] = {
    0xD0, 0xBF, 0xD1, 0x80, 0xD0, 0xB8, 0xD0, 0xB2, 0xD0, 0xB5, 0xD1,
    0x82, 0x20, 0xD0, 0xBC, 0xD0, 0xB8, 0xD1, 0x80, 0x20, 0xE2, 0x82,
    0xAC, 0x20, 0xF0, 0x9F, 0x98, 0x80, 0x20, 0x74, 0x65, 0x78, 0x74};
static const unsigned char SYN_UTF8_LONE_CONT[] = {0x80, 0x80, 0x80, 'a'};
static const unsigned char SYN_UTF8_TRUNC_2B[] = {0xD0, ' ', 'a'};
static const unsigned char SYN_UTF8_TRUNC_3B[] = {0xE2, 0x82, ' '};
static const unsigned char SYN_UTF8_TRUNC_4B[] = {0xF0, 0x9F, 0x98, ' '};
static const unsigned char SYN_UTF8_OVERLONG[] = {0xC0, 0x80, 0xC1, 0xBF, 'a'};
static const unsigned char SYN_UTF8_OVERLONG3[] = {0xE0, 0x80, 0x80, 'b'};
static const unsigned char SYN_UTF8_SURROGATE[] = {0xED, 0xA0, 0x80, 0xED, 0xB0, 0x80, 'c'};
static const unsigned char SYN_UTF8_OUTOFRANGE[] = {0xF4, 0x90, 0x80, 0x80, 'd'};
static const unsigned char SYN_UTF8_MIXED[] = {
    0xD0, 0xBF, 0x80, 0xD1, 0xC0, 0xB2, 0xD0, 0xB5, 0xFF};
static const unsigned char SYN_HIGH_ALTERNATING[] = {
    0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA,
    0x55, 0xAA, 0x55, 0xAA, 0x55};
static const unsigned char SYN_HIGH_RANDOM[] = {
    0x9C, 0xA1, 0x8E, 0xB4, 0x92, 0xC3, 0x89, 0xD6, 0x87, 0xB8, 0xA5,
    0x93, 0xC0, 0x8F, 0xB2, 0x9E, 0xD9, 0x84, 0xA7, 0x90};
static const unsigned char SYN_NULS[] = {0, 0, 0, 0, 0, 0, 0, 0};
static const unsigned char SYN_NUL_MIX[] = {'a', 0, 'b', 0, 'c', 0, 0, 'd'};
static const unsigned char SYN_NBSP[] = {'t', 'e', 'x', 't', 0xA0, 'h', 'e', 'r', 'e'};
static const unsigned char SYN_ESC_JP[] = {0x1B, '$', 'B', 0x24, 0x22, 0x24, 0x24,
    0x1B, '(', 'B', ' ', 't', 'r', 'a', 'i', 'l', 'e', 'r'};
static const unsigned char SYN_ESC_JP_PART[] = {0x1B, '$'};
static const unsigned char SYN_ESC_KR[] = {0x1B, '$', ')', 'C', 0x0E, 0x30, 0x21,
    0x30, 0x22, 0x0F, ' ', 'e', 'n', 'd'};
static const unsigned char SYN_ESC_CN[] = {0x1B, '$', ')', 'A', 0x0E, 0xB4, 0xF3,
    0xBC, 0xD2, 0xBA, 0xC3, 0x0F, ' ', 'e', 'n', 'd'};
static const unsigned char SYN_ESC_HZ[] = {'~', '{', 0xB4, 0xF3, 0xBC, 0xD2,
    '~', '}', ' ', 'a', 'f', 't', 'e', 'r'};
static const unsigned char SYN_ESC_BARE[] = {0x1B};
static const unsigned char SYN_ESC_ASCII[] = {0x1B, '(', 'B', ' ', 'p', 'l', 'a', 'i', 'n'};
static const unsigned char SYN_1023_HIGH[] = {0};
static const unsigned char SYN_1024_HIGH[] = {0};
static const unsigned char SYN_1025_HIGH[] = {0};
static const unsigned char SYN_4096_HIGH[] = {0};
static const unsigned char SYN_100K_ASCII[] = {0};
static const unsigned char SYN_SJIS_FRAG[] = {0x82, 0xB1, 0x82, 0xF1, 0x82,
    0xC9, 0x82, 0xBF, 0x82, 0xCD, 0x90, 0xA2, 0x8A, 0x45};
static const unsigned char SYN_EUCJP_FRAG[] = {0xA4, 0xB3, 0xA4, 0xF3, 0xA4,
    0xCB, 0xA4, 0xC1, 0xA4, 0xCF, 0xC0, 0xA4, 0xB3, 0xA6};
static const unsigned char SYN_BIG5_FRAG[] = {0xB9, 0xEA, 0xAC, 0x4F, 0xB4,
    0xFA, 0xC5, 0xE9, 0xA4, 0xE5, 0xA5, 0xF3};
static const unsigned char SYN_GB_FRAG[] = {0xD5, 0xE2, 0xCA, 0xC7, 0xD2,
    0xBB, 0xB8, 0xF6, 0xB2, 0xE2, 0xCA, 0xD4};
static const unsigned char SYN_KOR_FRAG[] = {0xC0, 0xCC, 0xB0, 0xC5, 0xB4,
    0xC2, 0xC5, 0xD7, 0xBD, 0xBA, 0xC6, 0xAE};

struct syn {
    const char *name;
    const unsigned char *data;
    size_t len;
};

#define S(x) {#x, x, sizeof x}
static const struct syn SYNS[] = {
    {"SYN_EMPTY", SYN_EMPTY, 0}, S(SYN_ONE), S(SYN_TWO), S(SYN_THREE),
    S(SYN_BOM_ONLY_UTF8), S(SYN_BOM_UTF16LE), S(SYN_BOM_UTF16BE),
    S(SYN_BOM_UTF32LE), S(SYN_BOM_UTF32BE), S(SYN_BOM_TRUNC1),
    S(SYN_BOM_TRUNC2), S(SYN_BOM_TRUNC3), S(SYN_BOM_TRUNC4),
    S(SYN_BOM_LATE), S(SYN_UTF8_VALID), S(SYN_UTF8_LONE_CONT),
    S(SYN_UTF8_TRUNC_2B), S(SYN_UTF8_TRUNC_3B), S(SYN_UTF8_TRUNC_4B),
    S(SYN_UTF8_OVERLONG), S(SYN_UTF8_OVERLONG3), S(SYN_UTF8_SURROGATE),
    S(SYN_UTF8_OUTOFRANGE), S(SYN_UTF8_MIXED), S(SYN_HIGH_ALTERNATING),
    S(SYN_HIGH_RANDOM), S(SYN_NULS), S(SYN_NUL_MIX), S(SYN_NBSP),
    S(SYN_ESC_JP), S(SYN_ESC_JP_PART), S(SYN_ESC_KR), S(SYN_ESC_CN),
    S(SYN_ESC_HZ), S(SYN_ESC_BARE), S(SYN_ESC_ASCII),
    S(SYN_SJIS_FRAG), S(SYN_EUCJP_FRAG), S(SYN_BIG5_FRAG),
    S(SYN_GB_FRAG), S(SYN_KOR_FRAG),
};

/* Large generated inputs are built once, deterministically. */
static unsigned char *make_pattern(size_t len, int kind)
{
    unsigned char *buf = (unsigned char *)malloc(len ? len : 1);
    size_t i;
    if (!buf) exit(2);
    for (i = 0; i < len; i++) {
        switch (kind) {
        case 0: /* high bytes around the 1024 boundary */
            buf[i] = (unsigned char)(0x80 + (i % 0x80));
            break;
        case 1: /* ASCII */
            buf[i] = (unsigned char)('a' + (i % 26));
            break;
        default: /* binary noise */
            buf[i] = (unsigned char)((i * 37 + 11) & 0xFF);
            break;
        }
    }
    return buf;
}

static void synthetic_battery(void)
{
    size_t i;
    for (i = 0; i < sizeof SYNS / sizeof SYNS[0]; i++)
        battery(SYNS[i].name, SYNS[i].data, SYNS[i].len);

    {
        const size_t sizes[] = {1023, 1024, 1025, 4096, 100 * 1024};
        const char *names[] = {"SYN_1023_HIGH", "SYN_1024_HIGH",
                               "SYN_1025_HIGH", "SYN_4096_HIGH",
                               "SYN_100K_ASCII"};
        const int kinds[] = {0, 0, 0, 0, 1};
        size_t k;
        for (k = 0; k < sizeof sizes / sizeof sizes[0]; k++) {
            unsigned char *buf = make_pattern(sizes[k], kinds[k]);
            battery(names[k], buf, sizes[k]);
            free(buf);
        }
    }
    {
        /* 1 MiB of binary noise through a 1024-byte schedule (memory +
         * large input behaviour; also stress for the MBCS group path
         * that historically overflowed upstream). */
        unsigned char *buf = make_pattern(1024 * 1024, 2);
        uchardet_t ud = uchardet_new();
        size_t off;
        for (off = 0; off < 1024 * 1024; off += 1024)
            uchardet_handle_data(ud, (const char *)(buf + off), 1024);
        uchardet_data_end(ud);
        print_candidates("SYN_1M_NOISE", ud);
        uchardet_delete(ud);
        free(buf);
    }
}

/* ------------------------------------------------------------------ */

int main(int argc, char **argv)
{
    int i;
    if (argc < 2) {
        fprintf(stderr,
                "usage: %s --files F1 [F2 ...] | --samples | --synthetic\n",
                argv[0]);
        return 2;
    }
    if (strcmp(argv[1], "--synthetic") == 0) {
        synthetic_battery();
        return 0;
    }
    if (strcmp(argv[1], "--samples") == 0) {
        size_t k;
        for (k = 0; k < SAMPLE_TABLE_LEN; k++) {
            char name[64];
            snprintf(name, sizeof name, "SAMPLE_%s", SAMPLE_TABLE[k].name);
            battery(name, SAMPLE_TABLE[k].data, SAMPLE_TABLE[k].len);
        }
        return 0;
    }
    if (strcmp(argv[1], "--files") == 0) {
        for (i = 2; i < argc; i++)
            file_battery(argv[i]);
        return 0;
    }
    fprintf(stderr, "unknown mode %s\n", argv[1]);
    return 2;
}
