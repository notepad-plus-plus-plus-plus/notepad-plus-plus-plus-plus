#!/usr/bin/env python3
"""Build the versioned bake-off manifest (roadmap §9, Phase 5).

Freezes the ground truth the accuracy bake-off scores against:

* every labelled corpus file under
  `crates/encode-detect/tests/corpus/**` (labels mirror
  `tests/accuracy.rs`; licence per tests/CORPUS-PROVENANCE.md), and
* every generated sample under `tools/detect-bench/samples/**`
  (metadata from SAMPLES.json written by make-samples.py),

each with SHA-256, byte size, size bucket, family, language, expected
encoding label, the documented acceptable-answer set, and origin.

Output: tools/detect-bench/manifest-v1.json

Run from anywhere:  python3 tools/detect-bench/make-manifest.py
"""

import hashlib
import importlib.util
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
CORPUS = os.path.join(REPO, "crates", "encode-detect", "tests", "corpus")

_spec = importlib.util.spec_from_file_location(
    "make_samples", os.path.join(HERE, "make-samples.py")
)
make_samples = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(make_samples)


def bucket_of(n):
    if n <= 64:
        return "64B"
    if n <= 512:
        return "512B"
    if n <= 4096:
        return "4KiB"
    if n <= 65536:
        return "64KiB"
    return "big"


def main():
    entries = []

    # --- the labelled corpus ---
    for rel, path in make_samples.corpus_files():
        data = open(path, "rb").read()
        stem = make_samples.stem_of(rel)
        lang = rel.split("/")[0]
        accepts = []
        if stem == "ascii":
            accepts = ["utf-8"]
        entries.append({
            "id": rel,
            "path": f"crates/encode-detect/tests/corpus/{rel}",
            "sha256": hashlib.sha256(data).hexdigest(),
            "bytes": len(data),
            "bucket": bucket_of(len(data)),
            "family": make_samples.classify(stem),
            "language": lang,
            "expected": stem,
            "accepts": accepts,
            "origin": "corpus",
            "note": "",
        })

    # --- the generated bake-off samples ---
    with open(os.path.join(HERE, "samples", "SAMPLES.json")) as f:
        samples = json.load(f)
    for sid in sorted(samples):
        m = samples[sid]
        entries.append({
            "id": sid,
            "path": f"tools/detect-bench/{m['path']}",
            "sha256": m["sha256"],
            "bytes": m["bytes"],
            "bucket": bucket_of(m["bytes"]),
            "family": m["family"],
            "language": m["language"],
            "expected": m["expected"],
            "accepts": m["accepts"],
            "origin": m["origin"],
            "note": m["note"],
        })

    manifest = {
        "version": 1,
        "generator": "tools/detect-bench/make-manifest.py",
        "uchardet_pin": "06029ec3340cdf6bf9a6a537dafb3f39eda0560e",
        "chardetng_version": "1.0.0",
        "entries": entries,
    }
    out = os.path.join(HERE, "manifest-v1.json")
    with open(out, "w") as f:
        json.dump(manifest, f, indent=1, sort_keys=True)

    n_bucket = sum(1 for e in entries if e["origin"].startswith("trunc"))
    print(
        f"manifest-v1: {len(entries)} entries "
        f"(corpus {len(entries) - sum(1 for e in entries if e['path'].startswith('tools/'))}, "
        f"buckets {n_bucket}, "
        f"wrapped {sum(1 for e in entries if e['origin'].startswith('wrapped'))}, "
        f"authored {sum(1 for e in entries if e['origin'].startswith('authored'))})"
    )


if __name__ == "__main__":
    main()
