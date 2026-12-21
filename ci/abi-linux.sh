#!/usr/bin/env bash
# Linux C-ABI pipeline (run by .github/workflows/abi.yml, also usable
# locally). Requires: cargo, gcc, g++, cmake, git, nm, readelf.
set -euo pipefail
cd "$(dirname "$0")/.."

PIN="${UCHARDET_PIN:-06029ec3340cdf6bf9a6a537dafb3f39eda0560e}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# The cdylib's soname is libuchardet.so.0 (upstream-compatible). Expose
# it in the cargo target dir so rpath-linked test binaries resolve to
# OUR library — CI runners may have an older system libuchardet that
# would otherwise satisfy the soname first.
if [ ! -e target/release/libuchardet.so.0 ]; then
    ln -s libuchardet.so target/release/libuchardet.so.0
fi

echo "== C consumer (gcc) =="
gcc -O2 -Wall -Wextra -Wno-deprecated-declarations \
    -I include -I c-tests \
    c-tests/test_abi.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi" -L target/release -luchardet -Wl,-rpath,"$PWD/target/release"
"$WORK/test_abi"

echo "== C++ consumer (g++) =="
g++ -O2 -Wall -Wextra -Wno-deprecated-declarations \
    -I include -I c-tests \
    c-tests/test_abi.cpp c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi_cpp" -L target/release -luchardet -Wl,-rpath,"$PWD/target/release"
"$WORK/test_abi_cpp"

echo "== Build upstream uchardet oracle at $PIN =="
git clone --quiet https://gitlab.freedesktop.org/uchardet/uchardet.git "$WORK/uchardet"
git -C "$WORK/uchardet" checkout --quiet "$PIN"
cmake -S "$WORK/uchardet" -B "$WORK/oracle-build" \
    -DCMAKE_BUILD_TYPE=Release -DBUILD_BINARY=OFF \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 > /dev/null
cmake --build "$WORK/oracle-build" --target libuchardet --parallel "$(nproc)" > /dev/null
ORACLE_LIB="$WORK/oracle-build/src"
echo "oracle: $ORACLE_LIB/libuchardet.so.0.0.8"

echo "== Differential driver: build against both libraries =="
gcc -O2 -w -I include -I c-tests \
    c-tests/differential_abi.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/diff_rustced" -L target/release -luchardet \
    -Wl,-rpath,"$PWD/target/release"
gcc -O2 -w -I "$WORK/uchardet/src" -I c-tests \
    c-tests/differential_abi.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/diff_upstream" -L "$ORACLE_LIB" -luchardet \
    -Wl,-rpath,"$ORACLE_LIB"

echo "== Differential: synthetic battery =="
"$WORK/diff_rustced" --synthetic > "$WORK/syn_rustced.txt"
"$WORK/diff_upstream" --synthetic > "$WORK/syn_upstream.txt"
diff "$WORK/syn_rustced.txt" "$WORK/syn_upstream.txt" \
    && echo "synthetic: IDENTICAL ($(wc -l < "$WORK/syn_rustced.txt") lines)"

echo "== Differential: encoding samples =="
"$WORK/diff_rustced" --samples > "$WORK/smp_rustced.txt"
"$WORK/diff_upstream" --samples > "$WORK/smp_upstream.txt"
diff "$WORK/smp_rustced.txt" "$WORK/smp_upstream.txt" \
    && echo "samples: IDENTICAL ($(wc -l < "$WORK/smp_rustced.txt") lines)"

echo "== Differential: corpus (all chunk schedules) =="
FILES=$(find crates/textdetect/tests/corpus -type f | LC_ALL=C sort)
"$WORK/diff_rustced" --files $FILES > "$WORK/corpus_rustced.txt"
"$WORK/diff_upstream" --files $FILES > "$WORK/corpus_upstream.txt"
diff "$WORK/corpus_rustced.txt" "$WORK/corpus_upstream.txt" \
    && echo "corpus: IDENTICAL ($(wc -l < "$WORK/corpus_rustced.txt") lines)"

echo "== CMake: install to a clean prefix, build external consumer =="
rm -rf "$WORK/prefix" "$WORK/build-cmake" "$WORK/build-consumer"
cmake -S . -B "$WORK/build-cmake" -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$WORK/build-cmake" --parallel "$(nproc)" > /dev/null
ctest --test-dir "$WORK/build-cmake" --output-on-failure
cmake --install "$WORK/build-cmake" --prefix "$WORK/prefix" > /dev/null
cmake -S examples/cmake-consumer -B "$WORK/build-consumer" \
    -DCMAKE_PREFIX_PATH="$WORK/prefix" -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$WORK/build-consumer" > /dev/null
export LD_LIBRARY_PATH="$WORK/prefix/lib"
"$WORK/build-consumer/rustced_consumer_c"
"$WORK/build-consumer/rustced_consumer_cpp"
ctest --test-dir "$WORK/build-consumer" --output-on-failure

echo "== pkg-config consumer =="
export PKG_CONFIG_PATH="$WORK/prefix/lib/pkgconfig"
cc -O2 -Wno-deprecated-declarations \
    $(pkg-config --cflags uchardet) examples/cmake-consumer/main.c \
    $(pkg-config --libs uchardet) -o "$WORK/pc_consumer"
"$WORK/pc_consumer"

echo "== Static-library consumer =="
cc -O2 -Wno-deprecated-declarations -I include \
    examples/cmake-consumer/main.c "$WORK/prefix/lib/libuchardet.a" \
    -lpthread -lm -o "$WORK/static_consumer"
"$WORK/static_consumer"

echo "ALL LINUX ABI CHECKS PASSED"
