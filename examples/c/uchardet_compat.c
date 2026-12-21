/*
 * Minimal C consumer using the uchardet compatibility API.
 *
 * Existing uchardet applications keep compiling and linking unchanged:
 * same header, same symbols, same link names. This is the drop-in
 * compatibility surface of EncodeDetect — see docs/compatibility.md.
 *
 * Compile & link against the installed library, e.g.:
 *   cc -I/usr/local/include examples/c/uchardet_compat.c -luchardet \
 *      -o uchardet_compat
 */
#include <uchardet.h>
#include <stdio.h>

int main(void)
{
    uchardet_t ud = uchardet_new();
    const char *text = "Hello, \xD0\xBC\xD0\xB8\xD1\x80!"; /* мир */

    uchardet_handle_data(ud, text, 18);
    uchardet_data_end(ud);

    /* Copy the string out: returned pointers stay valid only until
     * the next mutating call. */
    printf("%s (confidence %.2f)\n",
           uchardet_get_encoding(ud, 0),
           uchardet_get_confidence(ud, 0));

    uchardet_delete(ud);
    return 0;
}
