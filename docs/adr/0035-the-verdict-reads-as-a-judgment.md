# ADR-0035: The verdict reads as a judgment — sections, not a score

**Status:** accepted (2026-12-15). Defines the decision document's shape and the verdict
vocabulary the audit found undefined.

## Context

A verdict is the product. Until now it has been an envelope with fields — `verdict`,
`reasons`, `checks`, `explanations`, `ranking`, `trace` — which is enough for a program
and not enough for a person. Nothing in it said what the fact pattern was, which questions
were being decided, which sources were believed and why, or what the outcome obliges.

A judgment is the document that has solved this, for centuries, for readers who are not
lawyers: it states what happened, identifies the questions, sets out the principles and
tests, weighs the evidence, cites what came before, and orders a disposition. The
metaphor is useful precisely because it is *not* technical — a person who has read one
court decision can read a verdict.

Canadian judgments are a good reference because they are deliberately plain: numbered
paragraphs, a summary up front, and reasons organised issue by issue rather than as one
argument.

## The decision

**1. A decision has named sections, and each answers a question a reader will ask.**

| Section | The question it answers | It may cite |
|---|---|---|
| `summary` | what happened and what I decided, in a paragraph | the order below |
| `findings` | what I found, fact by fact | fact ids, sources, spans |
| `issues` | what I had to decide | claims from the pack |
| `analysis` | for each issue, the reasoning | rules, derivations, falsifiers |
| `credibility` | which sources I believed, and why | evidence classes, corroboration, discounts |
| `authorities` | what came before, and what weight I gave it | settled work products, as `custom` |
| `verdict` | the conclusion | the analysis |
| `order` | what follows from it | the policy in force |
| `costs` | what the decision cost to reach | spend, calls, tokens |
| `trace` | the derivation behind each finding | derivation rows |

**2. Reasons are organised per issue.** An issue is a claim the pack raised; the analysis
addresses them one at a time, each with the test applied and the falsifier's outcome. A
flat list of reasons is what this replaces.

**3. Credibility is a section, not a tone.** For each source the decision records its
class (direct, corroborated, expert, custom, hearsay), whether it was corroborated
independently, and any discount applied — including age, for precedent (ADR-0034). A
reader can therefore see *why* one source outranked another instead of inferring it from a
number.

**4. Authorities are cited with the weight given.** Past work products appear in a list
with their settlement and their class, never woven invisibly into the reasoning. This is
what keeps "custom is the weakest admitted class" visible to a reader rather than a hidden
constant.

**5. The order is separate from the reasons, and every verdict has one.** A conclusion is
not an instruction; the order says what follows.

| Verdict | What it means | The order it carries |
|---|---|---|
| `pass` | every claim held or was explained | eligible to merge under the policy in force; the comment records the claims |
| `block` | at least one falsifier fired | withhold merge; the comment names the claim, the evidence and the remedy |
| `unproven` | a claim was never evaluated | withhold merge until it is; the comment names what could not be read and why |

`unproven` is the honest middle: not a pass, not a refusal, but a refusal to pretend. It is
the section-level version of a judge saying the record does not permit a finding.

**6. An empty section says it is empty.** No findings is `unproven`, not a blank field. No
authorities is the sentence "none cited", not an omitted key. A reader should never have to
distinguish "nothing here" from "we forgot".

**7. Plain words, numbered sections.** `summary`, `findings`, `issues`, `analysis`,
`credibility`, `authorities`, `verdict`, `order`, `costs`, `trace` are ordinary English.
No Latin, no "hereinbefore", and no abbreviations a reader has to look up — the audience
is a product manager or a senior engineer, which is the same rule the reason registry
already follows.

**8. The decision is rendered, not summarised.** The comment on a pull request, the
dashboard page and the CLI output are three renderings of these sections. None of them
composes its own prose, so they cannot disagree about what was decided.

## Consequences

The document grows. That is the cost of being readable, and it is repaid the first time
someone disputes a verdict: they can point at a section instead of at a number, and the
sections map onto the hierarchy of authority — a `block` grounded in `legislation` is a
different argument from one grounded in `policy` (ADR-0035's sibling, §3.1).

`credibility` also gives the evidence classes somewhere to live. ADR-0034 declared them;
this says where a reader meets them.

Two things this deliberately does not adopt. There is no dissent, because the engine has
one answer and a second opinion would be a different decision with its own id. And there
are no procedural rulings, because the engine does not run a trial; the `analysis` section
carries everything a party would need to respond to.

The remaining gap this does not close is the question lifecycle — a judgment resolves
issues, but here the issues can also be *asked*, and the states of a question are still
undefined.

## Validation

- Every finding cites a fact id and a source, and the trace resolves it.
- Every authority names a settled work product and a class; an unsettled one is refused.
- Every verdict carries an order, and `pass` never appears with a fired falsifier.
- An empty section renders as an explicit sentence, never as an absent key.
- The three renderings (comment, page, CLI) are asserted against the same sections in a
  parity test.

## Related Decisions

[ADR-0024](0024-a-judgement-is-claims-and-falsifiers.md) (claims and falsifiers, which the
`issues` and `analysis` sections make visible),
[ADR-0034](0034-preponderance-weighs-the-survivors.md) (evidence classes, which the
`credibility` section records),
[ADR-0032](0032-identity-and-labels.md) (a decision needs a citable label, its neutral
citation),
[ADR-0027](0027-datalog-facts-and-a-rete-shaped-orchestrator.md) (the reasoning-first
principle this document displays).

## Revision History

- 2026-12-15 — created, giving the decision a judgment's sections and the verdict a
  vocabulary with orders.
