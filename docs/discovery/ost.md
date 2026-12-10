# Opportunity Solution Tree — the factory: coding agents under verdict

**Date:** 2026-12-02
**Facilitator:** PO session (chart) + coding agent, collaborative discovery
**Status:** draft <!-- draft | in-review | approved -->
**Version:** 0.1
**Round:** the factory — orchestrate coding agents on any codebase
**Supersedes:** the Pack Studio OST (2026-10-18, held in git history; PRD-007
records that round). Its premises predate the cleanroom pivot (ADR-0005).

ELI5: we are building the thing that watches the robots that write the code.
A person decides what to build. Agents build it. Facty checks the result and
says merge, fix, or abstain — and can show its work. This document is the map
of what has to become true for a maintainer to trust a merge they never
read.

---

## Desired outcome

A maintainer runs coding agents on their own repo through facty and trusts
the merges they did not read. The human stays at the two ends: deciding what
to build, and judging whether what got built is right.

Measured by (every metric maps to a committed, replayable artifact — the house rule):

| Metric | Target | The artifact that proves it |
|---|---|---|
| Gate misses on the seeded-defect corpus | 0, on every adopter repo | per-repo calibration report; names the check that caught each defect |
| False rejections on the merged-PR sample | at most 1 per repo | the `gate-calibrate` report, committed |
| Human attention per merged PR | needs-you queue only; no log-tailing | events stream + the attention audit (ASM-5) |
| Adoption | `facty adopt` on N unseen repos, zero manual ontology edits, first verdict within a week | adopt run records + the ontology PR in the adopter's repo |

Proposed dates (adjust at the PRD gate): dogfood on facty's own repo —
PRs auto-merged through the gate — by 2027-01-31; first external adopter
pilot by 2027-03-31.

---

## The tree

```
GOAL — the maintainer trusts merges they did not read
│
├── OPP-1  "I can't trust what agents produce"
│     ├── 1a  claims without evidence ("tests pass, trust me")
│     ├── 1b  the reviewer is another LLM
│     ├── 1c  no proof the gate can fail
│     └── 1d  verdicts without explanation or unwind
│
├── OPP-2  "supervising the agents is a full-time job"
│     ├── 2a  no at-a-glance dashboard
│     ├── 2b  stuck and working look the same
│     ├── 2c  interventions take ceremony
│     └── 2d  spend and history are invisible
│
├── OPP-3  "adopting the factory is its own project"
│     ├── 3a  it expects a server farm
│     ├── 3b  the ontology needs hand-curation
│     └── 3c  it wants to replace my tools
│
├── OPP-4  "agents run hot"
│     ├── 4a  retry storms and fix loops
│     ├── 4b  concurrent agents stomp each other
│     └── 4c  the plan changes mid-run
│
└── OPP-5  "work arrives as prose; the pipeline is prose"
      ├── 5a  intake: issues and PRDs with no shared shape
      └── 5b  the pipeline order lives in prompts
```

---

## Opportunities

### OPP-1: The maintainer can't trust what agents produce

**What goes wrong:** an agent reports success; the merge decision rests on
that report; nobody can check the claim itself.

**Evidence:** the six-factory survey (2026-12-02, this session; clones and
notes cited below) found an LLM verdict somewhere in the control path of
every one: Fusion's reviewer enum (`APPROVE|REVISE|RETHINK`) routes the
execution graph and its production merge path is an LLM merge agent
(`engine/src/execution/reviewer.ts`, `merge/merger-ai.ts`); eve's reviewer
verdict routes the pipeline; CodeAF's deliverable gate calls an LLM judge
(`internal/revision/judge.go`); fabro's agent nodes self-report `succeeded`
and the model picks the next node; foreman's verifier is another LLM worker;
coleam's merge gate reads an LLM reviewer's verdict enum. Facty's own rule 1
stands against all of these: the engine owns the verdict.

- **Impact:** every merge, on every repo, for every factory. Per
  [verticals.md](verticals.md), the wedge is the reasoning architecture —
  this opportunity is the wedge.
- **Frequency:** every changeset.
- **Source:** PO session 2026-12-02; the six-factory survey; ADR-0003.

Sub-opportunities:

- **1a — claims without evidence.** "Tests pass" with no exit codes, no
  before/after check roster, no artifact cited. Zero results recorded is not
  a pass (coleam's check rule: "zero is not pass").
- **1b — the reviewer is another LLM.** A model judging a model, with the
  same failure modes, in the same control path.
- **1c — no proof the gate can fail.** A gate that has never blocked
  anything has never been tested; trust in it is a guess.
- **1d — verdicts without explanation or unwind.** When the system merges,
  abstains, or loops, the maintainer gets no reason chain, and no way to
  replay the decision after the fact.

### OPP-2: Supervising the agents is a full-time job

**What goes wrong:** watching runs today means tailing logs, `make`
targets, and the audit file. The current web UI prototype lists cases; it
does not show the factory's live state — what is running, what is stuck, what is waiting
for a human, what it costs.

**Evidence:** ADR-0020 names the dashboard as build order #1 and
missing. The survey shows the patterns that work: Fusion's board with
column transitions and an SSE activity feed; CodeAF's control room with a
"needs you" queue; foreman's `inspect` timeline; fabro's `dump` per-stage
detail; coleam's sweeps that abandon stuck laps.

- **Impact:** the PO on the dogfood repo first; every adopter's supervisor
  after.
- **Frequency:** continuously, every run.
- **Source:** ADR-0020; the six-factory survey; the dogfood experience of
  supervising this repo's own agent runs.

Sub-opportunities:

- **2a — no at-a-glance dashboard.** Case states are not visible as a grid;
  lifecycle transitions are not visible as columns.
- **2b — stuck and working look the same.** A run mutating endlessly and a
  run making progress produce the same silence.
- **2c — interventions take ceremony.** Stopping or steering a run should
  be one action at a queue, not a shell excursion.
- **2d — spend and history are invisible.** No per-run, per-model cost;
  no replayable timeline of what the run did.

### OPP-3: Adopting the factory is its own project

**What goes wrong:** a repo owner evaluates the factory and the first
question is how much infrastructure to stand up and how much convention to
hand-write before anything is checked.

**Evidence:** FACTORY-PLAN names the main goal: the auto-sensed ontology
must work with zero manual curation on a new repo. First-shot calibration
already works on the bake-off corpus (jsdom, nest, fastapi). The deployment
shape is one process (ADR-0019: the gateway is the only moving part) plus
Postgres for orchestration state (ADR-0021). The adoption roadmap is: add a
blob, run adopt, watch a week of advisories, flip to auto-merge.

- **Impact:** every potential adopter; the product's growth surface.
- **Frequency:** once per repo, then at every dependency shift.
- **Source:** FACTORY-PLAN; ADR-0019/0021; the adoption roadmap.

Sub-opportunities:

- **3a — it expects a server farm.** Adopters fear a platform to babysit.
- **3b — the ontology needs hand-curation.** The 1980s bottleneck again
  (see the Pack Studio round, OPP-001): if conventions must be hand-written,
  adoption dies in the first week.
- **3c — it wants to replace my tools.** Harness lock-in is adoption
  friction. Agents should be whatever MCP-capable harness the adopter
  already runs (ADR-0010).

### OPP-4: Agents run hot

**What goes wrong:** unattended agents loop on failing fixes, retry past
sense, spend without bound, and occasionally two of them edit the same
files at once.

**Evidence:** Fusion terminalizes retry storms as a named error class with
per-category caps and burn telemetry (`core/src/tasks/retry-storm-error.ts`);
fabro counts failure signatures to abort infinite fix loops; CodeAF ends
nodes on named thresholds (deadline, step budget, no-progress count), never
on a reviewer's judgment; foreman emits exactly one intervention per
assessment; coleam sweeps abandon laps that are stuck (600s) or silent (60
min); fabro's parallel branches share one workspace with no conflict
detection — the flaw worktree-per-case exists to prevent.

- **Impact:** cost and reliability, on every run; the difference between a
  factory that needs babysitting and one that doesn't.
- **Frequency:** any time a run is unattended.
- **Source:** the six-factory survey; the dogfood repo's own retry history.

Sub-opportunities:

- **4a — retry storms and fix loops.** Same failure, N retries, no budget.
- **4b — concurrent agents stomp each other.** Overlapping writes with no
  claimed scope.
- **4c — the plan changes mid-run.** Config edited under a live run; the
  run keeps executing a plan that no longer exists as written.

### OPP-5: Work arrives as prose; the pipeline is prose

**What goes wrong:** a work item is a free-text issue; routing it is a
model's private judgment; and the pipeline itself — what step follows
which, how many retries, when a human is asked — lives in prompts, where
it drifts and cannot be audited.

**Evidence:** eve's pipeline order, its "retry once" rule, and its 2-cycle
cap all live in a natural-language instruction file
(`agent/instructions.ts`); nothing enforces that stations run in order.
Facty already has the counter-model: signed Pipeline/Step config on the
case branch, a deterministic turn dispatcher, per-turn modes
(ADR-0010 §3), and skip-ahead detection over merged assets
([GIT-NATIVE-PIPELINE.md](../GIT-NATIVE-PIPELINE.md)). Per the PO's
framing, discovery strategy is the root of the SDLC: the OST and its PRDs
are the first work items the factory consumes, and they are already typed
assets on branches.

- **Impact:** every work item; the auditability of every routing decision.
- **Frequency:** at intake, and at every step boundary.
- **Source:** the eve survey; ADR-0010; GIT-NATIVE-PIPELINE; PO session
  2026-12-02.

---

## Solutions

Effort: S/M/L. Confidence is high where the machinery behind a solution
already exists and is measured (the gate, the bake-off results, the
ADR-0010 dispatcher); the build work is wiring that machinery into the run
lifecycle.

### For OPP-1 (trust in the product)

**SOL-1-A: Verdict authority in the gate; reviewers are senses.**
Reviewer agents run as sensing: their findings are Facts committed into the
case, with source spans. The gate computes the verdict — merge, fix-loop,
abstain — from exit codes and shape rosters, never from a reviewer's prose.
Unconfigured checks record `skipped` plus a reason, never a pass. A
vanished check is itself a finding. Every verification line cites the
artifact it ran. *(Provenance: Fusion's verification-gate semantics; CodeAF
check rosters; coleam's evidence citations; facty ADR-0015/0016/0018.)*
Effort M · Confidence high — the gate exists and is measured; this wires it
into runs.

**SOL-1-B: Mutation-calibrated gates as a standing discipline.** Per-repo
seeded-defect corpus (smuggled hunks, coverage-accounted edits, convention
breaks) run through the gate's checks; the committed calibration report names
which check caught what. Recalibrate when the repo's checks change. A gate
is trusted only after it has been shown to fail. *(coleam's mutation rig;
facty's bake-off method generalized; the Phase-3 acceptance already stages
the smuggled-hunk mutant live.)* Effort M · Confidence high.

**SOL-1-C: A reason chain per verdict, replayable.** The verdict carries
its derivation trace; replay is a checkout of the case branch; every
human-facing name comes from the reason registry. *(ADR-0019; rule 10.)*
Effort S · Confidence high.

### For OPP-2 (the dashboard)

**SOL-2-A: The dashboard** — ADR-0020 build order #1, reading the
ADR-0021 schema through the ops registry: case grid, verdict feed, live
activity over SSE. The UI borrowings are itemized in the ledger below.
Effort L · Confidence high — it reads existing routes; the UI never sees a
store.

**SOL-2-B: Needs-you as a run state, not a message.** A decision point
without a human and without a default parks the run; it does not guess.
Held and needs-human are first-class states, reachable by policy or by
human, cleared by human. Interventions are ops calls surfaced where the
human already is: a dashboard card and a PR comment. *(coleam's
holds-as-states; CodeAF's stop-don't-guess AskAnswer; eve's in-venue
approval cards.)* Effort S–M · Confidence high.

**SOL-2-C: The run timeline.** Every assessment, intervention, and turn
is an events row; the dashboard renders a run's timeline on demand, each step
linked to its Turn doc. *(foreman's `inspect`; fabro's per-stage `dump`.)*
Effort M · Confidence high.

**SOL-2-D: Spend from the journal.** Every sense call records input,
output, and spend before the answer returns; the dashboard shows per-run and
per-model rollups. *(CodeAF's journal-as-ledger; Fusion's token
accounting.)* Effort S · Confidence high.

### For OPP-3 (adoption)

**SOL-3-A: The auto-sensing ratchet** — FACTORY-PLAN Phase 1 unchanged:
sense (layered recipes) → verify (patterns checked mechanically against the
tree) → calibrate (false rejections on merged-PR history) → iterate
(bounded) → commit (ontology PR, human-certified once). Effort L ·
Confidence high — first-shot results exist on the bake-off corpus.

**SOL-3-B: One process, embedded stores, adoption as a blob.** The
gateway plus embedded Ladybug and the Postgres orchestration schema in one
deployment; the GitHub Action path: add a blob, run adopt, watch
advisories, flip to auto-merge. *(ADR-0019/0021.)* Effort M · Confidence
high.

**SOL-3-C: Harness-agnostic surface.** MCP tools for anything an agent
does; hooks for anything the harness must guarantee; trust decided once on
the signed intake event, never re-derived from model-visible content.
*(ADR-0010 §4, ADR-0018; eve's dispatch-time trust.)* Effort S ·
Confidence high.

### For OPP-4 (control)

**SOL-4-A: Thresholds, not judgments.** Runs end on named budgets —
deadline, step count, no-progress count, spend. Fix loops cap by
failure-signature counting, then abstain. Retries are a taxonomy with
per-category caps and burn telemetry; a storm terminalizes the run with
the underlying error preserved. Repair of malformed LLM output gets its
own bounded budget, separate from step retries. *(CodeAF thresholds; fabro
failure signatures and output-repair budget; Fusion retry taxonomy.)*
Effort M · Confidence high.

**SOL-4-B: Worktree-per-case plus claimed write scopes.** A case is a
worktree (ADR-0019); a proposal claims its files; overlapping claims force
a dependency edge between the two runs instead of a race. Scope legality
is checked when the proposal is decoded. *(CodeAF's WriteScope → Needs
edges.)* Effort M · Confidence high.

**SOL-4-C: Pin the plan; detect drift.** The signed pipeline config is
hashed at run start; a resume that sees a different hash surfaces the
drift instead of silently continuing. The run record carries the
candidate's identity digest (source digest + argv + env), so verification
evidence binds to the exact artifact it tested. *(Fusion's workflow-IR
pinning; coleam's candidate identity.)* Effort S · Confidence high.

### For OPP-5 (intake and pipeline)

**SOL-5-A: Typed intake.** Work items — issues, PRD slices, OST-derived
opportunities — become typed proposals at the boundary: strictly decoded,
schema-checked (an unknown key is a model answering a different question),
scopes validated against the plan. Triage is a closed-set decision: the
model picks from the repo's own vocabulary, and code maps the pick to a
lane; the worst a hostile issue body can do is earn itself a wrong label.
*(CodeAF's Amendment contract; eve's closed-set triage plus pure-code
`laneFor`; ADR-0010's `ranked` mode.)* Effort M · Confidence high.

**SOL-5-B: The pipeline in signed config.** ADR-0010 §3 as decided: signed
Pipeline/Step docs on the case branch, a deterministic dispatcher reading
per-step modes, a Turn doc per turn, skip-ahead over merged assets. The
eve survey supplies the negative evidence: pipeline order in prompts
drifts and cannot be audited. Effort M · Confidence high — decided, not
redesigned here.

---

## The dashboard: UI borrowings from the survey

The web UI prototype (ADR-0011's Svelte static build) showed cases as a
list. The dashboard replaces that surface; the Svelte + shadcn component
kit stays (ADR-0020). Borrowings, each read through the ops registry —
the browser never sees a store:

| Dashboard screen | What the surveyed factories do | What facty adopts |
|---|---|---|
| Case grid | Fusion: kanban columns with `VALID_TRANSITIONS`; CodeAF: lanes per task | the ADR-0021 case lifecycle as columns; verdict chips carry reason-registry names |
| Live activity | Fusion: SSE feed with a sequence cursor | the events table over the SSE watch; deny-by-default metadata — closed enums and ids, prose only in derived views |
| Needs-you queue | CodeAF: "needs you"; coleam: held/needs-human as states | a first-class run state; interventions are ops calls |
| Approval cards | eve: approvals rendered where the human already is (GitHub comments) | the same decision surfaced as a dashboard card and a PR comment, one underlying action |
| Run timeline | foreman: `inspect` replays a run's assessments; fabro: per-stage `dump` | a timeline per run from the events stream, each step linked to its Turn doc |
| Verdict feed | (facty's own; none of the six has it) | verdict + derivation trace per merge, human-readable names first |
| Cost view | CodeAF: journal-summed spend; Fusion: per-model rollups | spend journaled before the answer returns; per-run and per-model rollups |
| Calibration view | coleam: "which check caught it" report | the per-repo calibration report as a dashboard artifact |

---

## Assumptions and experiments

| ID | Assumption | Experiment | Measurement | Pass signal | Status |
|---|---|---|---|---|---|
| ASM-1 | The auto-sensed ontology is usable with zero manual edits on unseen repos | FACTORY-PLAN Phase-1 acceptance: adopt N unseen repos from the fork-replay corpus | false-rejection rate; ratchet iteration count per repo | ≤ 1 false rejection per repo, bounded iterations, zero hand edits | pending (corpus + `research` machinery exist) |
| ASM-2 | The gate fails when it should, and names the check | Mutation calibration per adopter repo: seed the defect corpus, record the catching check | escapes per corpus | zero escapes; report committed | pending (bake-off + fork corpus are the seed) |
| ASM-3 | Symbolic supervision matches or beats LLM-judge supervision at spotting bad runs | Replay recorded dogfood runs plus a seeded stuck-run corpus through both policies: rules over run facts vs probability predicates | detection latency; false alarms; explanation quality | parity or better on latency and alarms; explanations carry reason-registry names | pending |
| ASM-4 | Reviewer findings, as facts, are load-bearing for the gate | FACTORY-PLAN Phase-3 acceptance: two-agent run, reviewer senses, gate decides, smuggled-hunk mutant seeded live | gate blocks the mutant; findings traceable in the derivation | the mutant is blocked with a committed trail | pending |
| ASM-5 | Supervisors actually look at the dashboard | Dogfood attention audit: needs-you dwell time; interventions per 10 merged PRs; log-tailing incidents | queue dwell; intervention counts and locations | interventions happen at the queue, not in terminals | pending |
| ASM-6 | Closed-set triage covers real intake | Route facty's own issue and PR history through the closed-set router | escalation rate; misroutes | most items route without escalation; misroutes are explainable | pending |
| ASM-7 | Worktree-per-case runs wide on one machine | Concurrency run on this repo: N parallel cases with induced scope overlaps | throughput; forced dependency edges; stomps | zero stomps; overlaps become edges | pending |
| ASM-8 | One process holds factory load | Churn test: orchestration schema under N active runs; SSE feed latency; Ladybug rebuild at open | event latency; rebuild time | rebuild in seconds (8s bulk-load measured); feed under 1s | pending |
| ASM-9 | The SDLC run kinds ride the case machinery with no bespoke per-phase pipeline code | Run this round's first PRD through the factory as a `prd` case: `sdlc/prd/<slug>` branch, decision agent drafts, PO gate as needs-you, merge materializes, skip-ahead fires the next phase | recorded ops calls, Turn docs, gate records; count of phase-specific special cases in the orchestration loop | the PRD lands through ops calls and gates with a full mode trail; no phase-specific branching beyond the signed pipeline config | pending (needs Phase 3) |
| ASM-10 | An OST-sensing layer produces a usable seed discovery tree from a repo's own history | Run the discovery recipes on facty's own repo; compare against the hand-authored OST (this round) | recall against the hand-authored opportunities; citation-check rejection rate; PO judgment on novel candidates | every accepted candidate passes citation checks; at least half the hand-authored tree is rediscovered (proposed bar); the PO keeps some novel candidates | pending (needs the Phase-1 recipe families) |

---

## Recommended path

The FACTORY-PLAN phase order stands; this OST feeds it rather than
reopening decided ADRs. Smallest slices first within each phase:

1. **Phase 1 — auto-sensing** (the main goal, substrate-independent):
   the ratchet driver, mechanical validators, calibration as the
   convergence signal. ASM-1, ASM-2, and ASM-10 run here; their artifacts
   are the first calibration reports and the first seed OSTs.
2. **Phase 2 — substrate migration** (ADR-0019's open items): the
   production adapter, worktree-per-case in the ops layer, the query
   payload swap. SOL-4-B's foundation.
3. **Phase 3 — the orchestration engine** (ADR-0021's schema and the loop):
   runs/agents/cases/events tables, typed intake (SOL-5-A), thresholds and
   scopes (SOL-4-A/B), the supervisor loop as rules over run facts, gate
   wiring (SOL-1-A). ASM-3, ASM-4, ASM-6, ASM-7, and ASM-9 run here.
4. **Phase 4 — the surfaces**: the dashboard (SOL-2-A), the waiting
   queue (SOL-2-B), timelines and spend (SOL-2-C/D), schema-driven
   artifact views, `facty adopt` packaging. ASM-5 and ASM-8 run here.

Then the external adopter pilot, and the auto-merge flip on the dogfood
repo — in that order, because the flip is only honest after ASM-2 is green
on the calibration corpus.

This OST is upstream of the PRDs: the PRD phase for this round derives
from the solution set above (the orchestration engine and the dashboard
are the first two PRD candidates), through the git-native pipeline as
usual.

---

## The SDLC as the factory's own pipeline

The orchestration model is work-kind-agnostic by construction: a case is
a worktree with a signed pipeline, runs over it, and verdicts. Nothing in
that shape is specific to code. The OST-driven SDLC rides the same
machinery — the git-native pipeline already models the phases as branches
(`sdlc/ost|prd|bdd|impl/<slug>`) and merges as materializations; the
orchestration model gives them runs, gates, and verdicts.

| SDLC piece today | Orchestration-model piece |
|---|---|
| An OST round (`docs/discovery/`) | a `discovery` case: branch `sdlc/ost/<slug>`, the decision agent drafts in free/ranked mode with Turn docs, the PO gate is a needs-you state |
| Opportunity (OPP-n) | a typed work item with evidence and a target metric — a backlog entry the scheduler draws from |
| Solution (SOL-n-x) | a proposal in the Amendment shape (SOL-5-A): strictly decoded, validated against the live plan |
| Assumption (ASM-n) | an experiment run whose pass signal is a deterministic predicate over the measurement artifact |
| Phase branch + merge | a case carrying the phase's signed pipeline config; the merge is the verdict that closes it; skip-ahead analysis is the transition rule |
| PO / QA human gates | needs-you states (SOL-2-B), cleared by human |
| The docs-only-to-main convention | per-kind gate config: the review gate and prose checks, never the changeset gate |

Design lines that follow:

- **Run kinds** enter the ADR-0021 schema (as `runs.kind` or `cases.kind` —
  exact placement deferred with the rest of the schema): `discovery`,
  `prd`, `bdd`, `impl`, `experiment`, alongside the plain task kind. The
  FACTORY-PLAN Phase-3 lifecycle line generalizes from "task → case" to
  "work item (opportunity, slice, issue, experiment) → case".
- **Phase transitions are verdicts.** Asset-present checks, approval
  checks, and skip-ahead analysis are deterministic rules over the asset
  graph — `deterministic`-mode turns in the dispatcher's vocabulary.
  Drafting inside a phase is `free`/`ranked` mode; the Turn-doc mode trail
  covers discovery work like any other work.
- **The ADR-0021 boundary holds.** The OST and its assets are decision
  artifacts in git, replayable; the runs over them are orchestration state
  in Postgres. Nothing is double-tracked.
- **The DSS vertical arrives as dogfood.** The phase router is rules over
  facts. SDLC management, named as a future vertical application of the
  DSS, lands as the factory's own pipeline rather than as a separate
  product.

The dogfood experiment is ASM-9: run this round's first PRD through the
factory as a `prd` case, end to end, and count what had to be special-cased.

---

## OST sensing as an ontology layer

[ONTOLOGY-LAYERS.md](../ONTOLOGY-LAYERS.md) already names the destination:
decision domain two, "planning through experiments" — the OST loop judged
as a verdict (did the working software actually test the assumption?).
What was missing is where the tree comes from before anything is built.
The base ontology carries that.

**The base layer (the committed, signed bundle) gains:**

- The OST artifact shapes as schema types: Opportunity (statement,
  evidence, impact, frequency, source), Solution (maps to an opportunity;
  effort, confidence, provenance), Experiment (experiment, measurement,
  pass signal) — the shapes this round's OST already uses.
- Discovery sensing recipes — one more recipe family in the Phase-1
  `facty/layers/` deliverable, beside the repo/language/framework
  families: how to read opportunity candidates from a repo's own history
  (closed-issue themes, merged-PR patterns, flaky and failing test
  areas, TODO/FIXME clusters, dependency drift, CI duration outliers,
  doc-vs-code gaps, the convention violations the gate keeps flagging).
- The deterministic quality rules: an opportunity without a checkable
  evidence citation is rejected at induction — the same rule that kills
  convention patterns that match nothing; frequency claims must match
  counted history; every experiment carries a pass signal that is a
  predicate over a measurement artifact.
- The elicitation loop for the human gate: the engine opens Question
  docs to refine the seeded tree at the PO gate — the meta-Facty loop
  from the Pack Studio round, applied to repo discovery.
- The tip-of-the-pyramid entities: **Journey** (a user-visible path
  through the working software), **E2E acceptance** (the journey's
  Playwright test), and the **regression suite** (one test per journey,
  growing with every slice). [ONTOLOGY-LAYERS.md](../ONTOLOGY-LAYERS.md)
  already names the verdict shape — an experiment is judged at the top of
  the test pyramid ("did the working software actually test the
  assumption?"). With these entities in the bundle, that judgement runs
  on every codebase facty develops: a slice's definition of done
  includes its journey's test, and an experiment's pass signal can be a
  passing journey.

**The sensed layer (per repo) populates it:** `facty adopt` senses the
standard layers (repo, language, framework: the ConventionRules the gate
enforces) and then a discovery layer — opportunity candidates in OST
shape, each citing the adopter's own history. The ratchet governs it like
any layer: sense → verify (citations checked mechanically against the
tree and history) → calibrate (would the sensed opportunities have
predicted the work that actually merged?) → iterate → commit. The seed
OST lands inside the adoption ontology PR, human-certified once at the
PO gate; from then on the scheduler draws work items from committed
artifacts.

The division of labor keeps the invariant: the LLM proposes candidates
(sensing); the rules verify citations (deterministic); the human certifies
the tree (the PO gate); the factory executes what was committed. The
methodology is base-layer and signed; the population is sensed, verified,
and certified.

ASM-10 measures it against the only ground truth available: run the
discovery recipes on facty's own history and compare against the
hand-authored OST this round produced.

---

## Sources

- [FACTORY-PLAN.md](../FACTORY-PLAN.md) — the four-phase product plan this
  round discovers above.
- [ADR-0010](../adr/0010-triadic-runtime-parity.md),
  [ADR-0015](../adr/0015-default-review-gate.md),
  [ADR-0018](../adr/0018-harness-invoked-verification.md),
  [ADR-0019](../adr/0019-git-system-of-record-ladybug-query-view.md),
  [ADR-0020](../adr/0020-ops-registry-product-contract-dashboard-factory-window.md),
  [ADR-0021](../adr/0021-orchestration-schema-postgres.md) — the decided
  architecture this OST must not contradict.
- The factory survey (six repos surveyed 2026-12-02, ESF added 2026-12-03;
  cloned and surveyed in the discovery session; detailed notes in the
  session scratchpad):
  - [fabro-sh/fabro](https://github.com/fabro-sh/fabro) — workflows as DOT
    graphs; goal gates; per-node git checkpoints.
  - [Runfusion/Fusion](https://github.com/Runfusion/Fusion) — kanban
    orchestration server; git authoritative over DB rows; verification
    gate as exit codes; retry taxonomy.
  - [vercel-labs/eve-software-factory-template](https://github.com/vercel-labs/eve-software-factory-template) —
    stations behind schema-validated wrappers; closed-set triage with code
    routing; pipeline-in-prompt as the counter-example.
  - [Agent-Field/CodeAF](https://github.com/Agent-Field/CodeAF) — the
    Amendment contract; thresholds not judgments; journal-as-ledger;
    write scopes as dependency edges; the needs-you queue.
  - [thruwire/foreman](https://github.com/thruwire/foreman) — the
    supervisor loop: bounded evidence, named predicates, one
    deterministic intervention; the attached-hooks path.
  - [coleam00/ai-software-factory](https://github.com/coleam00/ai-software-factory) —
    the holdout fence; mutation-calibrated gates; evidence-bound
    verification; holds as states; the two-ends framing.
  - [mitkox/esf](https://github.com/mitkox/esf) (surveyed 2026-12-03) —
    a Go factory on Temporal and CubeSandbox microVMs; deterministic
    verification gates ("the model never declares success"); a DSP +
    decision-model intake whose calibrated sense program carries a
    sha256 identity in every decision, its decision boundaries fit from
    operator labels and never auto-deployed.
- [PRD-003](../prd/PRD-003-agent-orchestration.md) — the gondolin-era
  two-agent PRD. Its premises (gondolin sessions, direct message queues)
  are superseded by ADR-0005/0010; it remains as the historical record.
  - [HarnessMinusMinus](https://arxiv.org/abs/2610.32813) (arXiv 2610.32813v3,
    2026-11-28; Microsoft Research Asia + Tsinghua) — replaces later reasoning
    callbacks with **Executable Decision Graphs**. A decision binds a native
    action and its literal arguments to causal predecessors and a public
    execution guard; **Guarded Decision Reuse** keeps the graph across tool
    transitions and activates nodes whose dependencies and guards hold, and
    **Certified Callback Substitution** executes them through the native
    interface while recording which reasoning callback it stood in for. New
    semantic decisions hand control back to the model. Measured: HumanEval
    Codex holds 90.82% success with tokens/task 66.72k → 47.02k; the DeepSeek
    harness goes 71.43% → 85.71% with 96.28k → 11.62k; on HumanEval the
    DeepSeek harness drops 954 → 415 paid model calls with 147 certified
    bypasses (1.50/task).
    Its discipline is the part we should copy: the **Substitution Paradox**
    holds that a harness saves only when removed reasoning exceeds introduced
    cost *including authorship, routing, extra context and recovery*, and the
    report charges development cost separately, amortized as
    `C_dev / N + episode cost`. It also states plainly that token savings do
    not establish latency or energy savings.
  - [githubnext/projections](https://github.com/githubnext/projections)
    (surveyed 2026-12-10) — "review code changes (without reviewing code)";
    each projection is an **extractor** (static JSON of the system, any
    language), a **comparator** (deterministic; custom rules in CEL) and a
    **renderer** (browser JS). Projections are folders with a declarative
    `projection.json`; the comparator is the part they gate with coverage and
    mutation testing.

- [verticals.md](verticals.md) — the wedge reasoning (the reasoning
  architecture is the differentiator, not another coding agent).

---

## Decision log

| Date | Decision | Decider | Rationale |
|---|---|---|---|
| 2026-12-02 | New discovery round: the factory (coding agents under verdict). The Pack Studio OST is superseded; git history holds it; PRD-007 remains that round's record. The Pack Studio round's `problems.md`/`solutions.md`/`assumptions.md` stay as its historical feeders. | PO (chart) | The orchestration work (FACTORY-PLAN) plus the six-factory survey make this the highest-value round. Product discovery is the root of the SDLC (PO framing): the OST is the first asset this round's pipeline consumes. |
| 2026-12-02 | Verdict authority stays with the gate; reviewer agents are sensing (findings are facts). | PO (chart) | Every surveyed factory puts an LLM verdict in its control path; coleam's DECISIONS.md records its own correction from LLM judgment toward deterministic, evidence-checked gates; facty's differentiator is the symbolic verdict (ADR-0003). |
| 2026-12-02 | Adopt contracts from the survey, not runtimes. | PO (chart) | ADR-0010: agents are any MCP-capable harness. The transferable parts are typed seams — Amendment-style proposals, schema-validated station calls, hook outcomes, journal records — not another agent executor. |
| 2026-12-02 | The floor view supersedes the web UI prototype's case list; the Svelte + shadcn kit stays. | PO (chart) | ADR-0020 build order; the surveyed floors (Fusion's board, CodeAF's needs-you, foreman's timeline, eve's in-venue approvals) are better references than the prototype's screens. |
| 2026-12-02 | Outcome dates proposed: dogfood 2027-01-31, external pilot 2027-03-31. | PO (chart) | Proposed in this draft; adjust at the PRD gate. |
| 2026-12-02 | OST-driven SDLC incorporated into the orchestration model: SDLC phases become run kinds on the same case machinery; opportunities, solutions, and experiments are first-class work items; phase transitions are deterministic verdicts; human gates are needs-you states; gate config varies by run kind. | PO (chart) | Discovery is the root of the SDLC, so the orchestration model speaks the root's artifacts natively. The git-native pipeline already models phases as branches and merges as materializations; one orchestration model serves the whole lifecycle instead of separate SDLC machinery. ASM-9 dogfoods it on this round's first PRD. |
| 2026-12-02 | The base ontology gains an OST design-thinking layer: the artifact shapes, discovery sensing recipes, deterministic quality rules, and the elicitation loop. `facty adopt` senses a per-repo discovery layer (a seed OST) alongside the standard convention layers. | PO (chart) | ONTOLOGY-LAYERS.md already names the OST loop as decision domain two; the tree's source was the missing half. Methodology is base-layer and signed; population is sensed, mechanically verified (no citation, no induction), and human-certified at the PO gate. ASM-10 measures it against this repo's hand-authored OST. |
| 2026-12-02 | The web app is one React SPA (React 19 + TypeScript + Vite; Tailwind + shadcn/ui; TanStack Query/Table; React Flow; pnpm), superseding this round's earlier "the Svelte + shadcn kit stays" entry. SPA over the ops registry unchanged; ADR-0011's hard constraints carry over. | PO (chart) | PO direction: no commitment to the current stack; the constraints that matter are SPA plus the current APIs. React + TypeScript maximizes agent-buildability (the factory builds its own UI) and carries the mature bench for the grid and tree screens; the floor app absorbs the prototype's case surfaces (proof tree becomes the verdict view, questionnaire becomes the PO gate). ADR-0022 records it. |
| 2026-12-02 | Motto candidate: **"Good Old Fashioned AI Software Factory"** — sharpened per PO: the GOFAI reference names the *architecture*, not the discovery methodology. It is the neurosymbolic looping harness integrated with the symbolic logic engine — the agentic loop is gated and driven by the deterministic engine (rules, abduction, proofs, verdicts), with the LLM as the senses. The OST is the SDLC *input* methodology that feeds that loop. | PO (chart) | The motto names the runtime differentiator: where the other factories put an LLM loop, facty puts a symbolic engine in the loop (ADR-0003/ADR-0010 — the dispatcher's modes, the supervisor as rules over run facts, the gate as verdict authority). README/tagline adoption remains the PO's call. |
| 2026-12-02 | The tip-of-the-pyramid discipline joins the base ontology as foundational reasoning entities: Journey, E2E acceptance, regression suite — alongside Opportunity/Solution/Experiment — so the discipline applies at runtime on every target codebase facty is used to develop. Every factory slice ships its journey's Playwright test; the e2e regression suite grows per journey. | PO (chart) | ONTOLOGY-LAYERS.md decision domain 2 already made the experiment's verdict top-of-pyramid; carrying the entities in the bundle makes it operational on adopted codebases, not only on facty's own repo. |
| 2026-12-03 | Plain-language names are a hard rule on every surface, not just the UI: the audience for docs, task files, commit messages and PR text is product managers and senior engineers — not LLMs. Private coinages ("floor", "rung", "planted defect") never carry meaning anywhere; the standard industry terms are the vocabulary (the dashboard; checks; seeded defects, i.e. mutation testing). Structured IDs (OPP, ASM, ADR, task numbers) stay as trace keys. The dashboard's copy is renamed accordingly (Floor becomes Overview, Calibration becomes Reliability). | PO (chart) | First user feedback on the dashboard: "nobody knows what floor means"; follow-up: even contributors should not have to learn private metaphors. Extends rule 10 the way it already treats machine codes. AGENTS.md rule 10 records it. |
| 2026-12-10 | Two inspirations join the set, with three adoptions: (1) a resolved decision is a guarded artifact — action, literal arguments, evidence digest, guard — and a changed guard returns control to the model (HarnessMM's EDG discipline, already half-built in Turn docs and the pinned-claim rule); (4) the bench must account for substitution — paid model calls removed by pinned claims and rules against calls spent authoring them, with authoring amortized over the sample, because a rule set that costs more to author than it saves is not a win; (2) the extractor/comparator/renderer split becomes the vocabulary for our three surfaces, with the comparator deterministic by rule and generative only where a human is reading; (3) CEL is recorded as the candidate expression surface for adopter-written comparator rules, not adopted now. | PO (chart) | HarnessMM measures the same substitution facty makes (resolve once, execute deterministically) from the efficiency side; Projections makes it from the review side, and its deterministic comparator plus mutation-tested rules is the closest external statement of our gate's design. Both corroborate existing choices rather than redirecting them; `cargo-nextest` and comparator mutation testing noted as later corroboration. |
| 2026-12-10 | Public MVP rides on the Rust port; the roadmap is [roadmap-mvp-rust.md](roadmap-mvp-rust.md). MVP scope: adopt, gate, calibrate on real merged PRs, shadow mode, auto-merge, replay. The dashboard and hosted surfaces follow the release. | PO (chart) | The Rust port changed the cost of the adoption path (one binary, no database, 206 s of Python acceptance becomes milliseconds). Sequencing the release around the merge loop ships the differentiator first; the dashboard is the largest remaining slice and does not block a maintainer trusting a merge. |
| 2026-12-03 | ESF (mitkox/esf) joins the inspiration set, and three of its patterns are adopted: (1) sense-program identity — every LLM assessment records the sensing program's digest, so Turn docs gain the sense-program version and replay knows which program produced what; (2) calibrated intake — the PO gate's certify/reject labels fit the typed-intake program's decision boundaries, and the calibrated program commits as a versioned artifact, never auto-deployed (feeds the Phase-1 discovery recipes and ASM-6); (3) decision-shaped sense output fails closed when its evidence fields are missing. | PO (chart) | The PO flagged ESF's DSP + decision-model use as sharing facty's approach. The survey confirms its intake is our `ranked` mode one step further along: the sense program itself becomes a calibrated, versioned artifact. Its verdict discipline (exit codes only) matches the six-factory finding. |
