# Tools

Development tooling for the EncodeDetect repository. Nothing here is
part of the built libraries, adds a crate dependency, or ships in any
package: this is the first-party data pipeline, the Phase-5 accuracy
bake-off, and the measurement harnesses.

## The first-party model pipeline (Phase 4 of the mastery roadmap)

`fetch-corpus.py` → `corpus-src/` → `gen-lang-model.py` →
`crates/encode-detect/src/data/new_models/`

1. **`fetch-corpus.py`** collects licence-clean plain text per
   language from Wikipedia (Wikimedia `action=query` + `prop=extracts`
   + `explaintext`, batched intro extracts, slow by design: the
   Wikimedia edge rate-limits datacenter sources; re-runs append).
   Output: `corpus-src/<lang>.txt` plus the attribution record
   `corpus-src/SOURCES.json` (per-article titles, CC-BY-SA 4.0).
   Requires python3 + `curl` on PATH.
2. **`gen-lang-model.py`** turns that text into the engine-consumable
   model tables: SBCS `SequenceModel`s (KOI8-U Ukrainian, mac-roman
   French/German/Italian, windows-874 Thai, ISO-8859-14 Welsh) and
   Unicode `LanguageModel`s (Armenian, Kazakh, Azerbaijani,
   Mongolian, Basque, Galician, Indonesian, Welsh). The method:
   case-folded unigram-rank classes over the model letters;
   PMI-bucketed bigram categories (2.5x / 0.8x independence
   thresholds → positive / probable / neutral / negative);
   typical-sequence and ratio facts measured on a held-out third of
   the source with an exact Python replica of the engine's counting
   (so native text lands near confidence 1.0). It prints a
   separation matrix (every model scoring every other model's
   holdout) and writes `new_models/REPORT.json`.
   `--emit-corpus` also writes the labelled corpus samples under
   `crates/encode-detect/tests/corpus/` (the cp874 sample is chosen
   to contain cp874-only bytes so the Thai charsets separate by
   rejection, not prober order).

Regenerating: re-run both scripts in order, then `cargo fmt --all`
(the generator's line wrapping is close to but not exactly
rustfmt's); commit the changed `new_models/**`, `REPORT.json`, and
corpus files together.

Provenance and licence: see `THIRD-PARTY-NOTICES.md` §7 and
`crates/encode-detect/src/data/README.md`. The rule from the
roadmap: never read or reproduce upstream generated matrices — the
statistics are ours, the sources are licence-clean, and every table
records how it was made.

## The accuracy bake-off (Phase 5 of the mastery roadmap)

`detect-bench/` is the versioned measurement harness whose results
are published as `docs/accuracy.md`:

1. **`detect-bench/make-samples.py`** expands the labelled corpus
   with the bake-off sample classes: 265 safe size-bucket truncations
   (64 B / 512 B / 4 KiB, cut at encoding-aware boundaries), 24
   markup wrappers (HTML / XML / markdown / plain, no encoding
   declarations in the markup), authored mixed-script documents,
   mojibake artefacts and adversarial inputs.
2. **`detect-bench/make-manifest.py`** freezes the ground truth as
   `detect-bench/manifest-v1.json` (per-file SHA-256, expected
   label, documented accept sets, origin, licence).
3. **`detect-bench/driver/`** — the satellite Rust crate running the
   engine's compat / modern / modern+bomless configurations per
   file; **`build-oracle.sh`** (uchardet at the pinned revision) and
   **`build-chardetng-oracle.sh`** (chardetng 1.0.0 with the
   committed wrapper source) build the reference oracles out-of-tree
   into `detect-bench/oracle/` (gitignored; never dependencies of
   anything).
4. **`detect-bench/bench.py`** runs the four engines over the
   manifest, scores top-1/top-3 overall, per family and per bucket,
   records confusions and median latency, and enforces the recorded
   baseline.

Reproduce the published numbers (also exactly what the CI
[accuracy workflow](../.github/workflows/accuracy.yml) runs):

```sh
bash tools/build-oracle.sh
bash tools/build-chardetng-oracle.sh
python3 tools/detect-bench/bench.py --check tools/detect-bench/baseline-v1.json
```

Changing samples or the manifest is a deliberate re-baseline:
re-run `make-samples.py` and `make-manifest.py`, re-record
`baseline-v1.json`, and update `docs/accuracy.md` — the CI check
fails on any manifest hash change by design.
