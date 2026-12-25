/* soak.c — the 200k-cycle ABI soak driver (Phase 9 of the roadmap).
 *
 * A deterministic stress run of the published C ABI from the C side:
 * the v1 textdetect_* handle API, the additive v2 textdetect2_*
 * surface (ids, labels, one-shot detection) and the lifecycle calls
 * (reset, double finish, feed-after-end, weighting), driven by a
 * seeded xorshift PRNG over synthetic buffers and the committed
 * sample table. Every cycle asserts the documented contracts:
 *
 *   - error codes stay in their documented sets (0/non-zero feeds,
 *     -1 only for the documented invalid-argument shapes);
 *   - ids stay in [0, id_count); names and labels are non-NULL and
 *     non-empty for valid ids, NULL for out-of-range ids;
 *   - confidences are finite and non-negative (the reference's own
 *     formulas exceed 1.0 — 1.0010 oracle-verified — so the soak
 *     asserts the same bound the Rust campaign does);
 *   - the whole pipeline is deterministic: the same bytes through two
 *     fresh handles produce identical candidate rows, bit-exact;
 *   - nothing crashes, and the crash-free property holds for NULL /
 *     zero-length / out-of-range shapes the header documents as safe.
 *
 * Usage: soak [cycles=200000] [seed=0x20261225]
 * Exit code 0 = clean; a violation prints the cycle, pattern and a
 * hex preview, and exits 1.
 */

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "textdetect.h"
#include "samples.h"

/* ------------------------------------------------------------------ */
/* Seeded xorshift64* PRNG — the same family the Rust harness uses.    */
/* ------------------------------------------------------------------ */

static uint64_t g_state;

static uint64_t prng_next(void) {
    uint64_t x = g_state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    g_state = x;
    return x * 0x2545F4914F6CDD1DULL;
}

static uint64_t below(uint64_t n) {
    return n ? prng_next() % n : 0;
}

static unsigned fail_count;

#define CHECK(cond, ...)                                                  \
    do {                                                                  \
        if (!(cond)) {                                                    \
            fprintf(stderr, "VIOLATION at cycle %llu pattern %s: ",       \
                    (unsigned long long)g_cycle, g_pattern);             \
            fprintf(stderr, __VA_ARGS__);                                 \
            fprintf(stderr, "\n");                                        \
            fail_count++;                                                 \
            return; /* stop the run at the first violation */             \
        }                                                                 \
    } while (0)

static uint64_t g_cycle;
static const char *g_pattern;

/* ------------------------------------------------------------------ */
/* Synthetic buffer generation (the C-side mirror of the Rust         */
/* generators, kept small: the deep input-space work is the Rust      */
/* harness's job; this file stresses the C ABI itself).               */
/* ------------------------------------------------------------------ */

#define BUF_CAP 4096
static unsigned char g_buf[BUF_CAP];

static size_t gen_buffer(void) {
    static const unsigned char boms[5][4] = {
        {0xEF, 0xBB, 0xBF},
        {0xFF, 0xFE},
        {0xFE, 0xFF},
        {0xFF, 0xFE, 0x00, 0x00},
        {0x00, 0x00, 0xFE, 0xFF},
    };
    size_t len = (size_t)below(600);
    switch (below(6)) {
    case 0:
        for (size_t i = 0; i < len; i++) g_buf[i] = (unsigned char)prng_next();
        break;
    case 1:
        for (size_t i = 0; i < len; i++) g_buf[i] = ' ' + (unsigned char)below(95);
        break;
    case 2:
        for (size_t i = 0; i < len; i++) g_buf[i] = 0x80 + (unsigned char)below(128);
        break;
    case 3: {
        size_t bom = (size_t)below(5);
        size_t pre = boms[bom][0] ? (boms[bom][1] ? (boms[bom][2] ? 3 : 2) : 1) : 0;
        if (bom == 3 || bom == 4) pre = 4;
        memcpy(g_buf, boms[bom], pre);
        for (size_t i = pre; i < pre + len && i < BUF_CAP; i++)
            g_buf[i] = (unsigned char)prng_next();
        len = pre + len < BUF_CAP ? pre + len : BUF_CAP;
        break;
    }
    case 4:
        /* Escape-heavy ISO-2022-flavoured garbage. */
        g_buf[0] = 0x1B;
        g_buf[1] = "$(*+)"[below(5)];
        for (size_t i = 2; i < len; i++)
            g_buf[i] = (i & 1) ? (unsigned char)below(128) : 0x80 + (unsigned char)below(128);
        if (len < 2) len = 2;
        break;
    default:
        for (size_t i = 0; i < len; i++) g_buf[i] = (i & 1) ? 0 : (unsigned char)below(256);
        break;
    }
    return len;
}

/* ------------------------------------------------------------------ */
/* Patterns                                                            */
/* ------------------------------------------------------------------ */

/* P1 — the v1 handle API over a random chunk schedule. */
static void pattern_handle(void) {
    size_t len = gen_buffer();
    textdetect_t td = textdetect_new();
    CHECK(td != NULL, "textdetect_new returned NULL");

    /* NULL/zero-length shapes documented safe. Note: a len == 0 call
     * returns 0 without touching the handle — even a NULL one — so
     * the NULL-handle rejection is probed with a positive length. */
    static const unsigned char probe[4] = {'a', 'b', 'c', 'd'};
    CHECK(textdetect_feed(NULL, probe, 4) != 0, "NULL handle accepted");
    CHECK(textdetect_feed(td, NULL, 0) == 0, "feed(NULL, 0) not a no-op");
    CHECK(textdetect_feed(td, NULL, 8) != 0, "feed(NULL, 8) accepted");
    CHECK(textdetect_feed(td, probe, 0) == 0, "feed(buf, 0) not a no-op");

    /* Random chunk schedule. */
    size_t off = 0;
    while (off < len) {
        size_t take = 1 + below(64);
        if (off + take > len) take = len - off;
        CHECK(textdetect_feed(td, g_buf + off, take) == 0, "feed failed");
        off += take;
    }
    textdetect_finish(td);

    size_t n = textdetect_num_candidates(td);
    CHECK(n <= 64, "candidate list unbounded: %zu", n);
    for (size_t i = 0; i < n + 2; i++) {
        const char *name = textdetect_encoding(td, i);
        CHECK(name != NULL, "encoding(%zu) is NULL", i);
        if (i >= n) {
            CHECK(name[0] == '\0', "out-of-range index not \"\": %s", name);
        } else {
            CHECK(name[0] != '\0', "empty encoding name at %zu", i);
            float conf = textdetect_confidence(td, i);
            CHECK(isfinite(conf) && conf >= 0.0f, "confidence invalid: %f", (double)conf);
        }
        (void)textdetect_language(td, i); /* NULL or a code; must not crash */
    }

    /* Feed-after-finish without reset is ignored (documented). */
    size_t n_before = textdetect_num_candidates(td);
    textdetect_feed(td, "tail", 4);
    CHECK(textdetect_num_candidates(td) == n_before, "feed after finish changed n");

    /* Double finish: the reference re-appends language-less rows;
     * the count may grow but the top answer must survive. */
    textdetect_finish(td);
    size_t n_after = textdetect_num_candidates(td);
    CHECK(n_after >= n_before, "double finish shrank the list");
    if (n_before > 0 && n_after > 0) {
        const char *top0 = textdetect_encoding(td, 0);
        CHECK(top0 != NULL && top0[0] != '\0', "top lost after double finish");
    }

    /* Reset clears; a second detection through the same handle
     * matches a fresh handle exactly. */
    textdetect_reset(td);
    CHECK(textdetect_num_candidates(td) == 0, "reset did not clear");

    textdetect_t fresh = textdetect_new();
    textdetect_feed(td, g_buf, len);
    textdetect_finish(td);
    textdetect_feed(fresh, g_buf, len);
    textdetect_finish(fresh);
    size_t n1 = textdetect_num_candidates(td);
    size_t n2 = textdetect_num_candidates(fresh);
    CHECK(n1 == n2, "reused handle n=%zu vs fresh n=%zu", n1, n2);
    for (size_t i = 0; i < n1; i++) {
        CHECK(strcmp(textdetect_encoding(td, i), textdetect_encoding(fresh, i)) == 0,
              "reused vs fresh name mismatch at %zu", i);
        float c1 = textdetect_confidence(td, i);
        float c2 = textdetect_confidence(fresh, i);
        CHECK(memcmp(&c1, &c2, sizeof c1) == 0, "bit-exact confidence mismatch at %zu", i);
    }
    textdetect_free(td);
    textdetect_free(fresh);
    (void)textdetect_free(NULL); /* documented no-op */
}

/* P2 — the v2 one-shot API over random flags and capacities. */
static void pattern_v2(void) {
    size_t len = gen_buffer();
    static const unsigned int flag_sets[] = {
        0,
        TEXTDETECT2_FLAG_MODE_MODERN,
        TEXTDETECT2_FLAG_MODE_MODERN | TEXTDETECT2_FLAG_UTF8_DENY,
        TEXTDETECT2_FLAG_MODE_MODERN | TEXTDETECT2_FLAG_ISO2022JP_DENY,
        TEXTDETECT2_FLAG_MODE_MODERN | TEXTDETECT2_FLAG_BOMLESS_UTF16_32,
        TEXTDETECT2_FLAG_MODE_MODERN | TEXTDETECT2_FLAG_UTF8_DENY
            | TEXTDETECT2_FLAG_ISO2022JP_DENY | TEXTDETECT2_FLAG_BOMLESS_UTF16_32,
    };
    unsigned int flags = flag_sets[below(sizeof flag_sets / sizeof *flag_sets)];

    /* Documented invalid-argument shapes (probed at a positive
     * length: a zero-length call is empty input, not an error). */
    CHECK(textdetect2_detect(NULL, 4, flags, NULL, 0) == -1,
          "data NULL with len>0 not rejected");
    CHECK(textdetect2_detect(NULL, 0, flags, NULL, 0) == 0,
          "data NULL with len 0 not treated empty");
    textdetect2_result_t out[8];
    CHECK(textdetect2_detect(g_buf, len, flags, NULL, 4) == -1,
          "out NULL with cap>0 not rejected");
    CHECK(textdetect2_detect(g_buf, len, flags, out, 0) >= 0,
          "out NULL with cap 0 failed");

    /* Size query then full call: counts agree, rows well-formed. */
    int full = textdetect2_detect(g_buf, len, flags, NULL, 0);
    CHECK(full >= 0, "size query failed");
    textdetect2_result_t big[64];
    int got = textdetect2_detect(g_buf, len, flags, big,
                                 full < 64 ? (size_t)full + 1 : 64);
    CHECK(got == full, "full call count %d != size query %d", got, full);
    unsigned count = (unsigned)textdetect2_id_count();
    for (int i = 0; i < got && i < 64; i++) {
        CHECK(big[i].encoding < count, "id out of range: %u", big[i].encoding);
        CHECK(isfinite(big[i].confidence) && big[i].confidence >= 0.0f,
              "confidence invalid: %f", (double)big[i].confidence);
        CHECK(big[i].method <= TEXTDETECT2_METHOD_HEURISTIC, "bad method %u",
              big[i].method);
    }

    /* Determinism: the identical call produces bit-exact rows. */
    textdetect2_result_t again[64];
    int got2 = textdetect2_detect(g_buf, len, flags, again,
                                  full < 64 ? (size_t)full + 1 : 64);
    CHECK(got2 == got, "repeat call count changed");
    for (int i = 0; i < got2 && i < 64; i++) {
        CHECK(big[i].encoding == again[i].encoding, "row %d id changed", i);
        CHECK(memcmp(&big[i].confidence, &again[i].confidence, sizeof(float)) == 0,
              "row %d confidence not bit-exact", i);
        CHECK(big[i].method == again[i].method, "row %d method changed", i);
        CHECK((big[i].language == NULL) == (again[i].language == NULL),
              "row %d language NULLness changed", i);
    }
}

/* P3 — the v2 id/name/label tables. */
static void pattern_tables(void) {
    unsigned count = textdetect2_id_count();
    CHECK(count >= 54, "id count below the documented 54: %u", count);
    CHECK(textdetect2_abi_version() == TEXTDETECT2_ABI_VERSION,
          "abi version mismatch");
    CHECK(textdetect_version() != NULL && textdetect_version()[0] != '\0',
          "version string empty");

    /* Valid ids round-trip; out-of-range ids are NULL/NONE. */
    unsigned id = (unsigned)below(count);
    const char *name = textdetect2_id_name(id);
    const char *label = textdetect2_id_label(id);
    CHECK(name != NULL && name[0] != '\0', "name(%u) empty", id);
    CHECK(label != NULL && label[0] != '\0', "label(%u) empty", id);
    CHECK(textdetect2_name_id(name) == id, "name round-trip broke at %u", id);
    CHECK(textdetect2_label_id(label) == id, "label round-trip broke at %u", id);

    CHECK(textdetect2_id_name(count) == NULL, "id(count) not NULL");
    CHECK(textdetect2_id_label(count) == NULL, "label(count) not NULL");
    CHECK(textdetect2_id_name(0x7FFFFFFFu) == NULL, "huge id not NULL");
    CHECK(textdetect2_name_id(NULL) == TEXTDETECT2_ID_NONE, "name_id(NULL)");
    CHECK(textdetect2_label_id(NULL) == TEXTDETECT2_ID_NONE, "label_id(NULL)");

    /* Junk strings never resolve outside the table. */
    static const char *junk[] = {"", "koi8", "UTF8 ", " utf-8", "not-charset",
                                 "x-sjis", "windows1252", "ISO-8859-99"};
    const char *pick = junk[below(sizeof junk / sizeof *junk)];
    unsigned r1 = textdetect2_name_id(pick);
    unsigned r2 = textdetect2_label_id(pick);
    CHECK(r1 == TEXTDETECT2_ID_NONE || r1 < count, "junk name_id out of range");
    CHECK(r2 == TEXTDETECT2_ID_NONE || r2 < count, "junk label_id out of range");
}

/* P4 — weighting and lifecycle on the v1 handle. */
static void pattern_weighting(void) {
    size_t len = gen_buffer();
    textdetect_t td = textdetect_new();
    static const char *langs[] = {"ru", "en", "ja", "zh", "de", "zz", "", "russian"};
    const char *lang = langs[below(sizeof langs / sizeof *langs)];
    float weights[4] = {0.5f, 1.0f, 2.0f, 0.0f};
    textdetect_weigh_language(td, lang, weights[below(4)]);
    textdetect_set_default_weight(td, weights[below(4)]);
    textdetect_weigh_language(td, NULL, 2.0f); /* documented no-op */
    textdetect_feed(td, g_buf, len);
    textdetect_finish(td);
    size_t n = textdetect_num_candidates(td);
    /* Weighed confidences multiply and may exceed 1.0 (reference
     * semantics) — the soak checks the shape, not the bound. */
    float prev = INFINITY;
    for (size_t i = 0; i < n; i++) {
        float conf = textdetect_confidence(td, i);
        CHECK(isfinite(conf), "weighed confidence not finite: %f", (double)conf);
        CHECK(conf <= prev, "weighed list not sorted at %zu", i);
        prev = conf;
    }
    textdetect_reset(td);
    CHECK(textdetect_num_candidates(td) == 0, "reset did not clear (weighted)");
    textdetect_free(td);
}

/* P5 — the committed sample table through random chunk schedules. */
static void pattern_samples(void) {
    size_t idx = below(SAMPLE_TABLE_LEN);
    const unsigned char *data = SAMPLE_TABLE[idx].data;
    size_t len = SAMPLE_TABLE[idx].len;

    textdetect_t a = textdetect_new();
    textdetect_t b = textdetect_new();
    /* a: whole buffer. b: random chunks. */
    textdetect_feed(a, data, len);
    size_t off = 0;
    while (off < len) {
        size_t take = 1 + below(16);
        if (off + take > len) take = len - off;
        textdetect_feed(b, data + off, take);
        off += take;
    }
    textdetect_finish(a);
    textdetect_finish(b);
    /* The top answer is NOT asserted across schedules here: the
     * pinned oracle itself flips iso885910_no (whole=IBM852,
     * chunked=UTF-8) — verified during the Phase 9 campaign — so
     * cross-schedule top-answer equality is not a
     * reference-preserved contract even for the sample table.
     * Well-formedness of both runs is the soak's contract. */
    size_t na = textdetect_num_candidates(a);
    size_t nb = textdetect_num_candidates(b);
    CHECK(na <= 64 && nb <= 64, "sample %s candidate list unbounded",
          SAMPLE_TABLE[idx].name);
    for (size_t i = 0; i < na; i++) {
        const char *name = textdetect_encoding(a, i);
        CHECK(name != NULL && name[0] != '\0', "sample %s empty name at %zu",
              SAMPLE_TABLE[idx].name, i);
        float conf = textdetect_confidence(a, i);
        CHECK(isfinite(conf) && conf >= 0.0f, "sample %s bad confidence %f",
              SAMPLE_TABLE[idx].name, (double)conf);
    }
    for (size_t i = 0; i < nb; i++) {
        const char *name = textdetect_encoding(b, i);
        CHECK(name != NULL && name[0] != '\0', "sample %s empty name (chunked) at %zu",
              SAMPLE_TABLE[idx].name, i);
    }
    textdetect_free(a);
    textdetect_free(b);
}

/* ------------------------------------------------------------------ */
/* Driver                                                              */
/* ------------------------------------------------------------------ */

int main(int argc, char **argv) {
    unsigned long long cycles = 200000;
    unsigned long long seed = 0x20261225ULL;
    if (argc > 1) cycles = strtoull(argv[1], NULL, 0);
    if (argc > 2) seed = strtoull(argv[2], NULL, 0);
    g_state = seed ? seed : 1;

    for (g_cycle = 0; g_cycle < cycles; g_cycle++) {
        switch (below(5)) {
        case 0: g_pattern = "handle"; pattern_handle(); break;
        case 1: g_pattern = "v2"; pattern_v2(); break;
        case 2: g_pattern = "tables"; pattern_tables(); break;
        case 3: g_pattern = "weighting"; pattern_weighting(); break;
        default: g_pattern = "samples"; pattern_samples(); break;
        }
        if (fail_count) break;
    }
    if (fail_count) {
        fprintf(stderr, "soak: FAILED after %llu cycles (%llu violations)\n",
                (unsigned long long)g_cycle, (unsigned long long)fail_count);
        return 1;
    }
    printf("soak: %llu cycles, seed 0x%llx, 0 violations\n",
           (unsigned long long)cycles, seed);
    return 0;
}
