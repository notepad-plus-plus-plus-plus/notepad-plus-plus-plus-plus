# External consumer of an *installed* TextDetect package.
#
# This project knows nothing about TextDetect's internal Rust workspace;
# it only uses find_package(TextDetect) against an installed prefix:
#
#   cmake -S examples/cmake-consumer -B build-consumer \
#       -DCMAKE_PREFIX_PATH=/path/to/rustced-prefix
#   cmake --build build-consumer
#   ./build-consumer/rustced_consumer_c
#   ./build-consumer/rustced_consumer_cpp
cmake_minimum_required(VERSION 3.16)
project(rustced_consumer LANGUAGES C CXX)

find_package(TextDetect REQUIRED)

add_executable(rustced_consumer_c main.c)
target_link_libraries(rustced_consumer_c PRIVATE TextDetect::TextDetect)

add_executable(rustced_consumer_cpp main.cpp)
target_link_libraries(rustced_consumer_cpp PRIVATE TextDetect::TextDetect)

enable_testing()
add_test(NAME consumer_c COMMAND rustced_consumer_c)
add_test(NAME consumer_cpp COMMAND rustced_consumer_cpp)
