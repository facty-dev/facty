package strategy

import (
	"fmt"
	"strconv"
	"strings"
)

// Outcome is what an evaluation read and what it concluded: the value, the
// status it earned against the stated threshold, and where the value came from.
//
// Nothing about a measurement goes through a model: an evaluation costs no call
// and replays byte-identically, or it is not an evaluation.
type Outcome struct {
	// At is when somebody read it.
	At string `json:"at"`
	// Measured is the value verbatim, empty when nothing could be read.
	Measured string `json:"measured,omitempty"`
	// Status is met, missed or inconclusive.
	Status string `json:"status"`
	// Artifact is the source the value was read from, as the slice names it.
	Artifact string `json:"artifact"`
}

// Evaluate reads one slice against its own threshold and records what it
// concluded.
//
// A value nobody could read is `inconclusive`, never `missed`: reporting a
// missing file as a failed slice would blame a person for a file that is not
// there.
func (t *Tree) Evaluate(experiment, measured string, found bool, at, artifact string) (string, error) {
	target := -1
	for i := range t.Experiments {
		if t.Experiments[i].ID == experiment {
			target = i
			break
		}
	}
	if target < 0 {
		return "", fmt.Errorf("%s is not a slice in this tree", experiment)
	}
	slice := &t.Experiments[target]
	status, value := "inconclusive", ""
	if found {
		number, err := strconv.ParseFloat(strings.TrimSpace(measured), 64)
		if err != nil {
			return "", fmt.Errorf("%s: %q is not a number to compare against the threshold",
				experiment, measured)
		}
		status = "missed"
		if passes(slice.PassSignal.Threshold, number) {
			status = "met"
		}
		value = measured
	}
	slice.Status = status
	slice.Outcome = &Outcome{At: at, Measured: value, Status: status, Artifact: artifact}
	return status, nil
}

// passes says whether a value meets the stated line. A threshold nobody stated
// passes nothing: a slice whose signal cannot fail is a demo.
func passes(threshold Threshold, value float64) bool {
	switch {
	case threshold.AtMost != nil:
		return value <= *threshold.AtMost
	case threshold.AtLeast != nil:
		return value >= *threshold.AtLeast
	}
	return false
}

// Wording is the stated line in the words a person reads.
func (target Threshold) Wording() string {
	switch {
	case target.AtMost != nil:
		return "at most " + number(*target.AtMost)
	case target.AtLeast != nil:
		return "at least " + number(*target.AtLeast)
	}
	return "no threshold stated"
}

func number(value float64) string {
	return strconv.FormatFloat(value, 'f', -1, 64)
}
