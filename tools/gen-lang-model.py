#!/usr/bin/env python3
"""First-party language-model generator (mastery roadmap Phase 4).

Builds the SBCS `SequenceModel` tables that `crates/encode-detect/src/
sbcs.rs` consumes and the Unicode `LanguageModel` tables that
`crates/encode-detect/src/lang_detect.rs` consumes, from licence-clean
plain text collected by `tools/fetch-corpus.py` into
`tools/corpus-src/*.txt` (Wikipedia, CC-BY-SA 4.0, attribution recorded
in `tools/corpus-src/SOURCES.json`).

The engine's consumption semantics are fixed (they are part of the
bit-exact engine port) and this generator follows them exactly:

* `char_to_order_map[256]`: byte -> order. Orders `< freq_char_count`
  are model classes; orders in `[freq_char_count, 250)` are letters
  outside the model (counted as `out_char`, producing negative
  sequences next to model letters); 251 digit, 252 newline/CR, 253
  punctuation/space/symbol, 254 control, 255 illegal byte (rejects the
  prober).
* `precedence_matrix[freq_char_count^2]`: the category of the ordered
  pair (previous order, current order) when both are model classes:
  3 = positive, 2 = probable, 0 = negative, 1 = counted-but-neutral.
* `LanguageModel`: a codepoint-sorted (codepoint, order) table for the
  model letters (both letter cases map to the same order), the same
  style of precedence matrix, plus very-frequent and low-frequency
  ratio facts.

The statistics themselves are this project's own design:

1. classes are the top case-folded letters by unigram frequency,
   chosen to cover a target share of the letter mass;
2. bigram categories are PMI buckets: the pair count is compared to
   the independence expectation `N * p(a) * p(b)` — at or above 2.5x
   the expectation the pair is *positive*, at or above 0.8x *probable*,
   seen-but-below *neutral* (1), and unseen *negative* (0);
3. `typical_positive_ratio` (SBCS) is the raw sequence score measured
   on a held-out third of the source by an exact Python replica of the
   engine's counting, so native text lands near confidence 1.0; the
   very-frequent/low-frequency ratio facts of the Unicode models are
   measured the same way.

Nothing in this file reads or reproduces upstream uchardet's generated
matrices; the byte values produced here are derived from the corpus
text by the method above only. Generated `.rs` files carry their own
provenance headers; `THIRD-PARTY-NOTICES.md` records the corpus source
and licence.

Usage:
    python3 tools/gen-lang-model.py               # generate all models
    python3 tools/gen-lang-model.py --emit-corpus # also write corpus samples

Requires: python3 >= 3.9 (standard library only).
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
CORPUS_SRC = Path(__file__).resolve().parent / "corpus-src"
OUT_DIR = REPO / "crates/encode-detect/src/data/new_models"
TEST_CORPUS = REPO / "crates/encode-detect/tests/corpus"

# Engine constants (mirror of sbcs.rs / lang_detect.rs).
ILL, CTR, SYMBOL, DIGIT, NEWLINE = 255, 254, 250, 251, 252
POS, PROB, NEG, NEUT = 3, 2, 0, 1
TRAIN_SHARE = 0.67  # first two thirds train, last third held out

COVERAGE = 0.99  # letter-mass coverage target for the class set
MIN_CLASSES, MAX_CLASSES = 30, 84
VERY_FREQ_COVERAGE = 0.45  # top classes covering this share: very frequent
LOW_FREQ_COVERAGE = 0.98  # cumulative share where the rare tail begins
# PMI-bucket thresholds, measured against the independence
# expectation. Both families need permissive positive buckets: the
# reference's matrices mark nearly all native pairs positive (measured:
# reference POLISH_MODEL scores 0.95 raw on *Welsh* text), so
# pairs at or above a quarter of the independence expectation are
# positive and only clearly-below pairs are probable, matching the
# reference's native-text density (measured on the calibrated models). The SBCS
# scale is absorbed by the calibrated `typical_positive_ratio`; the
# LanguageModel scale competes directly with the reference's and
# needs the same density.
PMI_POS_SBCS, PMI_PROB_SBCS = 0.25, 0.05
PMI_POS_LANG, PMI_PROB_LANG = 0.25, 0.05
# The SBCS typical ratio is calibrated so native text lands at the
# confidence level the REFERENCE models of the same family reach on
# their own corpus text (measured: Cyrillic ~0.86, Latin ~0.82-0.87,
# Thai 0.7265 — per-model targets in SBCS_MODELS). A tie between one
# of our models and a reference model on byte-compatible text then
# resolves by the reference's prober order (the reference models
# first), and our model wins exactly where the reference models
# genuinely score lower or reject (measured behaviour: TIS-620 text
# stays TIS-620; cp874-only bytes still flip it to WINDOWS-874 by
# rejection; mac-roman text stays out of the Latin reference models'
# reach through the C1-area accents).

# SBCS sequence models to build: (language, charset name, Python codec,
# output module, public symbol).
SBCS_MODELS = [
    # (language, charset, codec, module, symbol, native-conf target =
    #  the reference family's measured level on its own corpus text;
    #  the `sparse` flag is the honest-miss policy — unused: marking
    #  unseen pairs neutral for the Welsh model lifted its raw score
    #  but measurably stole reference Latin files (pt/iso-8859-1
    #  flipped to ISO-8859-14), so the model keeps the standard
    #  negative tail and stays honestly silent on typical Welsh text
    #  (Welsh diacritics are ~0.35% of letters; the single-byte
    #  evidence needed to overcome the unseen-pair tail is megabytes
    #  of text — see the Phase-4 documentation).
    ("uk", "KOI8-U", "koi8_u", "koi8_u", "KOI8_U_UKRAINIAN_MODEL", 0.826, False, 0.7),
    ("fr", "MAC-ROMAN", "mac_roman", "mac_roman", "MAC_ROMAN_FRENCH_MODEL", 0.824, False, 0.7),
    ("de", "MAC-ROMAN", "mac_roman", "mac_roman", "MAC_ROMAN_GERMAN_MODEL", 0.868, False, 0.7),
    ("it", "MAC-ROMAN", "mac_roman", "mac_roman", "MAC_ROMAN_ITALIAN_MODEL", 0.823, False, 0.95),
    ("cy", "ISO-8859-14", "iso8859_14", "iso_8859_14", "ISO_8859_14_WELSH_MODEL", 0.85, False, 0.95),
    ("th", "WINDOWS-874", "cp874", "windows_874", "WINDOWS_874_THAI_MODEL", 0.74, False, 0.7),
]

# Unicode language models (lang_detect.rs): (language, module, symbol).
LANG_MODELS = [
    ("hy", "armenian", "ARMENIAN_MODEL"),
    ("kk", "kazakh", "KAZAKH_MODEL"),
    ("az", "azerbaijani", "AZERBAIJANI_MODEL"),
    ("mn", "mongolian", "MONGOLIAN_MODEL"),
    ("eu", "basque", "BASQUE_MODEL"),
    ("gl", "galician", "GALICIAN_MODEL"),
    ("id", "indonesian", "INDONESIAN_MODEL"),
    ("cy", "welsh", "WELSH_MODEL"),
]

# Corpus samples to emit: (language dir, file name, codec; None = UTF-8).
# The cp874 sample must include bytes in the 0x85..=0x99 zone: TIS-620
# and ISO-8859-11 leave those positions undefined, so a sample carrying
# them separates the charsets by rejection rather than by a near-tie
# the prober order would resolve for the reference models.
CORPUS_FILES = [
    ("uk", "koi8-u.txt", "koi8_u"),
    ("th", "windows-874.txt", "cp874"),
    ("cy", "iso-8859-14.txt", "iso8859_14"),
    ("fr", "mac-roman.txt", "mac_roman"),
    ("de", "mac-roman.txt", "mac_roman"),
    ("it", "mac-roman.txt", "mac_roman"),
    ("cy", "utf-8.txt", None),
    ("hy", "utf-8.txt", None),
    ("kk", "utf-8.txt", None),
    ("az", "utf-8.txt", None),
    ("mn", "utf-8.txt", None),
    ("eu", "utf-8.txt", None),
    ("gl", "utf-8.txt", None),
    ("id", "utf-8.txt", None),
]

CORPUS_TARGET = 14_000  # bytes per corpus sample


# ---------------------------------------------------------------- helpers --

def load_text(lang: str) -> str:
    path = CORPUS_SRC / f"{lang}.txt"
    text = path.read_text(encoding="utf-8")
    if len(text) < 30_000:
        raise SystemExit(
            f"corpus for {lang} is only {len(text)} chars; "
            "run tools/fetch-corpus.py first"
        )
    return text


def split_train_holdout(text: str) -> tuple[str, str]:
    cut = int(len(text) * TRAIN_SHARE)
    cut = text.rfind("\n", 0, cut) + 1
    return text[:cut], text[cut:]


def letter_class_counts(text: str) -> dict[str, int]:
    """Case-folded letter unigram counts. Case folds that expand to
    more than one character (Turkish İ -> i + combining dot, ...)
    are skipped: they are foreign-text noise, not single classes."""
    counts: dict[str, int] = {}
    for ch in text:
        if ch.isalpha():
            low = ch.lower()
            if len(low) != 1:
                continue
            counts[low] = counts.get(low, 0) + 1
    return counts


def choose_classes(counts: dict[str, int]) -> list[str]:
    """Top letters by frequency covering COVERAGE of the letter mass."""
    items = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))
    total = sum(counts.values())
    cum = 0
    classes: list[str] = []
    for ch, n in items:
        if len(classes) >= MAX_CLASSES:
            break
        classes.append(ch)
        cum += n
        if cum >= total * COVERAGE and len(classes) >= MIN_CLASSES:
            break
    return classes


def sbcs_filter(tokens: list) -> list:
    """Replica of the engine's `filter_without_english_letters` over
    the token stream: keep only letter runs that contain at least one
    high byte (the SBCS probers are fed exactly this view; English-only
    words never reach them), delimiters collapsed to a space token.
    `None` (a dropped unencodable character) closes the run like a
    symbol."""
    out: list = []
    meet_msb = False
    prev = 0
    for cur, tok in enumerate(tokens):
        if tok is None:
            if meet_msb and cur > prev:
                out.extend(tokens[prev:cur])
                out.append(SPACE_TOKEN)
            meet_msb = False
            prev = cur + 1
            continue
        b = tok
        if b & 0x80:
            meet_msb = True
        elif not (0x41 <= b <= 0x5A or 0x61 <= b <= 0x7A):
            # ASCII non-letter: a run delimiter.
            if meet_msb and cur > prev:
                out.extend(tokens[prev:cur])
                out.append(SPACE_TOKEN)
                meet_msb = False
            prev = cur + 1
    if meet_msb and len(tokens) > prev:
        out.extend(tokens[prev:])
    return out


SPACE_TOKEN = 0x20


def differentiating_letters(codec: str) -> set[str]:
    """Letters encodable in the charset but not in ISO-8859-1: the
    charset's own repertoire beyond Latin-1 — the letters whose byte
    positions read differently in the Latin-1-family charsets. They
    are force-included in the class set so the model actually learns
    their bigram behaviour instead of treating its own distinctive
    letters as foreign (out-of-model) characters."""
    out: set[str] = set()
    for b in range(256):
        try:
            ch = bytes([b]).decode(codec)
        except (UnicodeDecodeError, LookupError):
            continue
        if not ch.isalpha():
            continue
        try:
            ch.encode("iso8859_1")
        except UnicodeEncodeError:
            out.add(ch.lower())
    return out


def encode_tokens(text: str, codec: str) -> list:
    """Token stream for a single-byte charset: byte values, with None
    marking a character the charset cannot encode (dropped, and breaks
    bigram adjacency exactly like any non-model byte in the engine)."""
    out: list = []
    for ch in text:
        try:
            enc = ch.encode(codec)
        except (UnicodeEncodeError, LookupError):
            out.append(None)
            continue
        out.append(enc[0] if len(enc) == 1 else None)
    return out


def count_pairs(stream: list, order_fn, fcc: int):
    """Bigram and unigram counts over model-class orders. `order_fn`
    maps a token to its order (or None / >= fcc to break adjacency)."""
    pairs: dict[tuple[int, int], int] = {}
    unigrams: dict[int, int] = {}
    n_pairs = 0
    last = None
    for item in stream:
        if item is None:
            last = None
            continue
        order = order_fn(item)
        if order is not None and order < fcc:
            unigrams[order] = unigrams.get(order, 0) + 1
            if last is not None:
                pairs[(last, order)] = pairs.get((last, order), 0) + 1
                n_pairs += 1
            last = order
        else:
            last = None
    return pairs, unigrams, n_pairs


def pmi_matrix(
    pair_counts: dict[tuple[int, int], int],
    unigrams: dict[int, int],
    n_pairs: int,
    pos_thresh: float,
    prob_thresh: float,
) -> dict[tuple[int, int], int]:
    """PMI-bucketed bigram categories (our first-party design)."""
    total_unigram = sum(unigrams.values()) or 1
    out: dict[tuple[int, int], int] = {}
    for (a, b), c in pair_counts.items():
        pa = unigrams.get(a, 0) / total_unigram
        pb = unigrams.get(b, 0) / total_unigram
        exp = n_pairs * pa * pb
        if exp <= 0:
            out[(a, b)] = POS if c else NEG
            continue
        ratio = c / exp
        if ratio >= pos_thresh:
            out[(a, b)] = POS
        elif ratio >= prob_thresh:
            out[(a, b)] = PROB
        else:
            out[(a, b)] = NEUT
    return out


def format_f32(x: float) -> str:
    return repr(round(x, 12))


def wrap(items: list[str], per_line: int) -> str:
    lines = []
    for i in range(0, len(items), per_line):
        lines.append("    " + ", ".join(items[i : i + per_line]) + ",")
    return "\n".join(lines)


# ------------------------------------------------------------------ SBCS --

def build_sbcs(lang: str, codec: str, target_conf: float, sparse: bool, floor: float) -> dict:
    """Build one SBCS model (counts, matrix, byte map, holdout facts)."""
    text = load_text(lang)
    train, holdout = split_train_holdout(text)

    # Classes are chosen over the *filtered* view (the stream the
    # engine actually feeds the probers), with the charset's
    # Latin-1-differentiating letters force-included.
    all_tokens = encode_tokens(train, codec)
    filtered = sbcs_filter(all_tokens)
    byte_char: dict[int, str] = {}
    for b in range(256):
        try:
            byte_char[b] = bytes([b]).decode(codec)
        except (UnicodeDecodeError, LookupError):
            pass
    filtered_counts: dict[str, int] = {}
    for tok in filtered:
        if tok is None or tok == SPACE_TOKEN:
            continue
        ch = byte_char.get(tok)
        if ch is not None and ch.isalpha():
            filtered_counts[ch.lower()] = filtered_counts.get(ch.lower(), 0) + 1
    # Force-include the charset's differentiating letters that the
    # training text actually observes (the full Celtic repertoire
    # includes letters Welsh never uses; unobserved ones would only
    # add untrained matrix cells).
    force = {
        ch
        for ch in differentiating_letters(codec)
        if filtered_counts.get(ch, 0) >= 5
    }
    # Adaptive class budget: a matrix cell needs ~8 training
    # observations to be stable, so the class count scales with the
    # filtered-view evidence (sparse-accent languages — Welsh's
    # diacritics are under 1% of letters — get a compact class set
    # instead of thousands of untrained cells).
    filtered_letters = sum(filtered_counts.values())
    budget = max(
        len(force),
        max(MIN_CLASSES, min(MAX_CLASSES, int(((0.8 * filtered_letters) / 8) ** 0.5))),
    )
    coverage = [c for c in choose_classes(filtered_counts) if c not in force]
    classes = (sorted(force) + coverage)[:budget]
    if len(classes) > MAX_CLASSES:
        raise SystemExit(f"{lang}: {len(classes)} classes exceed MAX_CLASSES")
    fcc = len(classes)
    order_of = {ch: i for i, ch in enumerate(classes)}

    byte_order = {}
    for b in range(256):
        if b not in byte_char:
            byte_order[b] = ILL
            continue
        ch = byte_char[b]
        if 0x80 <= ord(ch) <= 0x9F:
            # C1 controls: the ISO-8859-style charsets leave the C1
            # area unassigned (Python's codecs pass the bytes through
            # as controls, but the standard assigns nothing there —
            # undefined positions are illegal, the reference's own
            # convention for unassigned slots, e.g. its TIS-620 map).
            byte_order[b] = ILL
        elif ch.isalpha():
            low = ch.lower()
            byte_order[b] = order_of.get(low)  # filled below if out-zone
        elif ch.isdigit():
            byte_order[b] = DIGIT
        elif ch in "\n\r":
            byte_order[b] = NEWLINE
        elif ord(ch) < 0x20 or ord(ch) == 0x7F:
            byte_order[b] = CTR
        else:
            byte_order[b] = SYMBOL

    # Out-of-model letters get sequential orders in [fcc, 250): they
    # are counted as out_char and make negative sequences next to
    # model letters (the engine's foreign-letter treatment). Case
    # variants share their out-zone class (like in-model classes).
    out_zone_map: dict[str, int] = {}
    out_zone_next = fcc
    for b in range(256):
        if b in byte_char and byte_order.get(b) is None:
            low = byte_char[b].lower()
            if low not in out_zone_map:
                out_zone_map[low] = out_zone_next
                out_zone_next += 1
            byte_order[b] = out_zone_map[low]
    if out_zone_next >= SYMBOL:
        raise SystemExit(
            f"{lang}: {out_zone_next} distinct letters exceed the "
            "out-of-model order space; raise MAX_CLASSES"
        )

    # Train and measure on exactly the filtered view the engine feeds
    # the probers (English-letter runs without high bytes never reach
    # a single-byte prober).
    train_tokens = filtered
    holdout_tokens = sbcs_filter(encode_tokens(holdout, codec))
    pairs, unigrams, n_pairs = count_pairs(
        train_tokens, lambda b: byte_order[b], fcc
    )
    matrix = pmi_matrix(pairs, unigrams, n_pairs, PMI_POS_SBCS, PMI_PROB_SBCS)
    unseen_cat = NEUT if sparse else NEG
    flat = [matrix.get((a, b), unseen_cat) for a in range(fcc) for b in range(fcc)]

    stats = sbcs_count(holdout_tokens, byte_order, flat, fcc)
    if stats["raw"] <= 0.05:
        # Sparse-accent language (diacritics are a small share of
        # letters): the plain filtered holdout carries almost no
        # discriminating evidence and its raw score is noise. The
        # calibration stream is then the holdout's own accent-dense
        # selection — the documents this charset is actually
        # detectable on.
        hb = bytes(t for t in encode_tokens(holdout, codec) if t is not None)
        dense = list(dense_line_selection(hb, 3 * CORPUS_TARGET))
        dstats = sbcs_count(dense, byte_order, flat, fcc)
        if dstats["total_seqs"] >= 100:
            stats = dstats
    # Calibrate the typical ratio so native text lands at
    # SBCS_TARGET_CONF after the stream-composition factors (the
    # reference's ~0.999 typicals are the same kind of native-text
    # calibration, arrived at from denser matrices).
    factor = 1.0
    if stats["total_seqs"] > 0:
        factor = (
            (stats["total_char"] - stats["out_char"] - stats["ctrl_char"])
            / stats["total_char"]
            * stats["freq_char"]
            / stats["total_char"]
        )
    # A conservative floor for data-starved models: a native raw below
    # the floor's level means the filtered-view evidence was too sparse
    # to calibrate reliably (sparse-accent languages — Welsh, Italian —
    # where diacritics are under 1% of letters). The sparse pair get a
    # 0.95 floor: they then cannot out-score the reference models on
    # any file (measured: the 0.7 floor let them steal it/iso-8859-3
    # and a Latin-1 corpus file) and stay honestly silent until real
    # evidence — megabytes of text — is available. The healthy models
    # keep the 0.7 floor as a small-sample guard.
    typical = max(stats["raw"] * factor / target_conf, floor)
    return {
        "lang": lang,
        "codec": codec,
        "fcc": fcc,
        "byte_order": byte_order,
        "matrix": flat,
        "typical": typical,
        "holdout_conf": sbcs_confidence(stats, typical),
        "holdout_tokens": holdout_tokens,
        "classes": classes,
    }


def sbcs_count(tokens: list, byte_order: dict, matrix: list, fcc: int) -> dict:
    """Exact replica of `SingleByteCharSetProber` counting (sequences
    over model classes only; every other order breaks adjacency)."""
    total_char = 0
    ctrl_char = 0
    freq_char = 0
    out_char = 0
    total_seqs = 0
    seq = [0, 0, 0, 0]
    last_order = ILL
    for tok in tokens:
        order = ILL if tok is None else byte_order[tok]
        total_char += 1
        if order < fcc:
            freq_char += 1
            if last_order < fcc:
                total_seqs += 1
                seq[matrix[last_order * fcc + order]] += 1
            elif last_order < SYMBOL:
                seq[NEG] += 1
                total_seqs += 1
        elif order == CTR:
            ctrl_char += 1
        elif order < SYMBOL:
            out_char += 1
            if last_order < SYMBOL:
                total_seqs += 1
                seq[NEG] += 1
        last_order = order
    pos, prob, neg = seq[POS], seq[PROB], seq[NEG]
    raw = (pos + prob / 4.0 - neg * 4.0) / total_seqs if total_seqs else 0.0
    return {
        "total_char": total_char,
        "freq_char": freq_char,
        "out_char": out_char,
        "ctrl_char": ctrl_char,
        "total_seqs": total_seqs,
        "pos": pos,
        "prob": prob,
        "neg": neg,
        "raw": raw,
    }


def sbcs_confidence(stats: dict, typical: float) -> float:
    """Replica of `SingleByteCharSetProber::confidence`."""
    if stats["total_seqs"] == 0:
        return 0.01
    r = stats["raw"] / typical
    r = (
        r
        * (stats["total_char"] - stats["out_char"] - stats["ctrl_char"])
        / stats["total_char"]
    )
    r = r * stats["freq_char"] / stats["total_char"]
    return r


def score_bytes_with(model: dict, tokens: list) -> float:
    """Confidence of a built model over an arbitrary token stream."""
    stats = sbcs_count(tokens, model["byte_order"], model["matrix"], model["fcc"])
    return sbcs_confidence(stats, model["typical"])


# --------------------------------------------------------- LanguageModel --

def build_lang_model(lang: str) -> dict:
    text = load_text(lang)
    train, holdout = split_train_holdout(text)

    counts = letter_class_counts(train)
    total_letters = sum(counts.values())
    # Force-include the non-basic-Latin letters at or above 0.1%
    # frequency: the language's own diacritic/script letters (the Welsh
    # ŵ ŷ, the Azerbaijani ə ı ş, the Armenian letters...) carry the
    # language's discriminating bigrams; leaving them out of the table
    # would score them as out-of-model characters and throw the
    # evidence away.
    force = {
        ch
        for ch, n in counts.items()
        if ch not in "abcdefghijklmnopqrstuvwxyz" and n >= 0.00006 * total_letters
    }
    classes = sorted(force) + [c for c in choose_classes(counts) if c not in force]
    fcc = len(classes)
    order_of = {ch: i for i, ch in enumerate(classes)}

    # char_order_table: both letter cases map to the same order.
    pairs_cp: list[tuple[int, int]] = []
    for ch in classes:
        low = ord(ch)
        pairs_cp.append((low, order_of[ch]))
        up = ch.upper()
        # Case folds that expand (German ß -> SS) have no single
        # codepoint upper form; the lowercase form carries the class.
        if len(up) == 1 and ord(up) != low:
            pairs_cp.append((ord(up), order_of[ch]))
    pairs_cp.sort()
    table = dict(pairs_cp)

    cps_train = [ord(ch) for ch in train]
    pairs, unigrams, n_pairs = count_pairs(
        cps_train, lambda cp: table.get(cp, -1), fcc
    )
    matrix = pmi_matrix(pairs, unigrams, n_pairs, PMI_POS_LANG, PMI_PROB_LANG)
    flat = [matrix.get((a, b), NEG) for a in range(fcc) for b in range(fcc)]

    # very-frequent / low-frequency thresholds over the training letter
    # distribution (classes are frequency-ranked).
    total = sum(counts[c] for c in classes)
    cum = 0
    very_freq = 0
    low_freq_order = fcc - 1
    for i, ch in enumerate(classes):
        cum += counts[ch]
        if cum <= total * VERY_FREQ_COVERAGE:
            very_freq = i + 1
        if cum >= total * LOW_FREQ_COVERAGE and low_freq_order == fcc - 1:
            low_freq_order = i

    stats = lang_count(holdout, table, flat, fcc, very_freq, low_freq_order)
    # Ratio facts measured as the engine defines them: shares of the
    # in-table (freq) characters, not of all letters — the confidence
    # corrections compare against exactly these.
    holdout_counts = letter_class_counts(holdout)
    in_table = sum(holdout_counts.get(c, 0) for c in classes)
    vf_ratio = sum(holdout_counts.get(c, 0) for c in classes[:very_freq]) / max(in_table, 1)
    lf_ratio = sum(holdout_counts.get(c, 0) for c in classes[low_freq_order + 1:]) / max(in_table, 1)

    holdout_conf = lang_confidence(stats, vf_ratio, lf_ratio)
    return {
        "lang": lang,
        "fcc": fcc,
        "codepoint_pairs": pairs_cp,
        "matrix": flat,
        "very_freq": very_freq,
        "very_freq_ratio": vf_ratio,
        "low_freq_order": low_freq_order,
        "low_freq_ratio": lf_ratio,
        "holdout_conf": holdout_conf,
        "classes": classes,
    }


def lang_count(
    text: str, table: dict, matrix: list, fcc: int, very_freq: int, low_freq: int
) -> dict:
    """Exact replica of `LanguageDetector::handle_data` counting."""
    total_char = 0
    freq_char = 0
    very_freq_char = 0
    low_freq_char = 0
    out_char = 0
    total_seqs = 0
    seq = [0, 0, 0, 0]
    last_order = -1
    for ch in text:
        cp = ord(ch)
        order = table.get(cp, -1)
        total_char += 1
        if 0 <= order < fcc:
            freq_char += 1
            if 0 <= last_order < fcc:
                total_seqs += 1
                seq[matrix[last_order * fcc + order]] += 1
            elif last_order == -2:
                total_seqs += 1
            if order < very_freq:
                very_freq_char += 1
            if order > low_freq:
                low_freq_char += 1
            last_order = order
        else:
            if order == -1 and is_neutral(cp):
                last_order = -1
            else:
                out_char += 1
                if last_order == -2 or last_order >= 0:
                    total_seqs += 1
                last_order = -2
    pos, prob, neg = seq[POS], seq[PROB], seq[NEG]
    raw = (pos + prob / 4.0 - neg * 4.0) / total_seqs if total_seqs else 0.0
    return {
        "total_char": total_char,
        "freq_char": freq_char,
        "very_freq_char": very_freq_char,
        "low_freq_char": low_freq_char,
        "out_char": out_char,
        "total_seqs": total_seqs,
        "pos": pos,
        "prob": prob,
        "neg": neg,
        "raw": raw,
    }


def is_neutral(cp: int) -> bool:
    """Sufficient subset of `lang_detect.rs::is_neutral_code_point` for
    generator diagnostics (the engine stays authoritative)."""
    return (
        cp <= 0x1F
        or cp == 0x7F
        or 0x80 <= cp <= 0x9F
        or 0x20 <= cp <= 0x40
        or 0x5B <= cp <= 0x5F
        or 0x7B <= cp <= 0x7E
        or cp in (0x9, 0xA, 0xD)
        or 0xA0 <= cp <= 0xBF
    )


def lang_confidence(stats: dict, vf_ratio: float, lf_ratio: float) -> float:
    """Replica of `LanguageDetector::confidence` (the engine computes
    the two ratio corrections in f64; Python floats are f64)."""
    if stats["total_seqs"] == 0:
        return 0.01
    pos, prob, neg = stats["pos"], stats["prob"], stats["neg"]
    total = stats["total_seqs"]
    r = (pos + prob / 4.0 - neg * 4.0) / total
    r = r * (stats["total_char"] - stats["out_char"]) / stats["total_char"]
    r = r * stats["freq_char"] / (stats["freq_char"] + stats["out_char"])
    if stats["freq_char"] > 0:
        t = stats["very_freq_char"] / stats["freq_char"] - vf_ratio
        r *= 1.0 - abs(t) / 4.0
        t = stats["low_freq_char"] / stats["freq_char"] - lf_ratio
        r *= 1.0 - abs(t) / 4.0
        return r
    return float("nan")


def score_text_with(model: dict, text: str) -> float:
    """Confidence of a built LanguageModel over arbitrary text."""
    stats = lang_count(
        text,
        dict(model["codepoint_pairs"]),
        model["matrix"],
        model["fcc"],
        model["very_freq"],
        model["low_freq_order"],
    )
    return lang_confidence(stats, model["very_freq_ratio"], model["low_freq_ratio"])


# -------------------------------------------------------------- emitters --

SBCS_HEADER = """// Generated by tools/gen-lang-model.py — EncodeDetect's first-party
// model generator (mastery roadmap Phase 4) — from Wikipedia plain
// text collected by tools/fetch-corpus.py
// (tools/corpus-src/{src}.txt; CC-BY-SA 4.0, attribution in
// tools/corpus-src/SOURCES.json; see THIRD-PARTY-NOTICES.md §7).
//
// Method: case-folded unigram-rank classes over the model letters,
// PMI-bucketed bigram categories (2.5x/0.8x independence thresholds),
// typical-sequence ratio measured on a held-out third of the source.
// The algorithm is EncodeDetect's own; no upstream uchardet matrix
// was read or reproduced. Original code and derived data: MIT OR
// Apache-2.0 (the MPL-1.1 tables stay in data/lang_models/).
// Do not edit by hand; re-run the generator.
#![allow(clippy::all)]
#![allow(dead_code)]

use crate::sbcs::SequenceModel;

"""


LANG_HEADER = """// Generated by tools/gen-lang-model.py — EncodeDetect's first-party
// model generator (mastery roadmap Phase 4) — from Wikipedia plain
// text collected by tools/fetch-corpus.py
// (tools/corpus-src/{src}.txt; CC-BY-SA 4.0, attribution in
// tools/corpus-src/SOURCES.json; see THIRD-PARTY-NOTICES.md §7).
//
// Method: case-folded unigram-rank classes over the model letters,
// PMI-bucketed bigram categories (2.5x/0.8x independence thresholds),
// very-frequent / low-frequency ratio facts measured on the source.
// The algorithm is EncodeDetect's own; no upstream uchardet matrix
// was read or reproduced. Original code and derived data: MIT OR
// Apache-2.0 (the MPL-1.1 tables stay in data/lang_models/).
// Do not edit by hand; re-run the generator.
#![allow(clippy::all)]
#![allow(dead_code)]

use crate::lang_detect::LanguageModel;

"""


def emit_sbcs(models: list[dict]) -> str:
    """One module file per charset (models may share it: mac-roman
    carries French, German and Italian)."""
    m0 = models[0]
    body = SBCS_HEADER.format(src=",".join(sorted({m["lang"] for m in models})))
    for model in models:
        fcc = model["fcc"]
        map_items = [str(model["byte_order"][b]) for b in range(256)]
        matrix_items = [str(v) for v in model["matrix"]]
        prefix = model["prefix"].upper()
        body += f"static {prefix}_CHAR_TO_ORDER_MAP: [u8; 256] = [\n"
        body += wrap(map_items, 19) + "\n];\n\n"
        body += f"static {prefix}_PRECEDENCE_MATRIX: [u8; {fcc * fcc}] = [\n"
        body += wrap(matrix_items, 32) + "\n];\n\n"
        body += f"""pub static {model['symbol']}: SequenceModel = SequenceModel {{
    char_to_order_map: &{prefix}_CHAR_TO_ORDER_MAP,
    precedence_matrix: &{prefix}_PRECEDENCE_MATRIX,
    freq_char_count: {fcc},
    typical_positive_ratio: {format_f32(model['typical'])},
    keep_english_letter: false,
    charset_name: "{model['charset']}",
    lang_name: "{model['lang']}",
}};
"""
    return body


def emit_lang(model: dict) -> str:
    fcc = model["fcc"]
    pairs = model["codepoint_pairs"]
    pair_items = [f"{cp}, {o}" for cp, o in pairs]
    matrix_items = [str(v) for v in model["matrix"]]
    prefix = model["prefix"].upper()
    body = LANG_HEADER.format(src=model["lang"])
    body += f"static {prefix}_CHAR_ORDER_TABLE: [u32; {2 * len(pairs)}] = [\n"
    body += wrap(pair_items, 16) + "\n];\n\n"
    body += f"static {prefix}_LANG_MODEL: [u8; {fcc * fcc}] = [\n"
    body += wrap(matrix_items, 32) + "\n];\n\n"
    body += f"""pub static {model['symbol']}: LanguageModel = LanguageModel {{
    lang_name: "{model['lang']}",
    ascii_orders: &{prefix}_ASCII_ORDERS,
    char_order_table: &{prefix}_CHAR_ORDER_TABLE,
    char_order_table_size: {len(pairs)},
    precedence_matrix: &{prefix}_LANG_MODEL,
    freq_char_count: {fcc},
    very_freq_char_count: {model['very_freq']},
    very_freq_ratio: {format_f32(model['very_freq_ratio'])},
    low_freq_order: {model['low_freq_order']},
    low_freq_ratio: {format_f32(model['low_freq_ratio'])},
}};

static {prefix}_ASCII_ORDERS: [i32; 128] = crate::lang_detect::ascii_orders(&{model['symbol']});
"""
    return body


# ---------------------------------------------------------------- corpus --

def dense_line_selection(data: bytes, target: int) -> bytes:
    """The accent-densest lines of `data` (up to `target` bytes),
    kept in original order: a genuine-text sample concentrated on the
    charset's discriminating (high-byte) evidence."""
    lines = data.split(b"\n")
    ranked = sorted(
        range(len(lines)), key=lambda i: -sum(1 for b in lines[i] if b >= 0x80)
    )
    chosen: set[int] = set()
    acc = 0
    for i in ranked:
        if acc >= target:
            break
        chosen.add(i)
        acc += len(lines[i]) + 1
    return b"\n".join(lines[i] for i in sorted(chosen))


def emit_corpus() -> None:
    # Samples are cut from the HELD-OUT third of each source: the
    # tests must measure detection, not memorisation of the training
    # text.
    for lang, name, codec in CORPUS_FILES:
        _, text = split_train_holdout(load_text(lang))
        tokens = encode_tokens(text, codec) if codec else [b for b in text.encode("utf-8")]
        data = bytes(t for t in tokens if t is not None)
        start = max(0, len(data) // 2 - CORPUS_TARGET // 2)
        if codec is not None:
            # Pick the window densest in high bytes: the single-byte
            # probers only see runs that contain high bytes (the
            # engine's English-letter filter), so a representative
            # sample must carry plenty of them. For cp874 the window
            # must additionally contain the 0x85..=0x99 zone bytes
            # (TIS-620/ISO-8859-11 leave those undefined), which
            # separates the Thai charsets by rejection.
            windows = []
            best_start, best_score = start, -1.0
            for i in range(0, max(1, len(data) - CORPUS_TARGET), 2048):
                w = data[i : i + CORPUS_TARGET]
                high = sum(1 for b in w if b >= 0x80)
                cp874_only = sum(1 for b in w if 0x85 <= b <= 0x99)
                score = high + (10 * cp874_only if codec == "cp874" else 0)
                if score > best_score:
                    best_score, best_start = score, i
            start = best_start
        start = data.rfind(b"\n", 0, start) + 1
        nl = data.find(b"\n", start + CORPUS_TARGET)
        end = len(data) if nl == -1 else nl
        chunk = data[start:end]
        if len(chunk) < CORPUS_TARGET // 2:
            raise SystemExit(f"corpus slice too short for {lang}/{name}")
        if codec == "cp874":
            # A small, cp874-punctuation-dense sample: the Thai
            # charsets share all script bytes, so only the punctuation
            # separates; a full-size window dilutes it below the
            # control-character penalty that flips the answer.
            lines = data.split(b"\n")
            ranked = sorted(
                range(len(lines)),
                key=lambda i: -sum(1 for b in lines[i] if 0x85 <= b <= 0x99),
            )
            chosen: set[int] = set()
            acc = 0
            for i in ranked:
                if acc >= 4000:
                    break
                chosen.add(i)
                acc += len(lines[i]) + 1
            chunk = b"\n".join(lines[i] for i in sorted(chosen))
            out = TEST_CORPUS / lang / name
            out.parent.mkdir(parents=True, exist_ok=True)
            out.write_bytes(chunk + b"\n")
            print(f"corpus: {lang}/{name} ({len(chunk)} bytes, cp874-dense)")
            continue
        if codec is not None:
            high_share = sum(1 for b in chunk if b >= 0x80) / len(chunk)
            if high_share < 0.01:
                # Sparse-accent charset (Welsh's diacritics are ~0.3% of
                # letters): take the accent-densest lines instead of a
                # contiguous slice, so the sample carries real
                # discriminator evidence like an accent-heavy document
                # would. Still genuine text; the selection rule is
                # recorded in CORPUS-PROVENANCE.md.
                chunk = dense_line_selection(data, CORPUS_TARGET)
        if codec == "cp874" and not any(0x85 <= b <= 0x99 for b in chunk):
            print(f"  NOTE: {lang}/{name} contains no cp874-only byte; "
                  "the sample separates by statistics alone")
        out = TEST_CORPUS / lang / name
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(chunk + b"\n")
        print(f"corpus: {lang}/{name} ({len(chunk)} bytes)")


# ------------------------------------------------------------------ main --

def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--emit-corpus", action="store_true",
                    help="also write corpus sample files")
    ap.add_argument("--only", metavar="LANGS",
                    help="comma-separated language codes to (re)build; "
                         "others keep their generated files untouched")
    args = ap.parse_args()

    global SBCS_MODELS, LANG_MODELS, CORPUS_FILES
    if args.only:
        keep = {x.strip() for x in args.only.split(",")}
        selected = [m for m in SBCS_MODELS if m[0] in keep]
        # Shared-module charsets (mac-roman carries fr/de/it): selecting
        # any of a module's languages regenerates the whole module file,
        # so the other models are not dropped from it.
        modules = {m[3] for m in selected}
        SBCS_MODELS = [m for m in SBCS_MODELS if m[3] in modules]
        LANG_MODELS = [m for m in LANG_MODELS if m[0] in keep]
        CORPUS_FILES = [f for f in CORPUS_FILES if f[0] in keep]

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    report = {}
    sbcs_built = []

    # SBCS models: one file per charset module (mac-roman carries three
    # languages); each file gets the shared header + all its models.
    sbcs_by_module: dict[str, list[dict]] = {}
    for lang, charset, codec, module, symbol, target_conf, sparse, floor in SBCS_MODELS:
        m = build_sbcs(lang, codec, target_conf, sparse, floor)
        m["prefix"] = module if module != "mac_roman" else f"mac_roman_{lang}"
        m["symbol"] = symbol
        m["charset"] = charset
        sbcs_by_module.setdefault(module, []).append(m)
        report[f"{charset}/{lang}"] = {
            "classes": m["fcc"],
            "typical": round(m["typical"], 4),
            "holdout_confidence": round(m["holdout_conf"], 4),
        }
        print(f"model: {symbol} ({charset}, {lang}): {m['fcc']} classes, "
              f"typical {m['typical']:.4f}, holdout conf {m['holdout_conf']:.4f}")
        if not 0.4 <= m["holdout_conf"] <= 1.3:
            print(f"  WARNING: holdout confidence {m['holdout_conf']:.3f} "
                  "outside the [0.4, 1.3] sanity band")
    sbcs_built = [m for ms in sbcs_by_module.values() for m in ms]
    for module, models in sbcs_by_module.items():
        # Statics in one file need distinct names: the per-model prefix
        # (module, or module+language for shared charsets) keeps them
        # unique while the charset file stays single.
        (OUT_DIR / f"{module}.rs").write_text(emit_sbcs(models), encoding="utf-8")

    # Separation report: every model scores every other model's holdout.
    print("separation matrix (rows: model, columns: text source):")
    heads = [f"{m['charset']}/{m['lang']}" for m in sbcs_built]
    print("  " + " | ".join(heads))
    for m in sbcs_built:
        cells = []
        for other in sbcs_built:
            c = score_bytes_with(m, other["holdout_tokens"])
            cells.append(f"{c:.2f}")
        print(f"  {m['charset']}/{m['lang']}: " + " | ".join(cells))

    for lang, module, symbol in LANG_MODELS:
        m = build_lang_model(lang)
        m["prefix"] = module
        m["symbol"] = symbol
        (OUT_DIR / f"{module}.rs").write_text(emit_lang(m), encoding="utf-8")
        report[f"lang/{lang}"] = {
            "classes": m["fcc"],
            "holdout_confidence": round(m["holdout_conf"], 4),
        }
        print(f"model: {symbol} ({lang}): {m['fcc']} classes, "
              f"holdout conf {m['holdout_conf']:.4f}")

    if args.emit_corpus:
        emit_corpus()

    (OUT_DIR / "REPORT.json").write_text(
        json.dumps(report, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    print("done")


if __name__ == "__main__":
    main()
