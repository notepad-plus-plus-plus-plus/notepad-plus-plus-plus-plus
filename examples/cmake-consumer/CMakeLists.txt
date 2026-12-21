# External consumer of an *installed* EncodeDetect package.
#
# This project knows nothing about EncodeDetect's internal Rust workspace;
# it only uses find_package(EncodeDetect) against an installed prefix:
#
#   cmake -S examples/cmake-consumer -B build-consumer \
#       -DCMAKE_PREFIX_PATH=/path/to/textdetect-prefix
#   cmake --build build-consumer
#   ./build-consumer/textdetect_consumer_c
#   ./build-consumer/textdetect_consumer_cpp
#   ./build-consumer/textdetect_consumer_uchardet
cmake_minimum_required(VERSION 3.16)
project(textdetect_consumer LANGUAGES C CXX)

find_package(EncodeDetect REQUIRED)

# Primary textdetect_* API (shared library).
add_executable(textdetect_consumer_c main.c)
target_link_libraries(textdetect_consumer_c PRIVATE EncodeDetect::EncodeDetect)

add_executable(textdetect_consumer_cpp main.cpp)
target_link_libraries(textdetect_consumer_cpp PRIVATE EncodeDetect::EncodeDetect)

# uchardet_* compatibility API (the drop-in libuchardet replacement).
add_executable(textdetect_consumer_uchardet uchardet_compat.c)
target_link_libraries(textdetect_consumer_uchardet PRIVATE EncodeDetect::uchardet)

enable_testing()
add_test(NAME consumer_c COMMAND textdetect_consumer_c)
add_test(NAME consumer_cpp COMMAND textdetect_consumer_cpp)
add_test(NAME consumer_uchardet COMMAND textdetect_consumer_uchardet)
