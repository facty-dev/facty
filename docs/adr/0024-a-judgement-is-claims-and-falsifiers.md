# ADR-0024 — A judgement is claims, falsifiers and survivors

**Date:** 2026-12-11
**Status:** accepted
**Related:** [ADR-0003](0003-detective-dss-neurosymbolic-core.md) (the engine
owns the verdict), [ADR-0013](0013-run-spectrum.md) (the spectrum, and what a
non-authoritative verdict is), [ADR-0006](0006-bundle-trust-spine.md) (signed
bundles), [PRD-008](../prd/PRD-008-opportunity-solution-tree.md) (the evidence
rule this reuses).

## Context

Two of the workspace's judgements were written as checklists, and both had the
same defect: they asked a series of questions and stopped at the first one that
went wrong.

`facty-gate::decide` computed a structural fact and consumed it in the same
breath — `let orphaned = orphans(&diff)` followed immediately by the `if` that
acted on it — so there was never anything for a rule to match against, and the
reason a verdict carried was a string pushed by hand.

`facty_bundle::Bundle::load` did the same with trust: unsigned, then fingerprint,
then content hash, then signature, returning the first that failed. Those four
claims are independent — the signature covers the manifest, while the content
hashes cover the files — so a tampered file broke the hashes and left the
signature standing, and the caller could not be told.

## Decision

**A judgement names its claims, says what would falsify each, eliminates the
falsified ones, and reports the survivors. A claim whose falsifier was never
evaluated is not a pass.**

The shape, in four parts:

1. **The claim set is data.** `Claim` values with a `statement()` in the words a
   person reads, listed in one place, in priority order. The set is visible
   rather than implied by the order of `if` blocks.
2. **A falsifier is evidence, not a verdict.** The evidence that would retire a
   claim. `hollow_test_survives` is a falsifier: it answers "did this patch add
   test lines without a single assertion?" and nothing else.
3. **Elimination is one pass, and it runs to completion.** No early return once
   the first claim fails, because the remaining claims are still worth
   evaluating and the trace is still worth writing.
4. **Three outcomes, not two.** Eliminated, surviving, or unevaluated. A claim
   nothing could falsify is `unproven`, which is a first-class verdict rather
   than a special case bolted onto the end.

**Mechanical facts are materialised before any claim is evaluated.** A claim's
falsifier reads a `Fact`, so the layer that derives facts from a changeset
(`facty-gate::facts`) sits underneath the judgement. Facts carry no
`observed_at`, for the same reason the pmat sensor does not: a sensor that
stamps a clock cannot be compared across runs.

**The vocabulary is `falsifier`, not `killer`.** A falsifier names evidence; a
killer names an outcome. The field on `Hypothesis` is still serialised as
`killer` in bundle manifests, because renaming it is a change to signed artifact
content and therefore a format version — a separate decision.

## Where it applies, and where it does not

Applied: `facty-gate::decide` (five claims about a changeset) and
`facty-bundle::trust` (four claims about a bundle).

Not applied, deliberately:

- **Guard clauses.** `hook.rs` returns early when the tool is not an edit, or
  when no gate is configured. Those answer different questions rather than
  falsifying one claim, and collecting them into a ledger would be mimicry.
- **Already collect-all code.** `facty-author::validate` returns `Vec<Failure>`
  and `observe::drift` returns every finding. They already have the shape.

## Consequences

- **Behaviour is unchanged where it was observable.** Every corpus case still
  produces a byte-identical `Decision`, including the order of `checks` and the
  wording of `trace`. That was the acceptance test for the rewrite, and it
  caught three real semantic slips: R9 must outrank the config exemption, the
  description claim runs even when a mechanical claim already stands, and a
  skipped coverage check is absent rather than recorded as unevaluated.
- **Operators see more, not less.** `facty verify` prints every claim before it
  decides, so a broken bundle explains itself in one pass instead of one failure
  per run.
- **`Bundle::load` keeps its priority order.** `Trust::first_failure` preserves
  which error a caller sees; the richer picture is additive.
- **The gate's claims are still compiled-in policy, not bundle-carried rules.**
  A target repository cannot yet adjust them, so the claim in ADR-0003 that the
  engine owns the verdict is true of `facty selftest` and not yet of the PR gate.
  The shape is now ready to receive it: moving the claims into a signed
  review-gate bundle becomes a data move rather than a rewrite, and it needs the
  `Action` vocabulary to name a reason before it can happen.

## References

- [ADR-0003](0003-detective-dss-neurosymbolic-core.md) — the engine owns the
  verdict; the LLM senses and proposes.
- [ADR-0013](0013-run-spectrum.md) — frozen, assisted, exploratory; a verdict
  that cannot be replayed must not merge.
- `crates/facty-gate/src/lib.rs` — `Claim`, `CLAIMS`, `Ledger`, `decide`.
- `crates/facty-gate/src/facts.rs` — `facts_from_diff`.
- `crates/facty-bundle/src/trust.rs` — `Claim`, `Finding`, `Trust`, `inspect`.
