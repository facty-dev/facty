# Gary Marcus, late 2026 — what his latest statements say about this architecture

Sources (read 2026-11-27, raw scrapes in `.firecrawl/`):

1. [Levent Alpöge has solved the Riemann Hypothesis with help of Claude! What does it mean?](https://garymarcus.substack.com/p/levent-alpoge-has-solved-the-riemann) (Nov 22, 2026)
2. [BREAKING: Employees at OpenAI and Anthropic are panicking](https://garymarcus.substack.com/p/breaking-employees-at-openai-and) (Nov 24, 2026)
3. [Report from the Vatican](https://garymarcus.substack.com/p/report-from-the-vatican) (Oct 31, 2026 — his own remarks + Pope Leo XIV's five points, which he endorses)

## The one insight that matters most

Marcus's Riemann piece names the exact gap this project targets. The only
domain where LLM+AI just delivered a historic result is the only domain
with a mature **symbolic verifier (Lean)** and a **hand-built formal
library (mathlib — 2M lines, years, thousands of contributors)**. His
words: formal verifiability is "straightforward in math but difficult to
achieve elsewhere," and his 2024 prediction that "verifiable methods
have helped more with math than with other domains" is confirmed.

The Alpöge–Claude–Lean–mathlib stack maps one-to-one onto facty:

```
Alpöge   ≈ the human supervisor (pack factory, the PO)
Claude   ≈ the sensing LLM (probabilistic half)
Lean     ≈ the deterministic engine (verdict path, no LLM)
mathlib  ≈ the pack + ontology (the domain's formal library)
months of iteration ≈ the sensing/judging ratchet
```

Math has mathlib because thousands of people formalized it by hand.
Nobody will hand-write the mathlib for claims adjudication, incident RCA,
or PR review. **Facty's reason to exist is bootstrapping that library:
the factory loop induces the ontology and rules from the brownfield
itself.** Every domain deserves its mathlib; facty is the machine that
builds it.

## The other statements, and how they land here

| Marcus (late 2026) | Facty counterpart |
|---|---|
| "The mind is not one thing, but many" — prediction is one module; reasoning is another; the field bet everything on one | the neurosymbolic split: LLM senses, engine reasons — the modules exist and never swap jobs |
| LLMs are "really skilled at predicting… not so skilled at reasoning… not very good at sticking to instructions" ("don't invent references" → they still do) | measured, not just asserted: injecting ontology into the sensing prompt cost 13% recall — the model reads priors as permission. That is why ontology seeds rules, never prompts |
| LLMs are "bulls in a china shop, reckless and hard to control"; capabilities grew without interpretability or control | the gated ops layer: LLM outputs are typed, committed, replayable; the verdict path has no LLM at all; senses are sandboxed (no web egress in the VM) |
| Praises Bengio's "safe by design, follows instructions by design" | facty does at the decision level what Bengio wants at the model level: enforcement lives outside the probabilistic component |
| Pope's point (endorsed): "A reliable system… is of greater value than one exceptionally powerful but whose consequences cannot be foreseen or controlled" | determinism as baseline; the sell is the reliable verdict + audit trail, not the model |
| Pope's fifth point: institutions need "shared standards, independent oversight… decisions examined, challenged, with remedies" | the Turn/derivation trace + signed bundles + append-only audit; plain-language reasoning chains make review possible at scale |
| DeepBlue caution: special-purpose wins don't generalize; don't over-claim | rule 9 of AGENTS.md — every capability claim maps to a replayable artifact; the bench reports its own artifacts and exclusions |

## What to do with this

- Pitch framing: "mathlib for every domain" / "the Lean of messy domains."
- The bench's measured findings (constraint-following failure in prompts)
  are independent evidence for a claim Marcus only argues from anecdotes.
- Do NOT claim generality beyond what is measured — Marcus's DeepBlue
  point is also a warning about our own press.
