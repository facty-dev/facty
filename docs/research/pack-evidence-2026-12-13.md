# Evidence is typed and scoped; a count is a question

**Date:** 2026-12-13
**Status:** the catalogue change it describes is in `crates/facty-serve/src/catalog.rs`;
the provenance gap at the end is not built.

The bundles page listed `ontology-facty-dev` with **0 evidence**, which is true
and misleading in the same line. The column counted files under
`bundles/<id>/evidence/`. An ontology pack holds none of those and never will:
its content is the shape a change is judged against, not the material of a case.
A zero in that column reads as an empty pack when the pack is doing the most
work of any in the repository.

## What we already say about evidence, and where it was not applied

The model has the answer and the catalogue ignored it. Evidence is a typed
record — `fact`, `pull request`, `decision`, `incident`, `document` — attached to
a specific node: the outcome, a problem, a bet, a slice. Two things follow, and
neither is a count of files:

- **Kind.** A pull request that a maintainer merged is evidence that a
  convention holds. A customer complaint is evidence that a problem exists. An
  incident is evidence that a constraint was missing. They are not
  interchangeable, and a total over them says nothing.
- **Scope.** Evidence answers a question that belongs to one node. What
  supports "this problem is real" (interviews, support volume) is not what
  supports "this bet is feasible" (a spike, a cost estimate), and neither is what
  confirms "this slice worked" (its pass signal, measured).

So a count is only meaningful against a question, and the catalogue was asking
none. Its question is *what is in this pack*, and the honest answer depends on
what the pack is for.

## The three pack kinds, in the order an SDLC meets them

| Kind | When it is used | Its substance | What "evidence" means for it |
|---|---|---|---|
| **ontology** | every change, before anyone asks | the shape of the repository: source and test trees, config patterns, measured habits, exemptions | its **provenance**: the merged pull requests it was induced from, and how it calibrated against them |
| **domain** (case pack) | when a case is opened | rules, constraints, hypotheses, and the case's own material | the **case's evidence**: documents, transactions, messages, incidents |
| **demo** | when somebody is being convinced | a domain pack plus fixture evidence and an expected verdict | the **fixtures**, one of which states the verdict the pack must reach |

That is why one column cannot serve all three. The catalogue now prints the
substance in each kind's own unit: a domain pack "11 evidence files, 3 fixtures,
one states the expected verdict"; an ontology pack "conventions", qualified by
`rust · cargo test · 20 config patterns · states enough to judge a change`.

## The index question

"Do we not track the significant code elements the ontology names?" We do — in
the ontology, and that is the point. The ontology is not an index of files; it is
a set of claims about how this repository is shaped, and the gate is what turns
those claims into evidence about a particular diff. Code counts as evidence only
against a claim ("a source change with no covering test is unaccounted for"),
never on its own. Building a file index and calling it evidence would be exactly
the move the philosophy doc warns about: activity mistaken for support.

## The gap this leaves open

An ontology pack's most valuable evidence is missing from it: **what it was
induced from.** The calibration run knows (pulls read, blocked verdicts, false
rejections), and that report sits outside the pack. Carry it inside —
`provenance { repo, pullsRead, blocked, falseRejections, at }` — and the
catalogue can say, for the pack that judges every change, "induced from 340
merged pull requests, 0 false rejections". That is an evidence claim a person can
check, in the one place where a zero currently says nothing.
