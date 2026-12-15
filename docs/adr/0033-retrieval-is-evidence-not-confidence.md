# ADR-0033: Retrieval is evidence, not confidence

**Status:** accepted (2026-12-15). Lifts the embeddings deferral in
[REASONING-SYSTEM.md](../REASONING-SYSTEM.md) §11 and constrains how a similarity
may be used.

## Context

[ADR-0031](0031-numbers-name-their-reference-class.md) forbade model-supplied
numbers because a probability needs a reference class we can name, and a language
model cannot supply one. It left open what *can* supply one.

Retrieval can, and it is stack-native. Postgres already carries `hstore` and `ltree`
in this project; `pgvector` adds a nearest-neighbour index, `tsvector` with GIN adds
lexical ranking, and `pg_trgm` adds fuzzy matching. None of them produces a
probability — a BM25 score is unbounded and corpus-relative, a cosine distance is a
distance — but each produces **votes**, and a vote has a denominator.

There are two ways to get this wrong, and both look reasonable from a distance.
Treating a similarity as a confidence is the first. The second is subtler: labelling
a neighbour with a model's own assertion, which retrieves the model's earlier guesses
as though they were evidence and manufactures certainty out of repetition.

## The decision

**1. Three mechanisms, three different jobs.**

| Mechanism | Native support | Job |
|---|---|---|
| kNN over embeddings | `pgvector` HNSW, ordered by `<=>` | an empirical prior from already-settled outcomes |
| lexical ranking | `tsvector` + GIN, `ts_rank` (ParadeDB's `pg_search` for real BM25) | finding the spans worth reading at all |
| trigram similarity | `pg_trgm` + GIN | collapsing near-duplicates before anything is counted |

**2. A score is provenance; a count is arithmetic.** A retrieval score is stored with
the methods and parameters that produced it, for a reader to judge. A rule compares a
**rate or a count** — `support_rate`, `support_count`, `coverage` — never a
similarity, and the threshold it compares against is a declared measure keyed by
method, model and version, the same rule ADR-0029 applies to analysers.

**3. Labels come only from settled outcomes.** A neighbour is labelled by a decision
that was reached, or a case that was closed, never by a model's assertion, an open
question, or the material under judgement. The case being judged is excluded from its
own neighbour set, so an argument cannot cite itself.

**4. Retrieval is a sensing activity, so it happens when the index is built.** The
matcher never calls a database for neighbours. A kNN pass during the build turns
settled outcomes into ordinary facts:

```json
{ "id": "knn:prior:insurance-claim-fraud:settled-outcome",
  "subject": "insurance-claim-fraud", "predicate": "settled_prior",
  "value": 0.7, "confidence": 1.0,
  "source": "knn@mistral-embed-2026-11, k=10, index sha256:…",
  "label": "70% of ten nearest settled cases",
  "title": "Seven of the ten nearest settled cases reached the same verdict" }
```

The number is `observed` in ADR-0031's sense: it has a sample, a method and a corpus
snapshot. It enters the verdict as a fact, which is why the engine stays pure,
deterministic and network-free, and why a replay re-runs nothing.

**5. Embeddings are model calls and obey the one-client rule.** They are cached under
the same `backend|provider|model|text|prompt` key, logged in `llm-calls.jsonl`,
counted as spend, and replayed rather than recomputed. A missing vector is
regenerated explicitly or reported as a gap; it is never filled silently inside a
build, because a model call hidden in an index build is spend nobody audited.

**6. Duplicates are collapsed before counting.** A support count that double-counts
one clause quoted twice is worse than no count, so near-duplicates merge by trigram
similarity first and the merge is recorded — which spans became one — because a
silently collapsed count is its own kind of lie.

## Consequences

`pgvector` becomes a real extension in the stack, which is consistent with the
project's native-first preference and with the two extensions already installed. It
also means the dashboard can answer questions the engine never asks: "which settled
cases look most like this one" is a query, and it is the first genuinely useful thing
an operator can do with a corpus that the reasoning layer does not need.

A rate carries its `k` as its sample, so `k=10` reads as weak evidence in exactly the
way a prior with a small sample should. Nothing needs a separate confidence concept;
the sample size is the honesty.

The deferral in §11 is lifted for retrieval and stays in place for everything else.
What this does *not* license is a model's self-assessment travelling through the
kNN door: an assertion is not an outcome, and rule 3 is the line.

Two costs are worth stating. Embedding a corpus costs money per document and must be
re-run when the model changes, which the cache key handles by invalidating rather than
silently mixing vectors from two models. And a retrieval built over a corpus that
later improves will not reproduce its own numbers unless the corpus snapshot is in the
key, so the key includes it — a better corpus is a new index, not a changed answer.

## Validation

- A replay with the same index key returns the same neighbour set and the same rate.
- A neighbour set containing the case under judgement is rejected.
- A neighbour labelled by a model assertion is rejected, naming the assertion.
- Near-duplicate spans collapse before any count is computed, and the merge is
  recorded.
- A rule AST that compares a similarity score is rejected by validation, not merely
  discouraged by review.

## Related Decisions

[ADR-0031](0031-numbers-name-their-reference-class.md) (which numbers are legal, and
why this is one), [ADR-0026](0026-facty-coordinates-the-model-is-a-client.md) (one
client, one cache, one ledger), [ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md)
(reasoning first, storage chosen per need), [ADR-0028](0028-engine-internals-one-matcher-three-modes.md)
(the engine computes entailment, not retrieval).

## Update (2026-12-15): the unit is the work product, and resemblance is not a reason

Rule 3 said labels come from settled outcomes. Two refinements, after the observation
that history certainly exists — diffs, review comments, decisions — while a judgement
still cannot rest on resembling it, because the semantic validity of the work product is
the criterion.

**The unit is the work product, not the case.** A case is a branch, and it holds many
diffs, comments and decisions, each with its own outcome. The index is built over those,
and `spans` are extracted from them.

**Settledness is recorded rather than assumed.** A merged pull request is settled by the
merge, a comment when its thread resolved, a decision when it was reached. Each record
carries an outcome and who settled it; an unsettled one may inform retrieval and may
never label a neighbour.

The most valuable thing a corpus of work products offers is not similarity but
**conflict**: this decision says a code path is safe, the settled decision on another pull
request says the same path is untested. That is a fact about two records, it is worth
building before any prior, and similarity is only what gets you to the pair. And a reason
may never be resemblance — "similar to #48" is not a claim about this change.

## Revision History

- 2026-12-15 — created, making retrieval a sensing activity that produces observed
  facts.
- 2026-12-15 — the unit is the work product, settledness is recorded, and resemblance
  is never a reason.
