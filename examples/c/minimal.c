/*
 * Minimal C consumer of TextDetect's uchardet-compatible C ABI.
 *
 * Compile & link against the installed library, e.g.:
 *   cc -I/usr/local/include examples/c/minimal.c -luchardet -o minimal
 * or with pkg-config:
 *   cc $(pkg-config --cflags uchardet) examples/c/minimal.c \
 *      $(pkg-config --libs uchardet) -o minimal
 */
#include <uchardet.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    /* Streaming detection over chunks. */
    uchardet_t ud = uchardet_new();
    const char *chunks[] = {
        "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 ", /* Утро в  */
        "\xD0\xBC\xD0\xB0\xD0\xBB\xD0\xB5\xD0\xBD\xD1\x8C" /* маленьк */
        "\xD0\xBA\xD0\xBE\xD0\xBC ",                   /* ом      */
        "\xD0\xBF\xD0\xBE\xD1\x80\xD1\x82\xD1\x83."    /* порту.  */
    };
    size_t i;
    for (i = 0; i < sizeof chunks / sizeof chunks[0]; i++)
        uchardet_handle_data(ud, chunks[i], strlen(chunks[i]));
    uchardet_data_end(ud);

    /* Candidate list: ranked encodings with language + confidence. */
    {
        size_t n = uchardet_get_n_candidates(ud);
        size_t k;
        printf("%zu candidates:\n", n);
        for (k = 0; k < n; k++) {
            const char *enc = uchardet_get_encoding(ud, k);
            const char *lang = uchardet_get_language(ud, k);
            printf("  %2zu) %-12s lang=%-6s confidence=%.2f\n", k, enc,
                   lang ? lang : "-", uchardet_get_confidence(ud, k));
        }
    }

    uchardet_delete(ud);
    return 0;
}
