// External C++ consumer of an installed TextDetect package.
#include <uchardet.h>
#include <cstdio>
#include <cstring>

int main()
{
    uchardet_t ud = uchardet_new();
    const char *text = "\xEF\xBB\xBFstreaming via C++";
    uchardet_handle_data(ud, text, 19);
    uchardet_data_end(ud);

    const bool ok = std::strcmp(uchardet_get_charset(ud), "UTF-8") == 0
        && uchardet_get_n_candidates(ud) == 1;
    std::printf("consumer_cpp %s: %s\n", ok ? "OK" : "FAILED",
                uchardet_get_charset(ud));
    uchardet_delete(ud);
    return ok ? 0 : 1;
}
