# Frank Coyle, "Ontologies as Guardrails for Agents" — mapped to facty

Source: AI Engineer talk (youtube.com/watch?v=438fSpJ-FjE, transcript read
2026-11-28; raw scrape in `.firecrawl/`). Frank Coyle, UC Berkeley.

## The talk, compressed

Two lineages converge: agentic AI (McCarthy, Minsky) and ontologies
(Aristotle → Gruber's "a formal specification of a shared
conceptualization"). The convergence is neurosymbolic AI, which Coyle
defines in one line: **"probabilistic reasoning on the inside, logical
constraints on the outside."** LLMs are "brains in a box" — tokens in,
tokens out; they do not store facts, and hallucination is not a flaw but
the probabilistic system working as designed. What makes them dangerous
is the **loop**: Böhm–Jacopini proved sequence + conditional + loop is
Turing complete, and harnesses gave LLMs loop control ("my job is to
write loops" — Boris Cherny; "design loops that prompt your agents" —
Peter Steinberger).

The operative move: **think of the agent loop as a data flow** — split
the while loop out and guardrails go *between the steps*: validate the
shape of tool input before the call, examine the output against the
semantics after. The frontier harnesses expose exactly this seam as
**hooks** (session events, prompt submit, permission, pre-tool-use,
post-tool-use): "the hook is the guardrail opportunity."

On ontologies: definitions before reasoning (the hot-dog/sandwich
lesson — agree the glossary first), a ladder of **taxonomy → ontology →
knowledge graph → guardrails**, borrowing terms from existing
vocabularies (schema.org, FOAF, SKOS, PROV-O) — "the ontology pick and
roll." Expert systems died because they could not scale the expertise,
"but we're not having to scale the expertise — it's you, your
organization, finding the rules for your processes." And in knowledge
graphs the *relation itself is an entity* that carries provenance.

## The mapping

| Coyle (talk) | Facty (built + measured) |
|---|---|
| "Probabilistic inside, logical outside" | the architecture, verbatim: LLM senses, engine adjudicates; the verdict path has no LLM |
| Guardrails between the loop's steps | the gated ops layer; now concretely the hook handler (ADR-0018): pre-tool shape validation, post-turn semantic validation |
| "The hook is the guardrail opportunity" | `./facty hook` — the vibe hooks wire protocol; harness-invoked, not agent-invoked |
| Taxonomy → ontology → knowledge graph → guardrails | conventions → ProjectOntology → TerminusDB case facts → R1/R5/R9 rules; facty's edge: the factory bootstraps the ladder per repo (research → calibrate) |
| Validate tool input shape; examine tool output semantics | R9 on the edit's old/new pair before the write; the mechanical gate over the turn's diff after |
| LLMs don't store facts; hallucination is the system | the bench's construction-true labels + executed harness: mechanical ground truth, not model opinion |
| Relations are entities carrying provenance | the Turn/derivation lineage: fact ← rule ← facts, replayable (FACTY_SENSE=cache) |
| Borrow terms, not formats (pick and roll) | ADR-0014's stance exactly: no W3C/RDF/OWL baggage, plain typed JSON — but the research phase can borrow vocabulary |
| "Not scaling the expertise — the org finds its rules" | the pack factory: the elicitation loop, with the LLM accelerating the finding and the engine verifying it |

## The one practical gap it names — and our answer

Coyle's hooks point exposes the weakness in an MCP-only integration: an
MCP tool is **agent-invoked** — the LLM chooses to consult the verifier,
and an agent under pressure does not always choose to. A hook is
**harness-invoked** — the gate runs whether the agent wants it or not.
That is now the architecture (ADR-0018):

```
        ┌─ pre_tool ──── R9 on the edit pair: a broken edit never lands
agent   │
loop ───┼─ post_agent ── mechanical gate on the turn's diff; a deny comes
        │                back as a retry message — the agent must address
        │                the named rule or stop (self-correcting loop)
        └─ session_start ─ the repo's measured conventions as agent
                         context (the sensing prompts stay clean —
                         measured: ontology in a sensing prompt costs
                         13% recall; this is a different layer)
```

Fail-open by default — facty never blocks on its own crash; `strict`
escalates once the wiring has proven out. The full v19 gate is opt-in
(`FACTY_HOOK_GATE=1`) for CI-like settings where a turn's cost is
affordable.

## Where this puts the roadmap

1. **Harness integration** (this): hooks in vibe (shipped, dogfooded in
   `.vibe/hooks.toml`), same wire protocol for any hook-capable harness.
2. **MCP** (existing): agent-invoked exploration, research, calibration.
3. **CI** (next): `gate-calibrate` + the gate in GitHub Actions — the
   third surface, where the harness is the pipeline and the hooks are
   workflow events. The dogfooding target named months ago.
