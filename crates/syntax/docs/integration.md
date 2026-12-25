# Integrating the engine (Rust hosts)

This is the host integration guide: how an editor embeds the lexers,
drives styling and folding, and — the part that makes incremental
editing work — re-lexes after a change. It documents the embedding the
application itself uses (`npp-core`'s lexing bridge drives exactly this
protocol through the `edit` adapter). Everything here is the shipped
API (`notepadrust-syntax`); a complete runnable version of every snippet
is in `examples/rust-host/src/main.rs`, and the same protocol drives the
wasm32 parity target (`crates/syntax-wasm`).

The model in one paragraph: the host owns the text buffer and four
per-document arrays — style bytes (one per text byte), fold levels (one
per line), line states (one per line, the lexer's private context) — and
implements the [`Document`] trait over them. A lexer instance styles
and folds a *range* through that trait. A host creates one instance per
document; instances are `Send`, the global catalogue is a compile-time
constant (thread-safe by construction), and lexing is deterministic:
same document, same configuration, same output, every time.

## Creating and configuring a lexer

```rust
use notepadrust_syntax::create_lexer;

let mut lexer = create_lexer("cpp")           // or lexer_name_from_id(3)
    .expect("cpp is in the catalogue");

// Keyword lists by slot index; properties by name. Both return
// 0 = value changed, -1 = value already set (not an error).
lexer.word_list_set(0, b"int return void char if else");
lexer.property_set("fold", b"1");

// The lexer's own surface, for building a configuration UI:
let props = lexer.property_names();            // '\n'-joined names
let words = lexer.describe_word_list_sets();  // '\n'-joined word-list names
let current = lexer.property_get("fold");
```

Slot counts, property names and defaults are the reference's own
conventions — a host configuration written against the classic lexer
library ports over unchanged. The full per-lexer surface (word-list
names in slot order, properties with types and descriptions, the style
catalogue) is generated into [styles.md](styles.md) from the shipped
module metadata.

## The Document trait

```rust
use notepadrust_syntax::document::Document;
```

Lexers never touch host storage directly; every access goes through
`Document`, in the same method order as Scintilla's `IDocument`
(`ILexer.h`, 5.x), so the C ABI adapter calls straight through a host
vtable without reshuffling. The full list (semantics in the trait's
docs):

| Group | Methods |
| --- | --- |
| Geometry | `length`, `line_from_position`, `line_start`, `line_end`, `get_relative_position`, `get_character_and_width` |
| Reads | `get_char_range`, `style_at`, `get_level`, `get_line_state`, `get_line_indentation`, `code_page`, `is_dbcs_lead_byte` |
| Styling writes | `start_styling`, `set_style_for`, `set_styles` (applied sequentially from the styling position) |
| Line writes | `set_level`, `set_line_state` (return the previous value) |
| Notifications | `set_error_status`, `change_lexer_state`, `decoration_set_current_indicator`, `decoration_fill_range` |
| Housekeeping | `version` (return `DV_RELEASE_4`), `buffer_pointer` |

**The host must be defensive.** Positions are byte offsets and the
signed `Sci_Position` convention; lexers may query out-of-range or
negative positions on adversarial documents, and a host answers those
without crashing (clamp, return 0/empty — see `examples/rust-host` and
`test_support::TestDocument` for the reference discipline). The engine
itself is `#![forbid(unsafe_code)]` and the behaviour suites pin
defined behaviour on every input, but the trait contract expects the
same from its host.

## Whole-file styling and folding

```rust
lexer.lex(0, doc.length(), 0, &mut doc);   // styles [start, start+len)
lexer.fold(0, doc.length(), 0, &mut doc);  // levels for the same range
```

`lex` styles exactly the requested range: it reads context through
`style_at`/`get_line_state` as needed, writes styles through
`start_styling`/`set_style_for`/`set_styles`, and leaves the rest of the
document untouched. Call `lex` before `fold` for a range — folding is
derived from styles.

## The incremental re-lex protocol (the init-style rule)

After an edit at position `P`, re-lex from the **start of the edited
line**, seeded with the **style of the byte just before that line** (0
for the first line), and let the per-line states carry the rest:

```rust
let line = doc.line_from_position(edit_pos);
let start = doc.line_start(line);
let init_style = if start > 0 { i32::from(doc.style_at(start - 1)) } else { 0 };
let end = /* end of the edit's line, or further if you want a margin */;
lexer.lex(start, end - start, init_style, &mut doc);
lexer.fold(start, doc.length() - start, init_style, &mut doc);
```

Three rules make this correct:

1. **Seed with the previous byte's style.** Most lexers use the style
   to reconstruct their inner state at the restart point (the same
   discipline as the upstream `TestLexers` corpus: whole-file output
   must equal per-line-restart output, byte for byte).
2. **Line states carry the cross-line context** (block-comment depth,
   string continuation, preprocessor activity). They are written by
   the lexer as it passes a line; keep them per line, and on an edit
   that changes the line count, shift them with the geometry.
3. **Fold the changed line onwards.** Fold levels are derived from
   styles plus the *previous* line's stored level, so after the changed
   line the rest of the document may need recomputation — `fold` from
   the edit's line to the document end is the safe default (the level
   word tells you where a fold header ends; see below).

This protocol is not aspirational — it is the pinned invariant of the
property campaign (`tests/property_engine.rs`: per-line restart and
sliding-window re-lex over generated documents, every catalogue lexer,
plus CRLF==LF) and of the upstream corpus, which is run three ways
(whole file, per line, CRLF) in `tests/upstream_examples.rs`. The
per-lexer cases where the *reference* implementation itself cannot
restart stably are measured and documented in
[compatibility.md](compatibility.md) — none of them is a port bug.

## Fold levels

`set_level` stores one packed word per line:

```text
bits  0..11   the line's level number (SC_FOLDLEVELBASE = 0x400 and up)
bits 16..27   the NEXT line's level number (that's how a folder
              announces where a fold header ends)
bit  16 set   SC_FOLDLEVELHEADERFLAG: this line begins a foldable block
```

Read the word as `level | (next << 16) | flags` (see the README usage
snippet). Enable folding with `fold=1` before the first `fold` call;
`fold.compact` and the per-lexer `fold.*` options follow the reference
conventions ([styles.md](styles.md) lists them per lexer).

## Sub-styles

Some lexers (`cpp`, `python`, `ruby`, `lua`, `gdscript`) support
sub-styles: additional identifier classes mapped onto a base style:

```rust
let first = lexer.allocate_sub_styles(SCE_C_IDENTIFIER, 2); // returns start id, -1 if unsupported
lexer.set_identifiers(first, "boost std gsl");
let base = lexer.style_from_sub_style(first);     // SCE_C_IDENTIFIER
let distance = lexer.distance_to_secondary_styles();
```

Hosts that don't use sub-styles can ignore the whole surface — every
method has a defined unsupported answer (`-1`/`0`), matching the
reference ABI.

## Instances, threads and errors

- One lexer instance per document. Instances are `Send`; the catalogue
  and lexer modules are static data — creating a lexer never mutates
  global state (no lazy-init race exists here).
- Configuration changes (`word_list_set`, `property_set`) take effect
  on the next `lex`/`fold`; a host re-styles after changing them.
- A lexer that hits a host-side impossibility reports through
  `set_error_status`; it never panics and never hangs (pinned by the
  campaign's no-panic/no-hang watchdog).

## Where to look next

- `examples/rust-host/src/main.rs` — this whole guide as running code,
  including an edit + re-lex.
- `examples/c-host/main.c` — the same protocol from C, through the ABI.
- [abi.md](abi.md) — the C ABI (symbols, vtables, linking).
- [styles.md](styles.md) — the per-lexer catalogue.
- [benchmarks.md](benchmarks.md) — the measured performance contract.
- [compatibility.md](compatibility.md) — the exemption ledger (where the
  reference itself is unstable, with evidence).

[`Document`]: ../crates/syntax/src/document.rs
