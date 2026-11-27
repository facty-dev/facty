# ADR-0013 — Run spectrum: exploration is configurable, the verdict function is not

**Date:** 2026-11-25
**Status:** proposed
**Related:** [ADR-0003](0003-detective-dss-neurosymbolic-core.md) (the
verdict-path invariant — unchanged in scope), [ADR-0010](0010-triadic-runtime-parity.md)
§3 (turn modes), [ADR-0005](0005-cleanroom-stack-replaces-poc.md) (cleanroom
stack), [ADR-0006](0006-bundle-trust-spine.md) (signed bundles).

**Reinterprets, without editing:** `AGENTS.md` rule 1, the framework rule in
[IMPLEMENTATION.md](../IMPLEMENTATION.md), and OPP-003 in
[docs/discovery/ost.md](../discovery/ost.md). Those decisions govern the
**verdict path** and **signed bundles**. They were written as if they governed
every run — that is the scope error this ADR corrects.

## Context

Three things are true at once, and earlier wording ran them together:

1. The verdict function must be pure — same committed state, same verdict, no
   LLM call, no clock, no randomness. That purity is what makes replay, branch
   protection, postmortems, and `./facty selftest` possible. Not negotiable.
2. Everything *upstream* of the verdict — reading messy evidence, proposing
   hypotheses, suggesting rules, drafting queries, exploring an unfamiliar
   repository — is where an LLM is most useful, and where a ReAct-shaped tool
   loop is a reasonable way to work.
3. A pack cannot be authored by hand in a reasonable time, and a new domain
   (a CI gate, a PR policy) starts with no pack at all. If exploration is
   forbidden, adoption ends at "write every rule yourself first".

The docs read as if (1) forbids (2). It does not. The bug is scope: a rule
written for the verdict function was applied to the whole session.

## Decision

Three named run profiles. All three share one schema, one op layer, one signed
bundle gate. They differ on three axes — **pack authorship**, **session
shape**, **decision authority** — never on verdict purity.

| Profile | Pack | Loop | Who decides | Replay | Use |
|---|---|---|---|---|---|
| `frozen` | signed, human-authored, frozen for the run | deterministic pipeline | the engine | byte-identical from the branch | production, CI gates, branch protection, regulated work |
| `assisted` | LLM proposes rules/hypotheses/facts, a human signs | deterministic pipeline + sensing | the engine | committed artifacts + `FACTY_SENSE=cache` | pack authoring, onboarding a new domain (the pack factory) |
| `exploratory` | LLM may author rules and queries per case | agent loop with tools + the `facty mcp` server | the engine stays the oracle; the agent may act on its own answer | **replay-from-record** (every step committed as a Turn) | research, benchmarking, unknown domains, "help me find out" |

The invariant, across all three:

- the verdict path is pure — no LLM call, no clock, no randomness;
- every LLM output that can influence a verdict lands as a typed, committed
  artifact (fact with provenance, rule doc, Turn) **before** it is used;
- nothing uncommitted is trusted, and no artifact is promoted between profiles
  silently;
- `exploratory` verdicts are labelled non-authoritative.

## Why the profiles coexist

Determinism **by construction** for the verdict; reproducibility **by
recording** for the exploration. An exploratory session that commits every turn
replays exactly as it happened even though the path it took was not
deterministic in advance. That is a weaker guarantee than `frozen` and a much
stronger one than a chat log — which is precisely the point.

## Promotion path (how exploration pays for itself)

Exploration is not a dead end. A finding becomes a rule, the rule enters the
pack, the pack is signed, and the case is re-decided under `frozen`. The
verdict then replays. Exploration generates; the pack accumulates; frozen mode
proves. This is the compounding mechanism, and it is why the exploratory
profile is a feature rather than a concession.

## What this changes in practice

- ReAct-style loops are no longer "wrong fit" in general — they are wrong **in
  the verdict path**, and legitimate as an exploratory client of the engine.
  The banned thing is an LLM *judging*; an LLM *driving a tool loop that calls
  the engine* is a supported client, which is how `facty mcp` is already used.
- "No LLM-assisted authoring" (OPP-003) survives only in the sense that nothing
  LLM-authored becomes authoritative without human sign-off and a signature.
  Authoring assistance is the default in `assisted`.
- Every verdict doc carries its profile, so a downstream consumer can tell what
  kind of guarantee it has.

## Risks / mitigations

- **Prompt injection** — exploratory mode reads untrusted text with tools
  enabled. Sensing emits typed facts only, writes are gated through the ops
  layer, and exploratory profiles must not run against a case branch consumed
  by branch protection.
- **Anchoring** — an agent shown the engine's verdict will agree with it.
  Collect the agent's verdict blind, then reveal; treat agreement as signal
  only when blind.
- **Mode confusion** — a reader treats an exploratory verdict as a gate. The
  profile is mandatory on the Verdict doc and printed by CLI and UI.
- **Silent promotion** — an exploratory finding assumed to be re-decided.
  Promotion is an explicit op that re-runs the case under a signed pack and
  diffs the verdicts.

## Alternatives rejected

- **Keep the blanket prohibition** — blocks the pack factory, blocks dogfooding
  the gates we want to ship, and forces every new domain to start from
  hand-authored rules or nothing.
- **Allow LLM verdicts in a high-trust mode** — loses replay and branch
  protection, the only properties that make a gate trustworthy.
- **One "determinism level" knob** — reintroduces the framing PHILOSOPHY §4
  correctly rejected. Determinism of the *verdict* is not tunable; only the
  exploration is.
