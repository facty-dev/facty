// Package interview is the questions a person answers, as slots rather than a
// script.
//
// Most people handed an opportunity solution tree have never heard of one, and a
// blank form helps nobody. The interview asks one question at a time, in the
// order the thinking goes, and writes the artifact as the answers arrive. Which
// question comes next is a fact about the artifact, decided by the rules engine
// rather than by a script or by the model (AGENTS.md rule 13), so the terminal
// and the dashboard cannot disagree about what is missing.
package interview

import "strings"

// Question is one row of the table: the slot its answer fills, the words a
// person reads, why it is asked, and the slots that must be answered first.
//
// It declares what comes before it, never what comes after: the order is
// derived from the dependencies and the row's index.
type Question struct {
	// Stage is the layer, in the words the surfaces use.
	Stage string
	// Slot is what the answer fills, as in `goal.measure`.
	Slot string
	// Asks is the question.
	Asks string
	// Why is why it is asked, for the person who wonders.
	Why string
	// Requires are the slots that must already be answered.
	Requires []string
	// Operation and CLI name where an answer to this row goes, for a kind whose
	// answers are written by an operation of their own.
	Operation string
	CLI       string
}

// ostQuestions is the tree's interview: state the outcome, then diverge and
// converge three times — many problems, one worth working on; many bets, one to
// try; many slices, one to run first.
//
// `problem`, `bet` and `slice.statement` repeat for as long as the person has
// another one: the table names a slot, not a count.
var ostQuestions = []Question{
	{
		Stage:     "outcome",
		Slot:      "goal.statement",
		Asks:      "What outcome does this project serve, in one sentence?",
		Why:       "Everything else in the tree is there because it moves this.",
		Operation: "strategy goal-create",
		CLI:       "facty strategy goal-create",
	},
	{
		Stage:     "outcome",
		Slot:      "goal.measure",
		Asks:      "How would you recognise that outcome?",
		Why:       "A goal with no measure cannot be missed, and an engine cannot say whether you got there.",
		Requires:  []string{"goal.statement"},
		Operation: "strategy goal-create",
		CLI:       "facty strategy goal-create \"<the outcome, in the same words>\" --measure \"<how you would recognise it>\"",
	},
	{
		Stage:     "problems",
		Slot:      "problem",
		Asks:      "What is in the way, in the words of whoever has it?",
		Why:       "A solution with no problem behind it is a feature nobody asked for. Name as many as you can; you choose one next.",
		Requires:  []string{"goal.statement"},
		Operation: "strategy opportunity-create",
		CLI:       "facty strategy opportunity-create <the problem>",
	},
	{
		Stage:     "pick-problem",
		Slot:      "chosen.problem",
		Asks:      "Which problem will you work on first?",
		Why:       "You cannot work on all of them at once. Pick the one that costs the most, or the one you can learn the most from.",
		Requires:  []string{"problem"},
		Operation: "strategy solution-create",
		CLI:       "facty strategy solution-create <OPP-id> <what you would do>",
	},
	{
		Stage:     "bets",
		Slot:      "bet",
		Asks:      "What could you do about it?",
		Why:       "More than one, so the first idea is not the only one. A bet says what you would do and what you expect it to change.",
		Requires:  []string{"chosen.problem"},
		Operation: "strategy solution-create",
		CLI:       "facty strategy solution-create <OPP-id> <what you would do> --bet <what it bets>",
	},
	{
		Stage:     "pick-bet",
		Slot:      "chosen.bet",
		Asks:      "Which bet will you try?",
		Why:       "The one you would defend in a review: cheap enough to run, and wrong in a way you would notice.",
		Requires:  []string{"bet"},
		Operation: "strategy experiment-create",
		CLI:       "facty strategy experiment-create <SOL-id> <the hypothesis> --measure <what is measured>",
	},
	{
		Stage:     "slices",
		Slot:      "slice.statement",
		Asks:      "What would you test first?",
		Why:       "The smallest thing a person can walk through and judge.",
		Requires:  []string{"chosen.bet"},
		Operation: "strategy experiment-create",
		CLI:       "facty strategy experiment-create <SOL-id> <the hypothesis> --measure <what is measured> --source <where the reading comes from>",
	},
	{
		Stage:     "slices",
		Slot:      "slice.signal",
		Asks:      "What would let this slice fail? Measure, threshold and where the value is read from.",
		Why:       "A slice whose signal cannot fail is a demo. `reviews:blocked` or `json:<path>#/<pointer>`.",
		Requires:  []string{"slice.statement"},
		Operation: "strategy experiment-create",
		CLI:       "facty strategy experiment-create <SOL-id> <the hypothesis> --measure <what is measured> --source <where the reading comes from>",
	},
}

// ontologyQuestions is the shape interview: the claims a document needs before
// it can judge anything. Induction fills most of them; this asks the ones only a
// person can state, and says what an unstated slot costs.
//
// These answers have a write path of their own (`--answer`), because the
// ontology is a document this package can edit.
var ontologyQuestions = []Question{
	{
		Stage: "source",
		Slot:  "source.paths",
		Asks:  "Which paths hold the code?",
		Why:   "A change outside every source claim is never judged for coverage, and one inside it is.",
	},
	{
		Stage:    "source",
		Slot:     "source.language",
		Asks:     "What language is that code written in?",
		Why:      "The assertion spellings and the test runner are derived from it, and a wrong guess reads a real test as silence.",
		Requires: []string{"source.paths"},
	},
	{
		Stage:    "tests",
		Slot:     "tests.paths",
		Asks:     "Where do the tests live?",
		Why:      "Coverage is decided by the tests a change touches; a test tree nobody names is a test nobody counts.",
		Requires: []string{"source.paths"},
	},
	{
		Stage:    "tests",
		Slot:     "tests.runner",
		Asks:     "What command runs them?",
		Why:      "The loop's own check runs the repository's command, not one of ours.",
		Requires: []string{"tests.paths"},
	},
	{
		Stage:    "tests",
		Slot:     "tests.assertions",
		Asks:     "What does an assertion look like in this repository?",
		Why:      "A test with no spelling the document knows reads as hollow, which is the most expensive false block there is.",
		Requires: []string{"tests.paths"},
	},
}

// Kind names an interview: the artifact it reads and the table it asks.
type Kind string

// The two kinds. Two more are specified and not built, because their answers
// are not fields on any artifact.
const (
	// Ost reads strategy/tree.json.
	Ost Kind = "ost"
	// Ontology reads .facty/ontology.json.
	Ontology Kind = "ontology"
)

// ParseKind reads a kind as a person names it, with the aliases a surface may
// already use.
func ParseKind(name string) (Kind, bool) {
	switch strings.ToLower(strings.TrimSpace(name)) {
	case "ost", "tree", "strategy":
		return Ost, true
	case "ontology", "shape":
		return Ontology, true
	}
	return "", false
}

// Questions is the table for one kind, in the order its rows are asked when
// nothing else decides.
func Questions(kind Kind) []Question {
	if kind == Ontology {
		return ontologyQuestions
	}
	return ostQuestions
}

// find is the row for a slot.
func find(table []Question, slot string) (Question, bool) {
	for _, question := range table {
		if question.Slot == slot {
			return question, true
		}
	}
	return Question{}, false
}
