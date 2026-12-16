// Package render is the human surface: what a run means, in sentences.
//
// Everything here is a pure function of the pack, the state and the result, so
// the words are as replayable as the verdict — two runs over one set of
// artifacts print the same text. Nothing here decides anything; it renders
// decisions the engine already made.
//
// The audience is a person who does not read rule sheets: each conclusion
// carries the rule's own label and reason, and an outstanding question says what
// it would settle rather than which variables it binds.
package render

import (
	"fmt"
	"strings"

	"facty.dev/facty/internal/engine"
	"facty.dev/facty/internal/model"
)

// Why is the verdict, the chain that produced it, and what is still worth
// asking.
func Why(pack engine.Pack, state *engine.State, result engine.RunResult) string {
	var out []string
	out = append(out, fmt.Sprintf("Case %s, phase %s", result.Verdict.Case, result.Verdict.Phase))

	if result.Winner != "" {
		out = append(out, "Verdict: "+statement(pack, result.Winner))
	} else {
		alive := 0
		for _, row := range result.Ranking {
			if row.Status == "open" {
				alive++
			}
		}
		out = append(out, fmt.Sprintf("Undecided — %d explanation(s) still fit the evidence.", alive))
	}

	var others []engine.Ranking
	for _, row := range result.Ranking {
		if row.Hypothesis != result.Winner {
			others = append(others, row)
		}
	}
	if len(others) > 0 {
		out = append(out, "")
		if result.Winner != "" {
			out = append(out, "What the evidence ruled out")
		} else {
			out = append(out, "How the explanations rank")
		}
		for _, row := range others {
			eliminated := ""
			if row.Status != "open" {
				eliminated = " (eliminated)"
			}
			out = append(out, fmt.Sprintf("  %.3f  %s%s", row.Score, statement(pack, row.Hypothesis), eliminated))
		}
	}

	if lines := engine.Narrative(pack, state); len(lines) > 0 {
		out = append(out, "", "What the evidence establishes")
		for index, line := range lines {
			out = append(out, fmt.Sprintf("  %d. %s", index+1, line.Statement))
			if line.Because != "" {
				out = append(out, "     because "+line.Because)
			}
			if len(line.Premises) > 0 {
				out = append(out, "     from "+strings.Join(line.Premises, "; "))
			}
		}
	}

	out = append(out, "", "Worth asking next")
	if len(result.Questions) == 0 {
		out = append(out, "  Nothing: no known question would narrow what is left.")
	} else {
		for _, question := range result.Questions {
			out = append(out, "  - "+describeQuestion(question))
		}
	}
	return strings.Join(out, "\n") + "\n"
}

// Diagnose is why a rule never fired: per rule, how many facts matched each of
// its conditions. "No derivation" is not a diagnosis; "condition 2 matched
// nothing" is.
func Diagnose(pack engine.Pack, state *engine.State) string {
	diagnoses := engine.Diagnose(pack, state)
	var silent []engine.RuleDiagnosis
	for _, diagnosis := range diagnoses {
		if !diagnosis.Fired {
			silent = append(silent, diagnosis)
		}
	}
	out := []string{fmt.Sprintf("%d rule(s): %d fired, %d did not.",
		len(diagnoses), len(diagnoses)-len(silent), len(silent))}
	if len(silent) == 0 {
		return strings.Join(append(out, "", "Every rule found at least one fact per condition."), "\n") + "\n"
	}
	out = append(out, "", "Rules that did not fire")
	for _, diagnosis := range silent {
		out = append(out, fmt.Sprintf("  %s — %s", diagnosis.Rule, labelOf(pack, diagnosis.Rule)))
		for _, condition := range diagnosis.Conditions {
			verdict := "nothing matched"
			if condition.Matched > 0 {
				verdict = fmt.Sprintf("%d fact(s) matched", condition.Matched)
			}
			out = append(out, fmt.Sprintf("     condition %d: %s %s — %s",
				condition.Index+1, condition.Subject, condition.Predicate, verdict))
		}
	}
	return strings.Join(out, "\n") + "\n"
}

// describeQuestion is one open question as a person reads it: what it says, and
// what it would settle.
func describeQuestion(question model.Question) string {
	line := question.Text
	if line == "" {
		line = question.ID
	}
	var notes []string
	if question.Mandatory != nil && *question.Mandatory {
		notes = append(notes, "required")
	}
	if question.Slot != "" {
		notes = append(notes, "fills "+question.Slot)
	}
	if question.Discriminates != nil && len(*question.Discriminates) > 0 {
		notes = append(notes, fmt.Sprintf("splits %d explanation(s)", len(*question.Discriminates)))
	}
	if len(notes) == 0 {
		return line
	}
	return line + "  (" + strings.Join(notes, "; ") + ")"
}

// statement is a hypothesis as a person reads it, or its id when nobody wrote
// words for it.
func statement(pack engine.Pack, id string) string {
	for _, hypothesis := range pack.Hypotheses {
		if hypothesis.ID == id && strings.TrimSpace(hypothesis.Statement) != "" {
			return hypothesis.Statement
		}
	}
	return id
}

// labelOf is a rule's own words, or its id.
func labelOf(pack engine.Pack, id string) string {
	for _, rule := range pack.Rules {
		if rule.ID == id && strings.TrimSpace(rule.Label) != "" {
			return rule.Label
		}
	}
	return id
}
