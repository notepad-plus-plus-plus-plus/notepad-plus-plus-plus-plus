#!/usr/bin/env python3
"""Systematic reference-stability survey: for every catalogue lexer, measure
whether the COMPILED REFERENCE itself violates the two restart invariants
over generated soup documents:

  1. CRLF == LF (the TestCRLF discipline, reduced to raw arrays)
  2. whole-file == per-line restart (state and style diffs)

The output is the measured exemption basis for tests/property_engine.rs:
a lexer is exempted from an invariant only because the reference violates
it too, on generated inputs — never as an unverified assumption.

Usage: reference_stability_survey.py <catalogue-names-file>
"""
import subprocess
import sys
import tempfile
import os

DUMP = "/home/z/my-project/scripts/h2h/reference_dump"
PROBE = "/home/z/my-project/scripts/h2h/probe_per_line"

# Deterministic soup generator (SplitMix64), mirroring the property
# engine's byte-soup alphabet: printable ASCII, line ends (LF and CRLF),
# quotes, braces, backslash, digits, letters, a few high bytes.
ALPHABET = (
    [bytes([c]) for c in range(0x20, 0x7F)]
    + [b"\n", b"\r\n", b"\r\n", b"{", b"}", b"[", b"]", b"(", ")".encode(), b'"', b"'",
       b"\\", b"/*", b"<!--", b"@", b"$", b"#", b"%", b"&", b"*", b"/", b";", b"=", b"|",
       b"\xc3\xa9", b"\xce\x84", b"\xff", b"\x80", b"\xfe"]
)


class Rng:
    def __init__(self, seed):
        self.s = seed & 0xFFFFFFFFFFFFFFFF

    def next(self):
        self.s = ((self.s + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF)
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def byte_choice(self):
        return ALPHABET[self.next() % len(ALPHABET)]


def soup(rng, max_len):
    out = bytearray()
    target = rng.next() % max_len + 1
    while len(out) < target:
        out += rng.byte_choice()
    return bytes(out)


def run(cmd):
    return subprocess.run(cmd, capture_output=True, text=True)


def styles_of(lexer, path):
    r = run([DUMP, lexer, "-", "-", "-", "-", "-", path])
    if r.returncode != 0:
        return None
    return [int(x) for x in r.stdout.splitlines()[1].split(",")]


def crlf_twin(doc):
    out = bytearray()
    for i, b in enumerate(doc):
        if b == 0x0A and (i == 0 or doc[i - 1] != 0x0D):
            out += b"\r\n"
        else:
            out.append(b)
    return bytes(out)


def main():
    names = [l.strip() for l in open(sys.argv[1]) if l.strip()]
    tmp = tempfile.mkdtemp(prefix="survey_")
    lf_path = os.path.join(tmp, "doc.txt")
    crlf_path = os.path.join(tmp, "doc_crlf.txt")
    crlf_fail, perline_fail, split_fail = [], [], []
    per_doc = 6
    for index, lexer in enumerate(names):
        rng = Rng(0x5eed_1000 + index)
        fails_crlf = fails_perline = fails_split = fails_equiv = False
        for d in range(per_doc):
            doc = soup(rng, 400)
            open(lf_path, "wb").write(doc)
            # CRLF check against the reference.
            crlf = crlf_twin(doc)
            open(crlf_path, "wb").write(crlf)
            lf_styles = styles_of(lexer, lf_path)
            crlf_styles = styles_of(lexer, crlf_path)
            if lf_styles is not None and crlf_styles is not None:
                # reference_dump emits one extra style byte per
                # document (the extra-NUL-at-EOF convention); the CRLF
                # run's extra byte compensates its extra \r bytes, so
                # untruncated comparison minus the \r positions is
                # length-aligned.
                split = any(
                    crlf_styles[i] != crlf_styles[i + 1]
                    for i in range(len(crlf) - 1)
                    if crlf[i] == 0x0D and crlf[i + 1] == 0x0A
                )
                reduced = [s for i, s in enumerate(crlf_styles) if crlf[i] != 0x0D]
                if split:
                    fails_split = True
                if reduced != lf_styles:
                    fails_equiv = True
                    fails_crlf = True
            # Per-line restart check against the reference.
            r = run([PROBE, lexer, "-", "-", "-", "-", "-", lf_path])
            if r.returncode == 0 and "0 state diffs, 0 style diffs" not in r.stdout:
                fails_perline = True
            if fails_crlf and fails_perline:
                break
        if fails_split:
            split_fail.append(lexer)
        if fails_crlf:
            crlf_fail.append(lexer)
        if fails_perline:
            perline_fail.append(lexer)
        mark_c = "CRLF-FAIL" if fails_crlf else "crlf-ok"
        mark_p = "PERLINE-FAIL" if fails_perline else "perline-ok"
        print(f"{index:>3} {lexer:<16} {mark_c:<10} {mark_p}", flush=True)
    print("\nCRLF-equivalence violations (reference):", crlf_fail)
    print("\nCR/NL same-style split violations (reference):", split_fail)
    print("Per-line restart violations (reference):", perline_fail)


if __name__ == "__main__":
    main()
