# The factory plan — the full product: orchestrate coding agents on any codebase

**The one-paragraph product.** Point facty at a codebase. It senses
the ontology — structure, conventions, priors — by type-driven layer
induction, verifies the ontology mechanically, and calibrates it
against the repo's own merge history. Coding agents then work under
facty: tasks become cases (git worktrees), agents work through MCP
tools and hooks, and the measured gate turns their changesets into
verdicts — merge, fix, or abstain. The supervisor watches the factory
floor. Auto-merging our own PRs is the dogfood; the product is the
factory applied to other people's codebases, and **the main goal is
the auto-sensed ontology**: the part that must work with zero manual
curation when a new repo arrives.

## What exists, what's missing

| Capability | State | Evidence |
|---|---|---|
| Ontology induction (single-layer) | **works, first-shot** | `research`: jsdom, nest, fastapi — all calibrated clean on the first pass |
| Calibration on merged history | **works** | `gate-calibrate`: false-rejection measurement per repo |
| The gate (verdicts on changesets) | **works, measured** | the bake-off + fork corpus: release-side discipline proven |
| Layered, self-verifying induction | **missing** | today `research` is one LLM call, no mechanical verification loop |
| The substrate (git + Ladybug) | **decided, migration pending** | ADR-0019; adapters proven in the bake-off |
| Orchestration schema (runs/agents) | **decided, unbuilt** | ADR-0021 |
| MCP + hooks (the agent surface) | **exists** | ADR-0010 §4, ADR-0018 |
| Factory-floor dashboard | **missing** | ADR-0020 build order |
| Packaging (`facty adopt`, GitHub Action) | **planned** | the adoption roadmap |

Key fact enabling the sequencing: **sensing is substrate-independent**
(`research` → ontology JSON in git; `calibrate` → the TerminusDB-free
gate path). The main goal does not wait for the substrate migration.

## Phase 1 — the auto-sensing pipeline (the main goal)

The neurosymbolic ratchet, made procedural — sense → verify →
calibrate → iterate, per input type.

**The loop:**

```
facty adopt <owner>/<repo>
  1. SENSE      layered recipes induce the ontology drafts:
               repo layer (tree, manifests, build/test)
               language layer (idioms, packaging)
               framework layer (conventions from history)
  2. VERIFY    every pattern checked MECHANICALLY against the tree
               (the glob-footgun fix: patterns that match nothing
               are rejected at induction, not discovered in prod)
               conventions scored: observed_rate + sample_size
  3. CALIBRATE gate the merged-PR sample → false rejections measured
  4. ITERATE   the LLM sees the failures, refines the layer,
               back to VERIFY — bounded rounds, the ratchet
  5. COMMIT    the ontology lands as a PR in the adopter's repo,
               human-certified once, then trusted
```

**Deliverables:**

- `facty/ontology_factory.py` — the loop driver; `research` becomes
  its SENSE step, gaining VERIFY/CALIBRATE/ITERATE around it
- `facty/layers/` — the type recipes (repo, python, js, go, rust …),
  composable: a Python web framework repo gets repo+python+web
- Mechanical validators per layer: path patterns vs the real tree,
  assertion tokens vs real test files, build commands that run
- The calibration report as the loop's convergence signal

**Acceptance measurement** (the house rule — every claim maps to a
replayable artifact): N unseen repos (the bench's fork-replay method
supplies them), zero manual ontology edits, false-rejection rate ≤
one per repo on the merged-PR sample, with the iteration count
reported. The existing corpus (jquery, express, django, k8s, jsdom,
nest, fastapi) is the regression set.

## Phase 2 — the substrate migration (the foundation for cases)

ADR-0019's open items, in order:

1. The production adapter — the bake-off's 104-LOC Ladybug pilot grows
   the full client surface (bulk loads, search, the query form)
2. Worktree-per-case in the ops layer — git is the record; the
   Ladybug view rebuilds at open
3. The `/api/query` payload swap — Cypher behind the same read-only
   route (the single UI touch)

**Acceptance:** the selftest corpus and the bake-off reproduce
byte-identically through the new adapter; `facty serve` runs one
process with no TerminusDB container.

## Phase 3 — the orchestration engine

ADR-0021's schema and the agent loop on the Phase-2 foundation:

- Postgres tables: `runs` (a unit of agent work), `agents` (harness,
  model, capability), `cases` (the worktree binding), `events` (the
  activity stream the dashboard watches)
- The case lifecycle: task → case (worktree) → agent assigned →
  agent works (MCP tools + hooks; turns recorded) → gate changeset →
  verdict → merge | fix-loop | abstain → close
- Agents are any MCP-capable harness (vibe, crush, custom) — no
  bespoke agent runtime; facty is the supervisor and the verifier
- The turn dispatcher (ADR-0010) wired to run state

**Acceptance:** a two-agent run on a scratch repo — one agent ships
changes, one reviews — with the gate blocking the smuggled-hunk
mutant live, verdicts posted, the run visible on the floor.

## Phase 4 — the surfaces

- The factory-floor view (ADR-0020 build order #1): the case grid,
  live agent activity, the verdict feed — reads the Phase-3 schema
  through the ops registry
- Schema-driven artifact views (the FrameViewer pattern)
- `facty adopt` as the one command + the container GitHub Action (the
  adoption roadmap: add a blob, run adopt, watch a week of advisories,
  flip to auto-merge)

## Sequencing and why

| Order | Phase | Reason |
|---|---|---|
| 1 | Auto-sensing | the main goal; substrate-independent; uses proven machinery; every later phase consumes its output |
| 2 | Substrate migration | the foundation for cases and orchestration; unblocks Phases 3-4 |
| 3 | Orchestration engine | the product's runtime; needs the worktree foundation |
| 4 | Surfaces | the human window; reads what Phases 1-3 produce |

Each phase lands as PRs through the gate (code changes — the gate
stays on duty), each with its acceptance measurement, dogfooding all
the way down.
