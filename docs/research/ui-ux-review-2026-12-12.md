# What the dashboard should feel like: the inspiration review

**Date:** 2026-12-12
**Status:** working note; the screens named here are the ones `crates/facty-serve`
serves.
**Companion:** [product-strategy-ux-2026-12-12.md](product-strategy-ux-2026-12-12.md)
covers the strategy screens; this note covers the verdict and the shell.
**Sources read:** [landscape-2026.md](landscape-2026.md) (NVIDIA auto-ontology,
Polycog cognition), [spike-auto-ontology-substrate-2026.md](spike-auto-ontology-substrate-2026.md)
(their UI, from the boot of their stack), [slop-pr-pain-2026.md](slop-pr-pain-2026.md)
(the maintainer pain we answer), the factory survey in
[ost.md](../discovery/ost.md) (seven repos, 2026-12-02), [vision.md](../vision.md)
§ the BC Civil Resolution Tribunal, [PHILOSOPHY.md](../PHILOSOPHY.md) § reverse
centaur, [PRD-008](../prd/PRD-008-opportunity-solution-tree.md) §9, and
[ADR-0023](../adr/0023-web-stack-laravel-rust-templates.md).

The tree already names this work. OPP-2 is "supervising the agents is a
full-time job", and OPP-2a under it is "no at-a-glance dashboard". Everything
below is in service of that opportunity, so the screens are judged by one
question: does this make a person's attention go further.

## The surfaces we are up against

Seven, in the order they bear on our screens. The column that matters is the
third: what the human actually does there.

| Surface | It optimises for | What the human does | What we take | What we refuse |
|---|---|---|---|---|
| GitHub pull request (the status quo) | the diff | reads code, line by line | the pull request stays the anchor; the verdict links to it | making the diff the first thing on the screen |
| The agent factories (fabro, Fusion, eve, CodeAF, foreman, ai-software-factory, esf) | the run | watches machines, triages station output | CodeAF's needs-you queue; holds as visible states; a record per decision | a kanban of runs as the home screen; a live feed; a graph of the pipeline as the place you start |
| Linear and Jira | the issue | files, drags, closes tickets | density, keyboard, one object per page, quiet chrome | being the tracker (PRD-008 §11); low-level project management anywhere in the product |
| NVIDIA auto-ontology | the ontology element | browses elements, checks certification | a certified or uncertified state per element; a coverage number beside an abstention | their six-element SQL model, and the Next.js console shape |
| Polycog cognition | the reasoning trace | reads the provenance | the trace as a first-class section, not a debug panel | their code (fair-source) and their platform vocabulary |
| BC Civil Resolution Tribunal "Solution Explorer" | the person's problem | answers questions, gets a path | progressive disclosure; a decision readable without the vocabulary | a wizard as the only way through |
| The laravel-rust skeleton | the house template | — | layouts, partials, the `resources/` split, named routes | nothing |

GitHub and the factories share a shape: both put the human in the middle,
between the diff and the merge or between the run and the retry. That is the
reverse centaur, and it is what the maintainers quoted in
[slop-pr-pain-2026.md](slop-pr-pain-2026.md) describe when they say their time
goes to falsifying claims instead of deciding. A surface that leaves the middle
to the engine puts the person at the two ends only: what to build, and whether
what got built is right.

The Solution Explorer is the only precedent in the list that is a *product*
rather than a tool, and it is the only one whose user is not an engineer. Its
lesson is that a decision can be rendered as a short chain of questions with
the evidence attached to each answer. That is the same shape as our tree, one
level down.

## Three rules

1. **The verdict is the object.** A screen leads with a claim in a sentence a
   person can disagree with, then the evidence for it. A number with no record
   behind it does not appear. This is ADR-0024 at the pixel level: claims,
   falsifiers, survivors, and `unproven` as a real answer.
2. **Attention is the budget.** The front door answers "what needs me now" and
   nothing else. Everything that is merely true lives one click away. No feed,
   no counters that only go up, no badge without a number a person can act on.
3. **Two ends, not the middle.** Deciding what to build lives on Strategy.
   Judging what got built lives on Reviews. Runs, worktrees and logs are
   context for those two, shown on the slice they belong to and never promoted
   to the home screen.

## What changes on screen

| Screen | Today | Becomes | The idea it comes from |
|---|---|---|---|
| `/` | a catalog of signed bundles | the needs-you queue: verdicts waiting on a person, slices whose attempt stopped, slices with no pull request yet | CodeAF's queue; PRD-008 §9 |
| `/bundles` | — (was `/`) | the catalog, unchanged in content, moved off the front door | the same, demoted |
| `/reviews` | one table, newest first | the same table split by whether a person is needed, with the settled verdicts counted rather than listed | the queue rule |
| `/reviews/{key}/{number}` | verdict, then why, checks, trace, diff | verdict, then the single action, then what was checked, then trace and diff folded away | Linear density; GitHub anchor |
| `/strategy` | the tree | unchanged in content; the rung ladder reads as a divergence (spike, PoP) and a convergence (PoC, MVP) | the OST's own vocabulary |
| `/ontology` | the pack page | the element set with a stated or missing state per section | auto-ontology certification |

The bundle catalog moving is the smallest change with the largest effect. A
catalog answers "what exists", which is a question nobody arrives with. The
queue answers the one they do.

## What we refuse, and what it costs

- **No live feed on the home screen.** It is the cheapest thing to build and the
  fastest way to become a machine that watches machines. Cost: an operator who
  wants to watch a run must open the slice; the slice page already carries the
  log path.
- **No kanban, no pipeline graph.** A column is a state machine a person
  maintains by hand, and our states are already written by the engine. Cost:
  nothing to drag, so a person cannot reorder by feel.
- **No chart without a source.** A sparkline over an artifact we cannot replay
  is a claim. Cost: slower to read a trend; every number on screen is one we can
  defend.
- **No modal-first navigation.** Links and pages, so a URL is a finding and a
  screenshot can be sent to somebody. Cost: a full page load where an overlay
  would have felt quicker.
- **No colour without a meaning.** Three verdict colours, plus neutral. Adding a
  fourth semantic colour needs a fourth state, not a fourth hex.

## The visual grammar

Implemented in `crates/facty-serve/public/app.css`, which is hand-written and
served as one file; the framework's Tailwind entry stays unused until a build
step earns its place.

- **Shell.** A rail on the left named by question, a page header (section,
  question as the heading, one sentence of constraint), then content at a
  68-character measure. Under 900px the rail becomes a bar. Skip link first in
  the tab order.
- **Type.** System UI stack for prose, monospace only for identifiers, commits,
  paths and counts that align. Four sizes: 30/19/15/13, nothing in between.
- **Colour.** A near-black ink on warm paper, one indigo accent, three verdict
  colours. Dark mode follows `prefers-color-scheme`; every colour is a custom
  property so a state has one definition.
- **Space.** A 4px base with 8, 12, 16, 24, 32 as the steps. Cards carry a 1px
  line and no shadow.
- **Interaction.** Native `details` for anything a person only sometimes wants,
  forms folded until asked for, visible focus rings, no JavaScript for
  navigation. A keystroke for search comes when there is something to search.

## Open questions

- **A coverage number on an abstention.** auto-ontology scores how much of a
  question the ontology reaches before answering. The equivalent here is how
  much of a changeset the ontology touched when the verdict came out `unproven`.
  The data is close to hand; the wording is not yet.
- **A behaviour diff as a verb.** Polycog's "diff behaviour across runs" would be
  nearly free for us, since a replay is byte-identical. It wants a screen of its
  own, and one decision about whether it diffs verdicts, traces, or both.
- **A command palette.** Linear's speed is mostly one keystroke to anywhere.
  Server-rendered pages can carry it with a small script; it should arrive with
  the search it implies, not before.
