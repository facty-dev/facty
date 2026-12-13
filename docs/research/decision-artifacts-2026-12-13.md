# Where a decision lives

**Date:** 2026-12-13
**Status:** the comment gap is fixed; the commit-side artefacts are proposed, not
built.

A verdict is a document: `Decision` carries the verdict, the reasons, every check
with its counts, the deterministic trace, what the model calls cost, and the
exemptions that explain a change. Three surfaces show it, and until now they
disagreed about how much.

| Surface | Carries | Was missing |
|---|---|---|
| PR comment | verdict, checklist, why-and-remedy, folded trace | the exemptions, the cost, and any locator for the document |
| review card (`/reviews/{key}/{n}`) | all of the above plus exemptions and cost | nothing |
| the artifact | `.facty/reviews/<key>/<n>/record.json` + `diff.patch` | it is machine-local: gitignored, so a clone has no decisions |

The comment renderer was written when the mechanical layer was the whole verdict:
checks and trace. `explanations` and `calls` arrived later and nobody widened it,
and the footer promised "the decision is the run artifact" while naming a file
nobody could find. It now prints the exemption section, says whether the verdict
was mechanical or how many claims it read and at what cost, and points at the
record by path with the exact `facty explain` command.

## Should the decision go into the source tree

Half of it should, and the half matters.

**Not the trace.** It is a derivation over facts and rules — `fact ← rule ←
facts` — and it is *reproducible* from the decision, the ontology and the diff.
Committing it duplicates a computation, which ages badly: the ontology moves, the
trace no longer reflects what runs today, and the copy in the tree quietly
disagrees with the copy that would be produced now. The property worth keeping is
replayability, not the bytes.

**Yes the judgement.** Verdict, reasons, counts, the cost, and the digests of the
three inputs (diff, ontology, decision) are a claim about a commit that a person
or a future tool can check. That is ~1 KB and it belongs with the commit it
judged, for the same reason a commit message does: it survives the forge.

### Three ways to attach it, and the one that fits

| Mechanism | Visible where | Cost |
|---|---|---|
| commit trailer | `git log`, every forge's UI | one line; no structure |
| file in the tree (`decisions/<sha>.json`) | a checkout | grows without bound; needs a retention policy; noise in every diff |
| **git note on the commit** | `git notes show <sha>`; not in the tree | must be pushed (`refs/notes/*`) and nobody fetches it by default |

A note is the git-native way to attach metadata to a commit that already exists,
without rewriting it and without polluting the source. It is also forge-neutral:
GitHub, GitLab and a bare remote all carry it, which matters because the link
problem we just solved for pull requests exists for decisions too.

The recommendation is a note plus one trailer line on the **merge** commit:
`Facty: ready · 6 claims · 2 exemptions · decision sha256:…`. The evaluation
writes the note when it merges and pushes `refs/notes/facty`; the full document
stays the local artifact and the comment. A reviewer reading the commit gets the
one line, a curious one gets `git notes show`, and nobody has to keep a directory
of JSON files in sync with the tree.

## What this needs before it can be built

- A **digest** over a canonical serialisation of the decision. Today the document
  serialises in struct order, which is stable within a build and not guaranteed
  across one; the digest has to be defined before it is printed on a commit.
- `gate-pr --merge` writing the note and pushing it, plus the failure path when
  the remote refuses `refs/notes/*`.
- A decision on whether notes ride the same remote as the branch (they should;
  the merge commit and its judgement belong together).
