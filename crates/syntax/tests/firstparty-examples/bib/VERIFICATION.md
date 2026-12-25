# First-party corpus: hand-verification record (Phase 1, `bib`)

No reference oracle exists for BibTeX: the reference colouriser's local
`IsAlphaNumeric` helper calls itself (measured: stack overflow / SIGSEGV
on every document that reaches a parameter value) and its fold tail
reads fold levels at last+1 and last+2 (measured: `std::out_of_range`
in the reference's own harness on every input, including the empty
document). The expected files in this directory are therefore
**hand-verified**, not generated from the reference.

Method: every `.expected` file was derived by walking the state machine
of the first-party implementation against the documented intent of the
reference algorithm (`LexBibTeX.cxx`, 5.6.0), then cross-checked
against the engine output. Each document below lists the behaviours it
pins and any subtlety that was derived by hand. Two corner cases were
additionally verified against the **compiled reference itself** where
it survives (see `tools/reference_dump.cpp`'s BibTeXSafeTestDocument
class for how a clamped host tolerates its over-reads):

- `empty.bib`: the reference, on a host whose out-of-range level access
  is clamped (a real Scintilla host: `LineLevels::GetLevel` returns
  `FoldLevel::Base`, `SetLevel` drops out-of-range writes), leaves line
  0 at `0x400 | SC_FOLDLEVELWHITEFLAG` = 5120 — byte-identical to our
  committed expectation.
- `plain_text.bib`: a plain one-line-per-line document with no `@` at
  all — the reference (clamped host) writes base level 1024 for content
  lines and 5120 for the implicit final line; ours matches. (The
  reference was probed with `hello\n`: levels `1024, 5120` — the same
  per-line pattern this corpus pins for `plain_text.bib`.)

## Per-document verification notes

- `empty.bib` — the empty document. Level word `5120` on line 0 comes
  from the virtual-end iteration (the `endPos = lengthDocument + 1`
  convention admits exactly one iteration over the virtual NUL, where
  `atLineEnd` is true): `visible_chars == 0` with `fold.compact`
  defaulting to 1 sets the white flag on the base level.
- `plain_text.bib` — no `@` anywhere: everything `SCE_BIBTEX_DEFAULT`;
  level words 1024 per content line, 5120 on the implicit final line.
- `entries.bib` — the standard forms: `@article` with citation key
  (ENTRY 1 on `@article`, KEY 3 on `knuth84`), parameters (PARAMETER 4
  through the run up to `=`), brace-enclosed and quoted values (VALUE
  5 including the leading space inside the segment started at the byte
  after `=`), a bare numeric value, and the `{LaTeX}`-style nested
  braces inside a value. Fold: header flag (0x2000) on each entry
  line (9216), one-deep level words (1025) through the bodies, and the
  implicit final line at 5120 after both entries close.
- `known_unknown.bib` — entry names accumulate lower-cased and are
  matched exactly against word list 0: `article` and `ARTICLE` both
  style as ENTRY (2 × 1-bytes), the unknown `UnKnOwN` and
  `notanentry` restyle their whole `@name` run as UNKNOWN_ENTRY (2)
  through `ChangeState` semantics.
- `params.bib` — the three documented value forms: bare (`2005` runs
  to the `,`), quoted (`"one two {three}"` — a `{` inside quotes bumps
  the nesting counter, exactly as the reference scanner writes it),
  empty (`""`), doubled braces (`{{test}}`), the inner-quote case
  (`{a {"o} b}`), trailing spaces after a value (styled DEFAULT, not
  VALUE), and a value whose scan runs to the entry's closing brace
  (decrements the fold level and ends the entry).
- `comments.bib` — non-escaped `%` starts a COMMENT (6) to end of
  line, including one inside an entry (which orphans the entry's
  PARAMETER state: the later `title = {T % …}` line is styled entirely
  DEFAULT — the reference behaviour, since the `%` check fires in any
  non-comment state); `100\%` inside a value stays VALUE because the
  `%` is escaped; `trailing … \@ …` has no entry because the `@` is
  escaped. The unclosed entry keeps every later line one level deep
  (1025) and the implicit final line at `0x1401` = 5121.
- `string_entries.bib` — `@string` entries skip the citation key
  (PARAMETER starts right after the brace), in both `{` and `(` forms.
  The value-spanning fixup overwrites the header line's level with the
  plain previous level (1024, header flag clobbered) — the reference's
  documented `for (i = GetLine(start); i <= GetLine(end); ++i)
  SetLevel(i, prev_level)` behaviour, verified byte-for-byte.
- `parens.bib` — parenthesized entries track `)` as the closing
  counterpart: a bare value runs to the `)`, decrements the fold
  level, and ends the entry.
- `multiline_values.bib` — values spanning several lines: the whole
  run (including the interior newlines and indentation) styles as
  VALUE; the per-line fold fixup sets each spanned line to the entry's
  previous level; a second entry after the fold-level decrement gets
  its own header flag.
- `empty_key.bib` — `@book{,` (empty citation key: the `,` immediately
  ends the KEY state), `@article{},` (the `}` inside the key field
  styles as KEY 3 because only `,` ends a key — the entry then never
  closes, so `@misc`'s line is two levels deep with the header flag
  9217 and the implicit final line at 5122).
- `bare_braces.bib` — braces and parens outside entries are inert;
  an entry whose key never ends (`@article{a` then `}`) styles the
  newline and the `}` as KEY and never closes, so the following
  `@book` entry nests (9217 header) and its own close leaves one
  level open (5121 final).
- `escaped_at.bib` — `\@` is not an entry start; an `@` inside a
  value is transparent (the value scanner consumes it without the
  entry-start check); the escaped `\@` inside a value stays VALUE.
- `no_trailing_nl.bib` — the no-trailing-newline shape: the final
  implicit line keeps level 1024 (not the white-flag 5120), because
  the virtual NUL at the document end counts as a visible character
  (`isspacechar(0)` is false) and suppresses the white flag on the
  next iteration — derived by hand from the loop order and confirmed
  by tracing the SetLevel sequence.

The suites asserting this corpus: `crates/syntax/tests/firstparty.rs`
(whole-document byte equality against these `.expected` files, per-line
restart convergence, and CRLF/LF equivalence of styles and levels).
