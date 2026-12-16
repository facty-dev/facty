// Package prgate is one pull request judged: the gate over what a forge holds,
// rather than over a case directory somebody prepared.
//
// It reads the pull request, writes its three evidence files into a temporary
// case directory, asks the same gate every other surface asks, and writes back
// what the caller allowed: a comment, a label. Merging is not here, deliberately
// — it stays a person's decision and is the one capability no tool may call.
package prgate

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/forge"
	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
)

// Options is what a caller allows the gate to write back.
type Options struct {
	// Comment writes the judgment as a pull request comment.
	Comment bool
	// Label adds a label naming the verdict.
	Label bool
	// Cache is where a reading is answered from, and where a paid one is pinned.
	Cache *sense.Cache
	// Record is the checkout to leave a review record in, empty for none. The
	// record is what a slice's `reviews:` signal reads, so a judge that leaves
	// none leaves the signal blind.
	Record string
	// Experiment, when the caller knows it, stamps the record so that slice's
	// signal can find it.
	Experiment string
}

// Result is what the gate said about one pull request, and what it wrote back.
type Result struct {
	Repo     string             `json:"repo"`
	Number   int                `json:"number"`
	Verdict  string             `json:"verdict"`
	Reasons  []string           `json:"reasons,omitempty"`
	Comment  string             `json:"comment,omitempty"`
	Label    string             `json:"label,omitempty"`
	Decision *judgment.Decision `json:"-"`
}

// Gate judges one pull request.
func Gate(ctx context.Context, f forge.Forge, repo string, number int,
	onto *ontology.Ontology, opts Options) (Result, error) {
	pull, err := f.Pull(ctx, repo, number)
	if err != nil {
		return Result{}, err
	}
	// A pull request that is closed and never merged is a decision somebody made,
	// not work to gate. A merged one is history, and a calibration measures
	// against it.
	if !pull.Open() && !pull.Merged() {
		return Result{}, fmt.Errorf("%s is %s — nothing to gate", pull.Ref(repo), pull.State)
	}
	diff, err := f.Diff(ctx, repo, number)
	if err != nil {
		return Result{}, err
	}
	caseDir, err := writeCase(pull, diff)
	if err != nil {
		return Result{}, err
	}
	defer func() { _ = os.RemoveAll(caseDir) }()
	decision, err := gate.Decide(caseDir, onto, judgment.DefaultPolicy(), opts.Cache)
	if err != nil {
		return Result{}, err
	}
	result := Result{
		Repo: repo, Number: number, Verdict: decision.Verdict,
		Reasons: decision.Reasons, Decision: decision,
	}
	if opts.Record != "" {
		if err := recordReview(opts, repo, number, decision.Verdict); err != nil {
			return result, err
		}
	}
	if opts.Comment {
		result.Comment = judgment.RenderComment(decision, footer(pull, repo))
		if err := f.Comment(ctx, repo, number, result.Comment); err != nil {
			return result, err
		}
	}
	if opts.Label {
		result.Label = "facty:" + decision.Verdict
		if err := f.Label(ctx, repo, number, result.Label); err != nil {
			return result, err
		}
	}
	return result, nil
}

// footer is what the caller knows and the document does not: which pull request
// this judged, and at which commit. It never joins a section.
func footer(pull forge.PullRequest, repo string) string {
	commit := pull.HeadSHA
	if len(commit) > 7 {
		commit = commit[:7]
	}
	if commit == "" {
		return "facty judged " + pull.Ref(repo)
	}
	return "facty judged " + pull.Ref(repo) + " at " + commit
}

// writeCase is the case directory the gate reads: the same three evidence files
// a terminal would be handed by hand.
func writeCase(pull forge.PullRequest, diff string) (string, error) {
	dir, err := os.MkdirTemp("", "facty-gate-pr-")
	if err != nil {
		return "", err
	}
	evidence := filepath.Join(dir, "evidence")
	if err := os.MkdirAll(evidence, 0o755); err != nil {
		return "", err
	}
	files := map[string]string{
		"title.txt":  strings.TrimSpace(pull.Title) + "\n",
		"body.md":    pull.Body,
		"diff.patch": diff,
	}
	for name, content := range files {
		if err := os.WriteFile(filepath.Join(evidence, name), []byte(content), 0o644); err != nil {
			return "", err
		}
	}
	return dir, nil
}

// Summary is the one line the command prints.
func Summary(result Result) string {
	line := fmt.Sprintf("%s#%d: %s", result.Repo, result.Number, result.Verdict)
	if len(result.Reasons) > 0 {
		line += " (" + strings.Join(result.Reasons, ", ") + ")"
	}
	if result.Comment != "" {
		line += "; commented"
	}
	if result.Label != "" {
		line += "; labelled " + result.Label
	}
	return line
}
