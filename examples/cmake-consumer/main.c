/* External C consumer of an installed TextDetect package.
 * Uses only the public header and the linked shared library. */
#include <uchardet.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    uchardet_t ud = uchardet_new();
    const char *text = "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 \xD0\xBC\xD0\xB8\xD1\x80\xD0\xB5";
    uchardet_handle_data(ud, text, strlen(text));
    uchardet_data_end(ud);

    if (strcmp(uchardet_get_charset(ud), "UTF-8") != 0) {
        fprintf(stderr, "consumer_c: expected UTF-8, got %s\n",
                uchardet_get_charset(ud));
        uchardet_delete(ud);
        return 1;
    }
    if (uchardet_get_n_candidates(ud) < 1 ||
        uchardet_get_language(ud, 0) == NULL) {
        fprintf(stderr, "consumer_c: expected a language candidate\n");
        uchardet_delete(ud);
        return 1;
    }
    printf("consumer_c OK: %s/%s %.4f\n", uchardet_get_encoding(ud, 0),
           uchardet_get_language(ud, 0), uchardet_get_confidence(ud, 0));
    uchardet_delete(ud);
    return 0;
}
