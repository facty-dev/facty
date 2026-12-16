package prgate

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"

	"facty.dev/facty/internal/signal"
)

// recordReview leaves the verdict where a slice's `reviews:` signal reads it.
//
// A review record is the audit trail of one pull request judged: what it was,
// what the gate said, and which slice it served when the caller knew. Without
// it a `reviews:` signal has nothing to read, and a slice cannot be evaluated.
func recordReview(opts Options, repo string, number int, verdict string) error {
	record := signal.ReviewRecord{
		Repo: repo, Number: number, Experiment: opts.Experiment,
		At: time.Now().UTC().Format(time.RFC3339), Verdict: verdict,
	}
	dir := signal.ReviewsDir(opts.Record)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	raw, err := json.MarshalIndent(record, "", "  ")
	if err != nil {
		return err
	}
	name := strings.ReplaceAll(repo, "/", "-") + fmt.Sprintf("-%d.json", number)
	path := filepath.Join(dir, name)
	return os.WriteFile(path, append(raw, '\n'), 0o644)
}
