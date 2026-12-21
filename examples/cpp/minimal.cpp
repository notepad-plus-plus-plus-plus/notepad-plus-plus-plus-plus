// Minimal C++ consumer of EncodeDetect's primary C API.
//
// Compile & link against the installed library, e.g.:
//   c++ -I/usr/local/include examples/cpp/minimal.cpp -ltextdetect \
//       -o minimal
#include <textdetect.h>

#include <cstdio>
#include <memory>
#include <string>

struct EncodeDetectFree {
    void operator()(textdetect_t td) const noexcept { textdetect_free(td); }
};
using Detector = std::unique_ptr<textdetect, EncodeDetectFree>;

int main()
{
    Detector td(textdetect_new());

    const std::string bytes =
        "\xEF\xBB\xBF"          // UTF-8 BOM
        "Hello, \xD0\xBC\xD0\xB8\xD1\x80!"; // мир

    textdetect_feed(td.get(), bytes.data(), bytes.size());
    textdetect_finish(td.get());

    // Copy the strings out immediately: returned pointers stay valid
    // only until the next mutating call (see the header docs).
    const std::string encoding(textdetect_encoding(td.get(), 0));
    const size_t n = textdetect_num_candidates(td.get());

    std::printf("detected %s (%zu candidates, EncodeDetect %s)\n",
                encoding.c_str(), n, textdetect_version());
    for (size_t i = 0; i < n; ++i) {
        const char *lang = textdetect_language(td.get(), i);
        std::printf("  %zu: %s %s %.2f\n", i,
                    textdetect_encoding(td.get(), i),
                    lang ? lang : "-", textdetect_confidence(td.get(), i));
    }
    return encoding == "UTF-8" ? 0 : 1;
}
