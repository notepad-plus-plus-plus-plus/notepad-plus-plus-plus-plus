/* External C consumer using the uchardet compatibility library of an
 * installed EncodeDetect package — exactly how an existing uchardet
 * application links, unchanged. */
#include <uchardet.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    uchardet_t ud = uchardet_new();
    const char *text = "\xD0\x9F\xD1\x80\xD0\xB8\xD0\xB2\xD0\xB5\xD1\x82, \xD0\xBC\xD0\xB8\xD1\x80";
    uchardet_handle_data(ud, text, strlen(text));
    uchardet_data_end(ud);

    const int ok = strcmp(uchardet_get_charset(ud), "UTF-8") == 0;
    printf("consumer_uchardet %s: %s\n", ok ? "OK" : "FAILED",
           uchardet_get_charset(ud));
    uchardet_delete(ud);
    return ok ? 0 : 1;
}
