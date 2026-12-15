# ADR-0030: Ontology layers — provenance, ordering, and the ratchet as a state machine

**Status:** accepted (2026-12-15). Defines what [ONTOLOGY-LAYERS.md](../ONTOLOGY-LAYERS.md)
has called a layer without ever specifying.

## Context

The thesis is stated and has been for months: the knowledge base is layered, base
layers ship in the bundle, and a sensed layer is induced per input source by its
type. The ratchet is the point — every case starts from the base, senses what is
missing, and commits what it learned as a reviewable layer.

The artifact does not carry any of that. `Ontology` is one document with shape
fields, `priors`, `exemptions` and `problems()`. A convention a person stated and a
convention a model induced are the same bytes. Nothing records which layer a
statement came from, nothing orders layers against each other, and nothing
distinguishes a statement that was ratified from one that was guessed.

That is the failure rule 9 exists to prevent. The factory's claim is that it commits
what it sensed *after review*; an artifact that cannot tell "committed" from
"inferred" cannot support the claim, and a reader has no way to check it.

## The decision

**1. A layer is a named unit with provenance.**

```json
{ "name": "python-project", "kind": "shape",
  "provenance": { "from": "sensed", "source": "pyproject.toml",
                  "sensor": "adopt 0.1.0", "at": "2026-12-15T…" },
  "status": "proposed",
  "statements": { … } }
```

`kind` is one of `shape`, `conventions`, `priors`, `measures`, `exemptions`. `from`
is one of three, and they are not interchangeable:

| Provenance | Who wrote it | May it judge? |
|---|---|---|
| `base` | the signed bundle | yes, always |
| `stated` | a person, by editing the artifact | yes |
| `sensed` | a sensor or a model, from an input source | only once `status` is `ratified` |

**2. Layers are ordered by specificity, and the order resolves conflicts.** Base
first, then sensed-per-type, then stated-per-repository. The more specific layer
wins for the same statement, and a `stated` layer always wins over a `sensed` one.
The order is total and deterministic, so `problems()` can report a contradiction
between two committed layers rather than a resolver silently choosing.

**3. Nothing sensed acts until a person ratifies it.** A sensed layer enters the
artifact as `proposed`. The engine may read a proposed layer to *report* it — a page,
a calibration report, a suggested extension — and may never read it to judge. This
is the ontology-extension rule already in force for a single run, lifted to the
artifact: a model proposes, a person commits.

**4. The ratchet is a state machine on the layer, not a rebuild.** `proposed` →
`ratified` (records who) → `retired` (records why). A retired layer stops acting and
is never deleted, so a verdict that once relied on it can still explain itself. A
status change is an edit to the artifact, which means it is committed to git like any
other decision.

**5. `problems()` becomes cross-layer.** It reports, at minimum: a committed layer
contradicting another; a sensed layer with no source; a source that no longer exists
(the repository moved, the file went away); a statement whose kind does not parse; a
rule that references a measure from a layer that is still `proposed`; and a `stated`
layer that claims a `sensed` provenance or the reverse.

**6. The document is a projection of its layers.** `layers[]` is authoritative, and
the flat fields readers already use are the resolved view over committed layers. A
version 1 ontology, which has no `layers`, loads as a single `base` layer — which is
what it always was.

## Consequences

`facty adopt` stops being a writer of "the ontology" and becomes a producer of a
proposed layer, with the report it already writes being the review of that layer.
A person ratifies, and the ratification is a git commit that names them.

The gate gains the sentence it could not previously say. Today a missing runner reads
as a problem with the document; after this it reads as *which layer was expected,
which was missing, and whether anyone ever ratified it*, which is the difference
between "we never measured this" and "this repository has no test runner".

The dashboard's ontology page becomes a provenance view: statements grouped by layer,
with what was sensed and what a person accepted visibly distinct. That page is the
only place an operator can audit the ratchet without reading JSON.

The cost is real: every ontology reader goes through layer resolution, and a loader
that resolves differently from the engine would be a new way to disagree. The resolved
view has to be produced by the same code that `problems()` validates against, which is
the same discipline `facty-serve` already follows by depending on `facty-store`.

## Validation

- A proposed layer changes no verdict: the gate produces an identical decision with
  and without it in the artifact.
- A `stated` layer overrides a `sensed` layer on the same statement, and the trace
  names the layer that won.
- A rule referencing a measure from a `proposed` layer is rejected by `problems()`.
- A retired layer stops acting, and a decision that used it still replays.
- A version 1 ontology loads as one base layer and `problems()` reports nothing.

## Related Decisions

[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md) (the substrate),
[ADR-0029](0029-condition-vocabulary-atoms-operators-measures.md) (measures are
declared in the ontology, which is why provenance has to reach them),
[ADR-0006](0006-bundle-trust-spine.md) (base layers arrive signed),
[ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (a claim whose falsifier was
never evaluated is `unproven`), and
[ontology-extension-2026-12-13.md](../research/ontology-extension-2026-12-13.md) (the
run may propose an extension, never accept one).

## Revision History

- 2026-12-15 — created, defining provenance, ordering and the ratchet as a state
  machine.
