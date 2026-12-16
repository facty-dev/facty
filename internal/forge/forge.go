// Package forge is the pull request as the gate reads it: what changed, what it
// says, and the three things a gate may write back.
//
// The interface exists so the gate's own logic can be proved without a network:
// a test hands it a fake, and the GitHub adapter behind it is then a thin
// translation that the banking of this repo cannot exercise. Merging is
// deliberately absent — it is the one capability that stays a person's.
package forge

import (
	"context"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
)

// PullRequest is the part of a pull request the gate judges with.
type PullRequest struct {
	Number   int    `json:"number"`
	State    string `json:"state"`
	Title    string `json:"title"`
	Body     string `json:"body"`
	HeadSHA  string `json:"headSHA"`
	BaseRef  string `json:"baseRef"`
	MergedAt string `json:"mergedAt,omitempty"`
}

// Open says whether the pull request is still open: a closed one has nothing to
// gate.
func (p PullRequest) Open() bool { return strings.EqualFold(p.State, "open") }

// Merged says whether the pull request shipped. Only a merged one is history:
// a closed-but-unmerged pull request is a decision somebody made, not a
// convention to measure.
func (p PullRequest) Merged() bool { return strings.TrimSpace(p.MergedAt) != "" }

// Ref is the pull request as a person names it: owner/repo#123.
func (p PullRequest) Ref(repo string) string {
	return repo + "#" + strconv.Itoa(p.Number)
}

// Forge is one host's pull requests. Five reads and two writes; no merge.
type Forge interface {
	// Pull reads one pull request.
	Pull(ctx context.Context, repo string, number int) (PullRequest, error)
	// Diff reads its changes as a patch.
	Diff(ctx context.Context, repo string, number int) (string, error)
	// Merged lists pull requests that shipped, newest first, up to limit. A
	// closed-but-unmerged pull request is not history: it is a decision somebody
	// made, and measuring a convention against it would measure something else.
	Merged(ctx context.Context, repo string, limit int) ([]PullRequest, error)
	// Comment writes one comment on the pull request's conversation.
	Comment(ctx context.Context, repo string, number int, body string) error
	// Label adds one label, keeping the ones already there.
	Label(ctx context.Context, repo string, number int, name string) error
	// Checks reads the checks that ran on one commit. Merging waits on them:
	// facty is a layer on top of what the repository already enforces, not a
	// replacement for it.
	Checks(ctx context.Context, repo, sha string) ([]Check, error)
}

// Check is one check on one commit: what ran, and how it ended.
type Check struct {
	Name       string `json:"name"`
	Status     string `json:"status"`     // queued, in_progress, completed
	Conclusion string `json:"conclusion"` // success, failure, skipped, …
}

// Passed says whether this check is finished and green. A check still running
// is not green: nobody knows yet.
func (c Check) Passed() bool {
	return strings.EqualFold(c.Status, "completed") && strings.EqualFold(c.Conclusion, "success")
}

// Merger is the one capability that stays a person's, and it is a separate
// interface on purpose: no operation is served from it, and a surface that only
// holds a Forge cannot merge even by mistake.
type Merger interface {
	Merge(ctx context.Context, repo string, number int) error
}

// ErrNoToken is what a host answers when it has no credential.
var ErrNoToken = errors.New("no forge token: set GITHUB_TOKEN or GH_TOKEN")

// GitHub is the GitHub adapter: three endpoints and a bearer token.
type GitHub struct {
	// Token is the bearer credential, read from the environment once.
	Token string
	// Base is the API's root; https://api.github.com by default, and a test's
	// server instead of it.
	Base string
}

// FromEnv is the GitHub adapter with the token the environment carries.
func FromEnv() (*GitHub, error) {
	token := firstOf(os.Getenv("GITHUB_TOKEN"), os.Getenv("GH_TOKEN"))
	if token == "" {
		return nil, ErrNoToken
	}
	return &GitHub{Token: token}, nil
}

// splitRepo is owner and repository out of `owner/repo`.
func splitRepo(repo string) (string, string, error) {
	owner, name, ok := strings.Cut(strings.TrimSpace(repo), "/")
	if !ok || owner == "" || name == "" || strings.Contains(name, "/") {
		return "", "", fmt.Errorf("%q is not owner/repo", repo)
	}
	return owner, name, nil
}

func firstOf(values ...string) string {
	for _, value := range values {
		if strings.TrimSpace(value) != "" {
			return strings.TrimSpace(value)
		}
	}
	return ""
}
