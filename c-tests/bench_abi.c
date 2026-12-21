/*
 * bench_abi.c — performance driver for the uchardet-compatible C ABI.
 *
 * The same source is linked against upstream uchardet and against
 * EncodeDetect's ABI and run with identical inputs and schedules:
 *
 *   bench_abi <corpus-dir> <repetitions>
 *
 * Measures (monotonic clock):
 *   - whole-corpus one-shot detection throughput (MB/s)
 *   - byte-by-byte incremental feeding throughput (MB/s)
 *   - candidate enumeration cost (ns per get_* call)
 *   - detector create/use/destroy cycles per second
 */
#include "uchardet.h"

#include <dirent.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#if defined(_WIN32)
#include <windows.h>
static double now_sec(void)
{
    LARGE_INTEGER c, f;
    QueryPerformanceCounter(&c);
    QueryPerformanceFrequency(&f);
    return (double)c.QuadPart / (double)f.QuadPart;
}
#else
static double now_sec(void)
{
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}
#endif

struct file {
    char *path;
    unsigned char *data;
    size_t len;
};

static struct file *files;
static size_t n_files;
static size_t total_bytes;

static int cmp_str(const void *a, const void *b)
{
    return strcmp(*(const char *const *)a, *(const char *const *)b);
}

static void load_corpus(const char *dir)
{
    DIR *d = opendir(dir);
    struct dirent *e;
    char **paths = NULL;
    size_t n = 0, cap = 0;
    if (!d) {
        fprintf(stderr, "cannot open corpus dir %s\n", dir);
        exit(2);
    }
    while ((e = readdir(d)) != NULL) {
        if (e->d_name[0] == '.') continue;
        if (n == cap) {
            cap = cap ? cap * 2 : 256;
            paths = (char **)realloc(paths, cap * sizeof *paths);
        }
        size_t need = strlen(dir) + strlen(e->d_name) + 2;
        paths[n] = (char *)malloc(need);
        snprintf(paths[n], need, "%s/%s", dir, e->d_name);
        n++;
    }
    closedir(d);
    qsort(paths, n, sizeof *paths, cmp_str);

    /* Flatten: the corpus has one level of language subdirectories. */
    files = (struct file *)malloc((n + 1) * sizeof *files);
    n_files = 0;
    {
        size_t i;
        for (i = 0; i < n; i++) {
            DIR *sub = opendir(paths[i]);
            struct dirent *se;
            if (sub) {
                char **subs = NULL;
                size_t sn = 0, sc = 0;
                while ((se = readdir(sub)) != NULL) {
                    if (se->d_name[0] == '.') continue;
                    if (sn == sc) {
                        sc = sc ? sc * 2 : 64;
                        subs = (char **)realloc(subs, sc * sizeof *subs);
                    }
                    size_t need = strlen(paths[i]) + strlen(se->d_name) + 2;
                    subs[sn] = (char *)malloc(need);
                    snprintf(subs[sn], need, "%s/%s", paths[i], se->d_name);
                    sn++;
                }
                closedir(sub);
                qsort(subs, sn, sizeof *subs, cmp_str);
                {
                    size_t k;
                    for (k = 0; k < sn; k++) {
                        files[n_files++].path = subs[k];
                    }
                }
                free(subs);
                free(paths[i]);
            } else {
                files[n_files++].path = paths[i];
            }
        }
    }
    free(paths);

    {
        size_t i;
        for (i = 0; i < n_files; i++) {
            FILE *f = fopen(files[i].path, "rb");
            long sz;
            if (!f) { files[i].len = 0; files[i].data = NULL; continue; }
            fseek(f, 0, SEEK_END);
            sz = ftell(f);
            rewind(f);
            files[i].data = (unsigned char *)malloc(sz ? (size_t)sz : 1);
            if (sz > 0 && fread(files[i].data, 1, (size_t)sz, f) != (size_t)sz) {
                fclose(f);
                files[i].len = 0;
                continue;
            }
            fclose(f);
            files[i].len = (size_t)sz;
            total_bytes += (size_t)sz;
        }
    }
}

static double bench_oneshot(int reps)
{
    int r;
    size_t i;
    double t0 = now_sec();
    for (r = 0; r < reps; r++) {
        for (i = 0; i < n_files; i++) {
            uchardet_t ud = uchardet_new();
            uchardet_handle_data(ud, (const char *)files[i].data, files[i].len);
            uchardet_data_end(ud);
            (void)uchardet_get_n_candidates(ud);
            uchardet_delete(ud);
        }
    }
    return now_sec() - t0;
}

static double bench_incremental(int reps)
{
    int r;
    size_t i;
    double t0 = now_sec();
    for (r = 0; r < reps; r++) {
        for (i = 0; i < n_files; i++) {
            uchardet_t ud = uchardet_new();
            size_t k;
            for (k = 0; k < files[i].len; k++)
                uchardet_handle_data(ud, (const char *)(files[i].data + k), 1);
            uchardet_data_end(ud);
            (void)uchardet_get_n_candidates(ud);
            uchardet_delete(ud);
        }
    }
    return now_sec() - t0;
}

static double bench_enumeration(int reps)
{
    /* One representative detection, then hammer the getters. */
    const char *ru = "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 \xD0\xBC\xD0\xB8\xD1\x80\xD0\xB5. "
                     "\xD0\xA0\xD1\x8B\xD0\xB1\xD0\xB0\xD0\xBA\xD0\xB8 \xD0\xBF\xD1\x80\xD0\xBE"
                     "\xD0\xB2\xD0\xB5\xD1\x80\xD1\x8F\xD0\xBB\xD0\xB8 \xD1\x81\xD0\xB5\xD1\x82\xD0\xB8.";
    int r;
    volatile size_t sink = 0;
    volatile float fsink = 0.0f;
    volatile const char *psink = NULL;
    uchardet_t ud = uchardet_new();
    size_t n, k;
    double t0;
    uchardet_handle_data(ud, ru, strlen(ru));
    uchardet_data_end(ud);
    n = uchardet_get_n_candidates(ud);
    if (n == 0) n = 1;
    t0 = now_sec();
    for (r = 0; r < reps; r++) {
        for (k = 0; k < n; k++) {
            psink = uchardet_get_encoding(ud, k);
            psink = uchardet_get_language(ud, k);
            fsink = uchardet_get_confidence(ud, k);
            sink += uchardet_get_n_candidates(ud);
        }
    }
    (void)sink; (void)fsink; (void)psink;
    return now_sec() - t0;
}

static double bench_lifecycle(int reps)
{
    const char *txt = "\xEF\xBB\xBFhello world, this is a detection test";
    int r;
    double t0 = now_sec();
    for (r = 0; r < reps; r++) {
        uchardet_t ud = uchardet_new();
        uchardet_handle_data(ud, txt, strlen(txt));
        uchardet_data_end(ud);
        (void)uchardet_get_charset(ud);
        uchardet_delete(ud);
    }
    return now_sec() - t0;
}

int main(int argc, char **argv)
{
    int reps = 5, enum_reps = 2000000, life_reps = 200000;
    double t;
    if (argc < 2) {
        fprintf(stderr, "usage: %s <corpus-dir> [reps]\n", argv[0]);
        return 2;
    }
    if (argc > 2) reps = atoi(argv[2]);
    load_corpus(argv[1]);
    printf("corpus_files=%zu corpus_bytes=%zu reps=%d\n", n_files, total_bytes, reps);

    t = bench_oneshot(reps);
    printf("oneshot_mb_per_s=%.1f (total %.3fs for %zu MiB x%d)\n",
           (double)total_bytes * reps / t / (1024.0 * 1024.0), t,
           total_bytes / (1024 * 1024), reps);

    t = bench_incremental(reps > 2 ? 2 : reps);
    printf("incremental_mb_per_s=%.1f (total %.3fs)\n",
           (double)total_bytes * (reps > 2 ? 2 : reps) / t / (1024.0 * 1024.0), t);

    t = bench_enumeration(enum_reps);
    printf("enumeration_ns_per_call=%.1f (%.3fs for %d rounds)\n",
           t * 1e9 / (double)(enum_reps * 3), t, enum_reps);

    t = bench_lifecycle(life_reps);
    printf("lifecycle_cycles_per_s=%.0f (%.3fs for %d)\n",
           (double)life_reps / t, t, life_reps);
    return 0;
}
