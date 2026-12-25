#!/usr/bin/env bash
# The 200k-cycle ABI soak (Phase 9 of the roadmap): builds the native
# cdylib, compiles c-tests/soak.c against it and runs the full
# campaign. Requires: cargo, gcc. Run standalone or from abi.yml.
#
# The Rust-side campaign lives in tools/fuzz (see its README) — this
# script pins the C-ABI half: v1 handles, v2 one-shot + id tables,
# weighting and the sample table, 200k cycles, deterministic seed.
set -euo pipefail
cd "$(dirname "$0")/.."

# Honor CARGO_TARGET_DIR: in the unified NotepadRust workspace the
# cargo target directory lives at the repository root, not here.
TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

CYCLES="${SOAK_CYCLES:-200000}"
SEED="${SOAK_SEED:-0x20261225}"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

command -v cargo > /dev/null || { echo "cargo is required" >&2; exit 1; }
command -v gcc > /dev/null || { echo "gcc is required" >&2; exit 1; }

cargo build --release -p encode-detect-capi

# Expose the soname next to the cdylib (same idempotent guard as
# ci/abi-linux.sh) so rpath-linked soak binaries resolve OUR library.
if [ -e "$TARGET_DIR/release/libtextdetect.so" ]; then
    ln -sfn libtextdetect.so "$TARGET_DIR/release/libtextdetect.so.0"
fi

gcc -O2 -Wall -Wextra \
    -I include -I c-tests \
    c-tests/soak.c c-tests/samples.c c-tests/samples_table.c \
    -o "$WORK/soak" -L "$TARGET_DIR/release" -ltextdetect \
    -Wl,-rpath,"$TARGET_DIR/release"

"$WORK/soak" "$CYCLES" "$SEED"
echo "ABI SOAK PASSED"
