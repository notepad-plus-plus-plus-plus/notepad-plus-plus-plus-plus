# Exemption ledger audit — content-fed re-measurement (2026-12-25)

## Why this audit exists

The per-lexer exemption ledgers in
`crates/syntax/tests/property_engine.rs`
(`RESTART_EXEMPT_LEXERS`, `CRLF_SPLIT_EXEMPT_LEXERS`,
`WINDOW_EXEMPT_LEXERS`) record lexers whose *reference* implementation
cannot satisfy a campaign invariant on adversarial input. Every entry
was originally justified by a probe measurement against the compiled
Lexilla — but the 0.7.2 raku re-adjudication discovered that those
probe runs had been driven with keyword-file **paths** instead of file
contents, so most exemption verdicts rested on a garbage (single
path-word) configuration. The re-audit of the whole ledger with
content-fed word lists was recorded as the standing next convergence
task. This document is that audit.

## Methodology

For every member of all three ledgers (93 lexers total, including the
window-exempt `cpp`/`cppnocase` and the 24 CRLF-only members):

1. **Collect** — the campaign was run per-lexer with every skip list
   and exemption bypassed
   (`PROPERTY_CASE=<lexer> PROPERTY_COLLECT=1 PROPERTY_SHOW=999999`),
   enumerating every violating case with its full recipe: document
   bytes, word-list contents, properties, and phase.
2. **Replay** — every collected recipe was re-run against the
   compiled reference with the **exact** case configuration:
   - `whole-vs-per-line-fresh` → `tools/probe_per_line.cxx`
     (the campaign's fresh per-line protocol),
   - `sliding-window` → `tools/probe_window.cxx` (byte-exact
     windows, seed style from the byte before the window),
   - `crlf-r-n-style` → `tools/probe_crlf.cxx` on the case's
     **CRLF twin** (all `\r` dropped, then `\r` inserted before every
     `\n` — the campaign's own transform),
   all with word lists fed as file *contents* via the probes' `@file`
   argument support.
3. **Classify** — the reference diverges the same way → the exemption
   is **confirmed**; the reference aborts on the replay
   (`std::out_of_range` / `std::length_error` from the reference
   `TestDocument`'s unchecked level/line accesses) → **confirmed by
   the reference's own abort class**; the reference reproduces its
   whole-file output where our port violates → **port bug** (none
   were found); a lexer whose bypass run collects **zero** violations
   → the exemption is **unnecessary** and gets removed.

## Three measurement-defect generations found and closed

The audit itself flushed out two *new* classes of measurement defect,
on top of the path-fed bug that motivated it:

1. **Path-fed word lists** (0.7.1–0.7.2 era): probe drivers passed
   keyword-file paths as literal word lists. Closed by the probes'
   `@file` argument support and this audit.
2. **Stale probe binaries measuring the wrong protocol** (found this
   audit): the prebuilt `probe_per_line` binary predating the 0.7.2
   probe rewrites measured a *seeded* restart protocol, not the
   campaign's fresh protocol — its first-pass verdicts included 59
   false "reference is stable, this is a port bug" classifications
   that all dissolved once the probes were rebuilt from the committed
   sources (e.g. DMIS doc #6: the stale binary reported
   `0 level diffs`; the source-built probe measures
   `6 level diffs, 0 style diffs` — the reference is unstable, the
   exemption honest). Every probe is now built from
   `tools/*.cxx` by `tools/build-probes.sh`; the binary layout and
   protocol are pinned by the probe sources in-tree.
3. **CRLF replay on the wrong document**: the audit's first CRLF pass
   fed the probe the case's original document instead of the CRLF
   twin the campaign actually checks, under-measuring `\r`/`\n`
   splits. Closed by building the twin in the replay driver.

## Results

- **1358 cases confirmed**: the compiled reference diverges from its
  own whole-file output exactly like our port (style/state/level mix
  per lexer below).
- **78 cases confirmed by reference abort**: the reference itself
  dies with `std::out_of_range` (75 — e.g. the COBOL folder's level
  write at `lineCurrent - 1` on the first line, the documented
  `TestDocument` abort class) or `std::length_error` (3 — x12's
  negative-length styling class) during the replay.
- **0 port bugs**: no case where the reference reproduces whole-file
  output while our port violates.
- **Exemptions removed as unnecessary** (bypass run collects zero
  violations — the campaign checks these lexers in full again):
  - from `RESTART_EXEMPT_LEXERS`: fsharp, inno, modula, perl, rust,
    scriptol;
  - from `CRLF_SPLIT_EXEMPT_LEXERS`: fsharp and modula — whose bypass
    runs collected zero violations (the campaign checks their twins in
    full again). A third removal was attempted and REVERTED: the
    audit's wave-2 collect initially ran `sorcin`, a name matching no
    lexer (zero cases), which made the ledger's real `"sorcins"`
    entry (Sorcin's Script — `LexSorcus.cxx`, `lmSorc`) LOOK dead.
    Removing it failed the campaign instantly on `sorcins` doc #1,
    and the proper re-run — 19 collected CRLF cases, all replayed
    with content-fed twins — CONFIRMS the reference splits exactly
    like our port (e.g. doc #33: 8 pairs, 2 splits, first at byte
    62, style 3 then 0). Lesson recorded: verify a name against the
    catalogue before declaring a ledger entry dead;
  - from `WINDOW_EXEMPT_LEXERS`: cppnocase.

## Per-lexer evidence (86 lexers)

`sorcin` does not exist — see the sorcins note above; the real
`sorcins` lexer is measured and stays exempt. The six removed
restart members and cppnocase are absent because their bypass runs
collected nothing to replay.

`cases` counts collected campaign cases replayed against the
reference; `+N abort` counts replay aborts. `maxima` are the largest
divergence counts observed for a single case (style bytes / fold
levels / line states; CRLF cases count `\r`/`\n` style splits).

| lexer | cases | phases | maxima |
| --- | --- | --- | --- |
| abaqus | 36 (+14 abort) | crlf-r-n-style×21 sliding-window×14 whole-vs-per-line-fresh×1 | style≤71, level≤1, state≤0 |
| abl | 7 | whole-vs-per-line-fresh×7 | style≤8, level≤8, state≤42 |
| ada | 20 | whole-vs-per-line-fresh×20 | style≤0, level≤0, state≤10 |
| apdl | 27 | crlf-r-n-style×27 | style≤16, level≤0, state≤0 |
| au3 | 34 | crlf-r-n-style×33 whole-vs-per-line-fresh×1 | style≤8, level≤1, state≤0 |
| ave | 30 | crlf-r-n-style×30 | style≤4, level≤0, state≤0 |
| avs | 34 | crlf-r-n-style×32 whole-vs-per-line-fresh×2 | style≤37, level≤0, state≤1 |
| baan | 2 | crlf-r-n-style×2 | style≤4, level≤0, state≤0 |
| bib | 1 (+1 abort) | whole-vs-per-line-fresh×1 | style≤0, level≤0, state≤0 |
| blitzbasic | 32 | crlf-r-n-style×22 whole-vs-per-line-fresh×10 | style≤8, level≤63, state≤0 |
| bullant | 22 | crlf-r-n-style×4 whole-vs-per-line-fresh×18 | style≤18, level≤81, state≤0 |
| caml | 3 | crlf-r-n-style×1 whole-vs-per-line-fresh×2 | style≤176, level≤0, state≤0 |
| clarion | 11 | crlf-r-n-style×8 whole-vs-per-line-fresh×3 | style≤14, level≤0, state≤0 |
| clarionnocase | 20 | crlf-r-n-style×20 | style≤18, level≤0, state≤0 |
| cmake | 3 | crlf-r-n-style×3 | style≤4, level≤0, state≤0 |
| COBOL | 35 (+31 abort) | whole-vs-per-line-fresh×35 | style≤0, level≤0, state≤1 |
| coffeescript | 3 | whole-vs-per-line-fresh×3 | style≤2, level≤0, state≤0 |
| conf | 16 | crlf-r-n-style×7 whole-vs-per-line-fresh×9 | style≤4, level≤0, state≤0 |
| cpp | 1 (+1 abort) | sliding-window×1 | style≤0, level≤0, state≤0 |
| csound | 29 | crlf-r-n-style×29 | style≤9, level≤0, state≤0 |
| css | 6 | whole-vs-per-line-fresh×6 | style≤10, level≤0, state≤0 |
| dataflex | 6 | whole-vs-per-line-fresh×6 | style≤0, level≤0, state≤1 |
| DMIS | 24 | crlf-r-n-style×5 whole-vs-per-line-fresh×19 | style≤1, level≤55, state≤0 |
| ecl | 1 | whole-vs-per-line-fresh×1 | style≤1, level≤0, state≤0 |
| edifact | 18 | whole-vs-per-line-fresh×18 | style≤277, level≤58, state≤0 |
| eiffelkw | 3 | whole-vs-per-line-fresh×3 | style≤0, level≤75, state≤0 |
| erlang | 4 | whole-vs-per-line-fresh×4 | style≤419, level≤12, state≤0 |
| escript | 25 | crlf-r-n-style×24 whole-vs-per-line-fresh×1 | style≤11, level≤0, state≤0 |
| escseq | 4 | whole-vs-per-line-fresh×4 | style≤91, level≤0, state≤0 |
| f77 | 1 | whole-vs-per-line-fresh×1 | style≤254, level≤0, state≤0 |
| fcST | 7 | crlf-r-n-style×7 | style≤8, level≤0, state≤0 |
| flagship | 1 | crlf-r-n-style×1 | style≤1, level≤0, state≤0 |
| fortran | 2 | crlf-r-n-style×2 | style≤3, level≤0, state≤0 |
| freebasic | 30 | crlf-r-n-style×15 whole-vs-per-line-fresh×15 | style≤7, level≤90, state≤0 |
| gap | 29 | crlf-r-n-style×29 | style≤5, level≤0, state≤0 |
| gdscript | 2 | whole-vs-per-line-fresh×2 | style≤40, level≤0, state≤0 |
| gui4cli | 17 | crlf-r-n-style×14 whole-vs-per-line-fresh×3 | style≤5, level≤0, state≤0 |
| haskell | 20 (+1 abort) | crlf-r-n-style×5 sliding-window×1 whole-vs-per-line-fresh×14 | style≤5, level≤0, state≤1 |
| hollywood | 28 | crlf-r-n-style×28 | style≤5, level≤0, state≤0 |
| ihex | 23 | crlf-r-n-style×23 | style≤48, level≤0, state≤0 |
| julia | 5 | whole-vs-per-line-fresh×5 | style≤0, level≤50, state≤1 |
| kix | 28 | crlf-r-n-style×28 | style≤2, level≤0, state≤0 |
| kvirc | 3 | crlf-r-n-style×3 | style≤3, level≤0, state≤0 |
| latex | 25 (+25 abort) | sliding-window×25 | style≤0, level≤0, state≤0 |
| lisp | 29 | crlf-r-n-style×29 | style≤11, level≤0, state≤0 |
| literatehaskell | 5 | crlf-r-n-style×1 whole-vs-per-line-fresh×4 | style≤1, level≤0, state≤1 |
| lot | 22 | whole-vs-per-line-fresh×22 | style≤26, level≤30, state≤0 |
| lout | 30 | crlf-r-n-style×20 whole-vs-per-line-fresh×10 | style≤759, level≤23, state≤0 |
| lua | 11 | whole-vs-per-line-fresh×11 | style≤0, level≤0, state≤32 |
| magiksf | 29 | crlf-r-n-style×25 whole-vs-per-line-fresh×4 | style≤243, level≤0, state≤0 |
| matlab | 11 | crlf-r-n-style×6 whole-vs-per-line-fresh×5 | style≤3, level≤0, state≤1 |
| maxima | 32 | whole-vs-per-line-fresh×32 | style≤647, level≤0, state≤0 |
| metapost | 31 | crlf-r-n-style×30 whole-vs-per-line-fresh×1 | style≤11, level≤0, state≤0 |
| mmixal | 6 | whole-vs-per-line-fresh×6 | style≤30, level≤0, state≤0 |
| mssql | 4 | whole-vs-per-line-fresh×4 | style≤4, level≤50, state≤0 |
| nimrod | 36 | crlf-r-n-style×36 | style≤15, level≤0, state≤0 |
| nncrontab | 31 | crlf-r-n-style×8 whole-vs-per-line-fresh×23 | style≤13, level≤0, state≤0 |
| nsis | 6 | crlf-r-n-style×5 whole-vs-per-line-fresh×1 | style≤40, level≤0, state≤0 |
| oscript | 29 | whole-vs-per-line-fresh×29 | style≤586, level≤26, state≤0 |
| po | 36 | crlf-r-n-style×14 whole-vs-per-line-fresh×22 | style≤22, level≤18, state≤1 |
| pov | 4 | crlf-r-n-style×1 whole-vs-per-line-fresh×3 | style≤1, level≤0, state≤1 |
| powerbasic | 35 | crlf-r-n-style×2 whole-vs-per-line-fresh×33 | style≤1, level≤51, state≤0 |
| powerpro | 16 | whole-vs-per-line-fresh×16 | style≤0, level≤59, state≤0 |
| props | 6 | whole-vs-per-line-fresh×6 | style≤0, level≤1, state≤0 |
| ps | 22 | crlf-r-n-style×22 | style≤5, level≤0, state≤0 |
| purebasic | 32 | crlf-r-n-style×17 whole-vs-per-line-fresh×15 | style≤5, level≤52, state≤0 |
| raku | 2 (+1 abort) | sliding-window×1 whole-vs-per-line-fresh×1 | style≤3, level≤0, state≤0 |
| rebol | 24 | crlf-r-n-style×24 | style≤11, level≤0, state≤0 |
| registry | 28 | crlf-r-n-style×26 whole-vs-per-line-fresh×2 | style≤11, level≤0, state≤0 |
| sinex | 2 (+1 abort) | sliding-window×1 whole-vs-per-line-fresh×1 | style≤0, level≤29, state≤0 |
| sorcins | 19 | crlf-r-n-style×19 | style≤3, level≤0, state≤0 |
| SML | 1 | whole-vs-per-line-fresh×1 | style≤349, level≤0, state≤0 |
| spice | 7 | whole-vs-per-line-fresh×7 | style≤2, level≤0, state≤18 |
| srec | 26 | crlf-r-n-style×26 | style≤61, level≤0, state≤0 |
| TACL | 27 | crlf-r-n-style×2 whole-vs-per-line-fresh×25 | style≤160, level≤51, state≤0 |
| tads3 | 6 | whole-vs-per-line-fresh×6 | style≤0, level≤0, state≤22 |
| TAL | 30 | crlf-r-n-style×1 whole-vs-per-line-fresh×29 | style≤753, level≤44, state≤0 |
| tcl | 27 | crlf-r-n-style×26 whole-vs-per-line-fresh×1 | style≤21, level≤0, state≤0 |
| tehex | 24 | crlf-r-n-style×24 | style≤42, level≤0, state≤0 |
| tex | 17 | crlf-r-n-style×17 | style≤21, level≤0, state≤0 |
| troff | 1 | whole-vs-per-line-fresh×1 | style≤1, level≤0, state≤0 |
| txt2tags | 5 | whole-vs-per-line-fresh×5 | style≤415, level≤0, state≤0 |
| verilog | 16 | whole-vs-per-line-fresh×16 | style≤27, level≤11, state≤6 |
| vhdl | 29 | crlf-r-n-style×21 whole-vs-per-line-fresh×8 | style≤652, level≤20, state≤0 |
| x12 | 3 (+3 abort) | whole-vs-per-line-fresh×3 | style≤0, level≤0, state≤0 |
| zig | 1 | whole-vs-per-line-fresh×1 | style≤0, level≤0, state≤1 |
## Reproducing the audit

```sh
# 1. build the reference library and the probes from source
tools/build-probes.sh <path-to-lexilla> <path-to-scintilla>

# 2. collect every exempt lexer's violations (bypass + collect)
for L in <ledger members>; do
  PROPERTY_CASE=$L PROPERTY_COLLECT=1 PROPERTY_SHOW=999999 \
    cargo test --release -p notepadrust-syntax --test property_engine \
    property_engine_campaign -- --exact --nocapture
done

# 3. replay each collected recipe against the reference, content-fed:
#    - parse the recipe's escaped document, keyword slots and props
#      (format: property_engine.rs `recipe_base`),
#    - whole-vs-per-line-fresh:
#        probe_per_line <lexer> @kw0 .. @kw8|- <props|-> <doc>
#    - sliding-window (bytes from the recipe's window detail):
#        probe_window <lexer> <start> <end> @kw0 .. @kw8|- <props|-> <doc>
#    - crlf-r-n-style, on the case's CRLF TWIN (drop all \r, then
#      insert \r before every \n):
#        probe_crlf <lexer> @kw0 .. @kw8|- <props|-> <twin>
```

The audit ran on 2026-12-25 against Lexilla 5.6.0
(`lexilla-master`), master seed `0x005eed1390000001` (the campaign
default).

## Addendum: the 1.0 final-campaign extended soak (2026-12-25)

The Phase 9 extended soak (`PROPERTY_CAMPAIGN=extended`, the same
master seed) re-ran both campaign modes over the whole catalogue and
surfaced whole-vs-per-line-fresh divergences the default budget's
documents never generate — `as:6` and `asm:28` (the two profiles of
the reference's assembler module; one style diff each:
`SCE_ASM_CPUINSTRUCTION` in the per-line restart vs
`SCE_ASM_IDENTIFIER` whole-file, at byte 689 of 1272 and byte 2761 of
3150). Adjudicated with the same discipline as the audit above,
probes rebuilt from the committed sources via `tools/build-probes.sh`:

- `probe_per_line {as,asm} @kw0 … @kw7 - doc` (each case's own
  document and the campaign's keyword contents): the compiled
  reference diverges identically in both position and direction —
  first style diff at the same byte, whole `0x05` vs per-line `0x06`,
  `0 state diffs, 0 level diffs, 1 style diffs` (over 138 / 313
  lines);
- `reference_dump` whole-file parity on the same documents: our port
  matches the reference on all 1272 / 3150 style bytes.

Conclusion: reference-faithful restart instabilities, whole-file
parity intact. `as` and `asm` joined `RESTART_EXEMPT_LEXERS` (62
restart-unstable members now, up from 60); no port bug, KNOWN_BUGS
stays empty. Reproduce either side with `PROPERTY_CAMPAIGN=extended
PROPERTY_SEED=0x005eed1390000001 PROPERTY_CASE=<as:6|asm:28> cargo
test --test property_engine -- --test-threads=1` (bypasses the
exemptions).
