package interview

import (
	"strings"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// KnownOst is the slots the tree already states, in the table's vocabulary.
//
// A choice is recorded by what was built on it: the tree has no field for
// "which problem did you pick", so `chosen.problem` counts as answered once a
// bet exists beneath one, and `chosen.bet` once a slice does.
func KnownOst(tree *strategy.Tree) []string {
	var known []string
	if strings.TrimSpace(tree.Goal.Statement) != "" {
		known = append(known, "goal.statement")
	}
	if strings.TrimSpace(tree.Goal.Measure) != "" {
		known = append(known, "goal.measure")
	}
	if len(tree.Opportunities) > 0 {
		known = append(known, "problem")
	}
	if len(tree.Solutions) > 0 {
		known = append(known, "chosen.problem", "bet")
	}
	if len(tree.Experiments) > 0 {
		known = append(known, "chosen.bet", "slice.statement")
	}
	for _, experiment := range tree.Experiments {
		if strings.TrimSpace(experiment.PassSignal.Source) != "" {
			known = append(known, "slice.signal")
			break
		}
	}
	return known
}

// KnownOntology is the slots the document states.
func KnownOntology(onto *ontology.Ontology) []string {
	var known []string
	if strings.TrimSpace(onto.Source.PathPattern) != "" {
		known = append(known, "source.paths")
	}
	if strings.TrimSpace(onto.Source.Language) != "" {
		known = append(known, "source.language")
	}
	if strings.TrimSpace(onto.Tests.PathPattern) != "" {
		known = append(known, "tests.paths")
	}
	if strings.TrimSpace(onto.Tests.Framework) != "" {
		known = append(known, "tests.runner")
	}
	for _, token := range onto.Tests.AssertionTokens {
		if strings.TrimSpace(token) != "" {
			known = append(known, "tests.assertions")
			break
		}
	}
	return known
}

// KnownOntologyWith is what the document states plus what a person closed in
// the record: a slot answered "there is nothing to say" is answered.
func KnownOntologyWith(onto *ontology.Ontology, answers *Answers) []string {
	known := KnownOntology(onto)
	for _, question := range ontologyQuestions {
		if answers.States(question.Slot) && !has(known, question.Slot) {
			known = append(known, question.Slot)
		}
	}
	return known
}

func has(values []string, want string) bool {
	for _, value := range values {
		if value == want {
			return true
		}
	}
	return false
}
