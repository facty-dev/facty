// Package run is the slice harness: the brief a proposer works from, and the
// shape of the loop that drives one.
//
// A slice is one experiment on the intent tree, and the loop around it is: say
// what the slice is and where it sits, let a proposer work in its own worktree,
// judge what it wrote, and hand the failure back for the next attempt. The two
// halves of this package are the brief — which needs no network and is what
// `facty run --print-prompt` prints — and the loop, which needs a proposer
// command to run.
package run

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/spec"
	"facty.dev/facty/internal/strategy"
)

// Lineage is where the slice sits: the outcome it serves, the problems between
// the outcome and the bet, the bet itself, and the slice's stage.
//
// It is the same chain the session-start hook shows, because a proposer working
// in another directory cannot see the tree and this is the part of it that
// decides what "done" means.
func Lineage(tree *strategy.Tree, experiment string) string {
	slice := findExperiment(tree, experiment)
	if slice == nil {
		return ""
	}
	bet := findSolution(tree, slice.Solution)
	if bet == nil {
		return ""
	}
	var chain []*strategy.Opportunity
	cursor := findProblem(tree, bet.Opportunity)
	for cursor != nil {
		chain = append(chain, cursor)
		if cursor.Parent == "" {
			break
		}
		cursor = findProblem(tree, cursor.Parent)
	}
	for i, j := 0, len(chain)-1; i < j; i, j = i+1, j-1 {
		chain[i], chain[j] = chain[j], chain[i]
	}

	var out []string
	out = append(out, "## Where this slice sits", "")
	measure := ""
	if strings.TrimSpace(tree.Goal.Measure) != "" {
		measure = ", measured by " + tree.Goal.Measure
	}
	out = append(out, fmt.Sprintf("The outcome it serves: %s%s.", tree.Goal.Statement, measure))
	if len(chain) > 0 {
		out = append(out, "The problems in the way, outermost first:")
		for _, problem := range chain {
			out = append(out, "- "+problem.Statement+" ("+problem.ID+")")
		}
	}
	out = append(out, fmt.Sprintf("The bet: %s (%s).", bet.Statement, bet.ID))
	if strings.TrimSpace(bet.Bet) != "" {
		out = append(out, "  It bets that "+bet.Bet)
	}
	out = append(out, fmt.Sprintf(
		"This slice is at %s and %s, one of %d slice(s) on the tree.",
		orElse(slice.Stage, "not stated"), orElse(slice.Mode, "not stated"),
		len(tree.Experiments)))
	return strings.Join(out, "\n")
}

// Brief is what a proposer is told: the lineage, the spec, which attempt this
// is, and what the last one got wrong.
func Brief(lineage, specText string, attempt, maxAttempts int, failures []string) string {
	var out []string
	if strings.TrimSpace(lineage) != "" {
		out = append(out, strings.TrimRight(lineage, "\n"), "")
	}
	out = append(out, strings.TrimRight(specText, "\n"), "")
	out = append(out, "---")
	out = append(out, fmt.Sprintf(
		"Attempt %d of %d. Work in this worktree. The branch is yours to push and open a "+
			"draft pull request from; merging is not.", attempt, maxAttempts))
	if len(failures) == 0 {
		out = append(out, "Nothing has run yet, so there is no failure to work from.")
	} else {
		out = append(out, "", "## What the last attempt got wrong", "", "```")
		out = append(out, failures...)
		out = append(out, "```")
	}
	return strings.Join(out, "\n")
}

// PrintPrompt is the brief for one slice, as `facty run --print-prompt` prints
// it: no worktree is made and nothing is written.
func PrintPrompt(root, experiment, ontologyPath string) (string, error) {
	tree, err := strategy.Load(root)
	if err != nil {
		return "", err
	}
	if findExperiment(tree, experiment) == nil {
		return "", fmt.Errorf("%s is not a slice in this tree", experiment)
	}
	if ontologyPath == "" {
		ontologyPath = filepath.Join(root, ".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return "", fmt.Errorf("%s could not be read: %w", ontologyPath, err)
	}
	specText, err := spec.Render(tree, experiment, onto)
	if err != nil {
		return "", err
	}
	return Brief(Lineage(tree, experiment), specText, 1, 1, nil), nil
}

// SpecText is the spec a slice already has on disk, or the one derived from the
// tree when it has none.
func SpecText(root string, tree *strategy.Tree, experiment string, onto *ontology.Ontology) (string, error) {
	slice := findExperiment(tree, experiment)
	if slice == nil {
		return "", fmt.Errorf("%s is not a slice in this tree", experiment)
	}
	if slice.Spec != "" {
		raw, err := os.ReadFile(filepath.Join(root, slice.Spec))
		if err == nil {
			return string(raw), nil
		}
	}
	return spec.Render(tree, experiment, onto)
}

func findExperiment(tree *strategy.Tree, id string) *strategy.Experiment {
	for i := range tree.Experiments {
		if tree.Experiments[i].ID == id {
			return &tree.Experiments[i]
		}
	}
	return nil
}

func findSolution(tree *strategy.Tree, id string) *strategy.Solution {
	for i := range tree.Solutions {
		if tree.Solutions[i].ID == id {
			return &tree.Solutions[i]
		}
	}
	return nil
}

func findProblem(tree *strategy.Tree, id string) *strategy.Opportunity {
	for i := range tree.Opportunities {
		if tree.Opportunities[i].ID == id {
			return &tree.Opportunities[i]
		}
	}
	return nil
}

func orElse(value, fallback string) string {
	if strings.TrimSpace(value) == "" {
		return fallback
	}
	return value
}
