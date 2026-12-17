# EXP-2 — a statement typed wrong can be corrected where it is shown

Derived from `strategy/tree.json`. The tree is the source of truth: edit it and derive again rather than editing this file.

## The problem this serves

**OPP-6 — stating the tree is data entry**

## The solution

**SOL-1 — the app states the tree, one node at a time.** Its assumption: someone who knows the shape should not have to remember ids or leave the page

## The slice

a statement typed wrong can be corrected where it is shown

A person walks this path: open a problem, fix the wording, and see the tree agree

## What passes

at most 0 blocked verdicts on the pull request that lands it. The value is read from `reviews:blocked`.

`facty strategy slice-evaluate EXP-2` reads it and records met, missed or inconclusive. Nothing about this measurement goes through a model.

## What a change to this repository looks like

- source lives in `{.agents/**,crates/**}` (rust)
- tests live in `crates/**/tests/**` and run with `cargo test`
- an assertion reads as one of `assert!`, `assert_eq!`, `assert_ne!`, `#[test]`, `#[laravel::test]`, `.assert_see(`, `.assert_dont_see(`, `.assert_ok(`
- the repository also holds `bundles/**`, `strategy/**`, `assets/**`, `demos/**`, `specs/**`, `.agentic/**`, `scripts/**`; a new file there is neither source nor test

## Still to decide

- the contract test's name, and the journey above written as the steps a test takes
- the fixture, record or request the test starts from
- what this change must not break, beyond the checks the gate already runs
