package strategy

import (
	"fmt"
	"strconv"
	"strings"
)

// ParseThreshold reads the line a person writes: "at least 1", "at most 0".
//
// The wording is closed on purpose. A threshold nobody can parse is a slice
// nobody can evaluate, so a slice with a sentence in that field is refused when
// it is added rather than when somebody tries to read it.
func ParseThreshold(text string) (Threshold, error) {
	trimmed := strings.TrimSpace(strings.ToLower(text))
	for _, cut := range []struct {
		prefix string
		atMost bool
	}{
		{"at least ", false},
		{"at most ", true},
		{"<=", true},
		{">=", false},
	} {
		rest, ok := strings.CutPrefix(trimmed, cut.prefix)
		if !ok {
			continue
		}
		value, err := strconv.ParseFloat(strings.TrimSpace(rest), 64)
		if err != nil {
			return Threshold{}, fmt.Errorf("%q is not a threshold: %q is not a number", text, rest)
		}
		if cut.atMost {
			return Threshold{AtMost: &value}, nil
		}
		return Threshold{AtLeast: &value}, nil
	}
	return Threshold{}, fmt.Errorf("%q is not a threshold: write `at least <number>` or `at most <number>`",
		text)
}

// AddSlice states a slice with the whole signal it will be judged by. It is
// what a person's form and a model's proposal are both judged with, which is
// why the page and the terminal cannot disagree about what is acceptable.
func (t *Tree) AddSlice(solution, statement, journey string, signal PassSignal) (string, error) {
	if !t.hasSolution(solution) {
		return "", fmt.Errorf("%s is not a solution in this tree", solution)
	}
	if strings.TrimSpace(statement) == "" {
		return "", fmt.Errorf("a slice needs a statement")
	}
	if strings.TrimSpace(signal.Measure) == "" {
		return "", fmt.Errorf("a slice needs a measure: how the signal is read")
	}
	if signal.Threshold.AtMost == nil && signal.Threshold.AtLeast == nil {
		return "", fmt.Errorf("a slice needs a threshold: what the value has to be to pass")
	}
	if strings.TrimSpace(signal.Source) == "" {
		return "", fmt.Errorf("a slice needs a source: the committed artifact the value is read from")
	}
	id := t.NextID("EXP")
	t.Experiments = append(t.Experiments, Experiment{
		Type: "Experiment", ID: id, Solution: solution,
		Statement: strings.TrimSpace(statement),
		Journey:   strings.TrimSpace(journey),
		PassSignal: PassSignal{
			Measure: strings.TrimSpace(signal.Measure), Threshold: signal.Threshold,
			Source: strings.TrimSpace(signal.Source),
		},
		Stage: "spike", Mode: "diverge", Status: "planned",
	})
	return id, nil
}
