package run

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/index"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/rules"
)

// Verdict is the gate's second judgement over one attempt: what the tests could
// not say about the change.
type Verdict struct {
	// Name is the verdict the gate reached: ready, blocked or unproven.
	Name string `json:"verdict"`
	// Reasons are the claims that did not hold.
	Reasons  []string `json:"reasons,omitempty"`
	Decision *judgment.Decision
}

// Acceptable says whether a verdict lets an attempt through.
//
// A claim nobody evaluated is `unproven`, never a pass. With no way to read the
// description, the mechanical layer answers alone and its `unproven` is the
// verdict a person would also get — so it is accepted there and refused when the
// loop could have sensed. `blocked` is refused either way.
func Acceptable(verdict string, sensed bool) bool {
	switch verdict {
	case "ready":
		return true
	case "blocked":
		return false
	}
	return !sensed
}

// Judge is the gate's verdict over what an attempt wrote: the diff from the
// worktree, judged against the repository's ontology, with the code index's
// findings cited as evidence.
//
// The loop never senses here: no key is consulted and no cache is written, so
// this is the mechanical layer's verdict, and a claim it cannot read is
// `unproven` rather than a guess.
func Judge(worktree, ontologyPath, statement string) (Verdict, error) {
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return Verdict{}, fmt.Errorf("%s could not be read: %w", ontologyPath, err)
	}
	diff, err := worktreeDiff(worktree)
	if err != nil {
		return Verdict{}, err
	}
	caseDir, err := writeCase(diff, statement)
	if err != nil {
		return Verdict{}, err
	}
	defer func() { _ = os.RemoveAll(caseDir) }()
	built, err := index.Build(worktree, onto)
	if err != nil {
		return Verdict{}, err
	}
	cited := rules.Findings(diff, built, onto)
	decision, err := gate.DecideCited(caseDir, onto, judgment.DefaultPolicy(), nil, cited)
	if err != nil {
		return Verdict{}, err
	}
	return Verdict{Name: decision.Verdict, Reasons: decision.Reasons, Decision: decision}, nil
}

// worktreeDiff is the patch an attempt wrote: every change in the worktree,
// new files included, since a file nobody tracked yet is a change too.
func worktreeDiff(worktree string) (string, error) {
	if err := git(worktree, "add", "-N", "."); err != nil {
		return "", err
	}
	cmd := exec.Command("git", "diff")
	cmd.Dir = worktree
	cmd.Env = gitEnv()
	out, err := cmd.Output()
	if err != nil {
		return "", fmt.Errorf("git diff in %s: %w", worktree, err)
	}
	return string(out), nil
}

// writeCase is the case directory the gate reads: one evidence file per field,
// the same three a pull request would be judged from.
func writeCase(diff, statement string) (string, error) {
	dir, err := os.MkdirTemp("", "facty-run-case-")
	if err != nil {
		return "", err
	}
	evidence := filepath.Join(dir, "evidence")
	if err := os.MkdirAll(evidence, 0o755); err != nil {
		return "", err
	}
	files := map[string]string{
		"diff.patch": diff,
		"title.txt":  strings.TrimSpace(statement),
		"body.md":    strings.TrimSpace(statement),
	}
	for name, content := range files {
		if err := os.WriteFile(filepath.Join(evidence, name), []byte(content), 0o644); err != nil {
			return "", err
		}
	}
	return dir, nil
}

// JudgeText is the verdict as the next attempt reads it: what the gate said and
// which claims did not hold.
func JudgeText(verdict Verdict) string {
	line := "the gate said " + verdict.Name
	if len(verdict.Reasons) == 0 {
		return line
	}
	return line + ": " + strings.Join(verdict.Reasons, ", ")
}
