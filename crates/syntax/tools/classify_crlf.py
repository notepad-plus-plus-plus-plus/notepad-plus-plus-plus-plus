#!/usr/bin/env python3
"""Classify a property-engine campaign failure against the compiled reference.

Given a lexer and a document file, drives tools/reference_dump over the
document and its CRLF twin and reports:
  - positions where the reference styles \\r differently from its \\n
  - whether the reference's LF and CRLF outputs match after converting
    (the engine's CRLF protocol, reduced to raw arrays)

Usage: classify_crlf.py <lexer> <doc-file> [reference_dump]
"""
import subprocess
import sys

DUMP = sys.argv[3] if len(sys.argv) > 3 else "/home/z/my-project/scripts/h2h/reference_dump"


def styles_of(lexer, path):
    r = subprocess.run([DUMP, lexer, "-", "-", "-", "-", "-", path], capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit(f"reference_dump failed for {path}: {r.stderr[:400]}")
    return [int(x) for x in r.stdout.splitlines()[1].split(",")]


def main():
    lexer, doc_file = sys.argv[1], sys.argv[2]
    doc = open(doc_file, "rb").read()
    crlf = bytearray()
    for i, b in enumerate(doc):
        if b == 0x0A and (i == 0 or doc[i - 1] != 0x0D):
            crlf += b"\r\n"
        else:
            crlf.append(b)
    crlf_path = doc_file + ".crlf"
    open(crlf_path, "wb").write(bytes(crlf))

    lf_styles = styles_of(lexer, doc_file)
    crlf_styles = styles_of(lexer, crlf_path)
    data = bytes(crlf)

    splits = [
        (i, crlf_styles[i], crlf_styles[i + 1])
        for i in range(len(data) - 1)
        if data[i] == 0x0D and data[i + 1] == 0x0A and crlf_styles[i] != crlf_styles[i + 1]
    ]
    # LF-vs-CRLF equivalence: drop the \r style positions from the CRLF run.
    crlf_wo_cr = [s for i, s in enumerate(crlf_styles) if data[i] != 0x0D]
    same = crlf_wo_cr == lf_styles
    print(f"{lexer}: reference \\r/\\n style splits: {len(splits)} {splits[:6]}")
    print(f"{lexer}: reference LF styles == CRLF-minus-\\r styles: {same}")
    if not same:
        for i, (a, b) in enumerate(zip(crlf_wo_cr, lf_styles)):
            if a != b:
                print(f"  first raw difference at byte {i}: crlf-run {a} vs lf-run {b}")
                break


if __name__ == "__main__":
    main()
