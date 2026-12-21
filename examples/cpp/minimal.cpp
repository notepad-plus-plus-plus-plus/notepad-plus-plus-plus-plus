// Minimal C++ consumer of TextDetect's uchardet-compatible C ABI.
//
// Compile & link against the installed library, e.g.:
//   c++ -I/usr/local/include examples/cpp/minimal.cpp -luchardet -o minimal
#include <uchardet.h>

#include <cstdio>
#include <memory>
#include <string>

struct UchardetDelete {
    void operator()(uchardet_t ud) const noexcept { uchardet_delete(ud); }
};
using Uchardet = std::unique_ptr<uchardet, UchardetDelete>;

int main()
{
    Uchardet ud(uchardet_new());

    const std::string bytes =
        "\xEF\xBB\xBF"          // UTF-8 BOM
        "Hello, \xD0\xBC\xD0\xB8\xD1\x80!"; // мир

    uchardet_handle_data(ud.get(), bytes.data(), bytes.size());
    uchardet_data_end(ud.get());

    // Copy the strings out immediately: returned pointers stay valid
    // only until the next mutating call (see docs/c-abi.md).
    const std::string encoding(uchardet_get_charset(ud.get()));
    const size_t n = uchardet_get_n_candidates(ud.get());

    std::printf("detected %s (%zu candidates)\n", encoding.c_str(), n);
    for (size_t i = 0; i < n; ++i) {
        const char *lang = uchardet_get_language(ud.get(), i);
        std::printf("  %zu: %s %s %.2f\n", i, uchardet_get_encoding(ud.get(), i),
                    lang ? lang : "-", uchardet_get_confidence(ud.get(), i));
    }
    return encoding == "UTF-8" ? 0 : 1;
}
