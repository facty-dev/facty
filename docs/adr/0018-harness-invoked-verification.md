# ADR-0018 — Harness-invoked verification: the hook handler

**Date:** 2026-11-28
**Status:** decided (shipped, dogfooded in this repo's `.vibe/hooks.toml`)
**Related:** [ADR-0017](0017-gate-factory-transfer-protocol.md) (the
transfer protocol), [ADR-0016](0016-wellformedness-pre-rule.md) (R9),
[ADR-0015](0015-default-review-gate.md) (the gate),
[ADR-0013](0013-run-spectrum.md) (the run spectrum)

## Context

Frank Coyle's AI Engineer talk ("Ontologies as Guardrails for Agents")
names the seam this ADR occupies: think of the agent loop as a data flow,
and the guardrail opportunity is *between the loop's steps* — validate
tool input shape before the call, examine output semantics after. The
harnesses expose that seam as **hooks**.

Facty's existing integration surface is the MCP server — which is
**agent-invoked**: the LLM chooses to consult the verifier, and an agent
under pressure does not always choose to. Verification that depends on
the agent's goodwill is not verification.

## Decision

The gate ships as a **hook handler** (`./facty hook`, the vibe hooks wire
protocol: JSON on stdin, structured response on stdout), wired into this
repo's `.vibe/hooks.toml`:

| Hook | What runs | Cost | On deny |
|---|---|---|---|
| `pre_tool` (edit) | R9 on the old/new string pair — the precise diff invariant (zero false positives measured over three corpora) | microseconds | the edit never touches the file; the reason is the tool error the LLM sees |
| `pre_tool` (write) | whole-file delimiter balance — a report, not a deny (noisier than the pair invariant) | microseconds | — |
| `post_agent` | the mechanical layer over the turn's cumulative `git diff` | milliseconds | the deny returns as a retry message: the agent must address the named rule or stop — the self-correcting loop |
| `session_start` | the repo's measured conventions (from the project ontology) as `additional_context` for the **agent** | once per session | — |

Design rules, each measured or explicit:

1. **Mechanical first, probabilistic opt-in.** The hook paths run the
   deterministic layer only; the full v19 gate (sensing included) is
   `FACTY_HOOK_GATE=1`, for CI-like settings where a per-turn cost is
   affordable.
2. **The layer distinction holds**: `session_start` context goes to the
   coding agent's reasoning; the gate's *sensing prompts* stay clean
   (injecting ontology there costs 13% recall — measured, v13).
3. **Fail-open by default**: facty never blocks on its own crash; the
   hook may be configured `strict = true` once proven, escalating
   failures to blocks.
4. **MCP stays** — agent-invoked exploration, research, and calibration
   are still the right surface for questions; hooks are the surface for
   guarantees.

## Consequences

- Three integration surfaces, one engine: hooks (guarantees, harness-
  invoked), MCP (questions, agent-invoked), CI (the pipeline as harness
  — `gate-calibrate` + the gate in GitHub Actions, the dogfooding
  target).
- The hook handler is stdlib-only and reads a documented wire protocol;
  any hook-capable harness can wire the same command.
- Known gap: `post_agent` sees the cumulative diff, not a semantic
  changeset boundary — long sessions pay the mechanical check on the
  whole work-in-progress each turn (cheap, but worth revisiting if the
  gate grows).
