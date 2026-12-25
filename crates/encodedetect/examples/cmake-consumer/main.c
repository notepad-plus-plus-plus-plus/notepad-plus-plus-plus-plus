/* External C consumer of an installed EncodeDetect package.
 * Uses only the public header and the linked shared library. */
#include <textdetect.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    textdetect_t td = textdetect_new();
    const char *text = "\xD0\xA3\xD1\x82\xD1\x80\xD0\xBE \xD0\xB2 \xD0\xBC\xD0\xB8\xD1\x80\xD0\xB5";
    textdetect_feed(td, text, strlen(text));
    textdetect_finish(td);

    if (strcmp(textdetect_encoding(td, 0), "UTF-8") != 0) {
        fprintf(stderr, "consumer_c: expected UTF-8, got %s\n",
                textdetect_encoding(td, 0));
        textdetect_free(td);
        return 1;
    }
    if (textdetect_num_candidates(td) < 1 ||
        textdetect_language(td, 0) == NULL) {
        fprintf(stderr, "consumer_c: expected a language candidate\n");
        textdetect_free(td);
        return 1;
    }
    printf("consumer_c OK: %s/%s %.4f (EncodeDetect %s)\n",
           textdetect_encoding(td, 0), textdetect_language(td, 0),
           textdetect_confidence(td, 0), textdetect_version());
    textdetect_free(td);
    return 0;
}
