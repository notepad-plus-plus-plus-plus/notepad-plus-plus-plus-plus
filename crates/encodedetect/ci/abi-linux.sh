#!/usr/bin/env bash
# Linux native-library pipeline (run by .github/workflows/abi.yml, also
# usable locally). Requires: cargo, gcc, g++, cmake, git, nm, readelf.
set -euo pipefail
cd "$(dirname "$0")/.."

# Honor CARGO_TARGET_DIR: in the unified NotepadRust workspace the
# cargo target directory lives at the repository root, not here.
TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

PIN="${UCHARDET_PIN:-06029ec3340cdf6bf9a6a537dafb3f39eda0560e}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# The cdylibs' sonames are libtextdetect.so.0 and libuchardet.so.0.
# Expose them in the cargo target dir so rpath-linked test binaries
# resolve to OUR libraries — CI runners may have an older system
# libuchardet that would otherwise satisfy the soname first.
# `ln -sfn` is idempotent and replaces stale (possibly dangling)
# links left in a locally reused target dir by a previous run; the
# guard skips when the cdylib itself is missing so the failure
# surfaces at the link step with its clear "cannot find -ltextdetect"
# (build the release libraries first — the abi.yml workflow does).
if [ -e "$TARGET_DIR/release/libtextdetect.so" ]; then
    ln -sfn libtextdetect.so "$TARGET_DIR/release/libtextdetect.so.0"
fi
if [ -e "$TARGET_DIR/release/libuchardet.so" ]; then
    ln -sfn libuchardet.so "$TARGET_DIR/release/libuchardet.so.0"
fi

echo "== Primary C consumer (gcc, textdetect_* API) =="
gcc -O2 -Wall -Wextra \
    -I include -I c-tests \
    c-tests/test_td.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_td" -L "$TARGET_DIR/release" -ltextdetect \
    -Wl,-rpath,"$TARGET_DIR/release"
"$WORK/test_td"

echo "== Primary C++ consumer (g++, textdetect_* API) =="
g++ -O2 -Wall -Wextra \
    -I include -I c-tests \
    c-tests/test_td.cpp c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_td_cpp" -L "$TARGET_DIR/release" -ltextdetect \
    -Wl,-rpath,"$TARGET_DIR/release"
"$WORK/test_td_cpp"

echo "== ABI v2 C consumer (gcc, textdetect2_* API) =="
gcc -O2 -Wall -Wextra \
    -I include -I c-tests \
    c-tests/test_abi_v2.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi_v2" -L "$TARGET_DIR/release" -ltextdetect \
    -Wl,-rpath,"$TARGET_DIR/release"
"$WORK/test_abi_v2"

echo "== ABI v2 C++ consumer (g++, textdetect2_* API) =="
g++ -O2 -Wall -Wextra \
    -I include -I c-tests \
    c-tests/test_abi_v2.cpp c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi_v2_cpp" -L "$TARGET_DIR/release" -ltextdetect \
    -Wl,-rpath,"$TARGET_DIR/release"
"$WORK/test_abi_v2_cpp"

echo "== Compat C consumer (gcc, uchardet_* API) =="
gcc -O2 -Wall -Wextra -Wno-deprecated-declarations \
    -I include -I c-tests \
    c-tests/test_abi.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi" -L "$TARGET_DIR/release" -luchardet -Wl,-rpath,"$TARGET_DIR/release"
"$WORK/test_abi"

echo "== Compat C++ consumer (g++, uchardet_* API) =="
g++ -O2 -Wall -Wextra -Wno-deprecated-declarations \
    -I include -I c-tests \
    c-tests/test_abi.cpp c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/test_abi_cpp" -L "$TARGET_DIR/release" -luchardet -Wl,-rpath,"$TARGET_DIR/release"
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
    -o "$WORK/diff_textdetect" -L "$TARGET_DIR/release" -luchardet \
    -Wl,-rpath,"$TARGET_DIR/release"
gcc -O2 -w -I "$WORK/uchardet/src" -I c-tests \
    c-tests/differential_abi.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/diff_upstream" -L "$ORACLE_LIB" -luchardet \
    -Wl,-rpath,"$ORACLE_LIB"

echo "== Differential: synthetic battery =="
"$WORK/diff_textdetect" --synthetic > "$WORK/syn_textdetect.txt"
"$WORK/diff_upstream" --synthetic > "$WORK/syn_upstream.txt"
diff "$WORK/syn_textdetect.txt" "$WORK/syn_upstream.txt" \
    && echo "synthetic: IDENTICAL ($(wc -l < "$WORK/syn_textdetect.txt") lines)"

echo "== Differential: encoding samples =="
"$WORK/diff_textdetect" --samples > "$WORK/smp_textdetect.txt"
"$WORK/diff_upstream" --samples > "$WORK/smp_upstream.txt"
diff "$WORK/smp_textdetect.txt" "$WORK/smp_upstream.txt" \
    && echo "samples: IDENTICAL ($(wc -l < "$WORK/smp_textdetect.txt") lines)"

echo "== Differential: corpus (all chunk schedules) =="
FILES=$(find crates/encode-detect/tests/corpus -type f | LC_ALL=C sort)
"$WORK/diff_textdetect" --files $FILES > "$WORK/corpus_textdetect.txt"
"$WORK/diff_upstream" --files $FILES > "$WORK/corpus_upstream.txt"
diff "$WORK/corpus_textdetect.txt" "$WORK/corpus_upstream.txt" \
    && echo "corpus: IDENTICAL ($(wc -l < "$WORK/corpus_textdetect.txt") lines)"

echo "== CMake: install to a clean prefix, build external consumer =="
rm -rf "$WORK/prefix" "$WORK/build-cmake" "$WORK/build-consumer"
cmake -S . -B "$WORK/build-cmake" -DCMAKE_BUILD_TYPE=Release \
    -DTEXTDETECT_CARGO_TARGET_DIR="$TARGET_DIR" > /dev/null
cmake --build "$WORK/build-cmake" --parallel "$(nproc)" > /dev/null
ctest --test-dir "$WORK/build-cmake" --output-on-failure
cmake --install "$WORK/build-cmake" --prefix "$WORK/prefix" > /dev/null
cmake -S examples/cmake-consumer -B "$WORK/build-consumer" \
    -DCMAKE_PREFIX_PATH="$WORK/prefix" -DCMAKE_BUILD_TYPE=Release > /dev/null
cmake --build "$WORK/build-consumer" > /dev/null
export LD_LIBRARY_PATH="$WORK/prefix/lib"
"$WORK/build-consumer/textdetect_consumer_c"
"$WORK/build-consumer/textdetect_consumer_cpp"
"$WORK/build-consumer/textdetect_consumer_uchardet"
ctest --test-dir "$WORK/build-consumer" --output-on-failure

echo "== pkg-config consumers (textdetect + uchardet) =="
export PKG_CONFIG_PATH="$WORK/prefix/lib/pkgconfig"
cc -O2 -Wno-deprecated-declarations \
    $(pkg-config --cflags uchardet) examples/cmake-consumer/uchardet_compat.c \
    $(pkg-config --libs uchardet) -o "$WORK/pc_consumer_uchardet"
"$WORK/pc_consumer_uchardet"
cc -O2 \
    $(pkg-config --cflags textdetect) examples/cmake-consumer/main.c \
    $(pkg-config --libs textdetect) -o "$WORK/pc_consumer"
"$WORK/pc_consumer"

echo "== Static-library consumers =="
cc -O2 -Wno-deprecated-declarations -I include \
    examples/cmake-consumer/uchardet_compat.c "$WORK/prefix/lib/libuchardet.a" \
    -lpthread -lm -o "$WORK/static_consumer_uchardet"
"$WORK/static_consumer_uchardet"
cc -O2 -I include \
    examples/cmake-consumer/main.c "$WORK/prefix/lib/libtextdetect.a" \
    -lpthread -lm -o "$WORK/static_consumer"
"$WORK/static_consumer"

echo "ALL LINUX NATIVE CHECKS PASSED"
