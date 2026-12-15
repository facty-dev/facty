# The interview — questions as data, order from the engine

**Status:** built for `ost` and `ontology` (shape, then what it lets through); specified for `slice` and `review` · **Date:** 2026-12-14
**Inputs:** [design record](research/interview-as-slots-2026-12-14.md) (what we took from docassemble and what we refused), [AGENTS.md](../AGENTS.md) rule 13 (symbolic logic wherever it can apply), [USE-CASE-DOC-ASSEMBLY.md](USE-CASE-DOC-ASSEMBLY.md) (the richer slot model this is the first slice of)

**ELI5:** most people who are handed an opportunity solution tree have never
heard of one, and a blank form helps nobody. The interview asks one question at a
time, in the order the thinking goes, and writes the artifact as the answers
arrive. Which question comes next is a fact about the artifact, decided by the
rules engine rather than by a script or by the model. The terminal, the dashboard
and an agent in a harness therefore ask the same question.

## What an interview is

The interview is four parts; only the chain is code.

| Piece | What it is | Where it lives |
|---|---|---|
| A table | the questions, as data: a slot, the words, the reason, the slots that must come first | `crates/facty-gate/src/interview.rs` |
| A reader | what the artifact already states, in the slot vocabulary | same file, `known` and `known_ontology` |
| The chain | facts and rules the engine forward-chains to open the next question | same file, `first_unanswered` |
| A surface | asks the question, hands the answer to the operation that writes it | CLI, dashboard, a harness's question tool |

The chain is shared. A surface supplies the artifact and the words a person sees,
never a sequence.

## Definitions

- **Slot** — one thing the artifact has to state before it is finished, named
  `<layer>.<thing>`: `goal.measure`, `tests.runner`, `chosen.bet`. A slot is
  either **answered** (the artifact states it) or **open**.
- **Question** — a row of the table. It asks for one slot and declares the slots
  that must be answered before it can be asked. It does not declare what comes
  after it; that is derived.
- **Interview** — the pairing of a table with a reader. Over when no question
  qualifies, which is the same statement as "every slot that had to be filled is
  filled".
- **Kind** — the name of an interview: `ost`, `ontology`. Two more are specified
  below and not built.

## One turn

```
artifact (strategy/tree.json, .facty/ontology.json, …)
   │  known()          which slots it states
   ▼
facts      answered:<slot> …  open:<slot> …        one per slot
rules      ask-<slot>: when open:<slot> and answered:<requires…> → open a question
   ▼
facty-engine  forward chain → rank
   ▼
the first question it opened
   │  a surface asks it, in the table's words
   ▼
a person answers
   │  the operation that owns that edit (ost_solution_create, ontology edit, …)
   ▼
the artifact changes → next turn
```

## The two built kinds

### `ost` — the opportunity solution tree

Reads `strategy/tree.json` through `StrategyStore`.

| Slot | The question | Needs first | Where an answer lands |
|---|---|---|---|
| `goal.statement` | What outcome does this project serve, in one sentence? | — | `Goal.statement` |
| `goal.measure` | How would you recognise that outcome? | `goal.statement` | `Goal.measure` |
| `problem` | What is in the way, in the words of whoever has it? | `goal.statement` | a new `Opportunity` |
| `chosen.problem` | Which problem will you work on first? | `problem` | recorded by a bet beneath it |
| `bet` | What could you do about it? | `chosen.problem` | a new `Solution` |
| `chosen.bet` | Which bet will you try? | `bet` | recorded by a slice beneath it |
| `slice.statement` | What would you test first? | `chosen.bet` | a new `Experiment` |
| `slice.signal` | What would let that slice fail? | `slice.statement` | `Experiment.passSignal` |

Some entries in this table carry a decision worth knowing:

- **The measure is its own turn.** `set_goal` accepts a second call only when the
  statement is identical, so completing an outcome that arrived without a measure
  is a fill, and rewriting it is refused. Without that, the question could be
  asked and never answered.
- **A choice is recorded by what was built on it.** The tree has no
  `chosenProblem` field. `chosen.problem` counts as answered when a bet exists,
  and `chosen.bet` when a slice exists, because that is what choosing left behind.
- **The list rows repeat.** `problem`, `bet` and `slice.statement` are asked again
  for as long as the person has another one. The table names a slot, not a count;
  the surface decides when the list is done.

### `ontology` — the shape of a repository

Reads `.facty/ontology.json` through `facty_gate::Ontology`.

| Slot | The question | Needs first | Where an answer lands |
|---|---|---|---|
| `source.paths` | Which paths hold the code? | — | `source.path_pattern` |
| `source.language` | What language is that code written in? | `source.paths` | `source.language` |
| `tests.paths` | Where do the tests live? | `source.paths` | `tests.path_pattern` |
| `tests.runner` | What command runs them? | `tests.paths` | `tests.framework` |
| `tests.assertions` | What does an assertion look like here? | `tests.paths` | `tests.assertion_tokens` |
| `extension.exemption.claim` | Which change does this repository let through that the general rule would stop? | — | the record, until the exemption is whole |
| `extension.exemption.scope` | Which changed paths does that condition cover? | the claim | the record, until the exemption is whole |
| `extension.exemption.source` | Which pull request or commit shows it in use? | the scope | `exemptions[i].source` |

The last three are what **extending** the ontology is, and they behave the way the
rest of the interview does: once an exemption is written, the claim question is
asked again, so the interview keeps offering to add one until the person answers
`none`. The answer `none` closes all three, because a scope and a source belong to
a claim.

Two of them are held rather than written. A claim with no scope is not an
exemption — the document's own `problems()` says so — and writing half of one
would leave a claim in the document that explains nothing. So the record keeps
`claim` and `scope` until `source` arrives, and the write happens then, in one
document write, with the record cleared afterwards.

`source` may be `none`: an exemption with no pull request behind it still explains
a change, it just has no evidence to show. The trace will say so.

The shape rows and the extension rows are separated by order, not by a mode. The
extension question has no prerequisites, so it is eligible from the first turn;
the table's priority is what puts it last, which means a repository whose shape is
already stated is asked about exemptions straight away.

## The record — answers the artifact cannot hold

`.facty/interviews/<kind>.json`:

```json
{
  "@type": "InterviewAnswers",
  "kind": "ontology",
  "said": {},
  "none": ["extension.exemption.claim", "extension.exemption.scope", "extension.exemption.source"]
}
```

Two maps: `said` holds a slot's answer while it waits for the rest of an answer to
arrive, and `none` holds the slots a person closed by saying there is nothing to
state. A slot is answered when it appears in either.

The record exists because a document cannot say *never asked*. An empty
`exemptions` list is what both "this repository lets nothing through" and "nobody
looked" look like, so a question about it could be asked forever. The record turns
the second into a decision a later reader can see.

It holds answers only. Once an answer belongs in the document, it is written there
and removed from the record; an answer that was refused is left in the record and
reported, never silently dropped.

## The chain

Rule 13 of [AGENTS.md](../AGENTS.md): a judgement expressible over typed facts and
rules goes through `facty-engine`. "What is still unstated" is such a judgement,
so it is a chain and not a scan.

One compiled rule, abridged to what decides the order and the question:

```json
{
  "id": "ask-bet",
  "when": [
    { "subject": "artifact", "predicate": "slot", "valueString": "open:bet" },
    { "subject": "artifact", "predicate": "slot", "valueString": "answered:chosen.problem" }
  ],
  "then": [{ "op": "open", "question": { "id": "bet", "slot": "bet", "priority": 4 } }]
}
```

**Order.** The engine ranks open questions by how many live hypotheses they would
split, then by `priority` ascending, then by id. An interview question
discriminates nothing, so `priority` decides — and `priority` is the row's index
in the table. The table's order is the order among the questions whose
prerequisites are met, and the prerequisites are what make an interview a widening
question followed by a choosing one rather than a form.

**The negative is data.** Conditions compare one subject, predicate and value;
there is no negation, so no rule can say "this slot is empty". The caller states
it instead: an `open:<slot>` fact is written for every unanswered row. The rule
then reads entirely positive. Putting the statement in the facts rather than in
control flow is the pattern rule 13 records.

**Why not a scan.** The scan this replaced gave the same answers. What it could
not do is say why, and it could not take a question that branches on an answer's
content without a new `if` beside it. A row with a condition on another answer's
value is the next thing this shape buys, and it needs no new code.

## The surface contract

### Command line

```bash
./facty interview --kind ost --next [--repo-dir .]              # one question, as JSON
./facty interview --kind ontology --next [--repo-dir .]         # same, for the ontology
./facty interview --kind ontology --answer <SLOT> <VALUE>       # answer one slot
./facty interview --kind ontology --guide                       # the conversation
./facty interview                                               # the ost conversation
./facty strategy interview [--next]                             # the tree-named entry points
```

`--next` is read-only and deterministic: same artifact, same bytes. A harness reads
it and answers through `--answer`, one slot per call.

A person at a terminal gets the conversation instead: `--guide`, or simply a
terminal on stdin, which is what the command assumes when nobody pipes it. The
guide asks the chain's next question, writes the answer, and asks again — so a
refused answer is asked again rather than dropped, and an answer that opens a
question gets that question.

`--answer` is how the ontology's answers are written, and it writes the document
the kind owns. The tree's answers take a different route on purpose: each is an
operation under `facty strategy` with its own validation, and intent enters from a
person there. The ontology's five shape slots and three exemption slots needed a
way to be stated at all, which is what `--answer` is for.

So that a harness needs no document to conduct the tree's interview, every question
carries the operation that writes it:

```json
"answer_with": { "operation": "strategy solution-create", "cli": "facty strategy solution-create" }
```

A harness reads `--next`, asks the person, and runs the named operation. The walk, in
full, against a checkout with no tree:

```bash
./facty interview --next                     # goal.statement  → strategy goal-create
./facty strategy goal-create "<the outcome>" --measure "<how you would recognise it>"
./facty interview --next                     # problem         → strategy opportunity-create
./facty strategy opportunity-create "<what is in the way>"
./facty interview --next                     # chosen.problem  → strategy solution-create
./facty strategy solution-create OPP-1 "<what you would do>" --bet "<what it bets>"
./facty interview --next                     # chosen.bet      → strategy experiment-create
./facty strategy experiment-create SOL-1 "<the hypothesis>" \
    --measure "<what is measured>" --threshold "at most 0" --source "reviews:blocked" \
    --journey "<the path a person walks>"
./facty interview --next                     # stage: done
```

`--print-prompt` shows what the run would hand the agent, before a worktree exists:

```bash
./facty run EXP-1 --proposer ./scripts/vibe-harness.sh --print-prompt
```

A test asserts that every operation the feed names appears in `facty ops`, so the feed
cannot name a command nobody serves. `--answer` on a tree slot names that operation
rather than refusing flatly, and it writes nothing: the tree is an artifact with its
own validation, and the person's words reach it through the operation.

### The feed

One question, as JSON. Fields for `ost`:

| Field | Meaning |
|---|---|
| `@type` | `InterviewQuestion` |
| `kind` | `ost` |
| `stage` | the layer, in the words the surfaces use: `outcome`, `problems`, `pick-problem`, `bets`, `pick-bet`, `slices` |
| `header` | the stage, as a short chip for a question tool |
| `slot` | what the answer fills |
| `question` | the row's words |
| `why` | why it is asked |
| `context` | the same reason plus the slots already answered, for the line under the prompt |
| `answered` | the slots the artifact states |
| `options` | `chosen.problem` and `chosen.bet` only: `[{label, description}]`, the statement and the id |
| `problem`, `solution` | `bet` and `slice.statement` only: the id the new row lands under |

A finished interview answers with `stage: "done"` and the slots. The other kinds
carry `@type`, `kind`, `stage`, `slot`, `question` and `why`, and no options:
there is nothing to choose between.

Real output, an outcome with no measure:

```json
{
  "@type": "InterviewQuestion",
  "answered": ["goal.statement", "problem"],
  "context": "A goal with no measure cannot be missed, and an engine cannot say whether you got there. Already answered: goal.statement, problem.",
  "header": "outcome",
  "kind": "ost",
  "question": "How would you recognise that outcome?",
  "slot": "goal.measure",
  "stage": "outcome",
  "why": "A goal with no measure cannot be missed, and an engine cannot say whether you got there."
}
```

### A session's question tool

An agent with a question tool of its own (Vibe's is `ask_user_question`) passes the
feed through: `question` as the prompt, `header` as the chip, `context` as the
background, and `options` when they are present. With no options the answer is free
text, which is what the tool's free-text path is for. One question at a time; never
batched into a form, and never answered by the agent. The procedure a harness
follows is in `.vibe/skills/facty-slice/SKILL.md`.

### The dashboard

`/strategy/interview` asks `next_ost` and dispatches on the slot it gets back, so
the screens cannot disagree with the terminal about what is missing. The ontology
interview has no screen yet; it is conducted from a terminal or by a harness.

| Route | Screen |
|---|---|
| `GET /strategy/interview` | entry: whichever question is next |
| `GET /strategy/interview/problems`, `/pick-problem` | the problems, and choosing one |
| `GET /strategy/interview/bets/{problem}`, `/pick-bet/{problem}` | the bets under a problem, and choosing one |
| `GET /strategy/interview/slices/{solution}` | the slices under a bet |
| `GET /strategy/interview/done` | the tree is stated |
| `POST /strategy/interview/{outcome,problem,bet,slice,pick-problem,pick-bet}` | the writes |

The state is the path, so a screen can be bookmarked, sent to a colleague, or
reloaded after a deploy. A missing measure renders as its own screen with the
statement in a hidden field. It is the one place the app splits a slot out of a
form: an outcome with no measure cannot be missed, so it is not yet an outcome.

## What an answer may not do

- **The model asks; it does not answer.** It may read the feed, put the question to
  a person, and hand the reply to an operation. It may not fill a slot from
  inference: intent enters from a person, which is why `goal-create` and
  `opportunity-create` are `mcp: false` in the ops registry.
- **An answer goes through the operation that owns the edit.** The tree validates
  on write (`OstTree::add_solution` and its siblings), so a wrong answer is refused
  with a reason and the artifact keeps its words. The interview has no write path
  of its own.
- **An interview can stop anywhere.** Every answer is committed as it arrives, so an
  abandoned interview leaves a valid artifact, and `--next` picks up from there.

## Adding a question

1. Add a row to the table: `stage`, `slot`, `asks`, `why`, `requires`.
2. Teach the reader to report the slot when the artifact states it.
3. Add the operation that writes the answer, if it is a new slot.
4. Prove the order: a test that states the prerequisites and expects this row, and
   one that leaves them open and expects the row above.

Do not touch the chain. If a question needs a condition the table cannot express,
the row grows a condition — that is a change to the row shape, argued in this
document before it is coded.

## Adding a kind

A kind is a table plus a reader. Nothing else is shared, and nothing else should
be: the chain reads slot facts, and every surface asks the same question because
the table is the only thing that differs.

Two kinds are specified and not built, because their answers are not fields on any
artifact. The ontology kind shows the shape they need: the record
(`.facty/interviews/<kind>.json`, above) already holds answers that wait, so a
`slice` or `review` kind needs a record scoped by the thing it is about —
`.facty/interviews/<kind>/<id>.json` — and an accept step that turns a whole
answer into the edit, the way `--answer` turns three exemption answers into one
document write.

| Kind | Reads | The slots |
|---|---|---|
| `slice` | the experiment and its spec | the happy path a person walks, what "done" looks like, which files it touches, the test command that proves it |
| `review` | the review record for a blocked pull request | what the change does, which of the gate's complaints the person accepts, and the remedy: fix, exempt with a scope, or close |

The draft reuses `Answers`: one answer per slot, and `none` for a slot the person
closed. The reader is then the same shape as `known_ontology_with` — a slot is
closed when the record says so — and the accept step turns a whole draft into an
edit through the operation that owns it. Accepting is a person's action for the
same reason merging is.

## Acceptance

`crates/facty-cli/tests/interview.rs` drives the built binary, so it tests the
contract rather than the functions:

| Test | What it pins |
|---|---|
| `an_empty_checkout_becomes_a_tree_by_answering_questions` | the whole interview, answered through the terminal |
| `the_next_question_follows_the_tree` | the feed's order, including the measure before the problems |
| `stopping_halfway_leaves_a_tree_that_reads_back` | an abandoned interview leaves a valid artifact |
| `the_ontology_question_follows_the_document` | the second kind reads its own artifact, including the record's `none` |
| `the_ontology_interview_writes_the_shape_and_the_exemptions` | an exemption stated in three answers lands once, and the claim question returns |
| `an_exemption_with_no_scope_is_refused` | an answer that would make the document worse writes nothing |
| `answering_creates_the_document_it_is_about` | a checkout that never adopted an ontology can still be asked |
| `the_ontology_interview_can_be_conducted_at_a_terminal` | the guided conversation asks, writes, and asks what the write opened |

`crates/facty-serve/tests/interview.rs` drives the dashboard's routes:

| Test | What it pins |
|---|---|
| `an_outcome_with_no_measure_is_asked_for_before_any_problem` | the entry screen asks the chain, not a stage order of its own |
| `the_interview_walks_from_an_empty_checkout_to_a_slice` | every stage reachable, and the tree it writes reads back |

A change to a table or a reader without one of these failing first is a change
nobody has shown is safe.

## Not built

- **`slice` and `review`.** Specified above; blocked on the draft and accept step.
- **One slot per screen.** The dashboard splits only the outcome. The other layers
  still batch a statement with its detail, which is right for a first statement and
  wrong for a fill.
- **The ontology interview in the dashboard.** A person can extend the document
  from a terminal or through a harness; the page that shows the ontology reads it
  and does not ask.
- **Questions that branch on an answer's content.** The chain can express one
  already: a row whose condition reads an answer's value exists only for that kind
  of answer. The gap is a row shape, not machinery.
- **Intent prediction.** A person arriving with "let generated files through" and
  no idea which interview that belongs to is exactly what the use-case document's
  intent step is for: a model proposes the kind and the slot, the engine checks
  the proposal against the tree, and the person confirms. Today a surface has to
  name the kind, which is fine for a terminal where the person typed the command.
- **Fillers and confirmation.** [USE-CASE-DOC-ASSEMBLY.md](USE-CASE-DOC-ASSEMBLY.md)
  describes slots that any filler may fill — a person, a model reading evidence, a
  pipeline — each writing a fact with its own source, and a confirmation question
  when a non-human filler fills a slot the pack marks `confirm`. This interview has
  one filler on purpose: a person, stating intent. When a case interview arrives, it
  brings the filler vocabulary with it, and the chain above stays as it is.

## Code map

| File | The question it answers |
|---|---|
| `crates/facty-gate/src/interview.rs` | which slots exist, what the artifact states, which question is next, and the record of answers nothing else holds |
| `crates/facty-cli/src/interview.rs` | how a terminal conducts one, how the feed renders a question, and how an answer reaches the artifact |
| `crates/facty-serve/src/interview.rs` | which screen a slot belongs on |
| `.vibe/skills/facty-slice/SKILL.md` | what an agent does with the feed |
| `docs/research/interview-as-slots-2026-12-14.md` | how this was arrived at, and what was refused |
