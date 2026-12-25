#!/usr/bin/env python3
"""Fetch licence-clean plain-text samples per language from Wikipedia.

Purpose: reproducible source data for the first-party model generator
(`tools/gen-lang-model.py`). Text is fetched from the Wikimedia
`action=query` + `prop=extracts` + `explaintext` + `exintro` API and
accumulated to `tools/corpus-src/<lang>.txt`; the per-article provenance
record (titles, page ids, fetch date, licence) is written to
`tools/corpus-src/SOURCES.json`.

The fetch is deliberately slow and batched: one request returns twenty
random pages' intro extracts, requests are spaced seconds apart, and
HTTP 429 back-offs are honoured with minutes-long waits — the Wikimedia
edge rate-limits datacenter sources aggressively. Re-running the script
appends to what previous runs already collected (both the text file
and the SOURCES.json records), so collection can resume after limits.

Wikipedia article text is licensed CC-BY-SA 4.0 (attribution per
article; the title list in SOURCES.json is the attribution record for
the derived tables and corpus samples). This script is development
tooling only: it is not part of the built libraries, adds no dependency
to any crate, and uses only the Python standard library plus the
system `curl` binary (the Wikimedia edge currently rejects
Python-urllib clients by fingerprint, so the HTTP fetch itself runs
through `curl`).

Requires: python3 (>= 3.9) and curl on PATH.

Usage:
    python3 tools/fetch-corpus.py            # fetch all editions
    python3 tools/fetch-corpus.py uk th      # fetch a subset
"""

from __future__ import annotations

import argparse
import json
import random
import sys
import time
import urllib.parse
import subprocess
from pathlib import Path

# The language models need text in these languages (roadmap Phase 4):
#   SBCS models: uk (KOI8-U), th (windows-874), cy (ISO-8859-14),
#                fr/de/it (mac-roman)
#   Unicode language models: hy kk az mn eu gl id (new) + cy (new)
EDITIONS = {
    "uk": "Ukrainian",
    "th": "Thai",
    "cy": "Welsh",
    "fr": "French",
    "de": "German",
    "it": "Italian",
    "hy": "Armenian",
    "kk": "Kazakh",
    "az": "Azerbaijani",
    "mn": "Mongolian",
    "eu": "Basque",
    "gl": "Galician",
    "id": "Indonesian",
}

TARGET_CHARS = 250_000  # stop once this much text is collected
BATCH = 20  # intro extracts per request
MAX_BATCHES = 16  # ... or this many requests per edition
MIN_EXTRACT = 150  # skip empty/stub intros
UA = (
    "EncodeDetect-corpus-fetch/0.4 "
    "(one-time model training source collection; tools/fetch-corpus.py)"
)


def fetch_batch(lang: str) -> list[dict] | None:
    """Twenty random articles' intro extracts (None on soft failure)."""
    base = f"https://{lang}.wikipedia.org/w/api.php"
    params = {
        "action": "query",
        "format": "json",
        "formatversion": "2",
        "generator": "random",
        "grnnamespace": "0",
        "grnlimit": str(BATCH),
        "prop": "extracts",
        "explaintext": "1",
        "exintro": "1",
        "exlimit": str(BATCH),
    }
    url = base + "?" + urllib.parse.urlencode(params)
    out = subprocess.run(
        ["curl", "-sS", "--max-time", "40", "-A", UA, "--", url],
        capture_output=True,
        timeout=50,
        check=False,
    )
    if out.returncode != 0:
        print(f"  curl exit {out.returncode} for {lang}", file=sys.stderr)
        return None
    body = out.stdout.decode("utf-8", "replace")
    if not body.lstrip().startswith("{"):
        # HTML error page (rate limit / edge block).
        return None
    try:
        data = json.loads(body)
    except json.JSONDecodeError:
        return None
    return data.get("query", {}).get("pages", []) or None


def fetch_language(lang: str, out_dir: Path) -> tuple[str, list[dict]]:
    """Accumulate intro extracts for one edition (appending)."""
    out_path = out_dir / f"{lang}.txt"
    text = ""
    titles: list[str] = []
    if out_path.exists():
        text = out_path.read_text(encoding="utf-8")
    sources_path = out_dir / "SOURCES.json"
    sources = {}
    if sources_path.exists():
        sources = json.loads(sources_path.read_text(encoding="utf-8"))
    titles = [r.get("title") for r in sources.get(lang, {}).get("articles", [])]

    new_records: list[dict] = []
    batches = 0
    while len(text) < TARGET_CHARS and batches < MAX_BATCHES:
        pages = fetch_batch(lang)
        if pages is None:
            print(f"{lang}: request failed, backing off", file=sys.stderr)
            time.sleep(90 + 30 * batches)
            batches += 1
            continue
        accepted = 0
        for page in pages:
            extract = page.get("extract") or ""
            if len(extract) < MIN_EXTRACT:
                continue
            if page.get("title") in titles:
                continue  # already collected
            text += "\n\n" + extract if text else extract
            titles.append(page.get("title"))
            new_records.append(
                {
                    "title": page.get("title"),
                    "pageid": page.get("pageid"),
                    "extract_chars": len(extract),
                }
            )
            accepted += 1
        batches += 1
        print(f"{lang}: batch {batches}/{MAX_BATCHES}: +{accepted} "
              f"intros, {len(text)} chars total")
        time.sleep(random.uniform(9.0, 13.0))

    out_path.write_text(text, encoding="utf-8")
    return text, new_records


def main() -> None:
    global TARGET_CHARS
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("langs", nargs="*", choices=sorted(EDITIONS),
                    help="editions to fetch (default: all)")
    ap.add_argument("--cooldown", type=int, default=0, metavar="SEC",
                    help="wait before starting (rate-limit cooldown)")
    ap.add_argument("--target", type=int, default=TARGET_CHARS, metavar="CHARS",
                    help="characters to collect per edition (default "
                         f"{TARGET_CHARS})")
    args = ap.parse_args()
    if args.cooldown:
        print(f"cooling down {args.cooldown}s ...")
        time.sleep(args.cooldown)
    TARGET_CHARS = args.target
    langs = args.langs or sorted(EDITIONS)

    out_dir = Path(__file__).resolve().parent / "corpus-src"
    out_dir.mkdir(parents=True, exist_ok=True)
    sources_path = out_dir / "SOURCES.json"
    sources = {}
    if sources_path.exists():
        sources = json.loads(sources_path.read_text(encoding="utf-8"))

    for lang in langs:
        text, records = fetch_language(lang, out_dir)
        fetched_at = time.strftime("%Y-%m-%d")
        prev = sources.get(lang, {})
        prev_records = prev.get("articles", [])
        known = {r.get("title") for r in prev_records}
        merged = prev_records + [r for r in records if r.get("title") not in known]
        sources[lang] = {
            "edition": f"{lang}.wikipedia.org",
            "language": EDITIONS[lang],
            "fetched": prev.get("fetched", fetched_at),
            "articles": merged,
        }
        sources_path.write_text(
            json.dumps(sources, ensure_ascii=False, indent=2, sort_keys=True)
            + "\n",
            encoding="utf-8",
        )
        print(f"{lang}: {len(text)} chars on disk")
    print("done")


if __name__ == "__main__":
    main()
