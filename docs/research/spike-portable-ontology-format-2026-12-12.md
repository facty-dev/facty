# Spike: a portable, standards-compliant ontology format

**Question.** Should facty replace its ontology with a standards-compliant format —
Apache Ossie's, JSON-LD with schema.org, or OWL 2 with SHACL — so that
heterogeneous target repositories, and other tools, can read and write what facty
knows, without giving up deterministic, offline, signed artifacts?

**Result.** Partly, and not where the question points. Three documents are called
"the ontology" in this repository and they need different answers. The
*conventions* a standards document follows are adoptable now and cheap: a closed
root, a version pin, namespaces, an open annotation bag. Adopting RDF — or Ossie's
nouns — is not, and the reasons are structural rather than a matter of effort.

**Settled the same day (PO, 2026-12-12):** standards interop is out of scope. The
rules engine reading the abductive data model, with Postgres as the relational view,
is what matters; the format question closes here. Recorded in
[ADR-0021](../adr/0021-orchestration-schema-postgres.md). Read the rest of
this note as evidence for that decision rather than as a roadmap.

The finding that changes the shape of the answer: facty's fact is already a triple.
`{subject, predicate, value, confidence, source, observedAt}` is a statement with
provenance. What it lacks is not an RDF stack but **names**. `subject: "matter"`,
`predicate: "intake"` are unqualified strings, and the engine matches predicates as
strings, so an IRI is representable today with no parser. Namespacing is a small
change; a format migration is not.

## First: three documents, one name

| Document | What it says | Read by |
|---|---|---|
| `.facty/ontology.json` | where source, tests and config live; which tokens count as assertions; what a well-formed change to *this* repository looks like | the gate, the run loop, the hooks, the dashboard: 37 references in Rust |
| `bundles/*/pack/*.json` | facts, rules, hypotheses, constraints — the knowledge a domain is judged with, `@type`-tagged, signed | the engine, `selftest`, the authoring loop |
| `strategy/tree.json` | the outcome, the problems, the bets, the slices | the CLI, `facty run`, the dashboard |

"Portable ontology" means a different problem for each. The interop question only
has an answer per layer, and most of its value is in the first.

## What the port dropped

`.facty/ontologies/` holds eight documents written by the Python-era induction —
express, jsdom, nest, jquery, kubernetes, fastapi, one pilot, and one of facty's
own. Their keys are `repo`, `source`, `tests`, `config`, `build`, `rules`,
`exemptions`, `commit`, `priors`. The Rust `Ontology` struct keeps four of those and
adds `other`; nothing in `crates/` names `priors`, `exemptions` or `observed_rate`.
The richer half is read by no code, kept only because the gate corpus loads one file
for its path patterns.

What is in the dropped half, from `expressjs-express.json`:

```json
"priors": [
  { "convention": "dependency-bump PRs change package.json only (no source, no test files)",
    "observed_rate": 1.0, "sample_size": 3, "source": "merge-history (PRs #7580, #7565, #7563)" }
],
"exemptions": [
  { "condition": "docs-only changes are merged without tests",
    "source": "PR #7529 (Readme.md only)" }
],
"commit": { "format": "conventional commits '<type>(<scope>): <subject>' …",
            "source": "merge-history (15 recent merged PR titles)" }
```

That is an abductive artifact: a claim, a rate, a sample, and the evidence that
supports it. It is also untyped prose — `observed_rate` has no schema, `condition`
is a sentence no engine can evaluate, and nothing versions the document that holds
it. So the format question is not only "can another tool read this". It is that
facty's induced knowledge has outgrown a struct with four glob fields, and the port
dropped the part it could not carry.

One consequence is already visible in this repository's own session greeting:
`facty-dev-facty.json` is one of those Python-era documents, it says the source tree
is `src/**` and the tests are pytest, and the gate corpus loads it as a fixture. The
conventions the gate actually judges this checkout with are in `.facty/ontology.json`,
which `adopt` wrote in Rust. Two documents, same name, different eras — which is the
clearest argument for a version field that makes the era explicit.


## What Apache Ossie actually is

Read 2026-12-12 from the spec and the schemas (URLs in
[deps-log.md](deps-log.md)). Formerly Open Semantic Interchange, renamed and
entered the Apache Incubator in 2026.

- **Format:** YAML or JSON, validated by JSON Schema draft 2020-12
  (`ontology/ontology.json`, `mapping.json`, `core-spec/ossie-schema.json`). No
  JSON-LD, no `@context`, no Turtle. No OWL, SHACL or RDFS anywhere.
- **Closed root:** `additionalProperties: false`, so an unknown key is an error
  rather than a silent typo. Top-level keys are `version`, `name`, `description`,
  `ai_context`, `requires`, `concepts`, `prefixes`, `ontology_mappings`
  (deprecated), `annotations`.
- **Concepts and relationships:** a concept is `name`, `type`
  (`EntityType` | `ValueType`), `description`, `extends`, `derived_by`,
  `identify_by`, `requires`, `relationships`, `iri`, `annotations`. A relationship
  is `name`, `description`, `multiplicity`, `roles`, `derived_by`, `requires`,
  `verbalizes` (required), `iri`, `annotations`.
- **Rules are SQL:** `requires` and `derived_by` are strings typed as "ANSI SQL
  expression", parsed by an ANTLR grammar (`OssieExpression.g4`, dialect
  `OSSIE_SQL_2026`) that excludes `SELECT`/`FROM`/`WHERE`. A consumer needs a SQL
  engine to judge one.
- **Metrics are not in the ontology** — they live in the core semantic model, next
  to `datasets`.
- **Versioning:** per-document `version`, pinned by `"const": "0.3.0.dev0"` in the
  schema. The spec is pre-1.0 (core 0.1.1; the ontology layer unreleased), and its
  changelog is a list of breaking renames.
- **No signature field.** The root rejects unknown keys, so a signature cannot live
  beside the content in the document.
- **The nouns are analytics:** a repository-wide search for "test framework",
  "assertion" or "codebase" in the Ossie repository returns nothing. It describes
  customers, orders, salaries.

`opensemantic.com` is an advocacy site (its footer names Entropy Data) for Ossie
plus the Bitol data-contract specs. Its useful claim is a workflow rather than a
vocabulary: "semantics as code … keep ontologies … as YAML files in Git. Changes go
through pull requests and reviews, CI validates them against the JSON Schemas."

## The three properties RDF breaks

| Property facty relies on | What RDF does to it |
|---|---|
| Offline replay: the same bytes give the same verdict, with no network | JSON-LD expansion dereferences a `@context`. Vendoring one pins it, but a one-line context edit silently redefines every term below it, and the diff looks trivial |
| Byte-level signing: bundle v2 hashes each file and signs a canonical manifest | Hash-then-sign needs RDFC-1.0 canonicalization first; blank nodes are renumbered per parse, so two logically identical documents are two different byte strings |
| Reviewable diffs | Turtle round-trips renumber blank nodes, and a context edit changes meaning everywhere while reading as one changed line |

None of the three is a preference. Each is a property the current design already
sells, and all three would have to be rebuilt around whatever canonical form wins.

## The candidates

| | Format | A reader must implement | Signing and diffs | Rust | Fit for a code repository |
|---|---|---|---|---|---|
| **Ossie conventions** | YAML/JSON, closed root, JSON Schema 2020-12 | `serde` + a schema validator | clean lines, no indirection; signature must live outside the document | none official | good *shape*, wrong nouns |
| **JSON-LD + schema.org** | JSON-LD | context processing and expansion, IRI resolution, compaction | context is the fragile part | `json-ld` 0.23.0, `sophia_jsonld`, `oxjsonld` | `SoftwareSourceCode` covers the artifact, no paths or tests |
| **OWL 2 + SHACL** | Turtle | parser, graph store, SHACL engine | reviewable; blank nodes fight round-tripping | `sophia` 0.10.0, `shacl` 0.3.48 | most expressive, heaviest stack |
| **SPDX 3.0** | JSON-LD subset, hosted context | JSON Schema *and* SHACL | normative `signatures`, whole document only | as above | wrong axis: a bill of materials, not expectations |
| **today's flat JSON** | JSON | `serde` | trivial | `serde_json` | exact, and closed |

Rust ecosystem notes for the RDF column (crates.io, read 2026-12-12): `oxrdf`
0.3.6, `oxigraph` 0.5.14, `oxjsonld` 0.2.8, `oxttl` 0.2.6 all published
2026-12-09 from a live repository; `sophia` 0.10.0 family 2026-05-19; `shacl`
0.3.48 is a real validator running the W3C suite. `rio_turtle` 0.8.6 is dead by its
own description ("Unmaintained crate, use oxttl"), and the bare `rudof` crate is
stale while `rudof_lib`/`rudof_cli` are alive.

## What is worth taking from Ossie

1. **A closed root.** A misspelt key fails loudly instead of being ignored, which is
   the same rule the gate applies to a path no tree claims.
2. **A version pinned by `const`.** The schema rejects a document written for
   another version, so an upgrade is a compile error rather than a quiet
   reinterpretation.
3. **Names.** `prefixes` and an `iri` on every concept. This is the whole
   interoperability lever, and it costs nothing at runtime.
4. **An annotations bag** for what a tool wants to record without claiming it is
   portable semantics.
5. **The `requires`/`derived_by` split, implemented as typed facts rather than SQL.**
   "What this concept requires" and "what derives it" are the right two questions;
   SQL is the wrong answer for an engine that must judge offline.

## The proposal

**Two documents, one of them compiled.**

```
facty.ontology.yaml     authored, Ossie-shaped: closed root, version pin,
                        prefixes, concepts with iri + annotations
        |
        |  facty ontology compile     (deterministic, no model, no network)
        v
.facty/ontology.json    compiled: today's shape, plus version, prefixes, iri,
                        and the four things the port dropped — build, commit,
                        priors, exemptions — typed and versioned. Committed.
                        Byte-stable. Signed by the bundle like any other file.
```

Every question this document has to answer is one of six, and each wants a type
rather than a sentence:

| Question | Field | Typed as |
|---|---|---|
| Where does code live? | `source` | pattern + language (today's shape) |
| What counts as a test, and what proves one? | `tests` | patterns + framework + assertion tokens (today's shape) |
| What is not code? | `config`, `other` | patterns (today's shape) |
| How is it built and what runs it? | `build` | `{command, source}` — a command, not a paragraph |
| What is this repository's habit, and how well evidenced? | `priors` | `{claim, rate, sample, source}` |
| What does it let through that the general rule would stop? | `exemptions` | `{claim, scope, source}` |

A `prior` is the one shape no standard offers. Ossie has `annotations` (free-form),
OWL has annotation properties (untyped), SHACL validates whatever you hand it — none
of them says "a claim, a rate, a sample size and the evidence". That is facty's
primitive, and it needs to be first class in facty's document rather than hidden
inside an open bag.

Why a compiled artifact rather than one document: 37 call sites read the flat
shape, the gate's read is on the hot path of every review, and the bundle signature
hashes files. Compiling keeps all three, the way a lockfile keeps a dependency
graph while the authored manifest stays readable. The compiled document keeps every
field name it has today, so the change is a superset and no reader changes.

Migration in five slices, each shippable on its own. The decision of 2026-12-12
keeps the fourth and drops the rest, so list this as the ordering the work would
have taken rather than the plan:

1. **Schema and check.** Vendor `docs/schema/ontology.schema.json` (draft 2020-12,
   closed root, version `const`), add `facty ontology check`, and a test that the
   committed `.facty/ontology.json` validates.
2. **Compile.** `facty ontology compile` from the authored YAML, with a test that
   two runs are byte-identical and that compiling the authored file reproduces the
   committed one.
3. **Namespaces.** `prefixes` in the document, `iri` per concept, and IRI-shaped
   predicate names in packs as an *optional* widening (the engine matches strings,
   so this needs no engine change).
4. **The dropped half, typed.** `build`, `priors` and `exemptions` back in the
   compiled document, each with its provenance, and a gate claim that reads one: an
   exemption that matches this changeset is the cheapest evidence a reviewer can be
   handed, and today no code can see them.
5. **Export, only if a consumer asks.** `facty ontology export --to rdf|jsonld`,
   which is where an `oxrdf`/`oxjsonld` dependency would finally be justified.

**Falsifiers.** This is right only while all four hold, and each is cheap to test:

- Every convention a heterogeneous repository needs fits a closed root. If a target
  repository needs free-form rules to describe itself, the closed root is too tight
  and the annotations bag has to be promoted to a `rules` key with a typed shape.
- The compile is byte-stable across machines and runs, or the "compiled and
  committed" idea fails and the document stays single.
- No consumer needs SPARQL or SHACL. Export is enough when someone reads; it is not
  enough when someone queries.
- A YAML reader can be adopted without going unmaintained: `serde_yaml` is archived,
  and the would-be replacements (`serde_norway`, `serde_yaml_ng`, `serde-saphyr`)
  are forks or new parsers that would each need the reading rule 8 asks for. If none
  of them survives that reading, the authored document ships as JSON against the
  same schema, and the only thing lost is comments.

## What was NOT explored

- SPDX 3.0 field by field. It is a bill of materials: great for saying what a
  release contains, silent on what a change to it should look like.
- RDFC-1.0 canonicalization in detail, and whether an existing Rust implementation
  would make signing an RDF document practical.
- The Bitol specs (`ODCS` data contracts, `ODPS` data products).
- Whether `strategy/tree.json` should get the same treatment. It has the same
  problem (a flat file with no vocabulary) and none of the interop pressure yet.
- NVIDIA auto-ontology's element model, which the
  [earlier spike](spike-auto-ontology-substrate-2026.md) covered as a substrate
  question; this one only re-examines its "Ossie-YAML import" aside.

## Recommendation

**What survives the decision above is one slice, and it is the one that changes a
verdict:** type the knowledge the ontology already learned. `prior {claim, rate,
sample, source}` and `exemption {claim, scope, source}` come back into the compiled
document, and a gate claim reads the exemption that matches this changeset — "this
repository merges docs-only changes without tests, and here is the pull request that
shows it" is the cheapest evidence a reviewer can be handed. That is the rules engine
working with the abductive data model, which is the criterion that matters.

**What is dropped:** the authored YAML, `facty ontology compile`, the schema file,
`prefixes`, `iri`, and the RDF exporter. If a convention from Ossie costs nothing
when a field is next touched — a `version` string, an annotation bag — it can ride
along; nothing waits on it.

**What would reopen it:** a consumer that needs to *query* the ontology, or a
customer who needs SPDX or Ossie on the way out. Until one exists, `export` is a
smaller thing to build than a graph store is to keep deterministic, and this
repository's own record (ADR-0021) puts the effort on typing instead.
