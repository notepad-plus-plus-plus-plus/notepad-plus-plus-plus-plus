#!/usr/bin/env bash
# Build the upstream uchardet C oracle at the pinned revision (the
# same pin as ci/abi-linux.sh) for the Phase-5 bake-off
# (tools/detect-bench). Requires: git, cmake, a C compiler.
# Output: tools/detect-bench/oracle/libuchardet.so* (gitignored).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/detect-bench/oracle"
PIN="${UCHARDET_PIN:-06029ec3340cdf6bf9a6a537dafb3f39eda0560e}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

git clone --quiet https://gitlab.freedesktop.org/uchardet/uchardet.git "$WORK/uchardet"
git -C "$WORK/uchardet" checkout --quiet "$PIN"
cmake -S "$WORK/uchardet" -B "$WORK/build" \
    -DCMAKE_BUILD_TYPE=Release -DBUILD_BINARY=OFF \
    -DCMAKE_POLICY_VERSION_MINIMUM=3.5 > /dev/null
cmake --build "$WORK/build" --target libuchardet --parallel "$(nproc)" > /dev/null

rm -rf "$OUT"
mkdir -p "$OUT"
cp "$WORK"/build/src/libuchardet* "$OUT/"
echo "oracle: $OUT"
ls "$OUT"
