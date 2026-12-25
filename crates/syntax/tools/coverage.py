#!/usr/bin/env python3
"""Measure engine coverage: run the notepadrust-syntax test suite with
-C instrument-coverage, merge the profiles and report per-source-file
line coverage of the engine (crates/syntax/src).

Usage: python3 tools/coverage.py   (needs: rustup component add llvm-tools)
"""

import os
import pathlib
import subprocess
import sys
import shutil

ROOT = pathlib.Path(__file__).resolve().parent.parent
COV = pathlib.Path("/tmp/coverage")
PATH = os.environ.get("PATH", "") + ":" + str(
    pathlib.Path.home() / ".cargo/bin")
SYSROOT = subprocess.run(
    ["rustc", "--print", "sysroot"],
    capture_output=True, text=True, check=True,
    env={**os.environ, "PATH": PATH},
).stdout.strip()
BINDIR = pathlib.Path(SYSROOT) / "lib/rustlib/x86_64-unknown-linux-gnu/bin"
PROFDATA = BINDIR / "llvm-profdata"
LLVMCOV = BINDIR / "llvm-cov"


def main():
    if not PROFDATA.exists():
        sys.exit("llvm-tools component missing: rustup component add llvm-tools")
    shutil.rmtree(COV, ignore_errors=True)
    COV.mkdir(parents=True)
    env = {
        **os.environ,
        "PATH": PATH,
        "RUSTFLAGS": "-C instrument-coverage -C link-dead-code",
        "LLVM_PROFILE_FILE": str(COV / "cover-%p-%m.profraw"),
    }
    subprocess.run(
        ["cargo", "test", "-p", "notepadrust-syntax"],
        cwd=ROOT, env=env, check=True, capture_output=True)

    profraws = sorted(COV.glob("*.profraw"))
    if not profraws:
        sys.exit("no profiles written")
    subprocess.run(
        [PROFDATA, "merge", "-sparse", *[str(p) for p in profraws],
         "-o", str(COV / "merged.profdata")], check=True)

    # this cargo layout puts test binaries under
    # target/debug/build/notepadrust-syntax/<hash>/out/ — the engine is
    # statically linked into each test binary, which carries its
    # coverage map (the rlib itself has none)
    outs = ROOT / "target/debug/build/notepadrust-syntax"
    binaries = [
        out for out in outs.glob("*/out/*")
        if out.is_file() and out.suffix == "" and out.name != "libnotepadrust_syntax"
    ]
    newest = max(b.stat().st_mtime for b in binaries)
    binaries = [b for b in binaries if b.stat().st_mtime >= newest - 600]
    print(f"merging {len(binaries)} test binaries")

    report = subprocess.run(
        [LLVMCOV, "report", "--instr-profile", str(COV / "merged.profdata"),
         *[str(b) for b in binaries],
         "--sources", str(ROOT / "crates/syntax/src")],
        capture_output=True, text=True, check=True)
    lines = report.stdout.splitlines()
    print("\n".join(lines[-40:]))
    (ROOT / "bench/coverage-report.txt").parent.mkdir(exist_ok=True)
    (ROOT / "bench/coverage-report.txt").write_text(
        "\n".join(lines) + "\n")
    print("\nfull report: bench/coverage-report.txt")


if __name__ == "__main__":
    main()
