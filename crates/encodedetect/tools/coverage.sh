#!/usr/bin/env bash
# Engine test-coverage measurement (roadmap §10.5: "test-coverage
# measurement of the engine at least once before 1.0"). Requires the
# llvm-tools-preview rustup component:
#
#   rustup component add llvm-tools-preview
#
# Usage: bash tools/coverage.sh     (prints per-module and total line
# coverage for crates/encode-detect/src; leaves cov.profdata/cov.lcov
# for inspection)
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET_DIR="${CARGO_TARGET_DIR:-cov-target}"
rm -rf "$TARGET_DIR"
rm -f coverage-*.profraw cov.profdata cov.lcov crates/encode-detect/coverage-*.profraw

# Absolute pattern: cargo runs test binaries with the package root as
# CWD, so a relative LLVM_PROFILE_FILE would scatter the profraws.
CARGO_TARGET_DIR="$TARGET_DIR" RUSTFLAGS="-C instrument-coverage" \
    LLVM_PROFILE_FILE="$PWD/coverage-%p.profraw" \
    cargo test -p encode-detect --lib --tests

PROFDATA="$(command -v llvm-profdata || true)"
if [ -z "$PROFDATA" ]; then
    PROFDATA="$(find "$HOME/.rustup/toolchains" -name llvm-profdata \
        -path '*rustlib/x86_64-unknown-linux-gnu/bin/*' 2>/dev/null | head -1 || true)"
fi
[ -n "$PROFDATA" ] || { echo "llvm-profdata not found" >&2; exit 1; }
LLVMCOV="${PROFDATA%llvm-profdata}llvm-cov"

"$PROFDATA" merge -sparse coverage-*.profraw -o cov.profdata

# The instrumented test binaries live under the target dir (deps/ and
# the build-script out/ trees this repo's tests run from).
BINS=$(find "$TARGET_DIR/debug" -type f -perm -u+x 2>/dev/null \
    | grep -E '/deps/|/build/.*/out/' | grep -v '\.d$')
[ -n "$BINS" ] || { echo "no instrumented binaries found" >&2; exit 1; }

# llvm-cov takes one positional binary; the rest need -object.
first_bin=""
object_args=()
for b in $BINS; do
    if [ -z "$first_bin" ]; then
        first_bin="$b"
    else
        object_args+=(-object "$b")
    fi
done

"$LLVMCOV" export --format=lcov --instr-profile=cov.profdata \
    "$first_bin" "${object_args[@]}" > cov.lcov

python3 - <<'PY'
import collections
per_module = collections.OrderedDict()
cur_file = None
for line in open("cov.lcov"):
    if line.startswith("SF:"):
        cur_file = line[3:].strip()
    elif line.startswith("DA:") and cur_file:
        norm = cur_file.replace("\\", "/")
        # The engine is the lib: src/ minus the std-only CLI binary
        # (a convenience tool, not the detection engine).
        if "/src/" not in norm or "/src/bin/" in norm:
            continue
        # DA:<line>,<count>[,<checksum>]
        count = int(line.rstrip().split(",")[1])
        module = norm.split("/src/")[-1].split("/")[0]
        total, hit = per_module.get(module, (0, 0))
        per_module[module] = (total + 1, hit + (1 if count > 0 else 0))
print("module                 lines  covered  pct")
print("-------------------------------------------")
grand_t = grand_c = 0
for module, (total, hit) in sorted(per_module.items()):
    print(f"{module:<22}{total:>6}{hit:>9}   {100.0 * hit / total:5.1f}%")
    grand_t += total
    grand_c += hit
print("-------------------------------------------")
print(f"TOTAL (engine core){'':>4}{grand_t:>5}{grand_c:>8}   {100.0 * grand_c / grand_t:5.1f}%")
PY

echo "(line coverage of the engine lib only; the std-only CLI binary and"
echo " test harnesses are excluded; latin1.rs is the deliberately"
echo " dormant reference-parity module)"
