# The neurosymbolic reasoning layer in the wild: auto-ontology and polycog

**Why this note (2026-11-30):** two external projects landed on facty's
thesis from different directions within days of each other. NVIDIA
shipped [auto-ontology](https://github.com/NVIDIA/auto-ontology)
(18k stars), and [Polycog](https://polycog.ai) is building
[cognition](https://github.com/polycog/cognition), a direct conceptual
neighbour. This note maps both against facty, lists what is worth
borrowing as ideas, and records the license posture for each. No code
from either project is used or copied; polycog's core is fair-source
and off limits.

## NVIDIA auto-ontology (Apache-2.0)

A Python framework that drafts an ontology over enterprise databases
(schemas, metadata, query history), reconciles definitions across
systems, and serves the ontology to agent harnesses through MCP, CLI,
and API. First use case: text-to-SQL analytics. It leads two public
leaderboards (BIRD-Interact, BEAVER) and states its measurement
philosophy plainly:

> Judge an ontology by the lift it gives agent answers over the same
> agent without it: higher accuracy, with fewer tool calls and tokens.

That is facty-bench's design — the same model, with and without the
symbolic layer, scored on real cases. Two conclusions:

1. **The category is validated.** NVIDIA's thesis is that reliability,
   not capability, gates agentic analytics, and the ontology is the
   reliability layer. Facty's thesis for software decisions is the
   same shape: the verdict path is deterministic, the ontology is the
   ground truth, the LLM senses and drafts.
2. **The measurement philosophy converging independently is a strong
   signal** that "lift over the same agent without it" is the right
   way to sell the layer. The fork-corpus head-to-head
   ([fork-replay-2026.md](fork-replay-2026.md)) already reports in
   exactly that shape.

What facty shares with auto-ontology, and what to borrow:

| Their element | Facty today | Worth borrowing |
|---|---|---|
| Certification as a first-class ontology element ("Should I use it?") | calibrate + PR review of the ontology, but no explicit certified state | an explicit certified/reviewed flag per ontology element — the signed-bundle story gets a per-element granularity |
| `check_answerable` with a numeric coverage score before any attempt | "unproven" verdict, binary | a coverage score on unproven: how much of the changeset the ontology actually reaches |
| "keeping an inferred link only when the data confirms it" | executed checks beat narrated checks (ADR-0015) | nothing — validation, and good company |
| The Learn loop: certified corrections fold back into the ontology | calibrate iterates; usage does not fold back automatically | a small future step: rejected-by-human verdicts feed the next calibrate run |
| Ossie (Apache open standard) for semantic-model portability | signed bundles, own format | watch-item: adopt an exchange standard if one emerges for decision ontologies |
| Public leaderboards (BIRD-Interact, BEAVER) | facty-bench, self-published | facty-bench could position itself as the public eval for verdict tasks — no standard leaderboard exists for changeset-validity decisions |

Their six-question frame for ontology elements (meaning, location,
connection, calculation, lineage, certification) is a good design
vocabulary; facty's ontology answers the software cut of it (source,
tests, config, conventions, priors).

## Polycog cognition (FSL-1.1-ALv2)

A "neurosymbolic reasoning foundation for autonomous agents" — a
System 2 harness over System 1 models. The core library is
[fair-source](https://fsl.software) (free except for competing use,
converts to Apache-2.0 two years after each release), so: ideas only,
no code, no API mimicry. Two PhD founders, research-stage (11 stars,
active development, a Zenodo DOI — an academic orientation).

Their platform map is facty's architecture with different names:

| Polycog | Facty |
|---|---|
| WorldGraph: typed, persistent domain knowledge (concepts, relations, axioms) | the TerminusDB case pack: ontology + rules + constraints, committed and PR-reviewed |
| Rules with conditions and consequences | the forward/backward-chaining rules engine |
| Orchestration Directives: declarative policies from experts' mental models | the signed pipeline (ADR-0010), the interview, the pack |
| Causal provenance: every decision traced, deterministic lineage | the derivation trace: fact ← rule ← facts; Turn docs; byte-identical replay |
| "Constraints baked into the reasoning loop, not a post-hoc filter" | R9 runs before sensing (ADR-0016); the gate fails closed |

Their demos are facty's investigation families, one by one: legal
eligibility adjudication, incident triage under policy, payment
policy, logistics cost estimation. That is demand-side evidence for
[INVESTIGATION-TYPES.md](../INVESTIGATION-TYPES.md) — the verticals
facty was built for are the ones others reach for when they need
trustworthy decisions.

Two things they have that facty does not show yet:

1. **An explicit planner** (`SearchPlanner`, STRIPS-style, cited to
   1968): algorithmic action sequencing to a target state. Facty has
   abduction and discriminating tests; a planner would matter for
   use cases where the verdict must come with a remediation or
   next-action plan (incident response, remediation planning). A
   future pack-factory vertical, not a core gap.
2. **A behaviour-diff surface**: "diff behavior across runs" as a
   product verb. Facty replays deterministically, so the diff is
   cheap to add and would make ontology and rule edits auditable in
   exactly the way code diffs are.

What they do not show publicly, and facty does:

- **The factory.** Their knowledge is expert-drawn ("encode your
  knowledge — drawn from experts"). Facty's research → calibrate loop
  induces the ontology from the repo's own history and iterates to
  zero false positive changeset rejections. Auto-ontology has the
  auto-draft half; polycog, so far, has neither half public.
- **Measured lift.** No benchmark, no head-to-head, no false-block
  rate. facty-bench (191/191, four repos, three languages) plus the
  fork-corpus pilot are published and replayable.
- **A production loop.** The review gate merges facty's own PRs
  unsupervised, daily, with public comments and traces.
- **Apache-2.0.** Their core is fair-source; facty is Apache-2.0
  end to end. For the "sell the deterministic verdict, not the model"
  pitch, the license is part of the product.

## What to do with this

Nothing here changes the roadmap; all of it sharpens the pitch. The
borrowable ideas, ranked by value against effort:

1. **Certified state per ontology element** (cheap, aligns with the
   signed-bundle spine, makes calibrate's output inspectable).
2. **A coverage score on unproven verdicts** (cheap; makes the honest
   abstention quantitative).
3. **facty-bench as the public eval** for changeset-validity verdicts
   — the leaderboard position is open, and the fork-replay method is
   the realistic-evidence layer competitors do not have.
4. **Behaviour diff** across runs when the ontology or rules change
   (medium; replay makes it nearly free).
5. **Watch Ossie** for a decision-ontology exchange standard; adopt
   one if it emerges.
6. **Planner**: only if a remediation-planning vertical becomes a
   goal.

The strategic read: NVIDIA validating the ontology-as-reliability-
layer thesis at enterprise scale, and a well-credentialed startup
building the same architecture with facty's verticals as demos,
confirms the direction. Facty's defensible ground is the part neither
shows: automatic knowledge induction from the repo's own history,
measured lift published as a replayable benchmark, and a production
merge loop running on itself.
