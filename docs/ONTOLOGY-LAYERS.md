# Ontology layering and the dynamic verifier

**The thesis, stated whole.** A static compiler verifies code mechanically:
same input, same output, no probabilities. Facty is the same idea made
dynamic and generic — an LLM grounded symbolically, compiling verdicts
about *any kind of project* for the purpose of decision making. The
verdicts are deterministic; the reading of the world is not. That is the
whole architecture.

## The layered ontology

The knowledge base is layered, and the layers are of two kinds:

1. **Base layers — the bundle.** The reasoning capabilities (the
   rules/constraint engine, abduction, the question loop), the artifact
   model (the typed Fact/Rule/Hypothesis/Verdict spine), and domain
   best practices that ship with the pack. These are committed,
   signed, and versioned — the same for every case.
2. **Sensed layers — induced per input source, by its type.** Any new
   input source carries its own characteristics, and the factory
   senses them: a code repository has repo-shaped characteristics
   (source trees, test trees, conventions, merge history); a Python
   project adds Python-shaped ones (frameworks, packaging, idioms);
   a database schema, a compliance policy, a contract corpus each
   bring their own. The base layers describe *how to sense* a new
   type; the sensing adds the type's layer on top. This is the
   ratchet: every case starts from the base, senses what is missing,
   and commits what it learned back as a reviewable ontology layer.

The [factory loop](adr/0017-gate-factory-transfer-protocol.md)
(research → calibrate → gate → replay) is this ratchet made procedural,
and the fork preview
([fork-replay-2026.md](research/fork-replay-2026.md)) is its evidence
layer.

**What auto-ontology lends to this** (ideas, not substrate — see the
[spike](research/spike-auto-ontology-substrate-2026.md) for why not the
substrate): its compile pipeline is the pattern for type-driven layer
sensing — per-type profiling, cross-type linking kept only when the
data confirms it, certification as the human gate. Our factory
implements the same shape for source types it can ingest; the base
ontology carries the per-type sensing recipes.

## The decision domains

The verifier compiles verdicts for decisions. Decisions, not just
reviews:

1. **Merge (the spearhead).** Should this changeset be accepted? The
   measured use case — the review gate, the benchmark, the auto-merge
   loop running on this repo daily.
2. **Planning through experiments.** The OST loop: an opportunity
   solution tree drives development through planned experiments —
   assumptions to test by *building working software* and judging it
   at the top of the test pyramid: API and contract tests, regression
   tests, e2e acceptance with Playwright. The verdict layer treats an
   experiment's test suite as evidence and returns a verdict: did the
   working software actually test the assumption? Same spine, new
   evidence type, new decision.

## Why auto-merge is the spearhead

Agent-driven development floods the review queue: agents open issues,
tickets, and PRs faster than humans can read them, and the human
becomes the bottleneck doing machine-paced drudgework — the
**reverse-centaur trap** ([PHILOSOPHY.md](PHILOSOPHY.md): the human as
the slow, unreliable component of a machine pipeline). Auto-merge
removes that friction from the developer's life. What is left for the
human is the higher-level decision making: *why* something is needed,
whether it serves the ultimate goals, what to build next. The machine
owns the integrity of the changeset; the human owns the intent.

## The format question is closed; the typing question is not

The layers above are layers of *knowledge*; the file they land in is a separate
question, and it is settled: no RDF, OWL, SHACL or JSON-LD. The [portable ontology
spike](research/spike-portable-ontology-format-2026-12-12.md) reads Apache Ossie's
specification and the three standards-compliant alternatives, and finds the useful
part is conventions rather than a vocabulary — a closed root, a version pin,
namespaces, an annotation bag — while the stack itself would cost offline replay,
byte-level signing and reviewable diffs. The decision is recorded in
[ADR-0021](adr/0021-orchestration-schema-postgres.md).

What is left is the part that changes a verdict: the ontology has to *type* what it
learned. Eight induced documents hold priors and exemptions — a claim, a rate, a
sample, the evidence — and no code reads them, because the shape kept four glob
fields.

## The persistence layer is measured, not assumed

The symbolic persistence layer is a substrate claim, and substrate claims are
empirical. Two candidates have since been retired on that basis — TerminusDB with
[ADR-0019](adr/0019-git-system-of-record-ladybug-query-view.md), and LadybugDB's
query view with [ADR-0027](adr/0027-datalog-facts-and-a-rete-shaped-orchestrator.md),
which leaves git as the system of record and entailments as a cache. The bake-off
([persistence-bakeoff-2026.md](research/persistence-bakeoff-2026.md)) holds
everything else equal and measures the alternatives: the auto-ontology element
model, TrustGraph, LadybugDB. Whichever wins on measured grounds becomes config,
not religion — the same rule the model layer already follows.

What a layer *is*, and how a sensed one becomes committed, is specified in
[ADR-0030](adr/0030-ontology-layers-provenance-and-the-ratchet.md).
