# PRD-008 — The Opportunity Solution Tree as a Facty artifact model

**Status:** draft
**Author:** decision-agent (PRD phase)
**Date:** 2026-12-11
**Version:** 0.1
**Related:** [PRD-003](PRD-003-agent-orchestration.md) (the run model this
extends), [ost.md](../discovery/ost.md) (the tree that seeds it),
[ADR-0019](../adr/0019-git-system-of-record-ladybug-query-view.md) (why the
tree is git, not Postgres), [ADR-0020](../adr/0020-ops-registry-product-contract-dashboard-factory-window.md)
(the registry these ops join), [ADR-0021](../adr/0021-orchestration-schema-postgres.md)
(the boundary rule this PRD applies to a new store),
[ADR-0023](../adr/0023-web-stack-laravel-rust-templates.md) (the surface
that renders it).

---

## 1. Overview

### What

The Opportunity Solution Tree becomes a first-class artifact model inside
Facty, alongside `Fact`, `Rule` and `Verdict`. Goals, opportunities,
solutions and experiments get ids, schemas, ops and a render surface. Every
run and every pull request can name the experiment it serves.

### Why now

The review gate was built first on purpose. A verdict is only worth
something if it can be attached to an intention, and the substrate that
produces verdicts — diff and patch parsing, the git case store, the
ontology, the reason registry, the decision record — is now in place. The
intent layer above it is the next thing that has to exist, because without
it every merge is judged in isolation and nobody can answer the question
that matters afterwards: *was this the right thing to be building?*

### One-liner

"Every merge names the experiment it serves."

### What this is not

A project planner, a Kanban board, or a roadmap renderer. The tree does not
compete with Linear or Jira. It exists to supply the one input those tools
cannot: a checkable link from a change to the outcome it was meant to move.

---

## 2. Where this sits

Facty is layered. Each layer answers a narrower question than the one above
it, and each was made possible by the layer below.

```
┌──────────────────────────────────────────────────────────────┐
│  Intent         goal → opportunity → solution → experiment   │  ← this PRD
├──────────────────────────────────────────────────────────────┤
│  Orchestration  runs, agents, queue state                    │  ADR-0021
├──────────────────────────────────────────────────────────────┤
│  Judgement      evidence → rules → verdict + trace           │  ADR-0003, shipped
├──────────────────────────────────────────────────────────────┤
│  Substrate      git, diff, patch, worktree                   │  ADR-0019, shipped
└──────────────────────────────────────────────────────────────┘
```

The layers do not swap jobs. Judgement stays deterministic and stays below
intent: the tree says what is worth doing, the gate says whether a
particular change is well-made. A merge satisfies both or it does not
happen.

---

## 3. The artifact model

New types in `facty-model`, with serde derives like their neighbours and
JSON Schema through the existing `schemars` dependency.

```rust
pub struct Goal {
    pub id: String,
    pub statement: String,        // the outcome, in one sentence
    pub measure: Option<String>,  // how the outcome is recognised
    pub horizon: Option<String>,  // when it should be true
    pub status: GoalStatus,
    pub evidence: Vec<Evidence>,
}

pub struct Opportunity {
    pub id: String,
    pub goal: String,
    pub parent: Option<String>,   // sub-opportunities nest
    pub statement: String,        // the problem, as the person feels it
    pub status: OpportunityStatus,
    pub evidence: Vec<Evidence>,
}

pub struct Solution {
    pub id: String,
    pub opportunity: String,
    pub statement: String,
    pub bet: String,              // what we are betting this changes
    pub status: SolutionStatus,
    pub evidence: Vec<Evidence>,
}

pub struct Experiment {
    pub id: String,
    pub solution: String,
    pub hypothesis: String,       // stated so it can fail
    pub pass_signal: PassSignal,
    pub status: ExperimentStatus,
    pub outcome: Option<Outcome>,
    pub evidence: Vec<Evidence>,
}
```

Supporting types:

```rust
pub struct Evidence {
    pub kind: EvidenceKind,       // Fact | PullRequest | Decision | Incident | Document
    pub reference: String,        // a fact id, PR number, decision path, doc path
    pub note: Option<String>,
    pub confidence: f64,
}

pub struct PassSignal {
    pub measure: String,          // what is being measured
    pub threshold: Threshold,     // AtLeast(f64) | AtMost(f64) | Exactly(String)
    pub source: String,           // the committed artifact that carries the value
}

pub struct Outcome {
    pub at: String,
    pub measured: String,
    pub status: ExperimentStatus,
    pub artifact: String,         // where the measurement is recorded
}
```

### Status vocabularies

Kept small and in plain language, because every one of these appears on a
screen a person reads.

| Type | Statuses |
|---|---|
| Goal | `active`, `met`, `paused`, `dropped` |
| Opportunity | `unproven`, `supported`, `validated`, `retired` |
| Solution | `proposed`, `testing`, `adopted`, `abandoned` |
| Experiment | `planned`, `running`, `met`, `missed`, `inconclusive` |

`unproven` and `inconclusive` are borrowed deliberately from the verdict
vocabulary. An opportunity nobody has evidence for and a pull request the
gate could not sense are the same condition, and saying so in the same word
keeps the product honest in one language.

---

## 4. The evidence rule

**Every node carries `evidence: Vec<Evidence>`, and a node with an empty
list renders as `unproven`.** The same visual treatment the gate gives a
pull request it could not sense, applied to a claim about what to build.

The consequence is that the tree can answer "why do we believe this
problem exists?" with artifacts instead of assertion: a fact the sensing
half extracted, a pull request that broke something, a decision record, a
post-incident note. Opportunities that cannot answer it are visible as
unproven rather than assumed, which is the useful outcome either way.

Most planning tools cannot do this because they are not connected to
anything. Facty is already connected to the repository, so the cheapest
possible evidence for an opportunity is a reference to something the engine
already committed.

---

## 5. The pass signal

An experiment states a `hypothesis` and a `pass_signal`. The signal names a
measure, a threshold, and the committed artifact that carries the current
value. The engine evaluates it by reading the artifact and comparing. No
model call, and the same inputs produce the same status.

`docs/discovery/roadmap-mvp-rust.md` already states its acceptance this
way, as criteria with targets and artifacts:

| Roadmap row | Becomes |
|---|---|
| False rejections on merged PRs: 0 over at least 50 PRs | `PassSignal { measure: "false rejections on merged PRs", threshold: AtMost(0), source: "calibration report" }` |
| Seeded-defect catch rate: at least 80% | `PassSignal { measure: "seeded-defect catch rate", threshold: AtLeast(0.8), source: "corpus result" }` |
| Determinism: every merge replays byte-identically | `PassSignal { measure: "replay divergence", threshold: AtMost(0), source: "replay test output" }` |

Formalising that table is the whole trick. The organisation already knows
how to state an outcome and how to prove it; the PRD gives the practice a
schema so a machine can check it on a schedule.

### A missed experiment is an outcome, not a failure

`missed` closes an experiment and keeps it on the tree. The tree's value
comes from the record of what was tried and did not move the measure. A
surface that hides misses turns into a display of effort rather than
evidence, which is the failure mode of every roadmap tool.

---

## 6. Lineage

Two fields connect intent to work:

- `Turn` gains `experiment: Option<String>`.
- The decision record gains `experiment: Option<String>`.

With those, the chain is walkable in both directions. From a merge, the
reason it was allowed and the experiment it served. From an opportunity,
every attempt to address it and what happened.

### The store boundary

OST artifacts live in **git**, not Postgres, and this follows ADR-0021's
boundary rule exactly: anything that must replay alongside the verdict is
an artifact. "Why was this merged" is part of the audit story, so the
answer has to be versioned with the decision. Run state, queue state and
agent liveness stay in Postgres because they are supervisory and do not
replay.

---

## 7. The loop

```
        Goal  (the outcome, measured)
          │
    Opportunity ◄──── evidence ──── facts, PRs, decisions, incidents
          │
     Solution  (a bet)
          │
    Experiment  (a hypothesis + a pass signal)
          │
        Run ──► change ──► pull request ──► gate verdict
                                                │
                          merge ────────────────┘
                            │
                            └──► pass signal re-measured ──► Experiment status
                                                              │
                                        tree re-ranks ◄───────┘
```

Outcome-driven development, in this shape, means the run is scoped by
the experiment, the change is constrained by the ontology that `facty
adopt` induced for the repository, and the closure is a measurement
rather than an opinion.

The ontology plays two roles at once and both are legitimate: it describes
what a well-formed change looks like in this repository (authoring
constraint) and it is what the gate checks a change against (judging
constraint). That doubling is what a plan cannot supply on its own.

---

## 8. Ops

Additions to the `/api/ops` registry under ADR-0020's contract discipline.
Additions are safe; changing an existing op is a version event.

The `MCP` column is the `mcp` flag the registry already carries
(`crates/facty-cli/src/ops.rs`): an op marked yes is exposed as an agent
tool, an op marked no is reachable only from the CLI and the dashboard. The
rule the table encodes points one way — a model-callable op must also exist
on the CLI, never the reverse.

| Op | Kind | MCP | Purpose |
|---|---|---|---|
| `ost_tree` | GET | yes | the whole tree, or a subtree from a node |
| `ost_node` | GET | yes | one node with its evidence and lineage |
| `ost_evidence` | GET | yes | the evidence attached to a node, resolved |
| `ost_goal_create` | POST | **no** | open a goal — a human sets the outcome |
| `ost_opportunity_create` | POST | **no** | open an opportunity or sub-opportunity |
| `ost_solution_create` | POST | yes | propose a solution for an opportunity |
| `ost_experiment_create` | POST | yes | state an experiment with its pass signal |
| `ost_evidence_attach` | POST | yes | attach evidence to any node |
| `ost_experiment_evaluate` | POST | **no** | read the signal's artifact and set the status |
| `ost_promote_to_run` | POST | **no** | turn an experiment into a run bound to it |

The four human-only ops are marked no for one reason each. An agent may
propose a solution or an experiment, because both are falsifiable and the
signal decides. An agent may not set the goal, because that is where the
intent enters. It may not trigger its own evaluation, because the
measurement belongs to a scheduled workflow rather than to the party being
measured. It may not promote its own experiment into a run, because that
spends a budget.

Every op gets a CLI path in the same PR, which the registry requires. The
MCP twin applies only to the ops marked yes. `ost_promote_to_run` is the
only one that writes a case, and it goes through the same path as any other
run so the parity rule holds.

Under the stack in ADR-0023 these land where the framework's conventions
put them: the route file is `src/routes/api.rs`, which the framework
already prefixes with `/api`, and the handlers sit in
`src/http/handlers/ost.rs`. Durable work — measuring a pass signal, waiting
on an experiment — is a workflow in `src/workflows/`, so a measurement that
has to wait three days survives a deploy. Workflow code replays, so the
rules in ADR-0023 apply to it.

---

## 9. Screens

Plain names throughout, per the house rule. Internal codes stay trace keys.

| Route | Name | What a person sees |
|---|---|---|
| `/` | Overview | what needs you now: experiments with a signal due, pull requests waiting, runs stuck |
| `/strategy` | Strategy | the tree: goal, problems, solutions, experiments, each with an evidence badge |
| `/strategy/problems/:id` | Problem | the statement, its evidence as a readable list, the solutions tried, what happened |
| `/strategy/experiments/:id` | Experiment | the hypothesis, the pass signal with its current value, the runs and pull requests that touched it |
| `/review` | Review | the verdict card: what was checked, why, what to do, the trace, and the experiment it serves |

### UX rules for this surface

1. **Read-mostly.** ADR-0020 already says agents write through ops. The
   only writes a person makes here are attaching evidence, certifying a
   pass signal, and promoting an experiment to a run.
2. **Evidence before assertion.** A claim renders with its evidence or it
   renders as unproven. No exceptions, and no "add evidence later" prompt
   that makes the empty state feel like a form.
3. **Names, not codes.** An opportunity is shown by its statement. `OPP-3`
   is a trace key for the benchmark, not a label.
4. **One screen, one question.** Overview answers "what needs me".
   Strategy answers "why are we building this". Experiment answers "did it
   work".
5. **Server-rendered first.** Progressive enhancement only where a
   round-trip cannot carry the interaction, per ADR-0023.

---

## 10. Migrating the existing tree

`docs/discovery/ost.md` holds the current tree as prose and ASCII. It is
the seed, not the destination.

1. Import its five opportunities, their sub-opportunities, and the
   solution list into artifacts. The roadmap's acceptance table becomes
   experiments with real pass signals.
2. From then, the artifacts are the source of truth and the markdown is a
   rendered view. A hand-edited tree and a generated one must never both
   claim authority.
3. The import is a one-off script with a committed output, so the
   migration itself replays.

This is the dogfood: the first OST in the system is the one for building it.

---

## 11. Out of scope

- Portfolio rollups across multiple goals or repositories.
- Any learned prioritisation of opportunities. Ranking stays deterministic
  and derived from evidence count and experiment status.
- Replacing Jira, Linear or GitHub Issues. Intake from those is a separate
  concern (OPP-5).
- The paid tier, teams and hosting, per ADR-0020.
- Automatic experiment closure on merge. The signal is measured on a
  schedule or on demand; tying it to a merge is a later refinement,
  because most signals need more than one pull request to move.

---

## 12. Acceptance

- An opportunity with no evidence renders as `unproven` on every surface.
- A pass signal evaluated against a committed artifact produces `met`,
  `missed` or `inconclusive` with no model call, and replays byte-identically.
- A merged pull request is traceable to the experiment it serves, in both
  directions, from the decision record.
- Every op in §8 has an MCP twin and the parity test is green.
- The tree renders from artifacts, not from `ost.md`.
- A person who has never seen Facty can read the Strategy screen and say
  what the project is trying to achieve and how it will know.

---

## 13. Open questions

1. **Does an experiment belong to one solution, or can several solutions
   address one opportunity?** This PRD assumes one, with the tree showing
   siblings. Worth confirming against real use.
2. **Who certifies a goal?** The PO, presumably, on the same gate the
   horizon question uses. Undecided and deliberately left out of scope.
3. **How does a pass signal get re-measured without a scheduler?** The
   framework choice in ADR-0023 supplies `schedule`, but the cadence is a
   product decision.
