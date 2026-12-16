package prgate

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/forge"
)

// AutoMerge is the licence to merge, and it is a file a person writes rather
// than a flag a surface passes: a merge is the one action that cannot be taken
// back, so the decision is a policy artifact somebody signs by writing it.
//
// No file means no licence. A repository that never opted in is never merged.
type AutoMerge struct {
	Enabled bool   `json:"enabled"`
	By      string `json:"by,omitempty"`
}

// AutoMergePath is where the licence lives, relative to a checkout.
func AutoMergePath(root string) string {
	return filepath.Join(root, ".facty", "auto-merge.json")
}

// LoadAutoMerge reads the licence. Absent is not an error: it is the ordinary
// state of a repository that never opted in.
func LoadAutoMerge(root string) (AutoMerge, error) {
	raw, err := os.ReadFile(AutoMergePath(root))
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return AutoMerge{}, nil
		}
		return AutoMerge{}, fmt.Errorf("%s is not readable: %w", AutoMergePath(root), err)
	}
	var licence AutoMerge
	if err := json.Unmarshal(raw, &licence); err != nil {
		return AutoMerge{}, fmt.Errorf("%s is not an auto-merge licence: %w", AutoMergePath(root), err)
	}
	return licence, nil
}

// GateCheckName is the name the gate's own check carries. It is excluded from
// the check that merging waits on, because it is running while it decides: a
// gate that waited for its own verdict would wait forever.
const GateCheckName = "facty"

// MergeRefusal says why a ready verdict may not be merged, or "" when it may.
//
// Three things have to hold, and each is a person's decision recorded somewhere
// a reader can see: the repository opted in, the verdict is ready, and the
// repository's own checks are green.
func MergeRefusal(root, verdict string, checks []forge.Check) string {
	licence, err := LoadAutoMerge(root)
	if err != nil {
		return err.Error()
	}
	if !licence.Enabled {
		return "no licence to merge: write " + AutoMergePath(root) +
			` with {"enabled": true, "by": "<you>"}`
	}
	if verdict != "ready" {
		return "the verdict is " + verdict + ", and only a ready verdict merges"
	}
	for _, check := range checks {
		if strings.EqualFold(check.Name, GateCheckName) {
			continue
		}
		if !check.Passed() {
			return "a check is not green: " + check.Name + " is " + stateOf(check)
		}
	}
	return ""
}

// stateOf is how one check ended, in the words a person reads.
func stateOf(check forge.Check) string {
	if check.Conclusion != "" {
		return check.Conclusion
	}
	return check.Status
}

// Merge merges one pull request, when the licence, the verdict and the
// repository's own checks all allow it. The refusal comes back rather than
// being swallowed: a merge that did not happen must never look like one that did.
func Merge(ctx context.Context, merger forge.Merger, f forge.Forge, repo string, number int,
	pull forge.PullRequest, root, verdict string) error {
	checks, err := f.Checks(ctx, repo, pull.HeadSHA)
	if err != nil {
		return err
	}
	if refusal := MergeRefusal(root, verdict, checks); refusal != "" {
		return fmt.Errorf("%s#%d: %s", repo, number, refusal)
	}
	return merger.Merge(ctx, repo, number)
}
