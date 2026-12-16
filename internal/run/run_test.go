package run

import (
	"strings"
	"testing"

	"facty.dev/facty/internal/strategy"
)

func tree() *strategy.Tree {
	atMost := 0.0
	return &strategy.Tree{
		Goal: strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{
			{ID: "OPP-1", Statement: "nobody reads the diff"},
			{ID: "OPP-2", Parent: "OPP-1", Statement: "the comment says nothing useful"},
		},
		Solutions: []strategy.Solution{{
			ID: "SOL-1", Opportunity: "OPP-2", Statement: "say what changed", Bet: "reviewers see the change",
		}},
		Experiments: []strategy.Experiment{{
			ID: "EXP-1", Solution: "SOL-1", Statement: "the comment names the file",
			Journey: "open a pull request and read the comment",
			PassSignal: strategy.PassSignal{
				Measure: "blocked verdicts", Source: "reviews:blocked",
				Threshold: strategy.Threshold{AtMost: &atMost},
			},
			Stage: "spike", Mode: "diverge",
		}},
	}
}

// The lineage is the part of the tree that decides what "done" means: the
// outcome, the problems outermost first, the bet, and where the slice stands.
func TestTheLineageIsTheChainAboveTheSlice(t *testing.T) {
	text := Lineage(tree(), "EXP-1")
	outcome := strings.Index(text, "The outcome it serves: ship the gate, measured by a blocked change is caught.")
	if outcome < 0 {
		t.Fatalf("the lineage does not state the outcome:\n%s", text)
	}
	outer := strings.Index(text, "- nobody reads the diff (OPP-1)")
	inner := strings.Index(text, "- the comment says nothing useful (OPP-2)")
	if outer < 0 || inner < 0 {
		t.Fatalf("the lineage does not name the problems:\n%s", text)
	}
	if outer > inner {
		t.Errorf("the problems are not outermost first:\n%s", text)
	}
	for _, want := range []string{
		"The bet: say what changed (SOL-1).",
		"It bets that reviewers see the change",
		"This slice is at spike and diverge",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("the lineage is missing %q:\n%s", want, text)
		}
	}
	if got := Lineage(tree(), "EXP-9"); got != "" {
		t.Errorf("a slice the tree does not hold produced a lineage: %q", got)
	}
}

// The brief is the lineage, the spec, which attempt this is, and what the last
// one got wrong — everything a person would want in its place.
func TestTheBriefCarriesTheChainTheSpecAndTheFailure(t *testing.T) {
	first := Brief("## Where this slice sits\n\nan outcome.", "# EXP-1 — a slice", 1, 3, nil)
	for _, want := range []string{
		"## Where this slice sits", "# EXP-1 — a slice",
		"Attempt 1 of 3.", "Work in this worktree",
		"Nothing has run yet",
	} {
		if !strings.Contains(first, want) {
			t.Errorf("a first brief is missing %q:\n%s", want, first)
		}
	}
	if strings.Contains(first, "What the last attempt got wrong") {
		t.Errorf("a first brief carries a failure:\n%s", first)
	}
	again := Brief("an outcome.", "a spec", 2, 3, []string{"the suite failed: a_test.go:12"})
	if !strings.Contains(again, "## What the last attempt got wrong") {
		t.Errorf("a later brief does not carry the failure:\n%s", again)
	}
	if !strings.Contains(again, "a_test.go:12") {
		t.Errorf("the failure is not the one that was handed back:\n%s", again)
	}
	if !strings.Contains(again, "Attempt 2 of 3.") {
		t.Errorf("the brief does not say which attempt it is:\n%s", again)
	}
}
