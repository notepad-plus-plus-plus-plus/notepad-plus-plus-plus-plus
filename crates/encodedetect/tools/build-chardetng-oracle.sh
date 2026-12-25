#!/usr/bin/env bash
# Build the chardetng oracle at the pinned crate version for the
# Phase-5 bake-off (tools/detect-bench). The wrapper source is the
# committed tools/detect-bench/chardetng-oracle-src/main.rs; it is
# compiled out-of-tree so no dependency ever enters this repository's
# Cargo manifests (the engine keeps zero dependencies; comparison
# harnesses are dev-time tooling only).
# Requires: cargo on PATH, crates.io reachable.
# Output: tools/detect-bench/oracle/chardetng-detector (gitignored).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
OUT="$HERE/detect-bench/oracle"
PIN="${CHARDETNG_PIN:-1.0.0}"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/src"
cat > "$WORK/Cargo.toml" <<EOF
[package]
name = "chardetng-oracle"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
chardetng = "=${PIN}"

[profile.release]
opt-level = 3
EOF
cp "$HERE/detect-bench/chardetng-oracle-src/main.rs" "$WORK/src/main.rs"

(cd "$WORK" && cargo build --release --quiet)

mkdir -p "$OUT"
cp "$WORK/target/release/chardetng-oracle" "$OUT/chardetng-detector"
echo "oracle: $OUT/chardetng-detector (chardetng ${PIN})"
