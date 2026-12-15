# ADR-0032: Identity, labels, and the width that makes collisions arithmetic

**Status:** accepted (2026-12-15). Covers every record in
[REASONING-SYSTEM.md](../REASONING-SYSTEM.md) §3.

## Context

Three notions get conflated in one word, "id", and the codebase already treats them
differently without saying so:

- a fact's id is a readable composite of its identity —
  `pmat:complexity:<path>#<symbol>:cyclomatic` — with a `relative()` normaliser whose
  own doc comment explains why: "so a fact does not depend on how the caller spelled
  the root";
- a derivation's id is a truncated hash, `der-` plus the first twelve hex characters
  of SHA-1 over `rule:sorted premises`;
- tree nodes get counters a person allocates — `OPP-3c`, `EXP-2`.

All three are reasonable and only one of them is safe at the scale the architecture
now implies. Twelve hex characters is 48 bits, and identity is not the place to be
approximate: at a million derivations the chance of at least one collision is about
one in 560, and because derivations are keyed *by id*, a collision does not fail
loudly, it merges two proofs into one entry and reports a trace that never happened.

| Hex chars | Bits | 1-in-a-billion up to | 50% at |
|---|---|---|---|
| 8 | 32 | 2 records | 77 thousand |
| 12 | 48 | 750 records | 20 million |
| 16 | 64 | 192 thousand | 5 billion |
| 24 | 96 | 12 billion | 3.3 × 10¹⁴ |
| 32 | 128 | 8 × 10¹⁴ | 2.2 × 10¹⁹ |

The other half of the concern is the one humans feel: an id that a person cannot
read is an id a person cannot cite in a conversation, and an id that changes when a
description is edited is a link that rots.

## The decision

**1. Three fields, three jobs.** Every record carries:

| Field | Who owns it | Stable across | Appears in |
|---|---|---|---|
| `id` | the machine, derived from an identity tuple | every edit | references, keys, joins |
| `label` | whoever minted the record, then frozen | every edit, forever | prose, screens, conversation |
| `title`, `description` | whoever created it | prose edits, which change nothing else | everything a person reads (§4.1.1) |

**2. A fact's id is its identity, spelled out.** `producer:kind:subject:predicate`
stays. The tuple *is* the meaning, so a hash would only hide it, and the producer is
part of identity on purpose: a different analyser is a different measurement claim,
and ADR-0029 already keys thresholds by analyser for the same reason. A re-measurement
by the same analyser keeps the id and changes the value, which is the signal worth
having.

**3. Machine-minted opaque ids are at least 96 bits.** Derivations move from twelve
hex characters to twenty-four. The scheme is recorded in the decision document, so a
replay knows which width to recompute rather than guessing.

**4. Labels are allocated by lookup, not by a counter, for anything a machine
mints.** Given an identity tuple, the allocator returns the label already associated
with it, or mints a new one and records the association. Re-running a producer is
therefore idempotent, and a counter — which depends on the order runs happened in —
is reserved for records a person creates, where the counter is the point.

**5. A label is frozen at mint.** Deriving a label from a description is forbidden:
edit the description and the label would drift, which turns every reference to it
into a stale link. Slugs are allocated strings, never recomputed.

**6. Uniqueness is scoped and checked, never repaired by suffixing.**

| Record | Unique within |
|---|---|
| Pack | globally |
| Rule | its pack |
| Hypothesis, constraint, question | its case |
| Tree node | its tree |
| Fact | its index key |
| Derivation | its case or index |

A duplicate is a validation error naming both records. Auto-suffixing (`-2`) is
forbidden because it makes an id depend on what else exists, so re-creating a record
after deleting another would silently give it a different name.

**7. Subjects are normalised at the boundary, and the normaliser is part of
identity.** Repository-relative, POSIX separators, no trailing slash, symbols written
`path#symbol`. The existing `relative()` is the seed; it becomes one function with
tests for `./x`, `x`, `x/`, `\\x\\y` and an absolute path resolving inside the root,
because two spellings of one subject are two facts, and duplicates do more damage
than any missing fact.

**8. Prose cites the label; the machine cites the id; both sit adjacent.** A decision
that reads `c-3 (claim) [c-3f1a…]` is one a reviewer can quote and a replay can
resolve. A Postgres primary key is the domain id — as `facts` and `derivations`
already do — never a surrogate, so a row and its document share identity and the
reconciler has something to join on.

**9. Not allowed.** An id that depends on a clock, on a mutable field, on a
description, or on what else exists in the store. Reuse of a retired label, because a
reference to it would silently point at a different record.

## Consequences

Fact ids get longer. `codemetrics:complexity:crates/facty-gate/src/sense.rs#post:cyclomatic`
is honest in `psql` and unusable in a URL, so display truncates to the subject and
predicate with the full id available on hover or in the artifact. Truncation is a
presentation concern and never a stored value.

Raising derivation ids to 96 bits has one wrinkle worth stating: a decision written
under the old width cites old ids, and a re-derivation under the new width produces
different ones. Recording the scheme in the decision makes a replay correct rather
than lucky, and decisions written before this ADR are historical records rather than
replayable ones. The projection is already safer than the engine here — `derivations`
keys on the tuple `(index_key, fact, rule, via)`, not on the hash — so a collision can
only corrupt one run's in-memory trace, never the stored one. That narrows the blast
radius without removing the reason to widen the hash.

Labels cost a store. The allocation table is small — an identity tuple to a string —
and it belongs to the same artifacts that own the records, so it is committed and
audited like everything else rather than living in a database.

## Validation

- An id depends only on its identity tuple: the same inputs in any call order produce
  the same id, and editing a title, description or value changes no id.
- Label allocation is idempotent: running a producer twice yields the same labels.
- A duplicate label within its scope is rejected, naming both records.
- A property test generates 10⁶ derivations and asserts no duplicate ids.
- Subject normalisation maps `./x`, `x`, `x/` and an absolute in-root path to one id,
  and refuses a path outside the root.

## Related Decisions

[ADR-0031](0031-numbers-name-their-reference-class.md) (records that explain
themselves, which needs a label to cite),
[ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md) (measures keyed by
analyser, the same argument as the producer appearing in a fact id),
[ADR-0030](0030-ontology-layers-provenance-and-the-ratchet.md) (layers are named and
frozen, never renumbered).

## Revision History

- 2026-12-15 — created, separating identity from labels and raising hashed ids to 96
  bits.
