#!/usr/bin/env python3
"""Phase-5 accuracy bake-off (roadmap-strongest §9, Phase 5).

One harness, four detectors, one versioned manifest:

* **EncodeDetect compat** — the frozen bit-exact reference behaviour
  (`Detector::new()`);
* **EncodeDetect modern** — the improved default (`Detector::modern()`);
* **uchardet** — upstream at the pinned revision (the C oracle built by
  `tools/build-oracle.sh`), driven through its public C API;
* **chardetng** — v1.0.0 (the oracle built by
  `tools/build-chardetng-oracle.sh`), driven in the matching
  unsupervised posture: ISO-2022-JP allowed, UTF-8 allowed, no TLD
  prior.

Scoring: top-1 (exact label or documented accept/synonym), top-3
(EncodeDetect only; the references return a single answer), per family
and per size bucket, confusion counts, and median latency per bucket.
chardetng's accuracy is reported both over all manifest files and over
the subset its 27 scorers can name at all — its breadth is a detected
property of the comparison, not a scoring gift.

Modes:
  (default) run and print the summary
  --save FILE      also write the full result JSON (the baseline)
  --check FILE     compare against a saved baseline: compat answers
                   must be identical (the bit-exact contract) and no
                   compat/modern accuracy aggregate may regress; exit 1
                   on violation
  --tables         print the markdown tables consumed by
                   docs/accuracy.md
  --repeat N       timing repetitions per file (default 5; accuracy is
                   deterministic regardless)

Requires: the two oracles under tools/detect-bench/oracle/ (build with
tools/build-oracle.sh and tools/build-chardetng-oracle.sh) and cargo on
PATH for the driver (built automatically on first run).
"""

import argparse
import ctypes
import hashlib
import json
import os
import statistics
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
MANIFEST = os.path.join(HERE, "manifest-v1.json")
ORACLE = os.path.join(HERE, "oracle")
DRIVER_BIN = os.path.join(HERE, "driver", "target", "release",
                          "detect-bench-driver")
CHARDETNG_BIN = os.path.join(ORACLE, "chardetng-detector")
UCHARDET_SO = os.path.join(ORACLE, "libuchardet.so")

# Family-equivalent names the references emit for the same truth: an
# answer mapping here scores as correct for the paired expected label,
# with the equivalence documented in docs/accuracy.md.
SYNONYMS = {
    "gb18030": {"gbk"},  # chardetng names the GB family "GBK"; ours
    # answers the superset GB18030 — same family, same decode of real
    # corpus text.
    "ascii": {"utf-8"},  # ASCII is valid UTF-8; chardetng's documented
    # posture answers UTF-8 for pure-ASCII files.
}

def key(s):
    """normalised comparison key for an encoding name."""
    if not s:
        return "unknown"
    return "".join(ch for ch in s.lower() if ch.isalnum())


# Encodings chardetng 1.0.0 can name at all (its 27 scorers; from the
# roadmap §4.1 source inspection). Files outside this set are counted
# as out-of-coverage for chardetng and reported separately.
CHARDETNG_CAN_KEYS = {
    key(x) for x in (
        "utf-8", "gbk", "euc-jp", "euc-kr", "shift_jis", "big5",
        "iso-2022-jp",
        "windows-1250", "windows-1251", "windows-1252",
        "windows-1253", "windows-1254", "windows-1255", "windows-1256",
        "windows-1257", "windows-1258", "windows-874", "koi8-u",
        "ibm866",
        "iso-8859-2", "iso-8859-4", "iso-8859-5", "iso-8859-6",
        "iso-8859-7", "iso-8859-8", "iso-8859-13",
    )
}


def is_correct(expected_k, answer_k, accepts):
    if answer_k == expected_k:
        return True
    if answer_k in accepts:
        return True
    return answer_k in SYNONYMS.get(expected_k, set())


def build_driver():
    if not os.path.exists(DRIVER_BIN):
        print("building the bake-off driver (cargo build --release)...")
        subprocess.run(
            ["cargo", "build", "--release"],
            cwd=os.path.join(HERE, "driver"),
            check=True,
        )
    if not os.path.exists(DRIVER_BIN):
        sys.exit("detect-bench: driver binary missing after build")


def run_driver(paths, repeat):
    build_driver()
    out = subprocess.run(
        [DRIVER_BIN, f"--repeat={repeat}", *paths],
        check=True, capture_output=True, text=True,
    )
    results = {}
    for line in out.stdout.splitlines():
        rec = json.loads(line)
        results[rec["file"]] = rec
    return results


def run_chardetng(paths, repeat):
    if not os.path.exists(CHARDETNG_BIN):
        sys.exit(
            "detect-bench: chardetng oracle missing — run "
            "tools/build-chardetng-oracle.sh first"
        )
    out = subprocess.run(
        [CHARDETNG_BIN, f"--repeat={repeat}", *paths],
        check=True, capture_output=True, text=True,
    )
    results = {}
    for line in out.stdout.splitlines():
        rec = json.loads(line)
        results[rec["file"]] = rec
    return results


def run_uchardet(paths, repeat):
    if not os.path.exists(UCHARDET_SO):
        sys.exit(
            "detect-bench: uchardet oracle missing — run "
            "tools/build-oracle.sh first"
        )
    lib = ctypes.CDLL(UCHARDET_SO)
    lib.uchardet_new.restype = ctypes.c_void_p
    lib.uchardet_handle_data.argtypes = [
        ctypes.c_void_p, ctypes.c_char_p, ctypes.c_size_t]
    lib.uchardet_data_end.argtypes = [ctypes.c_void_p]
    lib.uchardet_get_charset.restype = ctypes.c_char_p
    lib.uchardet_reset.argtypes = [ctypes.c_void_p]
    lib.uchardet_delete.argtypes = [ctypes.c_void_p]
    handle = lib.uchardet_new()

    datas = {p: open(p, "rb").read() for p in paths}  # warm the cache

    def detect_once(data):
        lib.uchardet_reset(handle)
        # feed in 64 KiB blocks, exactly like the uchardet CLI
        for i in range(0, len(data), 65536):
            chunk = data[i:i + 65536]
            lib.uchardet_handle_data(handle, chunk, len(chunk))
        lib.uchardet_data_end(handle)
        ans = lib.uchardet_get_charset(handle)
        return ans.decode("latin-1", "replace")

    # warmup pass
    for data in datas.values():
        detect_once(data)

    results = {}
    for p in paths:
        data = datas[p]
        ns, ans = [], ""
        for _ in range(repeat):
            t = time.perf_counter_ns()
            ans = detect_once(data)
            ns.append(time.perf_counter_ns() - t)
        results[p] = {"answer": ans, "ns": statistics.median(ns)}
    lib.uchardet_delete(handle)
    return results


def aggregate(entries, answers, top3_answers=None):
    """accuracy aggregates for one engine.

    `answers[id] = {"answer": str, "ns": int}`; `top3_answers[id]` is
    the ranked list of keys, when the engine reports one.
    """
    fam, buck = {}, {}
    confusions = {}
    correct = 0
    covered_correct = covered = 0
    top3_correct = 0
    lat = {}
    for e in entries:
        eid = e["id"]
        rec = answers[eid]
        expected_k = key(e["expected"])
        accepts = {key(a) for a in e["accepts"]}
        answer_k = key(rec["answer"])
        ok = is_correct(expected_k, answer_k, accepts)
        correct += ok
        if key(e["expected"]) in CHARDETNG_CAN_KEYS:
            covered += 1
            covered_correct += ok
        if top3_answers is not None:
            keys3 = top3_answers[eid]
            top3_correct += (
                expected_k in keys3
                or any(k in accepts for k in keys3)
                or any(k in SYNONYMS.get(expected_k, set()) for k in keys3)
            )
        if not ok:
            confusions[(expected_k, answer_k)] = \
                confusions.get((expected_k, answer_k), 0) + 1
        for agg, tag in ((fam, e["family"]), (buck, e["bucket"])):
            d = agg.setdefault(tag, [0, 0, 0])
            d[0] += 1
            d[1] += ok
        lat.setdefault(e["bucket"], []).append(rec["ns"])

    n = len(entries)
    agg = {
        "n": n,
        "top1_correct": correct,
        "top1": round(correct / n, 4) if n else 0.0,
    }
    if top3_answers is not None:
        agg["top3_correct"] = top3_correct
        agg["top3"] = round(top3_correct / n, 4) if n else 0.0
    if covered:
        agg["covered_n"] = covered
        agg["covered_top1_correct"] = covered_correct
        agg["covered_top1"] = round(covered_correct / covered, 4)
    agg["by_family"] = {
        f: {"n": d[0], "correct": d[1],
            "rate": round(d[1] / d[0], 4)}
        for f, d in sorted(fam.items())
    }
    agg["by_bucket"] = {
        b: {"n": d[0], "correct": d[1],
            "rate": round(d[1] / d[0], 4)}
        for b, d in sorted(buck.items())
    }
    agg["confusions"] = {
        f"{a}>{b}": n_ for (a, b), n_
        in sorted(confusions.items(), key=lambda kv: -kv[1])
    }
    agg["latency_us_by_bucket"] = {
        b: round(statistics.median(v) / 1000, 1)
        for b, v in sorted(lat.items())
    }
    return agg


def run_bakeoff(repeat):
    with open(MANIFEST) as f:
        manifest = json.load(f)
    entries = manifest["entries"]
    paths = [os.path.join(REPO, e["path"]) for e in entries]
    for p, e in zip(paths, entries):
        if not os.path.exists(p):
            sys.exit(f"detect-bench: manifest file missing: {e['path']}")

    print(f"manifest v{manifest['version']}: {len(entries)} files, "
          f"repeat={repeat}")
    driver = run_driver(paths, repeat)
    chardetng = run_chardetng(paths, repeat)
    uchardet = run_uchardet(paths, repeat)

    engines = {}
    for name, mode in (("compat", "compat"), ("modern", "modern")):
        answers = {}
        top3 = {}
        for e, p in zip(entries, paths):
            rec = driver[p][mode]
            top = rec["top"] or []
            answers[e["id"]] = {
                "answer": top[0]["e"] if top else "unknown",
                "ns": rec["ns"],
            }
            top3[e["id"]] = [key(t["e"]) for t in top]
        engines[f"encodedetect-{name}"] = (answers, top3)
    engines["uchardet"] = (
        {e["id"]: {"answer": uchardet[p]["answer"],
                    "ns": uchardet[p]["ns"]}
         for e, p in zip(entries, paths)},
        None,
    )
    engines["chardetng"] = (
        {e["id"]: {"answer": chardetng[p]["guess"],
                    "ns": chardetng[p]["ns"]}
         for e, p in zip(entries, paths)},
        None,
    )

    aggregates = {}
    per_file = {}
    for engine, (answers, top3) in engines.items():
        aggregates[engine] = aggregate(
            entries, answers, top3)
        per_file[engine] = {
            eid: rec["answer"] for eid, rec in answers.items()
        }

    # informational: the opt-in BOM-less UTF-16/32 heuristic on the
    # BOM-less Unicode manifest entries
    bomless_note = {}
    bomless_ids = [e["id"] for e in entries
                   if e["expected"] in ("utf-16le", "utf-16be")]
    for eid in bomless_ids:
        p = os.path.join(REPO, next(
            e["path"] for e in entries if e["id"] == eid))
        bomless_note[eid] = [
            t["e"] for t in driver[p]["modern_bomless"]["top"]
        ]

    result = {
        "meta": {
            "manifest_version": manifest["version"],
            "manifest_sha256": hashlib.sha256(
                open(MANIFEST, "rb").read()).hexdigest(),
            "files": len(entries),
            "repeat": repeat,
            "uchardet_pin": manifest["uchardet_pin"],
            "chardetng_version": manifest["chardetng_version"],
        },
        "aggregates": aggregates,
        "per_file_answers": per_file,
        "modern_bomless_on_bomless_unicode": bomless_note,
    }
    return result


def fmt_pct(x):
    return f"{100 * x:.1f}%"


def summary(result):
    for engine, agg in result["aggregates"].items():
        line = (f"{engine:22s} top-1 {fmt_pct(agg['top1'])} "
                f"({agg['top1_correct']}/{agg['n']})")
        if "top3" in agg:
            line += f"  top-3 {fmt_pct(agg['top3'])}"
        if "covered_n" in agg and engine == "chardetng":
            line += (f"  | in-coverage {fmt_pct(agg['covered_top1'])} "
                    f"({agg['covered_top1_correct']}/{agg['covered_n']})")
        print(line)


def tables(result):
    agg = result["aggregates"]
    print()
    print("### Top-1 accuracy overall")
    print()
    print("| engine | top-1 | top-3 |")
    print("| --- | --- | --- |")
    for engine in ("encodedetect-compat", "encodedetect-modern",
                   "uchardet", "chardetng"):
        a = agg[engine]
        top3 = fmt_pct(a["top3"]) if "top3" in a else "—"
        extra = ""
        if engine == "chardetng" and "covered_n" in a:
            extra = (f" (in its coverage: {fmt_pct(a['covered_top1'])} "
                     f"of {a['covered_n']} files)")
        print(f"| {engine}{extra} | {fmt_pct(a['top1'])} | {top3} |")

    print()
    print("### Top-1 by encoding family")
    print()
    fams = ["unicode", "sbcs", "mbcs", "escape"]
    print("| family | " + " | ".join(fams) + " |")
    print("| --- | " + " | ".join(["---"] * len(fams)) + " |")
    row = "| n | " + " | ".join(
        str(agg["encodedetect-compat"]["by_family"][f]["n"]) for f in fams
    ) + " |"
    print(row)
    for engine in ("encodedetect-compat", "encodedetect-modern",
                   "uchardet", "chardetng"):
        cells = []
        for f in fams:
            d = agg[engine]["by_family"].get(f)
            cells.append(fmt_pct(d["rate"]) if d else "—")
        print(f"| {engine} | " + " | ".join(cells) + " |")

    print()
    print("### Top-1 by input size bucket")
    print()
    buckets = ["64B", "512B", "4KiB", "64KiB"]
    print("| bucket | " + " | ".join(buckets) + " |")
    print("| --- | " + " | ".join(["---"] * len(buckets)) + " |")
    row = "| n | " + " | ".join(
        str(agg["encodedetect-compat"]["by_bucket"][b]["n"])
        for b in buckets) + " |"
    print(row)
    for engine in ("encodedetect-compat", "encodedetect-modern",
                   "uchardet", "chardetng"):
        cells = []
        for b in buckets:
            d = agg[engine]["by_bucket"].get(b)
            cells.append(fmt_pct(d["rate"]) if d else "—")
        print(f"| {engine} | " + " | ".join(cells) + " |")

    print()
    print("### Median latency per file (µs, by bucket)")
    print()
    print("| bucket | compat | modern | uchardet | chardetng |")
    print("| --- | --- | --- | --- | --- |")
    for b in buckets:
        cells = []
        for engine in ("encodedetect-compat", "encodedetect-modern",
                       "uchardet", "chardetng"):
            d = agg[engine]["latency_us_by_bucket"].get(b)
            cells.append(f"{d:.1f}" if d else "—")
        print(f"| {b} | " + " | ".join(cells) + " |")

    print()
    print("### Leading confusions (expected > answered, count)")
    print()
    for engine in ("encodedetect-modern", "uchardet", "chardetng"):
        conf = list(agg[engine]["confusions"].items())[:6]
        if not conf:
            continue
        items = ", ".join(f"`{k}` ({v})" for k, v in conf)
        print(f"- {engine}: {items}")

    if result["modern_bomless_on_bomless_unicode"]:
        print()
        print("### BOM-less Unicode entries with the opt-in heuristic")
        print()
        for eid, top in result["modern_bomless_on_bomless_unicode"].items():
            print(f"- `{eid}` → modern+bomless answers {top}")


def check(result, baseline_path):
    with open(baseline_path) as f:
        baseline = json.load(f)
    problems = []
    if (result["meta"]["manifest_sha256"]
            != baseline["meta"]["manifest_sha256"]):
        sys.exit(
            "detect-bench: manifest changed since the baseline was "
            "recorded — re-run make-manifest.py, re-baseline "
            "deliberately and update docs/accuracy.md"
        )
    if (result["meta"]["uchardet_pin"]
            != baseline["meta"]["uchardet_pin"]
            or result["meta"]["chardetng_version"]
            != baseline["meta"]["chardetng_version"]):
        sys.exit("detect-bench: oracle pins changed — re-baseline")

    # 1. the bit-exact contract: compat answers are identical
    compat_now = result["per_file_answers"]["encodedetect-compat"]
    compat_then = baseline["per_file_answers"]["encodedetect-compat"]
    changed = [k for k in compat_then
               if compat_now.get(k) != compat_then[k]]
    if changed:
        problems.append(
            f"compat answers changed on {len(changed)} files "
            f"(bit-exact contract): {changed[:8]}"
        )

    # 2. no accuracy aggregate may regress
    for engine in ("encodedetect-compat", "encodedetect-modern"):
        now = result["aggregates"][engine]
        then = baseline["aggregates"][engine]
        if now["top1"] < then["top1"]:
            problems.append(
                f"{engine} overall top-1 regressed: "
                f"{then['top1']} -> {now['top1']}"
            )
        for f, d in then["by_family"].items():
            if now["by_family"].get(f, {}).get("rate", 0) < d["rate"]:
                problems.append(
                    f"{engine} family {f} regressed: "
                    f"{d['rate']} -> {now['by_family'][f]['rate']}"
                )
        for b, d in then["by_bucket"].items():
            if now["by_bucket"].get(b, {}).get("rate", 0) < d["rate"]:
                problems.append(
                    f"{engine} bucket {b} regressed: "
                    f"{d['rate']} -> {now['by_bucket'][b]['rate']}"
                )
    if "top3" in baseline["aggregates"]["encodedetect-modern"]:
        if (result["aggregates"]["encodedetect-modern"]["top3"]
                < baseline["aggregates"]["encodedetect-modern"]["top3"]):
            problems.append("modern top-3 regressed")

    # 3. informational: answer drift on modern (accuracy-affecting
    #    changes are visible even when they are improvements)
    modern_now = result["per_file_answers"]["encodedetect-modern"]
    modern_then = baseline["per_file_answers"]["encodedetect-modern"]
    drift = [k for k in modern_then
             if modern_now.get(k) != modern_then[k]]
    if drift:
        print(f"note: modern answers changed on {len(drift)} files "
              f"(accuracy went "
              f"{baseline['aggregates']['encodedetect-modern']['top1']}"
              f" -> {result['aggregates']['encodedetect-modern']['top1']}); "
              f"first: {list(zip(drift, (modern_now[k] for k in drift)))[:6]}"
              )
    if problems:
        print("BASELINE CHECK FAILED:")
        for p in problems:
            print(f"  - {p}")
        sys.exit(1)
    print("baseline check: OK (compat answers identical, "
          "no accuracy regression)")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--save", metavar="FILE",
                    help="write the full result JSON to FILE")
    ap.add_argument("--check", metavar="FILE",
                    help="compare against the recorded baseline FILE")
    ap.add_argument("--tables", action="store_true",
                    help="print the markdown tables for docs/accuracy.md")
    ap.add_argument("--repeat", type=int, default=5)
    args = ap.parse_args()

    result = run_bakeoff(args.repeat)
    summary(result)
    if args.tables:
        tables(result)
    if args.save:
        with open(args.save, "w") as f:
            json.dump(result, f, indent=1, sort_keys=True)
        print(f"saved: {args.save}")
    if args.check:
        check(result, args.check)


if __name__ == "__main__":
    main()
