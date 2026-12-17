---
name: facty-slice
description: The OST-driven SDLC as it actually runs, and how to work one slice of it to review-ready. Load when implementing a vertical slice, when asked to "work a slice" or "do EXP-n", when writing the contract test for a feature, when judging whether a slice is ready for review, when asked why a slice exists or what stage it is at, or when the facty MCP tools or `facty run` are in play.
---

# Working a slice

A slice is one vertical piece of a product, stated so it can fail: a person
walks a path, and a test walks the same path. Your job is to make that true —
not to make the code compile, and not to make the tests pass by weakening them.

The tree says what should become true and how it will be measured. The spec says
what a change to *this* repository looks like. The gate says whether the change
is reviewable. Three artifacts, three questions, and none of them is yours to
overrule.

## Where this sits: the OST-driven SDLC

This repository does not run a ticket queue. It runs an Opportunity Solution
Tree — outcome, problems, solutions, slices — and the work you are doing is one slice
of it. Knowing the shape tells you what to do when the brief is thin.

Three diamonds, each opening out and closing down:

| Diamond | Opens out | Closes down | In the tree |
|---|---|---|---|
| 1. Outcome | what is in the way: interviews, incidents, support | the outcome, and the problems worth solving | `goal`, `opportunities` |
| 2. Solution | what we could do about them: more than one, so the first is not the only | the solutions worth testing, and the slice that falsifies each | `solutions`, `experiments` |
| 3. Delivery | how to build one slice: options, unknowns | the approach that survives its evidence | the slice's `stage` and `mode` |

Diamond 3 is a ladder, and every rung is a small diamond of its own:

**spike** (retire an unknown) → **proof of principle** (it can work, thinly) →
**proof of concept** (integrated, deployable, a user can exercise it) →
**minimum viable product** (the first version in production).

A slice records two facts, not one: `stage` (how far) and `mode` (`diverge` while
options are open, `converge` while the evidence closes them). A slice is born a
spike and diverging. The product's own rung is the **lowest** any slice has
reached, so a spike left open holds the whole product back — which is why an
unfinished slice is not a small thing.

### The lifecycle you are inside

```
goal ─► problem ─► solution ─► slice ─► spec ─► code + golden-journey test
                                        └─► repository tests pass
                                             └─► the gate judges the diff
                                                  └─► a person merges
```

Each arrow is an artifact, and each artifact is checkable:

- **The slice** states a hypothesis and a pass signal: a measure, a threshold, and
  the committed file that carries the value. If you cannot say what would show it
  false, it is not a slice yet.
- **The spec** (`strategy/specs/EXP-n.md`) is derived from the slice and the
  repository's ontology. It says where code goes, what the journey is, and what a
  well-formed change looks like *here*. It is not a suggestion.
- **The code and the golden-journey test** land together, because a source change
  with no test is an uncovered change the gate blocks.
- **The gate** (`facty gate`, and `gate-pr` on a pull request) renders a verdict
  from claims and falsifiers. `ready` is not "a model approved it"; `blocked`
  names the claim that survived and the remedy.
- **The merge** is a person's, or the `auto-merge` label with a policy file. Never
  yours.

Nothing in that chain is yours to overrule, and none of the four decisions (the
slice, the spec, the gate, the merge) is made by the agent doing the work.

### Why a slice exists — ask, do not guess

Before you judge whether a change is in scope, you can ask facty for the chain
that put the slice there instead of inferring it from the brief:

- `facty_ost_slice EXP-n` (MCP) or `./facty strategy slice EXP-n` (CLI) returns
  the goal, the problems between it and the slice, the solution, the slice's signal,
  its evidence, its stage and mode, its last run and any pull request that
  served it. Read that before deciding a request is out of scope.
- `facty_ost_tree` is the whole tree, when you need the neighbours.
- `facty_why <decision.json>` explains a verdict: the claims, the evidence that
  retired them, the remedy.

An answer from one of those is an artifact. Quote it; do not paraphrase it into
something the tree did not say.

## What you were handed at session start

Two of these arrive before your first turn, so you do not spend turns on them:

- **The brief** opens with the stack above the slice — the outcome and its
  measure, the problems between it and this change, the solution and the assumption it rests on,
  and the slice's stage and mode.
- **The `session_start` hook** adds the same chain when `facty run` names the
  slice, plus the measured conventions of this repository and the list of
  deterministic tools you may call. If a hook and the brief ever disagree, the
  brief is what this run is judged against; say so rather than picking one.
- **Every turn, two hooks fire.** At the end of a turn, `post_agent` runs the
  mechanical gate over your cumulative diff (an orphaned closer denies and comes
  back as a retry message) and, inside a run, measures the Rust you touched with
  the complexity analyzer. Before the next model call, `pre_agent` repeats the
  slice you are on and that measurement. Neither is advice: the gate denies, and
  the analyzer counts. If the count is above the ceiling, lower it or move the
  work — the merge path enforces the same ceiling over the whole tree.

## Before you write code

1. **Read the slice, not a summary of it.** `facty_ost_tree` (MCP) or
   `./facty strategy tree` prints the goal, the problems, the solutions and the
   slices. Find the slice id you are working.
2. **Get the spec.** `./facty strategy spec EXP-n` derives it from the slice and
   the repository's ontology and writes `strategy/specs/EXP-n.md`. Read it: it
   names the problem the slice serves, the solution, the happy path, what passes, and
   where this repository puts source and tests.
3. **Stop if the slice has no happy path.** A slice with no journey cannot be
   falsified by one, and the spec command refuses it. Say so rather than
   inventing the path — the person who has the problem owns it.
4. **Check the ontology claim.** The spec quotes the ontology's source and test
   patterns. If they do not match the tree you are standing in, say so; the
   ontology is `./facty ontology induce --repo . --out .facty/ontology.json`.

## Writing the change

- **Source and test together.** A source change with no test is an uncovered
  change: the gate blocks it once its claims are pinned, and until then the
  verdict is `unproven` rather than `ready` — abstention, not approval. A test
  with no real assertion is a hollow test, which the mechanical layer catches on
  its own.
- **A golden journey asserts what a person would notice.** One test that walks
  the path in the brief from the outside — the entry point a user has, not an
  internal helper — and fails if the feature is absent. Name it after the path,
  not after the function: `a_named_person_is_greeted_by_name`, not `test_greet`.
- **No mocks of the thing under test.** Fake the network, the clock and the
  filesystem if you must. Never fake the code the slice is about; a test that
  stubs its own subject proves the stub works.
- **Assert on behaviour, not on shape.** `assert_eq!(greet("ada"), "hello, ada")`
  survives a refactor; asserting that a struct has a field does not.
- **A full-stack slice is tested at the boundary it crosses.** A journey that
  goes through the web app is an HTTP feature test against the real database
  (`crates/facty-serve/tests/` is the pattern: a request in, a rendered page or
  a JSON body out). A journey a person walks in a browser is a Playwright
  script against the running app. Never test a full-stack journey by calling the
  handler directly: the point of the slice is that the layers meet.
- **Keep to the slice.** Work the brief describes. Anything else is a separate
  slice, and sneaking it in makes the review larger for no reason the gate can
  see.

## Deciding you are done

Done means three things, in this order:

1. **The repository's own tests pass** — the command in the spec, run by you,
   not assumed.
2. **The gate does not refuse the change.** `facty run` checks this itself after
   the tests pass, mechanically, against the ontology. Locally you can ask it
   directly: write the diff to a case directory and run
   `./facty gate <case> --ontology .facty/ontology.json --mechanical-only`.
3. **The measurement is readable.** If the slice's pass signal names an artifact
   (`json:report.json#/misses`), the artifact either exists or the slice is not
   yet measurable. `./facty strategy slice-evaluate EXP-n` records `met`,
   `missed` or `inconclusive`; inconclusive is a real answer, not a failure.

Do not report a slice as ready on the strength of a passing test alone. Tests
pass over an empty test function; that is why the gate exists.

## When you are asked to fill in the tree

`facty strategy interview --next` prints the next unanswered layer as JSON —
`stage`, `question`, and the ids involved. It is deterministic and read-only: it
tells you what to ask, never what the answer is. The contract behind it — every
slot, the engine chain that picks the next question, and what each field means —
is [docs/INTERVIEWS.md](../../docs/INTERVIEWS.md); `facty interview --kind
ontology --next` asks the same way about the repository's shape, and
`--answer <SLOT> <VALUE>` hands back what the person said — including `none`, and
the exemption slots once the shape is stated.

- Ask the person the question it printed with your **question tool** — the one
  built into this session — passing its `question`, its `header`, its `context`
  and, when it carries `options`, those options. One question at a time; do not
  answer it for them and do not batch the questions into a form. When there are
  no options the answer is free text, which is exactly what the tool's free-text
  path is for.
- Hand the answer to the operation that fits: `ost_solution_create` for a solution,
  `ost_experiment_create` for a slice (it needs the measure, the threshold and
  the source), `ost_evidence_attach` for a citation. A problem and the outcome
  are intent, and those two enter from a person — point them at
  `/strategy/interview` or `facty strategy interview` rather than creating them
  yourself.
- After each answer, call `--next` again. The spiral is widen-then-choose at each
  layer, so a list is never a single question: ask for another problem, another
  solution, another slice, and let the person stop when they have nothing to add.

## Keeping the loop going

An unattended run has two loops, and it helps to know which one you are in.

- **Inside one attempt** you are the inner loop. Keep working until the stopping
  condition holds; do not stop to ask, and do not stop because the first attempt
  failed. Read the failure output, change the code, run the tests again.
- **The turn limit is a circuit breaker, not a budget.** It exists to stop a
  runaway loop, so it is not a reason to hurry or to wrap up half-done. What it
  does forbid is spending it twice on the same action: if two tries produce the
  same output, the third has to change something — a smaller step, a different
  read of the failure, or a report that says what blocked you.
- **A hang ends the attempt, and is not retried.** Your process group is killed at
  a deadline (`FACTY_RUN_TIMEOUT`, `FACTY_TEST_TIMEOUT`), and the loop stops rather
  than trying again — so a command that never finishes is a result, not a step.
  If something needs longer than that, say so; do not work around it by splitting
  a test run in ways the repository does not.
- **Across attempts** the outer loop is `facty run`: it re-invokes the harness
  with the new failure output, and it stops on attempts or on rounds that change
  nothing. That loop *is* the durable goal. Vibe has a `/goal` command, but a
  headless session has none — the app builds it with `goals=not
  options.headless` — so do not expect one and do not try to create one by
  typing `/goal`: the text goes to the model as a prompt, and the reply looks
  like a goal without being one.

What you must never do: **merge** a pull request, rewrite history
(`git reset --hard`), or mark a slice `met`. The merge belongs to a person
or the auto-merge policy, history is evidence of what was attempted, and the
artifact decides whether a measurement passed.

Committing, pushing the run's branch and opening a pull request are part of the
work and allowed when the brief or the slice needs them. `facty run` commits what
you leave behind with a message that names the slice, so a commit of your own is
fine and a no-op final commit is fine too; it records HEAD either way.

## Working with the remote

There is no skill for this, so here is the whole of it:

```bash
git push -u origin facty/EXP-n                 # the run's branch, never main
gh pr create --draft --base main \
  --title "feat(EXP-n): <the slice statement>" \
  --body "Serves OPP-n; passes when <the signal>. The gate judges this diff."
gh pr checks                                    # watch CI without leaving the loop
```

- **Draft first.** A run opens a draft; a person marks it ready when the gate says
  `ready`. Opening a ready-for-review PR that the gate would refuse spends a
  reviewer's attention on nothing.
- **The body names the slice**, because the review card and the gate both look for
  it: `EXP-n`, the problem it serves, and what the pass signal reads.
- **`gh pr merge` is denied** by the guard, and should be: if you believe the PR
  is ready, say so and stop. The gate and a person decide.
- `gh` needs a token; if it is not signed in, `gh auth status` says so. Do not
  paste a token into a file or a command — say the branch is pushed and stop.

## What to report

One short message when you stop: the slice id, what you changed, the test that
now proves it, and the command you ran to see it pass. If you could not finish,
say what blocked you in the terms of the brief — not "it did not work" but
"the journey needs a person who is already signed in, and the fixtures have no
account". That sentence is what the next attempt reads.

## Where things live

| Artifact | Path |
|---|---|
| The tree | `strategy/tree.json` (committed; the source of truth) |
| Specs | `strategy/specs/EXP-n.md` (derived; edit the tree, not the spec) |
| Review records | `.facty/reviews/<owner>-<repo>/<n>/` (the gate's verdict) |
| Run records | `.facty/runs/EXP-n-*.json` (what each attempt did) |
| A run's worktree | `.facty/worktrees/run-EXP-n` (on branch `facty/EXP-n`) |
| Ontology | `.facty/ontology.json` (induced by `facty adopt`, extended through the ontology interview, never hand-edited) |

## In an interactive session

Three things the CLI offers that a headless run does not:

- **`/goal <objective>`** — the durable goal, interactive only. A headless
  session is built with `goals=not options.headless`, so an unattended run uses
  the outer loop instead; sending `/goal ...` to `vibe -p` reaches the model as
  prose and creates nothing. Interactive, set it to the stopping condition in one
  sentence: `/goal make the golden-journey test for EXP-1 pass, and leave the
  change one the gate would not refuse`.
- **`/vibe:worktree`** — a managed checkout under `$VIBE_HOME/worktrees`. Useful
  outside a run. Inside one it fights the run's branch; see below.
- **The same hooks, and the same MCP tools, as a run.** This repository is a
  trusted folder, so `.vibe/hooks.toml` applies to an interactive session too:
  `pre_tool` still denies an edit that orphans a closer, `post_agent` still runs
  the mechanical gate and the complexity measurement, and `pre_agent` still
  repeats the slice before each model call. What differs is only how the slice is
  found: the harness exports `FACTY_SLICE`, and a person working a `facty/EXP-n`
  branch — in the run's worktree or after checking that branch out to steer —
  gets it from the branch. Set `FACTY_SLICE=EXP-3` yourself to steer a slice from
  another checkout. This repository's config sets
  `default_approval_policy = "auto-approve"`, so an interactive session here does
  not stop at approval prompts for MCP calls either — the boundary is the hooks
  and the gate, exactly as in a run. In a checkout without that line the default
  is `accept-edits`: a file edit proceeds and a tool call asks first.
  `scripts/vibe-guard.sh` keeps the decisions that belong to a person: `gh pr
  merge`, `git reset --hard`, a second `git worktree add` and `rm -rf /` are
  refused, including through `sh -c`. Pushing the branch, committing and opening
  a pull request are allowed — that is the work. Wire it with
  `scripts/vibe-guard-hooks.toml` when you want a run's walls in a session.

## When a run is stuck, and you want it in your hands

A run leaves its worktree behind when it stops: `.facty/worktrees/run-EXP-n`, on
the branch `facty/EXP-n`, holding exactly what the last attempt produced. To
continue that work yourself, open a session **in that directory**
(`vibe --workdir .facty/worktrees/run-EXP-n`) and work there.

Do not create a second worktree of the same branch, and if you are running
inside a run, do not reach for `/vibe:worktree` at all. Git allows one checkout
per branch, and that procedure is for work that starts somewhere else: it cuts a
fresh branch from the remote default and prefixes it `vibe/`. Here it would
either fail or move your work off `facty/EXP-n`, which is the artifact the run
commits and pushes. `/vibe:worktree` is the right tool for exploring a
repository outside a run, not inside one.

Once the work is done, remove the stale checkout
(`git worktree remove --force .facty/worktrees/run-EXP-n`, from the target
repository) and re-run: `facty run EXP-n` reuses the branch, so the next attempt
starts from what the last one left.

## The tools

`facty mcp` serves these to a model; each also has a CLI path:

| Tool | What it answers |
|---|---|
| `facty_ost_tree` | the whole tree, as the project states it |
| `facty_ost_slice` | why one slice exists: goal, problems, solution, signal, evidence, stage, runs, reviews |
| `facty_ost_propose_slices` | candidate slices for a solution, judged by the tree before you see them (spends one bounded, cached call) |
| `facty_ost_spec_derive` | what this slice entails in this repository |
| `facty_ost_solution_create` | record a solution you propose (a person decides what is in the way) |
| `facty_ost_experiment_create` | state a falsifiable slice, with its pass signal |
| `facty_ost_evidence_attach` | attach the artifact that supports a claim |
| `facty_ost_experiment_evaluate` | read the pass signal and record met, missed or inconclusive |

Two operations are deliberately not callable by a model: setting the goal, and
opening a problem. Intent enters from a person. Everything else you may propose,
because a proposal is falsifiable and the tests decide.

A headless run cannot answer an approval prompt, so the harness runs with
`auto-approve` and the boundary is elsewhere: the worktree you are in, the guard
hook that refuses merging and history rewrites, and the gate that judges your
diff. That is a reason to stay inside the slice you were given, not a reason
to widen it.

## When the tools fail as `mcp_transport_failed`

Measured 2026-12-12, in a target repo: the `facty mcp` child is spawned with the
session's cwd and **without** the harness's environment, so `FACTY_BIN` does not
reach it. A config whose `command` is `./facty` therefore starts nothing when the
cwd has no working wrapper, and every call fails at the transport layer while the
connector still reports itself connected.

Two ways out, both meaning the same thing:

- work in a worktree of this repository: `./facty` resolves the build from the
  main checkout through the git common dir, so no environment is needed. Proved
  2026-12-12 — a headless session in a worktree, with `FACTY_BIN` unset, called
  `facty_ost_tree` and quoted `GOAL-1` back; or
- for any other checkout, register the server once at user scope with an absolute
  path: `vibe mcp add facty --transport stdio --command "$PWD/target/debug/facty" --arg mcp`.

Do not spend turns retrying the call. Report it: a tool that never answered is a
transport problem, not a slice without a signal.
