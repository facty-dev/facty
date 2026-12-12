# ADR-0026: facty coordinates; the model is a client with two roles

**Status:** accepted (2026-12-12).

## Context

The question: should facty adopt a Rust equivalent of LangGraph, pydantic-ai or
DSPy to coordinate its model calls?

The survey is in `docs/research/deps-log.md` ("Rust equivalents … read
2026-12-12"): versions, download counts and release dates from crates.io, and the
READMEs of `rig`, `graph-flow` and `adk-rust`. Three things came out of it. The
two abandoned candidates (`llm-chain`, `kalosm`) are out. The structured-workflow
frameworks (`graph-flow`, `adk-rust`) persist sessions so a run can resume, which
is durable execution rather than replay: resuming continues, replaying
re-decides. And the one real overlap with facty is not coordination at all — it
is **provider abstraction**: `sense.rs` hardcodes one endpoint, so AGENTS.md rule
11 ("provider choice is config, not code") is a promise the code does not keep.

What facty already has bears on the question. `facty-gate/src/sense.rs` makes
typed calls to the model over HTTP with a disk cache keyed by
`sha256("<backend>|text|<prompt>")`, so a replay is free and deterministic.
`facty-engine` owns the state machine, and `facty-gate::decide` walks claims and
falsifiers to a verdict without a model in the path. Both loops that write code
or packs (`facty run`, `facty author`) treat the model as an external command:
stdin in, JSON out, validated by facty. None of the three is coupled to a
framework.

## The decision

**facty is the coordinator. A model gets exactly one of two roles, and neither
needs a framework.**

1. **Sense.** Evidence in, typed facts out, cached, replayable. Shipped, and the
   reason a verdict replays without a model call.

2. **Propose.** A typed object the engine will judge: a hypothesis, a rule, a
   constraint, a candidate slice. The shape is a schema facty owns, the failure
   mode is a rejected proposal rather than a bad verdict, and the answer must
   come back cacheable so the same case replays.

3. **The verdict path never gains a model call.** This restates ADR-0003 §1 on
   purpose: every framework in this family is a loop, and a loop in the verdict
   path is the failure the whole design exists to prevent. An exploratory agent
   loop that wants the engine calls it through `facty mcp`, which is a client.

4. **Code generation keeps an external agent loop.** `facty run` needs tools, a
   worktree and a test runner; a single typed request cannot write and check
   code. So the loop stays external, and the bound on it stays facty's
   (`--max-attempts`, `--max-stalled`, plus the gate and the ontology's
   source-and-tests rule), never the model's own judgement about being done.

5. **Provider choice is the one overlap worth an experiment.** Not a framework
   adoption: a shim. Two providers behind one small trait of facty's own, the
   pinned corpus replayed through both, and the verdicts compared. `rig` covers
   this today (20+ providers, a release this month, pre-1.0 with breaking
   releases); whether it is worth the churn is answered by that replay, not by
   its download count.

6. **A crate is adopted only when it beats the loop on evidence.** The criteria,
   in order: it replays from a disk cache with no network; it validates typed
   output against a schema facty defines; it can be kept out of the verdict path;
   and it wins the same slice twice — once on facty's loop, once on its — on
   replayability, tokens and failure modes. Fashion and adoption counts do not
   satisfy any of the four.

## Consequences

- No new dependency today. The primitive to reuse is `SenseCache`: prompt in,
   text out, cached, deterministic on replay, and the one thing every framework
  would have to reimplement anyway.
- The gap this named — facty calls the model directly to sense, and not to
  propose — is closed: `facty-gate::propose` and `facty strategy propose-slices`
  ask the model directly and the tree judges the answer before anybody reads it.
- DSPy's actual contribution, prompt optimisation against a metric, has a facty
  analogue that is not yet built: the benchmark corpus plus the sensing cache
  can measure a prompt change, and nothing optimises one. That is a later
  experiment, and it is a measurement rather than a dependency.
- The provider shim is a slice of its own. Until it lands, a second provider
  means editing `sense.rs`, and this ADR says so rather than implying otherwise.
