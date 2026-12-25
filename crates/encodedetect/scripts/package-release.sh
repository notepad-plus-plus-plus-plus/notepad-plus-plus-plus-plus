#!/usr/bin/env bash
# Package a release of the EncodeDetect native library for the host target.
#
# Produces:
#   dist/textdetect-<version>-<target>/          install tree
#   dist/textdetect-<version>-<target>.tar.gz    (Linux/macOS)
#   dist/textdetect-<version>-<target>.zip       (Windows)
#
# The install tree is the standard CMake install layout (see
# CMakeLists.txt): headers, both native libraries (libtextdetect +
# libuchardet, shared and static), CMake package config and both
# pkg-config files. Consumers need no Rust toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
TARGET=$(rustc -vV | sed -n 's/^host: //p')
OUT="dist/textdetect-${VERSION}-${TARGET}"
BUILD="build-package"

command -v cmake > /dev/null || { echo "cmake is required" >&2; exit 1; }

echo "Packaging EncodeDetect ${VERSION} for ${TARGET}"
rm -rf "${OUT}" "${BUILD}" "${OUT}.tar.gz" "${OUT}.zip"
cmake -S . -B "${BUILD}" -DCMAKE_BUILD_TYPE=Release
cmake --build "${BUILD}"
cmake --install "${BUILD}" --prefix "${OUT}"

cp README.md "${OUT}/README.md"
mkdir -p "${OUT}/docs"
cp docs/compatibility.md docs/benchmarks.md docs/integration.md "${OUT}/docs/" 2>/dev/null || true
cp examples/c/minimal.c "${OUT}/example.c"
cp examples/c/uchardet_compat.c "${OUT}/example-uchardet-compat.c"
cp examples/cpp/minimal.cpp "${OUT}/example.cpp"

if [[ "${TARGET}" == *windows* ]]; then
    (cd dist && cmake -E tar cf "$(basename "${OUT}").zip" --format=zip "$(basename "${OUT}")")
    echo "Wrote ${OUT}.zip"
else
    (cd dist && cmake -E tar czf "$(basename "${OUT}").tar.gz" --format=gnutar "$(basename "${OUT}")")
    echo "Wrote ${OUT}.tar.gz"
fi
