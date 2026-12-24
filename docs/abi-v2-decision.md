# ABI v2 — decision record (roadmap Phase 7, "Additive ABI v2 decision")

Status: **deferred by decision** — v2 is not designed or frozen now;
this record defines when it must be and the constraints any v2
design is bound by. Last reviewed: 2026-12-24 (0.8.0).

## Context

The frozen C ABI (v1, the Lexilla-compatible surface exposed by
`crates/syntax-cabi`) deliberately exposes **classic mode only**:
byte-exact reference behaviour, all of it verified by the frozen
differential battery and the C++ host round-trip in CI. Two
not-yet-released capabilities exist beyond it:

1. **Refined mode** — the reference's documented intent with its
   defects fixed (`Mode::Refined` in the Rust API; the divergence
   ledger in `docs/compatibility.md` is the contract). Refined mode
   has no C-side surface today.
2. **The extended catalogue** (roadmap Phase 5) — first-party lexers
   beyond the reference's 139, not started.

The roadmap asks Phase 7 to design the additive v2 symbols for these
**or** record the decision not to.

## Decision

**Do not design or freeze v2 now.** Both drivers are still in motion:

- The extended catalogue does not exist, so its C surface needs
  (names, count, capability queries) cannot be known without
  inventing them.
- ENGINE-2 (roadmap Part B) carries its own typed-configuration model
  (typed state blobs, config schema types); freezing a v2 catalogue
  extension point before that exists risks freezing the wrong shape
  twice.

Freezing a C ABI around a guess violates the same discipline that
kept v1 frozen: the contract is cheap to extend deliberately and
expensive to change.

## Triggers (any one forces the v2 design review)

1. Phase 5 ships first-party `extended` lexers that C hosts must be
   able to create.
2. A C host asks for refined mode (a concrete consumer, not a
   hypothetical).
3. ENGINE-2 pilots (roadmap Phase 10) stabilize a configuration model
   that hosts need to drive from C.

## Constraints the v2 design must satisfy (binding now)

- **Additive only.** v1's eight symbols, their semantics and the
  28-slot `ILexer5` vtable never change; v2 is new symbols plus
  versioned entry points, discovered by a capability query — not by
  probing.
- **Typed mode flags, not strings.** Classic/refined selection is an
  explicit, versioned flags argument (the Rust `Mode` enum's C
  twin), never a magic property string that silently changes
  byte-exact classic behaviour.
- **Catalogue extension points with capabilities.** New lexers
  announce the features they actually have (substyles, folding,
  multi-byte code-page awareness) so hosts can adapt without
  probing lexer-by-lexer.
- **A frozen ABI suite from day one.** The v2 entry points ship with
  the same class of verification v1 has: symbol check, C++ host
  round-trip on all three OSes in CI, and a byte-exact differential
  contract for anything v2 exposes.

## Consequences

- Phase 8's `abi.md` documents v1 only, plus a pointer to this
  record.
- When a trigger fires, the v2 design is a phase of its own with a
  frozen suite — not a rider on a feature branch.
