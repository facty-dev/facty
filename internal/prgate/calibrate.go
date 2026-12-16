package prgate

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"facty.dev/facty/internal/forge"
	"facty.dev/facty/internal/ontology"
)

// Rejection is one merged pull request the gate would have blocked. Every pull
// request in the sample shipped, so a block here is a false rejection: the
// number that decides whether merging may be turned on at all.
type Rejection struct {
	Number int    `json:"number"`
	Why    string `json:"why"`
}

// Calibration is the gate measured against a repository's own merged history.
type Calibration struct {
	Repo            string      `json:"repo"`
	Sampled         int         `json:"sampled"`
	Ready           int         `json:"ready"`
	Unproven        int         `json:"unproven"`
	FalseRejections []Rejection `json:"falseRejections"`
	// FirstMerged and LastMerged bound the sample in time: a calibration that
	// silently reaches back a decade is measuring an old convention.
	FirstMerged string `json:"firstMerged,omitempty"`
	LastMerged  string `json:"lastMerged,omitempty"`
}

// Clean says whether the gate passed every pull request that shipped.
func (c Calibration) Clean() bool { return len(c.FalseRejections) == 0 }

// Headline is the calibration as one line a person reads.
func (c Calibration) Headline() string {
	if c.Clean() {
		return fmt.Sprintf("%d merged pull requests sampled, %d passed, 0 false rejections",
			c.Sampled, c.Ready)
	}
	return fmt.Sprintf("%d merged pull requests sampled, %d false rejection(s)",
		c.Sampled, len(c.FalseRejections))
}

// Calibrate judges the repository's own merged pull requests.
//
// Every one of them shipped, so any `blocked` verdict is a false rejection; the
// calibration exists to make that number visible before anybody turns merging
// on. Nothing is written back to the forge: calibrating is reading.
func Calibrate(ctx context.Context, f forge.Forge, repo string, limit int,
	onto *ontology.Ontology, opts Options) (Calibration, error) {
	merged, err := f.Merged(ctx, repo, limit)
	if err != nil {
		return Calibration{}, err
	}
	calibration := Calibration{Repo: repo, FalseRejections: []Rejection{}}
	dates := make([]string, 0, len(merged))
	for _, pull := range merged {
		if !pull.Merged() {
			continue
		}
		result, err := Gate(ctx, f, repo, pull.Number, onto, Options{Cache: opts.Cache})
		if err != nil {
			return calibration, fmt.Errorf("%s: %w", pull.Ref(repo), err)
		}
		calibration.Sampled++
		switch result.Verdict {
		case "ready":
			calibration.Ready++
		case "unproven":
			calibration.Unproven++
		default:
			calibration.FalseRejections = append(calibration.FalseRejections,
				Rejection{Number: pull.Number, Why: why(result)})
		}
		if pull.MergedAt != "" {
			dates = append(dates, pull.MergedAt)
		}
	}
	sort.Strings(dates)
	if len(dates) > 0 {
		calibration.FirstMerged = dates[0]
		calibration.LastMerged = dates[len(dates)-1]
	}
	return calibration, nil
}

// why is the first thing the verdict says, in the words a maintainer reads.
func why(result Result) string {
	if len(result.Reasons) > 0 {
		return strings.Join(result.Reasons, ", ")
	}
	return result.Verdict
}

// CalibrationPath is where a repository's calibration is kept.
func CalibrationPath(root string) string {
	return filepath.Join(root, ".facty", "calibration.json")
}

// SaveCalibration writes the calibration at path, beside the ontology it
// measured.
func SaveCalibration(path string, calibration Calibration) (string, error) {
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return "", err
	}
	raw, err := json.MarshalIndent(calibration, "", "  ")
	if err != nil {
		return "", err
	}
	return path, os.WriteFile(path, append(raw, '\n'), 0o644)
}
