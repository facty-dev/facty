---
name: facty-slice
description: Work one slice of an Opportunity Solution Tree to review-ready, the facty way — read the tree and the slice's spec, write the source change and the golden-journey contract test together, run the repository's own tests, check the gate's verdict locally, and report. Load when implementing a vertical slice, when asked to "work a slice" or "do EXP-n", when writing the contract test for a feature, when judging whether a slice is ready for review, or when the facty MCP tools or `facty run` are in play.
---

# Working a slice

A slice is one vertical piece of a product, stated so it can fail: a person
walks a path, and a test walks the same path. Your job is to make that true —
not to make the code compile, and not to make the tests pass by weakening them.

The tree says what should become true and how it will be measured. The spec says
what a change to *this* repository looks like. The gate says whether the change
is reviewable. Three artifacts, three questions, and none of them is yours to
overrule.

## Before you write code

1. **Read the slice, not a summary of it.** `facty_ost_tree` (MCP) or
   `./facty strategy tree` prints the goal, the problems, the bets and the
   slices. Find the experiment id you are working.
2. **Get the spec.** `./facty strategy spec EXP-n` derives it from the slice and
   the repository's ontology and writes `strategy/specs/EXP-n.md`. Read it: it
   names the problem the slice serves, the bet, the happy path, what passes, and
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
   yet measurable. `./facty strategy experiment-evaluate EXP-n` records `met`,
   `missed` or `inconclusive`; inconclusive is a real answer, not a failure.

Do not report a slice as ready on the strength of a passing test alone. Tests
pass over an empty test function; that is why the gate exists.

## Keeping the loop going

An unattended run has two loops, and it helps to know which one you are in.

- **Inside one attempt** you are the inner loop. Keep working until the stopping
  condition holds; do not stop to ask, and do not stop because the first attempt
  failed. Read the failure output, change the code, run the tests again.
- **Across attempts** the outer loop is `facty run`: it re-invokes the harness
  with the new failure output, and it stops on attempts or on rounds that change
  nothing. Your session's own goal facility, where the app offers one, can hold
  the slice's objective for the duration of a session; Vibe's `/goal` is not
  available in headless mode (`vibe -p`), so there the outer loop is the goal.

What you must never do on your own initiative: commit, push, open or merge a
pull request, or mark an experiment `met`. A person decides what happens to a
branch, and the artifact decides whether a measurement passed.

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
| Ontology | `.facty/ontology.json` (induced, never hand-edited) |

## In an interactive session

Three things the CLI offers that a headless run does not:

- **`/goal <objective>`** — the durable goal. Unified Harness only; it is
  documented as unavailable in `vibe -p`, so an unattended run uses the outer
  loop instead. Interactive, set it to the stopping condition in one sentence,
  for example `/goal make the golden-journey test for EXP-1 pass, and leave the
  change one the gate would not refuse`.
- **`/vibe:worktree`** — a managed checkout under `$VIBE_HOME/worktrees`. Useful
  outside a run. Inside one it fights the run's branch; see below.
- **Hooks** — `pre_tool` can deny a command outright, which is stronger than
  being told not to run it. `scripts/vibe-guard.sh` refuses `git push`,
  `git commit`, `git reset --hard`, a second `git worktree add`, and `rm -rf /`,
  including through `sh -c`. Wire it up with `scripts/vibe-guard-hooks.toml` (a
  repository's `.vibe/hooks.toml` applies to a run, because a worktree session
  is implicitly trusted).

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
| `facty_ost_spec_derive` | what this slice entails in this repository |
| `facty_ost_solution_create` | record a bet you propose (a person decides what is in the way) |
| `facty_ost_experiment_create` | state a falsifiable slice, with its pass signal |
| `facty_ost_evidence_attach` | attach the artifact that supports a claim |
| `facty_ost_experiment_evaluate` | read the pass signal and record met, missed or inconclusive |

Two operations are deliberately not callable by a model: setting the goal, and
opening a problem. Intent enters from a person. Everything else you may propose,
because a proposal is falsifiable and the tests decide.
