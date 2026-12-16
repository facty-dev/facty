// Package slices is the slices a bet would be broken into: asked once, judged
// by the tree.
//
// This is the one question facty asks a model on its own behalf rather than
// shelling out to an agent. A slice has a contract the tree can check — a
// statement that can fail, a journey a person walks, a measure, a threshold and
// an artifact to read the value from — so the tree can refuse a proposal before
// it reaches anybody. What the model adds is the part a form cannot: options a
// person did not think of.
//
// Nothing here writes. A proposal is a claim about what to try, printed with the
// reason each refused one was refused, and a person decides what lands.
package slices

import (
	"encoding/json"
	"fmt"
	"strings"

	"facty.dev/facty/internal/propose"
	"facty.dev/facty/internal/strategy"
)

// Accepted is one proposal the tree accepted, as data rather than as a
// sentence: the pieces a form needs to re-add it rather than retype it.
type Accepted struct {
	Statement  string `json:"statement"`
	Journey    string `json:"journey,omitempty"`
	Measure    string `json:"measure"`
	PassesWhen string `json:"passesWhen"`
	Source     string `json:"source"`
}

// Refused is one proposal the tree refused, and why — in the tree's own words.
type Refused struct {
	Statement string `json:"statement"`
	Reason    string `json:"reason"`
}

// Judged is what the tree did with a proposal. Typed, because the next caller
// is a program: the CLI prints it, a page renders it, and an MCP tool returns it.
type Judged struct {
	Solution string     `json:"solution"`
	Accepted []Accepted `json:"accepted"`
	Refused  []Refused  `json:"refused"`
	// Wrote is always false. A field rather than a comment, so a caller cannot
	// mistake a proposal for a change to the tree.
	Wrote bool `json:"wrote"`
}

// Proposal is the question and the shape, so a test can state what the model was
// asked without keeping a copy of the prompt in two places.
func Proposal(tree *strategy.Tree, bet *strategy.Solution, problem *strategy.Opportunity) propose.Proposal {
	existing := []string{}
	for _, experiment := range tree.Experiments {
		if experiment.Solution == bet.ID {
			existing = append(existing, experiment.Statement)
		}
	}
	return propose.Proposal{
		Ask: "propose up to three vertical slices that would test this bet, each " +
			"falsifiable by one happy path a person walks",
		Shape: map[string]any{
			"slices": []any{map[string]any{
				"statement": "the hypothesis, in one sentence that could be shown false",
				"journey":   "what a person does, in their words, from start to result",
				"measure":   "what the signal counts, in words",
				"threshold": "at least 1",
				"source":    "the committed artifact that carries the value, such as reviews:ready",
			}},
		},
		Input: map[string]any{
			"goal": map[string]any{
				"statement": tree.Goal.Statement, "measure": tree.Goal.Measure,
			},
			"problem": problem.Statement,
			"bet": map[string]any{
				"statement": bet.Statement, "changes": bet.Bet,
			},
			"slices_that_already_exist": existing,
		},
	}
}

// Ask asks for slices at a bet and judges them against the tree it sits in.
//
// The bet and its problem are looked up first, because a question about a node
// that does not exist is not worth a model call: the tree answers that one for
// free.
func Ask(answer propose.Answer, tree *strategy.Tree, solution string) (Judged, error) {
	bet, problem, err := locate(tree, solution)
	if err != nil {
		return Judged{}, err
	}
	reply, err := propose.Ask(answer, Proposal(tree, bet, problem))
	if err != nil {
		return Judged{}, err
	}
	return Judge(tree, solution, reply), nil
}

// locate is the bet and the problem it answers.
func locate(tree *strategy.Tree, solution string) (*strategy.Solution, *strategy.Opportunity, error) {
	for i := range tree.Solutions {
		if tree.Solutions[i].ID != solution {
			continue
		}
		bet := &tree.Solutions[i]
		for j := range tree.Opportunities {
			if tree.Opportunities[j].ID == bet.Opportunity {
				return bet, &tree.Opportunities[j], nil
			}
		}
		return nil, nil, fmt.Errorf("%s answers %s, which is not in this tree",
			solution, bet.Opportunity)
	}
	return nil, nil, fmt.Errorf("%s is not a bet in this tree", solution)
}

// Judge asks the tree what it thinks of every proposed slice.
//
// Each candidate is tried on a copy, so a refusal is a refusal and not a
// half-written tree: the tree's own validation is the judge, so a proposal is
// held to the same contract a person's form is — and to one thing more: a
// proposal must name the source its value is read from, because a signal nobody
// can read is a slice nobody can evaluate.
func Judge(tree *strategy.Tree, solution string, reply map[string]any) Judged {
	judged := Judged{Solution: solution, Accepted: []Accepted{}, Refused: []Refused{}}
	items, _ := reply["slices"].([]any)
	for _, raw := range items {
		item, _ := raw.(map[string]any)
		statement := strings.TrimSpace(text(item["statement"]))
		journey := strings.TrimSpace(text(item["journey"]))
		measure := strings.TrimSpace(text(item["measure"]))
		source := strings.TrimSpace(text(item["source"]))
		threshold := strings.TrimSpace(text(item["threshold"]))

		verdict := tryAdd(tree, solution, statement, journey, measure, threshold, source)
		if verdict != "" {
			judged.Refused = append(judged.Refused, Refused{Statement: statement, Reason: verdict})
			continue
		}
		judged.Accepted = append(judged.Accepted, Accepted{
			Statement: statement, Journey: journey, Measure: measure,
			PassesWhen: threshold, Source: source,
		})
	}
	return judged
}

// tryAdd is one candidate against a copy of the tree: "" when it would be
// accepted, the tree's own reason when it would not.
func tryAdd(tree *strategy.Tree, solution, statement, journey, measure, threshold, source string) string {
	parsed, err := strategy.ParseThreshold(threshold)
	if err != nil {
		return err.Error()
	}
	copied, err := copyOf(tree)
	if err != nil {
		return err.Error()
	}
	if _, err := copied.AddSlice(solution, statement, journey, strategy.PassSignal{
		Measure: measure, Threshold: parsed, Source: source,
	}); err != nil {
		return err.Error()
	}
	return ""
}

// copyOf is the tree as a value of its own, so a try changes nothing.
func copyOf(tree *strategy.Tree) (*strategy.Tree, error) {
	raw, err := json.Marshal(tree)
	if err != nil {
		return nil, err
	}
	var copied strategy.Tree
	if err := json.Unmarshal(raw, &copied); err != nil {
		return nil, err
	}
	return &copied, nil
}

// Prose is what a person reads: the count, then each slice as the sentence it is.
func Prose(judged Judged) string {
	if len(judged.Accepted) == 0 && len(judged.Refused) == 0 {
		return "The model proposed nothing it could state as a slice. That is an answer: " +
			"this bet may need a sharper problem first."
	}
	var out []string
	out = append(out, fmt.Sprintf("%d slice(s) the tree would accept, %d it would not. Nothing was written.",
		len(judged.Accepted), len(judged.Refused)))
	for _, accepted := range judged.Accepted {
		out = append(out, "  "+accepted.Statement)
		if accepted.Journey != "" {
			out = append(out, "    a person walks: "+accepted.Journey)
		}
		out = append(out, fmt.Sprintf("    passes when %s, read from %s", accepted.PassesWhen, accepted.Source))
	}
	for _, refused := range judged.Refused {
		out = append(out, "  refused: "+refused.Statement)
		out = append(out, "    "+refused.Reason)
	}
	return strings.Join(out, "\n")
}

func text(value any) string {
	given, _ := value.(string)
	return given
}
