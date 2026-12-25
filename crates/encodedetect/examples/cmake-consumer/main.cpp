// External C++ consumer of an installed EncodeDetect package.
#include <textdetect.h>
#include <cstdio>
#include <cstring>

int main()
{
    textdetect_t td = textdetect_new();
    const char *text = "\xEF\xBB\xBFstreaming via C++";
    textdetect_feed(td, text, 19);
    textdetect_finish(td);

    const bool ok = std::strcmp(textdetect_encoding(td, 0), "UTF-8") == 0
        && textdetect_num_candidates(td) == 1;
    std::printf("consumer_cpp %s: %s\n", ok ? "OK" : "FAILED",
                textdetect_encoding(td, 0));
    textdetect_free(td);
    return ok ? 0 : 1;
}
