# The interview as slots, not a script

**Contract:** [docs/INTERVIEWS.md](../INTERVIEWS.md) is the specification — the
slots, the chain, the feed, the screens. This note is how we got there and what we
refused on the way.

**Date:** 2026-12-14
**Status:** one table and one chain drive every surface — the terminal, the
harness feed and the dashboard's screens (PR #49). Two kinds are built: `ost`, and
`ontology`, which states the repository's shape and then takes the exemptions that
extend it. `slice` and `review` are specified in the contract and not built.

docassemble's interviews are not forms with a fixed order. Each question
declares the variable it fills and the variables it depends on, and the
interviewer resolves which question to ask by walking that graph — ask anything
whose dependencies are known and whose answer is still missing, and the interview
is over when the goal's variables are all set. A question nobody needs is never
asked; a variable already known is never asked for; the ordering is a property of
the data, not of the code.

That is the model ours was missing. `facty strategy interview` was a script: the
outcome, then problems, then bets, then slices, in that order, whether or not the
tree already held half of it.

## What we took

`crates/facty-cli/src/interview.rs` now holds the interview as a table of
questions:

| Slot | Asks | Requires |
|---|---|---|
| `goal.statement` | what outcome does this project serve | — |
| `goal.measure` | how would you recognise it | `goal.statement` |
| `problem` | what is in the way | `goal.statement` |
| `chosen.problem` | which one first | `problem` |
| `bet` | what could you do about it | `chosen.problem` |
| `chosen.bet` | which bet will you try | `bet` |
| `slice.statement` | what would you test first | `chosen.bet` |
| `slice.signal` | what would let it fail | `slice.statement` |

`known(tree)` answers which slots the artifact already fills; `first_unanswered`
walks the table and returns the first question whose prerequisites are answered
and whose slot is empty. One pass is enough because a question only depends on
slots above it. The harness feed (`--next`) renders that question as JSON with
its `why`, and says `done` when nothing qualifies — the "there are no more
questions" case that docassemble's runtime reports.

Two behaviours fall out of this that a script could not have:

- **A missing measure is asked for.** An outcome stated without one leaves
  `goal.measure` empty, so the chain asks it as its own question instead of
  moving on. That exposed a dead end in the model: `OstTree::set_goal` refused a
  second call, so the question could be asked and never answered. It now accepts
  a second call when the statement is *the same* — completing what the same
  outcome left blank is not rewriting it — and still refuses a different one.
- **The layer follows what exists.** With a problem and no bet, the next question
  is the choice of problem; with a bet, it is the choice of bet; with a slice
  that carries a signal, there is nothing left to ask. The test walks exactly
  that sequence.

## What we refused

- **A general-purpose interview DSL.** docassemble's breadth (documents, code
  blocks, custom data types) exists to assemble paperwork. Ours asks eight
  questions about intent; a table of eight rows is the right size, and a language
  would be the heavy tool this repository keeps warning about.
- **Letting the model choose the order.** The chain is deterministic: same tree,
  same next question, same bytes. A model may ask the question and hand the
  answer to the operation that fits; it does not get to decide what is still
  unknown, because "what is unknown" is a fact about the artifact.
- **A chain the engine does not run.** Our first cut scanned the table for the
  first question whose prerequisites were answered. It gave the right answer and
  was the wrong shape: "what is still unknown" is a judgement over facts, and a
  judgement this project does not route through the engine is a judgement nobody
  can replay. It now compiles: one fact per slot (`open:<slot>` /
  `answered:<slot>`) and one rule per question, whose `when` is the slot being
  open plus each prerequisite being answered. The engine forward-chains and
  ranks; the first question it opens is the next one asked
  (`crates/facty-cli/src/interview.rs`, `first_unanswered`). The table stayed —
  a table is data, and it is now data the engine reads rather than data a loop
  walks.
  The engine's one limit surfaced here: conditions cannot express "this slot is
  empty", because there is no negation. The caller states it instead, as an
  `open:` fact. That is the general pattern — when the engine cannot say
  something, put the statement in the facts rather than in control flow.

## What is not built

- **One slot per screen in the app.** The outcome form still offers statement,
  measure and horizon together, which is the right shape for a first statement
  and the wrong shape for a missing measure: the *screen* now branches on the
  slot the chain says is open, so a missing measure is asked on its own with the
  statement carried forward. The other layers batch in the same way, and the same
  branch would split them.

- **Conditional questions on answers.** Nothing yet asks a different question
  because of what the previous answer *said* — only because a slot is empty. The
  chain can already express it: a rule whose `when` reads `answer:<slot>` with a
  value is a question that only exists for one kind of answer. What is missing is
  a table row that carries such a condition, not machinery. That is where
  docassemble is genuinely ahead of us, and the gap is now a row rather than a
  design.

The app used to keep its own stage order. It no longer does: `interview::start`
asks `facty_gate::interview::next_ost` and dispatches on the slot it gets back,
so the dashboard, `facty interview --next` and a harness asking through a
session's question tool cannot disagree about what is still unstated. That is
why the table and the chain moved out of the CLI crate: one implementation, three
surfaces, and `crates/facty-serve/tests/interview.rs` proves the measure is asked
before any problem is.

## One primitive, four tables

The chain is the same for every interview; only the table and the thing it reads
change. `facty interview --kind <kind> --next` prints the next unstated slot of
one of them.

| Kind | `known` reads | The slots | Status |
|---|---|---|---|
| `ost` | `strategy/tree.json` | outcome and measure, problems, the chosen problem, bets, the chosen bet, a slice and its signal | built |
| `ontology` | `.facty/ontology.json` | source paths and language, test paths, runner, assertion spellings | built |
| `slice` | the experiment and its spec | the journey, what "done" looks like, which files it touches, what the test command is | next |
| `review` | the review record for a blocked pull request | what the change does, which of the gate's complaints the person accepts, and the remedy: fix, exempt with a scope, or close | next |

Two of the four are data today. The other two need one thing the first two do
not: an answer that is not already a field on an artifact. "Which of these
complaints do you accept" and "what does this change actually do" are decisions,
and a decision has to be *written* somewhere before it can be `known` — the draft
file, exactly as the model's slice proposals are drafts until a person accepts
one. That is the next build: a draft per interview under `.facty/interviews/`,
one answer per slot, and an accept step that turns the draft into an edit.

The exemption slot left the ontology table for the same reason: a repository may
have none, and "none" is indistinguishable from "not asked" in the document, so
it would be a slot that never closes the interview. Exemptions stay with
`facty ontology scope` and a person's edit, which is where the pull request that
shows one in use belongs.