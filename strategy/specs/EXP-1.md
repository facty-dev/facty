# EXP-1 — the outcome can be stated from the page that shows it

Derived from `strategy/tree.json`. The tree is the source of truth: edit it and derive again rather than editing this file.

## The problem this serves

**OPP-6 — stating the tree is data entry**

## The bet

**SOL-1 — the app states the tree, one node at a time.** It bets that someone who knows the shape should not have to remember ids or leave the page

## The slice

the outcome can be stated from the page that shows it

A person walks this path: open Strategy with no outcome, state it, and see it at the top of the tree

## What passes

At most 0 blocked verdicts on the pull request that lands it. The value is read from `reviews:blocked`.

Nothing about this measurement goes through a model.

## What a change to this repository looks like

- source lives in `{.agents/**,cmd/**,internal/**,serve/**}` (go)
- tests live in `**/*_test.go` and run with `go test`
- an assertion reads as one of `t.Error(`, `t.Errorf(`, `t.Fatal(`, `t.Fatalf(`, `t.Skip(`
- the repository also holds `packs/**`, `strategy/**`, `assets/**`, `demos/**`, `specs/**`, `.agentic/**`, `scripts/**`, `testdata/**`; a new file there is neither source nor test

## Still to decide

- the contract test's name, and the journey above written as the steps a test takes
- the fixture, record or request the test starts from
- what this change must not break, beyond the checks the gate already runs
