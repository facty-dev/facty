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

5. **The typed call follows the session's model.** The reason is coherence, not
   neutrality: a proposal facty makes should come from the model the agent is
   reasoning with, or the two disagree by accident. `sense.rs` therefore resolves
   its model as `FACTY_MODEL`, then `active_model` in the project's
   `.vibe/config.toml`, then a built-in default — from the *file*, because a
   child process does not inherit the session's environment (measured
   2026-12-12). `FACTY_PROVIDER_BASE_URL` moves the endpoint off Mistral, which
   is the whole of the local-serving story for now.

6. **Provider choice is the one overlap worth an experiment.** Not a framework
   adoption: a shim. Two providers behind one small trait of facty's own, the
   pinned corpus replayed through both, and the verdicts compared. `rig` covers
   this today (20+ providers, a release this month, pre-1.0 with breaking
   releases); whether it is worth the churn is answered by that replay, not by
   its download count.

6. **Structured output is a reason for our own client, not for a framework.**
   The harness exposes no schema-constrained generation: `vibe --help` lists 23
   options and none of them constrains the reply (`--output json` is the
   harness's own event stream, not the model's document). So a call whose answer
   must match a shape facty owns goes through `facty-gate/src/sense.rs`, which
   now asks for `response_format: {"type": "json_object"}` and still validates
   the keys it needs. Measured 2026-12-12: the provider honours the flag, and
   three proposals came back as one clean object that the tree accepted without
   a repair round. A framework would sit on top of exactly that call.

7. **The harness calls the MCP server, and the MCP server may call a model —
   once the approval gate lets it.**
   That is the composition worth having, and it is why `ost_propose_slices` is
   now on the tool list. An agent working an open-ended task (writing code,
   bootstrapping an ontology) spends its context on the task; a bounded question
   with a shape belongs to facty's client, which answers it once, validates it
   against the tree, and pins the answer so the next turn is free. The rule the
   registry enforces is therefore not "no spending": it is no merging, no
   rewriting history, no unbounded loop. Publishing a branch is the loop's work —
   a run that cannot push cannot watch its own CI — and the merge stays where the
   gate and a person (or the auto-merge policy) decide it. A harness that has the typed tools gets a cheaper
   path to the same question, and the tree still decides.

8. **A crate is adopted only when it beats the loop on evidence.** The criteria,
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
- **Where a typed call should live, in order.** Agentic work that needs tools and
  a worktree is the harness's job, and the harness stays. A question whose reply
  must be a document is `facty-gate::propose`'s job, cached and replayable. A
  caller that wants the result as data gets `Judged` as JSON
  (`facty strategy propose-slices --json`), which is the shape an MCP tool would
  return — `ost_propose_slices` stays `mcp: false` until the spend policy is
  settled, because a model calling it spends another model's budget.
- **The MCP server reaches a codegen loop; calling it headlessly is still
  gated.** `.vibe/config.toml` registers `./facty mcp`, and a worktree inherits
  that config without the built binary, so `scripts/vibe-harness.sh` exports
  `FACTY_BIN` at this checkout's binary. Verified 2026-12-12, in a real worktree:
  the wrapper lists ten tools with `FACTY_BIN` set and fails with build
  instructions without it; a headless session finds `facty_ost_tree` through
  tool discovery. What does not work yet is the *call*: under the harness's
  default `accept-edits` policy an MCP call comes back `tool_denied`, "Tool
  execution denied by approval callback", because a headless run has nobody to
  approve it. Under `--approval-policy auto-approve` the agent reaches facty
  through `./facty strategy tree` in a shell instead, which is the same answer by
  a wider door. Two candidates, neither settled: a per-tool permission for
  `mcp_facty.*` in the project config (unverified — one probe was inconclusive),
  or making the harness policy `auto-approve` with `scripts/vibe-guard.sh` as the
  only boundary, which is a safety decision, not a configuration detail.
- The provider shim is a slice of its own. Until it lands, a second provider
  means editing `sense.rs`, and this ADR says so rather than implying otherwise.

## Update (2026-12-12): the four mechanisms a client needs, and a second survey

A second pass over the Rust LLM ecosystem, and the first pass at making the client
usable from every surface, changed three things and confirmed one.

**The survey** (`docs/research/deps-log.md`, "Rust LLM clients and orchestration,
read 2026-12-12"). Every orchestration candidate pulls `tokio` and `reqwest` as
non-optional dependencies — `genai`, `langchain-rust`, `rmcp`, `dspy-rs`, the `llm`
crate — which would put an async runtime beside a blocking client and, in the bad
case, an orchestration loop inside the process that owns the verdict. `rig` is the
closest on weight (no tokio, `schemars` already in its tree, a pluggable
transport) and the furthest on churn: five crates split apart between July and
September, a 1.97 MSRV, and a release candidate in flight. `llm-chain` (last
publish 2023-11-15) and `kalosm` (2025-02-09) are abandoned. `schemars` alone would
be a clean addition — one job, no runtime — and facty's validator does not need it
yet. **Nothing was adopted**, and `dspy-rs` 0.7.3 fails the maintenance bar in §8
on its own release date.

What the corpus needs from a library is not orchestration but four mechanisms, and
they are now facty's own, in `facty-gate`:

1. **A cache key that names what answered.** `backend|provider|model|text|prompt`.
   Without the model in the key, pointing at another model replays the previous
   one's words and nothing says so. A cache written under the older
   `backend|text|prompt` key is still *read* — the corpora were pinned by a model
   nobody can name any more, and re-pinning them would mean paying for every case
   to relearn what a previous run already asked. Only new answers land under the
   fuller key, so the migration costs nothing and no entry lies about where it
   came from.

2. **A spend ledger.** One line per call that reached a provider
   (`llm-calls.jsonl`, beside the cache): time, operation, provider, model, prompt
   digest, tokens. A replay writes nothing, because the point is to make spend
   visible and a replay is not spend. It is the analogue of `.agentic/audit.jsonl`
   for the model half of the system.

3. **One repair, then refuse.** A proposal that misses a key is asked again once
   with the validator's reason appended — the reason names the path, which is the
   instruction the next attempt needs. It is a second question under its own prompt
   (so it caches separately), not a loop: after it, the answer is refused and the
   caller learns why. Nothing here decides whether an answer is good.

4. **A ceiling per surface.** The operation registry declares which operations can
   reach a model (`Op::spends`), `facty ops` prints it, and the MCP server allows
   32 such calls per session (`FACTY_MAX_MODEL_CALLS`). Generous on purpose: a
   circuit breaker for a loop that has lost the plot, not a budget. A refusal
   spends nothing, and the tools that cannot spend are never refused.

**The dashboard asks through the same client, from a queued job.** The Strategy
page's "Ask the model for slices" button dispatches a job
(`crates/facty-serve/src/jobs/propose_slices.rs`); the job runs the blocking client
on a blocking thread; the answer is judged by the tree in `facty_gate::slices` —
the same module the CLI calls, moved out of the binary so the two surfaces cannot
ask different questions — and lands as a draft in `.facty/proposals/<SOL>.json`.
Nothing in the tree changes. Accepting a slice is the form that already exists,
pressed by a person, so the page can ask on the operator's behalf and cannot decide
for them. No request handler calls a model: a page that blocks on a provider is a
page that times out on the day it matters.

**Superseded detail.** §6 above expected the key change to invalidate the pinned
corpus once. The legacy read means it does not: a replay is honest and free, and
only a fetch pays for the fuller key. The consequence bullet that kept
`ost_propose_slices` at `mcp: false` is also superseded — the operation is on the
tool list, and mechanism 4 is the limit that made that defensible.

**The sensing half is on the tool list too.** `facty_gate` judges a changeset the
way `facty gate` does — same function, one implementation — so a loop can ask
whether its own diff would pass before it hands the diff over, and gets the
decision a reviewer will see. It replays from the cache unless `live` says
otherwise, it counts against mechanism 4, and it cannot merge anything: the tool
that judges and the action that publishes stay on opposite sides of the surface.
