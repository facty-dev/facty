// Package spec derives a code spec from a slice.
//
// Two artifacts already say most of what an implementer needs. The tree says
// what should become true and how it will be measured; the ontology says what a
// well-formed change to this repository looks like, because `facty adopt`
// induced it from the code. A spec is those two facts written down together,
// which turns a sentence in JSON into a brief somebody can work from.
//
// What a spec is not: a design. It states the slice, the measurement, where
// code goes and what is still undecided. The undecided list is the point — a
// spec that pretended to have settled the contract test's name and fixture
// would be inventing decisions nobody made.
package spec

import (
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// Specs is where the specs live, relative to the repository they belong to.
const Specs = "strategy/specs"

// Derive writes the spec for one slice and records its path on the node, so the
// screen and the tree agree about where it is.
func Derive(root, experiment, ontologyPath string) (string, error) {
	tree, err := strategy.Load(root)
	if err != nil {
		return "", fmt.Errorf("this repository has no strategy tree yet: %w", err)
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return "", fmt.Errorf("%s could not be read: %w. Induce it with `facty adopt .`", ontologyPath, err)
	}
	text, err := Render(tree, experiment, onto)
	if err != nil {
		return "", err
	}
	relative := Specs + "/" + experiment + ".md"
	path := filepath.Join(root, Specs, experiment+".md")
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return "", fmt.Errorf("%s: %w", filepath.Dir(path), err)
	}
	if err := os.WriteFile(path, []byte(text), 0o644); err != nil {
		return "", fmt.Errorf("%s: %w", path, err)
	}
	node := -1
	for i := range tree.Experiments {
		if tree.Experiments[i].ID == experiment {
			node = i
			break
		}
	}
	if node < 0 {
		return "", fmt.Errorf("%s disappeared from the tree", experiment)
	}
	tree.Experiments[node].Spec = relative
	if err := tree.Save(root); err != nil {
		return "", err
	}
	return relative + "\n" + path, nil
}

// Render is the spec as text, from the tree and the ontology. It is public so a
// test can read it without touching a disk.
func Render(tree *strategy.Tree, experiment string, onto *ontology.Ontology) (string, error) {
	slice, ok := findSlice(tree, experiment)
	if !ok {
		return "", fmt.Errorf("%s is not a slice in this tree", experiment)
	}
	journey := strings.TrimSpace(slice.Journey)
	if journey == "" {
		return "", fmt.Errorf("%s states no happy path, so nothing can show the slice working. "+
			"State the path a person walks in %s, then derive again", slice.ID, strategy.TreePath)
	}
	solution, ok := findSolution(tree, slice.Solution)
	if !ok {
		return "", fmt.Errorf("%s names bet %s which is not in the tree", slice.ID, slice.Solution)
	}
	problem, ok := findProblem(tree, solution.Opportunity)
	if !ok {
		return "", fmt.Errorf("%s answers problem %s which is not in the tree",
			solution.ID, solution.Opportunity)
	}
	var out []string
	out = append(out,
		"# "+slice.ID+" — "+slice.Statement,
		"",
		"Derived from `"+strategy.TreePath+"`. The tree is the source of truth: edit it and "+
			"derive again rather than editing this file.",
		"",
		"## The problem this serves",
		"",
		"**"+problem.ID+" — "+problem.Statement+"**",
		"",
		"## The bet",
		"",
		betLine(solution),
		"",
		"## The slice",
		"",
		slice.Statement,
		"",
		"A person walks this path: "+journey,
		"",
		"## What passes",
		"",
		fmt.Sprintf("%s. The value is read from `%s`.",
			thresholdWording(slice.PassSignal), slice.PassSignal.Source),
		"",
		"Nothing about this measurement goes through a model.",
		"",
		"## What a change to this repository looks like",
		"",
		"- source lives in `"+onto.Source.PathPattern+"`"+language(onto.Source.Language),
		"- tests live in `"+onto.Tests.PathPattern+"` and run with `"+runner(onto.Tests.Framework)+"`",
	)
	if len(onto.Tests.AssertionTokens) > 0 {
		out = append(out, "- an assertion reads as one of "+codeList(onto.Tests.AssertionTokens))
	}
	if len(onto.Other) > 0 {
		out = append(out,
			"- the repository also holds "+codeList(onto.Other)+
				"; a new file there is neither source nor test")
	}
	out = append(out,
		"",
		"## Still to decide",
		"",
		"- the contract test's name, and the journey above written as the steps a test takes",
		"- the fixture, record or request the test starts from",
		"- what this change must not break, beyond the checks the gate already runs",
		"",
	)
	return strings.Join(out, "\n"), nil
}

// betLine is what the bet says it will change, or the sentence that says nobody
// wrote it down.
func betLine(solution *strategy.Solution) string {
	head := "**" + solution.ID + " — " + solution.Statement + ".**"
	if bet := strings.TrimSpace(solution.Bet); bet != "" {
		return head + " It bets that " + bet
	}
	return head + " Nobody has written down what it bets will change."
}

// thresholdWording is the stated line a slice is judged against, in the words a
// person reads.
func thresholdWording(signal strategy.PassSignal) string {
	switch {
	case signal.Threshold.AtMost != nil:
		return "At most " + number(*signal.Threshold.AtMost) + " " + signal.Measure
	case signal.Threshold.AtLeast != nil:
		return "At least " + number(*signal.Threshold.AtLeast) + " " + signal.Measure
	}
	return "No threshold is stated for " + signal.Measure
}

func language(given string) string {
	if strings.TrimSpace(given) == "" {
		return ""
	}
	return " (" + given + ")"
}

func runner(framework string) string {
	if strings.TrimSpace(framework) == "" {
		return "the repository's own runner"
	}
	return framework
}

func codeList(values []string) string {
	quoted := make([]string, 0, len(values))
	for _, value := range values {
		quoted = append(quoted, "`"+value+"`")
	}
	return strings.Join(quoted, ", ")
}

// number prints a threshold without a trailing zero: a line says "at most 3",
// not "at most 3.0".
func number(value float64) string {
	return strconv.FormatFloat(value, 'f', -1, 64)
}

func findSlice(tree *strategy.Tree, id string) (*strategy.Experiment, bool) {
	for i := range tree.Experiments {
		if tree.Experiments[i].ID == id {
			return &tree.Experiments[i], true
		}
	}
	return nil, false
}

func findSolution(tree *strategy.Tree, id string) (*strategy.Solution, bool) {
	for i := range tree.Solutions {
		if tree.Solutions[i].ID == id {
			return &tree.Solutions[i], true
		}
	}
	return nil, false
}

func findProblem(tree *strategy.Tree, id string) (*strategy.Opportunity, bool) {
	for i := range tree.Opportunities {
		if tree.Opportunities[i].ID == id {
			return &tree.Opportunities[i], true
		}
	}
	return nil, false
}
