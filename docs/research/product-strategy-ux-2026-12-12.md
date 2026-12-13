# How product strategy tooling earns its screen: an OST-oriented review

**Date:** 2026-12-12
**Status:** working note. Built 2026-12-12: evidence on every node, the read-only
view, and the per-bet rung ladder. The rest are ranked and unbuilt.
**Companion to:** [ui-ux-review-2026-12-12.md](ui-ux-review-2026-12-12.md) (the review
and factory surfaces) and [PRD-008](../prd/PRD-008-opportunity-solution-tree.md)
(the tree's contract).

The previous note read the surfaces that judge work. This one reads the surfaces
that decide what work exists, because the dashboard now owns both ends and only
the strategy end is unfinished: `/strategy` shows a tree a person can add to,
and nothing about it has been measured against what product teams already use.

Sources read 2026-12-12, listed here so the claims can be checked:
[Product Talk on OSTs](https://www.producttalk.org/opportunity-solution-trees/),
[Jira Product Discovery views](https://www.atlassian.com/software/jira/product-discovery/guides/views/overview)
and [insights](https://www.atlassian.com/software/jira/product-discovery/guides/insights/overview),
[Aha! strategy](https://support.aha.io/aha-roadmaps/support-articles/strategy/strategy-introduction~7444674143548073697)
and [prioritisation](https://support.aha.io/aha-roadmaps/support-articles/strategy/prioritize-initiatives),
[Productboard drivers](https://support.productboard.com/hc/en-us/articles/360056348954-Use-drivers-and-prioritization-scores)
and [insights](https://support.productboard.com/hc/en-us/articles/360056354514-Link-feedback-to-feature-ideas-via-insights),
[Maze reporting](https://maze.co/platform/ux-reporting/),
[Dovetail highlights](https://docs.dovetail.com/help/projects/highlights),
[Looppanel's comparison of synthesis tools](https://www.looppanel.com/blog/ai-thematic-analysis),
[Figma's list of AI discovery tools](https://www.figma.com/resource-library/ai-tools-for-product-discovery/),
[G2 on ProdPad and airfocus](https://www.g2.com/compare/prodpad-vs-airfocus-by-lucid),
[Aha!'s OST whiteboard template](https://www.aha.io/roadmapping/guide/templates/create/opportunity-solution-tree),
[a JPD OST walkthrough](https://www.holyshift.ai/insights/academy/jira-product-discovery-opportunity-solution-tree),
and the [CraftUp OST builder](https://craftuplearn.com/tools/opportunity-solution-tree).

## Where the tree actually lives

Teresa Torres, who wrote the framework, recommends a whiteboard — Miro, FigJam,
Mural, or paper — and is explicit that the tree is a **thinking tool, not a
planning or presentation tool**. Her warning against over-tooling is the loudest
thing in the source material: a heavy tool turns "what do we still not know"
into "who updates the board".

In the commercial tools the tree arrives as a **template**, not as a data model:
a whiteboard template in Aha! or Miro, a configured project in Jira Product
Discovery, a "links to prioritisation" story in airfocus. The tool underneath
still thinks in ideas, fields and roadmaps; the tree is a shape you draw on top
of it. Dedicated builders do exist (CraftUp is the cleanest), and they are small
single-purpose web apps with collapse, search and export. A newer wave drafts
the tree from interview transcripts (Perspective AI, Koji), which moves the cost
from drawing to correcting.

That matters for us in an uncomfortable way. Facty is the opposite of a
whiteboard: the tree is an artifact, committed, with rules that refuse a bet on
a problem that does not exist. If we are not careful we become the heavy tool
Torres warns about — and the thing that makes us different, that the tree is
executable, is also what makes it expensive to change.

The tree is cheap to change and expensive to get wrong, so the interface's job
is to keep the first half true. Every pattern below is judged on that.

## Who it is for

The audience is one engineer, not a room. The cross-functional team that used to
carry discovery — a product manager beside a designer beside an engineer — is
thinner than it was, and the work has moved to the people who ship. The engineer
who keeps the practice alive now has a software factory that can build a slice,
which leaves the tree and the verdict as the two surfaces that need a person at
all.

That settles a scope question the commercial tools leave open. We are not
building a multiplayer canvas: no cursors, no comment threads, no presence, no
voting. The tree is **represented and tracked**, and the factory is what it
steers. Every affordance below is read by one person at a time, which is why a
read-only view and a printable brief are worth more to us than a collaborative
board.

It also means the departure from Torres is deliberate. She calls the tree a
thinking tool and warns that heavy tooling kills the thinking; we are a planning
tool to some degree, on purpose. The point is not to think harder inside a
whiteboard but to hand a falsifiable slice to an agent and hold the result to
it. Keeping the tree cheap to change is what stops that from becoming the
bureaucracy she warns about, and that is the test every pattern below has to
pass.

## What the four families do

| Family | Products | The UI idea it gets right | The teaching inside it |
|---|---|---|---|
| Whiteboards | Miro, FigJam, Mural, CraftUp | the tree is spatial and cheap: drag a node, collapse a branch, export a picture | thinking over process; the internal tree is messy, the stakeholder copy is clean |
| Discovery backlogs | Jira Product Discovery, Productboard, Aha! ideas | an idea is a record, and customer evidence attaches to it from wherever it lives (Slack, Zendesk, Intercom, a browser highlight) | a claim without an attached insight is visibly weaker than one with five |
| Outcome frameworks | Aha!, ProdPad, airfocus | goals → initiatives → work is the *navigation*, not a report you generate | an item that serves no goal has nowhere to sit |
| Research repositories | Dovetail, Maze, Looppanel, Condens, Notably | a theme links to the exact quote; reports are shareable artifacts, not dashboards | traceability is what makes synthesis defensible, and tag sprawl is what kills it |

The scoring systems cut against the category in an interesting way. JPD's impact
formula, Aha! scorecards and Productboard drivers all converge on one shape: a
custom formula over fields, shown as a matrix or a sorted list. Every source
frames that as replacing subjective debate with "transparent, challengeable
criteria", and none of them claims the number is right — only that it is
arguable. The research tools converge on something else and pay for it: they
make every theme traceable to a quote, then drown in their own taxonomy, with
Dovetail's users reporting that tag proliferation makes search worse as the
repository grows.

## What we take, ranked

Each entry names the screen it changes and what it costs. "Cheap" means a
template and a column, no schema change.

1. **Evidence on the face of every node** (cheap, built). Our tree already carries
   `evidence` per node and the page mostly hides it. JPD, Productboard and
   Dovetail all make the attachment visible at the point of the claim, because
   an unsupported statement should look unsupported. Show the count and the
   first citation on each opportunity and bet, and make "attach evidence" the
   same affordance beside it.
2. **A stakeholder view of the same tree** (cheap, built at `/strategy/brief`). Torres keeps two versions:
   the messy internal one and a clean one for the room. A URL that renders
   statements, signals and evidence and hides forms, proposals and internal
   counts gives us that without a second artifact. Read-only by construction,
   since the dashboard never writes outside a form anyway.
3. **The tree drawn as a tree** (cheap, built at `/strategy/map`). Aha! ships the
   OST as a whiteboard template and CraftUp's builder draws it, because nested
   cards show the statements and hide the shape. Ours is a nested list with
   connectors and native folding: no canvas, so it prints, collapses, and
   renders in a browser with no JavaScript. Absence of evidence is left to the
   status badge rather than repeated on every node.
4. **One list view beside the tree** (medium). JPD's matrix and airfocus's
   modular views exist because a tree is good for reasoning and bad for
   scanning: "which slices are on which rung, with what signal, serving which
   problem" is a table. The data is already in `Strategy`; the view is new.
5. **The ladder on the tree page** (cheap, built). Aha! and ProdPad both put the
   outcome above the roadmap as navigation, and our own stage ladder
   (spike → PoP → PoC → MVP, each diverging then converging) is currently
   visible only inside a slice. A rail per bet, with counts per rung, shows
   where the product has actually got to.
6. **A slice brief worth sending** (medium). Maze's reports and Dovetail's
   highlight reels are the same idea: the synthesis becomes a shareable
   artifact. Our slice page is close — hypothesis, signal, spec, runs, reviews
   — and a print stylesheet plus a permalink would make it the thing you send a
   stakeholder instead of a screenshot.
7. **Capture that meets the evidence** (medium). JPD's Slack app, Zendesk
   links and Chrome extension all exist so that capturing a quote costs one
   gesture in the place the quote already is. Our form asks for a kind and a
   reference. Accepting a URL and resolving the kind would remove the only
   decision a person has to make.
8. **Arithmetic over vibes, if we ever score** (expensive, and refused for now).
   A score has to be a formula over committed facts — evidence count, verdicts
   on the PRs that served it, signal readings — never a field somebody typed.
   Our rule is stronger than the category's: the number must replay.

## How a node enters

The tree has four kinds of node and four ways in, and the split is about who is
allowed to say what rather than about which surface is convenient.

| Surface | What a person does there | What the model may do there |
|---|---|---|
| The dashboard | states the outcome, adds a problem in the words of whoever has it, adds a bet against an existing problem, adds a slice with a signal, attaches evidence, moves a slice's rung, turns the loop | nothing: no handler calls a model, and a proposal only lands as a draft behind a button |
| The CLI | the same edits, for a person at a terminal or a script | n/a |
| `facty strategy interview` | is asked, one question at a time: the outcome, then every problem, then a bet on one of them, then a slice with a signal — widen, choose, widen, choose | nothing; it is a person answering, and each answer is written through the same model methods as the forms |
| `facty mcp` in a harness | — | adds a bet, adds a slice, attaches evidence, derives a spec, evaluates a signal; the tool list in `ops.rs` is what decides |
| An import | a tree that already exists elsewhere | nothing |

The ordering is the point. Intent — the outcome, the problems — enters from a
person, which is why `ost_goal_create` and `ost_opportunity_create` are
`mcp: false` in the registry. A bet or a slice a model proposes is judged by
the tree before anyone sees it, and the pass signal decides, so those two are
safe to expose. That is the same rule the gate follows for changesets.

The interview is the answer to "most people have not heard of an OST": a blank
form asks for a tree, and a conversation asks the questions a discovery
interview asks. It follows the same divergence-then-convergence as the slice
ladder — many problems then one worth a bet, many bets then one to try — and it
writes as it goes, so stopping halfway leaves a valid tree rather than a
transcript.

Two gaps remain, and both are about typing rather than thinking. **There is no
edit.** A statement cannot be corrected from any surface: the store has
`add_*` and no rename, so a typo is permanent and the only recovery is to add a
corrected sibling. **There is no import**, so an adopter with a tree in Miro or
a Confluence page retypes it. The first is a small model method plus a form on
the node; the second is a one-off converter with a committed output, which is
what PRD-008 §10 already describes for this repository's own migration.

## What we refuse

- **The idea portal.** Votes are not evidence, and a vote is the one artifact
  that cannot be replayed. OPP-5 already puts intake out of scope.
- **Score-first prioritisation.** RICE et al. are useful in a tool where the
  number is the product; here the verdict is, and a score would become a second
  authority that cannot be falsified.
- **A tag taxonomy.** Dovetail's own users report that tags multiply until
  search is worse than no tags. Our evidence is typed by kind and referenced by
  id; that is the whole taxonomy.
- **Anything that makes the tree expensive to edit.** Forms stay folded, a node
  is one sentence, and a new bet must name an existing problem — the friction
  that exists is the friction that keeps the tree true.

## What this changes about our own claims

Nothing here changes the data model. It changes the order of work: the cheapest
three (evidence on every node, the stakeholder view, the ladder on the tree)
make the existing screen honest without adding a single field, while a list view
and a brief are the first things that would make it useful to somebody who is
not steering the build.

## Open questions

- **Should a stakeholder view be a URL or an export?** A URL invites a person to
  keep reading and to follow a citation; an export freezes the story. Torres's
  advice is about the room, which suggests PDF, but our citations are live.
- **Does the queue belong on the strategy screen?** A stem with a missed signal
  is work to start, and it appears on `/`. Two places to start the same slice
  is one too many, unless the tree's version is a summary line.
- **How does an insight enter without a portal?** The repository's own
  `evidence/` folders, docs and reviews are the source we already have; the
  question is whether a person can drag one in, or only type its reference.
