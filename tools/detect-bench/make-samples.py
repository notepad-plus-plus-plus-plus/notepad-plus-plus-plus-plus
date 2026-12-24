#!/usr/bin/env python3
"""Generate the Phase-5 bake-off sample classes (roadmap-strongest §9).

Expands the labelled corpus with the classes the bake-off manifest needs
beyond the existing per-language files:

* size buckets — safe truncations of every corpus file at 64 B / 512 B /
  4 KiB / 64 KiB, cut only at positions that keep the prefix decodable
  in the file's own encoding (code-point boundaries for UTF-8, unit
  boundaries for UTF-16/32, tracked ASCII-mode boundaries for the
  escape family, ASCII boundaries for the multi-byte family);
* wrappers — the same text wrapped in authored HTML / XML / markdown /
  plain-text markup (the markup carries no encoding declaration, so the
  only signal stays statistical);
* mixed-script — project-authored multilingual UTF-8 documents;
* mojibake — the two classic double-decoding artefacts, with byte-level
  ground truth and the documented "both readings correct" accept sets;
* adversarial — degenerate and truncated inputs with honest expected
  answers.

Everything is deterministic. Output: samples/<class>/<id>.bin plus
samples/SAMPLES.json (per-file metadata consumed by make-manifest.py)
and samples/PROVENANCE.md (per roadmap §10.1).

Run from anywhere:  python3 tools/detect-bench/make-samples.py
"""

import hashlib
import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
CORPUS = os.path.join(REPO, "crates", "encode-detect", "tests", "corpus")
OUT = os.path.join(HERE, "samples")

# --- encoding classification (from the corpus file-stem labels) ------

MULTI = {"shift_jis", "euc-jp", "gb18030", "big5", "euc-tw", "uhc", "johab"}
WIDE2 = {"utf-16", "utf-16le", "utf-16be"}
WIDE4 = {"utf-32", "utf-32le", "utf-32be"}
ESCAPE = {"iso-2022-jp", "iso-2022-kr", "iso-2022-cn", "hz-gb2312"}
# Multi-byte sets whose high bytes are strictly two-byte (no single-byte
# high range): the pairing walk is exact for these.
STRICT_PAIRS = {"big5", "euc-tw", "uhc", "johab"}

# Corpus label stems that need normalisation to the reportable name.
STEM_FIX = {
    "ibm862.logical": "ibm862",
    "ibm862.visual": "ibm862",
}


def classify(label):
    """family of the expected encoding, from the corpus label stem."""
    if label in ("utf-8", "ascii", "us-ascii") or label in WIDE2 or label in WIDE4:
        return "unicode"
    if label in MULTI:
        return "mbcs"
    if label in ESCAPE:
        return "escape"
    return "sbcs"


def corpus_files():
    """(relpath, abspath) for every labelled corpus file, sorted."""
    out = []
    for lang in sorted(os.listdir(CORPUS)):
        d = os.path.join(CORPUS, lang)
        if not os.path.isdir(d):
            continue
        for f in sorted(os.listdir(d)):
            out.append((f"{lang}/{f}", os.path.join(d, f)))
    return out


def stem_of(rel):
    """the encoding label from the file name (mirrors tests/accuracy.rs)."""
    name = rel.split("/")[-1]
    base = name
    for ext in (".txt", ".smi", ".be", ".le"):
        if base.endswith(ext):
            base = base[: -len(ext)]
            break
    return STEM_FIX.get(base, base)


def base_of(rel):
    base = rel.replace("/", "__")
    for ext in (".txt", ".smi", ".be", ".le"):
        if base.endswith(ext):
            base = base[: -len(ext)]
            break
    return base


# --- safe truncation -------------------------------------------------


def escape_boundaries(data, limit):
    """positions <= limit that are safe cut points for iso-2022 streams.

    Walks the stream with a small designator/SO-SI state machine: an
    escape sequence is ESC, zero or more intermediates (<0x40), one final
    (>=0x40); "ESC $ <final>" selects a two-byte graphic set, SO (0x0E)
    enters it, SI (0x0F) returns to ASCII. Cuts are allowed only
    between two printable ASCII bytes while inside the ASCII mode.
    """
    cuts = []
    i, mode2 = 0, False
    while i < len(data):
        b = data[i]
        if b == 0x1B:
            j = i + 1
            while j < len(data) and data[j] < 0x40:
                j += 1
            seq = data[i + 1 : min(j + 1, len(data))]
            mode2 = seq[:1] == b"$"
            i = j + 1
            continue
        if b == 0x0E:
            mode2 = True
            i += 1
            continue
        if b == 0x0F:
            mode2 = False
            i += 1
            continue
        if mode2:
            i += 2
            continue
        nxt = data[i + 1] if i + 1 < len(data) else None
        if (
            nxt is not None
            and 0x20 <= b <= 0x7E
            and 0x20 <= nxt <= 0x7E
            and i + 1 <= limit
        ):
            cuts.append(i + 1)
        i += 1
    return cuts


def safe_cut(data, target, kind, label):
    """largest cut <= target keeping data[:cut] well-formed.

    Returns (cut, skipped_reason or None).
    """
    n = min(target, len(data))
    if n == 0:
        return 0, "empty"
    if kind == "sbcs":
        return n, None  # every position is a character boundary
    if kind == "utf8":
        c = n
        # walking back over continuation bytes lands on the lead byte;
        # cutting there excludes the whole sequence.
        while c > 0 and c < len(data) and (data[c] & 0xC0) == 0x80:
            c -= 1
        return c, None
    if kind == "u16":
        return n & ~1, None
    if kind == "u32":
        return n & ~3, None
    if kind == "escape":
        cuts = escape_boundaries(data, n)
        best = cuts[-1] if cuts else 0
        if best < 64:
            return best, "no printable-ASCII boundary early enough"
        return best, None
    # kind == "mbcs": ASCII-ASCII boundaries are always safe; the exact
    # pairing walk additionally covers files with sparse ASCII, but is
    # only trusted for the strictly-two-byte charsets.
    best = 0
    for c in range(1, n + 1):
        if data[c - 1] < 0x80 and data[c] < 0x80:
            best = c
    if best < 64:
        if label in STRICT_PAIRS:
            pos, mark = 0, [0]
            while pos < len(data):
                pos += 1 if data[pos] < 0x81 else 2
                mark.append(pos)
            best = max(best, max(m for m in mark if m <= n))
        if best < 64:
            return best, "no safe boundary at usable size"
    return best, None


# --- emission ---------------------------------------------------------

meta = {}  # id -> metadata for SAMPLES.json


def emit(relpath, class_dir, file_name, data, expected, family, language,
         origin, accepts=None, note=None):
    os.makedirs(os.path.join(OUT, class_dir), exist_ok=True)
    path = os.path.join(class_dir, file_name)
    with open(os.path.join(OUT, path), "wb") as f:
        f.write(data)
    sid = file_name[: -len(".bin")]
    meta[sid] = {
        "path": f"samples/{class_dir}/{file_name}",
        "expected": expected,
        "family": family,
        "language": language,
        "origin": origin,
        "accepts": accepts or [],
        "note": note or "",
        "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }
    return sid


def generate_buckets():
    sizes = [(64, "b64"), (512, "b512"), (4096, "b4k"), (65536, "b64k")]
    for rel, path in corpus_files():
        data = open(path, "rb").read()
        stem = stem_of(rel)
        family = classify(stem)
        kind = (
            "utf8" if stem == "utf-8"
            else "u16" if stem in WIDE2
            else "u32" if stem in WIDE4
            else "escape" if stem in ESCAPE
            else "mbcs" if stem in MULTI
            else "sbcs"
        )
        lang = rel.split("/")[0]
        base = base_of(rel)
        for target, tag in sizes:
            if len(data) <= target:
                continue
            cut, skip = safe_cut(data, target, kind, stem)
            if skip or cut < 32:
                continue
            prefix = data[:cut]
            # A truncated prefix that turns out pure ASCII has "ASCII"
            # as an equally-correct byte reading, whatever the source
            # file's encoding was — record it in the accept set.
            accepts = ["ascii"] if all(b < 0x80 for b in prefix) else None
            emit(
                rel, "buckets", f"{base}-{tag}.bin", prefix,
                stem, family, lang,
                f"truncation:{rel}@{cut}",
                accepts=accepts,
                note=f"safe cut at byte {cut} of {len(data)}"
                + ("" if accepts is None else "; prefix is pure ASCII"),
            )


def generate_wrappers():
    sources = [
        "ru/koi8-r.txt", "de/windows-1252.txt", "el/iso-8859-7.txt",
        "tr/iso-8859-9.txt", "ja/euc-jp.txt", "zh/big5.txt",
    ]
    formats = {
        "html": (b"<!DOCTYPE html>\n<html>\n<head><title>Field notes"
                 b"</title></head>\n<body>\n<p>\n", b"\n</p>\n<hr>\n"
                 b"<p class=\"footer\">archived copy</p>\n</body>\n</html>\n"),
        "xml": (b"<?xml version=\"1.0\"?>\n<catalog>\n  <entry>\n    <text>\n",
                b"\n    </text>\n  </entry>\n</catalog>\n"),
        "md": (b"# Field notes\n\n* collected edition\n\n---\n\n",
               b"\n\n---\n\n*fin*\n"),
        "plain": (b"Field notes\n============\n\n",
                  b"\n\n-- \nend of archived copy\n"),
    }
    for rel in sources:
        path = os.path.join(CORPUS, rel)
        content = open(path, "rb").read()[:1536]
        stem = stem_of(rel)
        family = classify(stem)
        lang = rel.split("/")[0]
        base = base_of(rel)
        for fmt, (pre, suf) in formats.items():
            emit(
                rel, "wrappers", f"{base}-{fmt}.bin", pre + content + suf,
                stem, family, lang,
                f"wrapped:{rel}:{fmt}",
                note="authored ASCII markup around corpus text; no "
                     "encoding declaration anywhere in the markup",
            )


MIXED_TEXTS = [
    (
        "mixed-en-ru-zh",
        "Quarterly report extract. Russian section: Рыбаки покинули "
        "гавань до рассвета, лодки везли сети и бочки с водой. Chinese "
        "section: 渔民们在天亮前离开了港口，船上装着渔网和淡水。The mixed "
        "extracts continue with more ordinary prose lines so the file "
        "reaches a realistic size for the models to work with. Russian "
        "follow-up: к полудню ветер переменился и волны выросли. Chinese "
        "follow-up: 中午时分风向变了，浪也大了起来。English closing: the "
        "archive keeps all three scripts in one UTF-8 document.\n",
        "en",
    ),
    (
        "mixed-fr-ar-ja",
        "Résumé des travaux. Partie arabe: غادر الصيادون الميناء قبل "
        "شروق الشمس وحملت قواربهم الشباك والحبال. 日本語の節：漁師たちは"
        "夜明け前に港を出て、船には網とロープと水の樽を積んだ。Résumé "
        "final: les trois écritures cohabitent dans un même document "
        "UTF-8, avec suffisamment de texte pour les modèles "
        "statistiques. المقطع العربي الثاني: وفي الظهر تغيرت الريح "
        "فعادوا إلى الشاطئ. 日本語の続き：昼になると風向きが変わり、"
        "岸に戻って網を繕った。\n",
        "fr",
    ),
    (
        "mixed-ru-el-ko",
        "Кириллическое начало: рыбаки чинили сети на пирсе. Ελληνικό "
        "τμήμα: οι ψαράδες έφτασαν στο λιμάνι πριν ανατείλει ο ήλιος. "
        "한국어 부분: 어부들은 해 뜨기 전에 항구를 떠났습니다. Кириллица "
        "продолжается: их лодки вязали сети и канаты. Ελληνικά συνέχεια: τα "
        "σκάφη τους μετέφεραν δίχτυα και βαρέλια νερού. 한국어 계속: 배에는 "
        "그물과 밧줄, 물통이 실려 있었습니다. Все три письменности в одном "
        "файле UTF-8, με αρκετό κείμενο, 충분한 분량의 텍스트입니다.\n",
        "ru",
    ),
]


def generate_mixed():
    for sid, text, lang in MIXED_TEXTS:
        data = text.encode("utf-8") * 3  # to a healthy detector size
        emit(sid, "authored", f"{sid}.bin", data, "utf-8", "unicode", lang,
             "authored:mixed-script",
             note="project-authored multilingual document, pure UTF-8")


def generate_mojibake():
    # 1) UTF-8 text whose bytes are equally valid windows-1252 (the
    #    "cafÃ©" artefact). Byte-level ground truth is windows-1252; the
    #    polyglot reading (valid UTF-8) is documented as acceptable.
    base = "Café déjà vu, garçon naïf — croûton, à côté du bergère.\n"
    data = base.encode("utf-8") * 8
    emit("mojibake-utf8-as-1252", "authored",
         "mojibake-utf8-as-1252.bin", data, "windows-1252", "sbcs", "fr",
         "authored:mojibake",
         accepts=["utf-8"],
         note="UTF-8 bytes that are simultaneously valid (and plausible) "
              "windows-1252 — both readings are defensible")
    # 2) The reverse artefact: UTF-8 decoded as windows-1251 then
    #    re-encoded as UTF-8. The file is honest UTF-8 spelling mojibake
    #    characters; a statistical windows-1251 answer is also a legal
    #    byte reading of the same stream.
    base = "Привет мир, рыбаки и сети.\n"
    moji = base.encode("utf-8").decode("windows-1251")
    data = moji.encode("utf-8") * 8
    emit("mojibake-utf8-as-1251", "authored",
         "mojibake-utf8-as-1251.bin", data, "utf-8", "unicode", "ru",
         "authored:mojibake",
         accepts=["windows-1251"],
         note="double-decoded Cyrillic re-encoded as UTF-8; the byte "
              "stream is polyglot-legal in both encodings")


def generate_adversarial():
    cases = []
    prose = (
        b"The quick brown fox jumps over the lazy dog. Pack my box with "
        b"five dozen liquor jugs. How vexingly quick daft zebras jump! "
    )
    cases.append(("adv-ascii-only", prose * 2, "ascii", "unicode", "en",
                  ["utf-8"], "pure ASCII; UTF-8 is the equally correct "
                  "superset reading (chardetng's documented posture)"))
    cases.append(("adv-single-high", b"A short note about \xe9 one letter.",
                  "iso-8859-1", "sbcs", "en",
                  ["windows-1252", "unknown"],
                  "one accented byte: insufficient evidence, an honest "
                  "'unknown' is as correct as either Latin-1 answer"))
    cases.append(("adv-nul-512", bytes(512), "unknown", "unicode", None,
                  ["ascii", "utf-8", "utf-16", "utf-32"],
                  "degenerate all-NUL stream: decodes as NUL characters "
                  "under every ASCII-superset encoding; 'unknown' is the "
                  "honest verdict"))
    cases.append(("adv-utf8-bom-only", b"\xef\xbb\xbf", "utf-8",
                  "unicode", None, [],
                  "a bare UTF-8 BOM: the three bytes are decisive "
                  "evidence"))
    cases.append(("adv-utf16le-bom-a", b"\xff\xfe\x41\x00", "utf-16",
                  "unicode", "en", ["unknown"],
                  "UTF-16LE BOM plus one letter"))
    cases.append(("adv-truncated-utf8", b"Caf\xc3 galore", "iso-8859-1",
                  "sbcs", "en", ["windows-1252", "windows-1250", "unknown"],
                  "UTF-8 sequence cut at EOF: the stream as-is is not "
                  "valid UTF-8; the Latin readings are the byte truth"))
    cases.append(("adv-mac-roman-c1",
                  "Précédemment, café naïve; façade élégante "
                  "garçon aîné coût.\n".encode("mac-roman") * 4,
                  "mac-roman", "sbcs", "fr", [],
                  "accents land in the C1 area: the reading that makes "
                  "sense of them is mac-roman"))
    cases.append(("adv-empty", b"", "unknown", "unicode", None, [],
                  "empty input: no evidence, 'unknown' is the only "
                  "honest answer"))
    for sid, data, expected, family, lang, accepts, note in cases:
        emit(sid, "authored", f"{sid}.bin", data, expected, family, lang,
             "authored:adversarial", accepts=accepts, note=note)


def main():
    if os.path.isdir(OUT):
        import shutil
        shutil.rmtree(OUT)
    os.makedirs(OUT)
    generate_buckets()
    generate_wrappers()
    generate_mixed()
    generate_mojibake()
    generate_adversarial()

    with open(os.path.join(OUT, "SAMPLES.json"), "w") as f:
        json.dump(meta, f, indent=1, sort_keys=True)

    with open(os.path.join(OUT, "PROVENANCE.md"), "w") as f:
        f.write("# Bake-off sample provenance (Phase 5)\n\n")
        f.write(
            "Generated by `tools/detect-bench/make-samples.py` "
            "(deterministic; re-runs reproduce identical bytes).\n\n"
        )
        f.write("| class | files | origin & licence |\n| --- | --- | --- |\n")
        n = sum(1 for m in meta.values() if m["origin"].startswith("trunc"))
        f.write(f"| buckets | {n} | derived by safe truncation from "
                "`crates/encode-detect/tests/corpus/**` (Wikipedia text, "
                "CC-BY-SA 4.0, per tests/CORPUS-PROVENANCE.md) |\n")
        n = sum(1 for m in meta.values() if m["origin"].startswith("wrapped"))
        f.write(f"| wrappers | {n} | derived: corpus text (CC-BY-SA 4.0) "
                "wrapped in project-authored ASCII markup (MIT OR "
                "Apache-2.0) |\n")
        n = sum(1 for m in meta.values() if m["origin"].startswith("authored"))
        f.write(f"| authored | {n} | project-authored (MIT OR "
                "Apache-2.0): mixed-script documents, mojibake "
                "artefacts, adversarial cases |\n")
        f.write("\nEvery generated file's SHA-256 is recorded in "
                "SAMPLES.json and frozen in the versioned manifest.\n")
    print(f"samples: {len(meta)} files in {OUT}")


if __name__ == "__main__":
    main()
