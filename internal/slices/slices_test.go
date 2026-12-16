package slices

import (
	"strings"
	"testing"

	"facty.dev/facty/internal/strategy"
)

func tree() *strategy.Tree {
	atMost := 0.0
	return &strategy.Tree{
		Goal:          strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff"}},
		Solutions: []strategy.Solution{{
			ID: "SOL-1", Opportunity: "OPP-1", Statement: "comment on the pull request", Bet: "reviewers see it",
		}},
		Experiments: []strategy.Experiment{{
			ID: "EXP-1", Solution: "SOL-1", Statement: "the comment appears",
			PassSignal: strategy.PassSignal{
				Measure: "blocked verdicts", Source: "reviews:blocked",
				Threshold: strategy.Threshold{AtMost: &atMost},
			},
		}},
	}
}

// The tree is the judge: a slice that states a falsifiable contract is accepted,
// and the two that break it are refused in the tree's own words. Nothing is
// written.
func TestTheTreeJudgesEveryProposal(t *testing.T) {
	tree := tree()
	reply := map[string]any{"slices": []any{
		map[string]any{
			"statement": "the comment names the file", "journey": "open a pull request",
			"measure": "misses", "threshold": "at most 0", "source": "json:r.json#/misses",
		},
		map[string]any{
			"statement": "a slice with no threshold", "measure": "misses",
			"threshold": "roughly none", "source": "json:r.json#/misses",
		},
		map[string]any{
			"statement": "a slice with no source", "measure": "misses", "threshold": "at most 0",
		},
	}}
	judged := Judge(tree, "SOL-1", reply)
	if len(judged.Accepted) != 1 || len(judged.Refused) != 2 {
		t.Fatalf("judged = %+v", judged)
	}
	if judged.Accepted[0].PassesWhen != "at most 0" || judged.Accepted[0].Source != "json:r.json#/misses" {
		t.Errorf("the accepted slice is %+v", judged.Accepted[0])
	}
	if !strings.Contains(judged.Refused[0].Reason, "threshold") {
		t.Errorf("the refusal does not say why: %q", judged.Refused[0].Reason)
	}
	if !strings.Contains(judged.Refused[1].Reason, "source") {
		t.Errorf("the second refusal does not say why: %q", judged.Refused[1].Reason)
	}
	if judged.Wrote {
		t.Error("a proposal says it wrote to the tree")
	}
	if len(tree.Experiments) != 1 {
		t.Errorf("the tree changed: %+v", tree.Experiments)
	}
	prose := Prose(judged)
	for _, want := range []string{"1 slice(s) the tree would accept", "refused:", "Nothing was written."} {
		if !strings.Contains(prose, want) {
			t.Errorf("the prose is missing %q:\n%s", want, prose)
		}
	}
}

// A bet the tree does not hold is answered for free: no model call is worth
// making to learn the node does not exist.
func TestAskNeedsNoModelForABetTheTreeDoesNotHold(t *testing.T) {
	calls := 0
	answer := func(string) (string, bool) { calls++; return "{}", true }
	if _, err := Ask(answer, tree(), "SOL-9"); err == nil {
		t.Fatal("a bet the tree does not hold produced a proposal")
	}
	if calls != 0 {
		t.Errorf("the model was asked %d time(s) about a bet that does not exist", calls)
	}
}

// The question names the bet, the problem and the slices that already exist, so
// a model proposes something new rather than repeating the tree.
func TestAskPutsTheChainInTheQuestion(t *testing.T) {
	var asked string
	answer := func(prompt string) (string, bool) {
		asked = prompt
		return `{"slices":[{"statement":"a slice","journey":"a path","measure":"misses",` +
			`"threshold":"at least 1","source":"reviews:ready"}]}`, true
	}
	judged, err := Ask(answer, tree(), "SOL-1")
	if err != nil {
		t.Fatalf("ask: %v", err)
	}
	if len(judged.Accepted) != 1 {
		t.Fatalf("judged = %+v", judged)
	}
	for _, want := range []string{
		"ship the gate", "nobody reads the diff", "comment on the pull request", "the comment appears",
	} {
		if !strings.Contains(asked, want) {
			t.Errorf("the question omits %q:\n%s", want, asked)
		}
	}
}
