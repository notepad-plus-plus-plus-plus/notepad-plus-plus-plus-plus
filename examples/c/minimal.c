/*
 * Minimal C consumer of EncodeDetect's primary C API.
 *
 * Compile & link against the installed library, e.g.:
 *   cc -I/usr/local/include examples/c/minimal.c -ltextdetect -o minimal
 * or with pkg-config:
 *   cc $(pkg-config --cflags textdetect) examples/c/minimal.c \
 *      $(pkg-config --libs textdetect) -o minimal
 */
#include <textdetect.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    /* Streaming detection over chunks. */
    textdetect_t td = textdetect_new();
    const char *chunks[] = {
        "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 ", /* Утро в  */
        "\xD0\xBC\xD0\xB0\xD0\xBB\xD0\xB5\xD0\xBD\xD1\x8C" /* маленьк */
        "\xD0\xBA\xD0\xBE\xD0\xBC ",                   /* ом      */
        "\xD0\xBF\xD0\xBE\xD1\x80\xD1\x82\xD1\x83."    /* порту.  */
    };
    size_t i;
    for (i = 0; i < sizeof chunks / sizeof chunks[0]; i++)
        textdetect_feed(td, chunks[i], strlen(chunks[i]));
    textdetect_finish(td);

    /* Candidate list: ranked encodings with language + confidence. */
    {
        size_t n = textdetect_num_candidates(td);
        size_t k;
        printf("EncodeDetect %s: %zu candidates:\n", textdetect_version(), n);
        for (k = 0; k < n; k++) {
            const char *enc = textdetect_encoding(td, k);
            const char *lang = textdetect_language(td, k);
            printf("  %2zu) %-12s lang=%-6s confidence=%.2f\n", k, enc,
                   lang ? lang : "-", textdetect_confidence(td, k));
        }
    }

    textdetect_free(td);
    return 0;
}
