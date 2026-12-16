package prgate

import (
	"context"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/forge"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
)

// newServer stands in for GitHub: one handler, one URL.
func newServer(t *testing.T, handler func(method, path, accept, body string) (int, string)) string {
	t.Helper()
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		status, body := handler(r.Method, r.URL.Path, r.Header.Get("Accept"), string(raw))
		w.WriteHeader(status)
		_, _ = w.Write([]byte(body))
	}))
	t.Cleanup(server.Close)
	return server.URL
}

// fake is one pull request held in memory, and a history of them: the diff and
// the words, and a note of what the gate wrote back.
type fake struct {
	pull     forge.PullRequest
	diff     string
	history  []forge.PullRequest
	diffs    map[int]string
	comments []string
	labels   []string
}

func (f *fake) Pull(_ context.Context, _ string, number int) (forge.PullRequest, error) {
	for _, pull := range f.history {
		if pull.Number == number {
			return pull, nil
		}
	}
	return f.pull, nil
}

func (f *fake) Diff(_ context.Context, _ string, number int) (string, error) {
	if diff, ok := f.diffs[number]; ok {
		return diff, nil
	}
	return f.diff, nil
}

func (f *fake) Merged(_ context.Context, _ string, limit int) ([]forge.PullRequest, error) {
	if limit > 0 && len(f.history) > limit {
		return f.history[:limit], nil
	}
	return f.history, nil
}

func (f *fake) Comment(_ context.Context, _ string, _ int, body string) error {
	f.comments = append(f.comments, body)
	return nil
}

func (f *fake) Label(_ context.Context, _ string, _ int, name string) error {
	f.labels = append(f.labels, name)
	return nil
}

// caseFake is one corpus case as a pull request: the evidence a terminal would
// be handed by hand, arriving from a forge instead.
func caseFake(t *testing.T, name string) *fake {
	t.Helper()
	dir := filepath.Join("..", "..", "tests", "gate-corpus", name, "evidence")
	read := func(file string) string {
		raw, err := os.ReadFile(filepath.Join(dir, file))
		if err != nil {
			t.Fatalf("read %s: %v", file, err)
		}
		return string(raw)
	}
	return &fake{
		pull: forge.PullRequest{
			Number: 12, State: "open", Title: read("title.txt"), Body: read("body.md"),
			HeadSHA: "0123456789abcdef", BaseRef: "main",
		},
		diff: read("diff.patch"),
	}
}

func corpusOntology(t *testing.T) *ontology.Ontology {
	t.Helper()
	onto, err := ontology.Load(filepath.Join("..", "..", ".facty", "ontologies",
		"facty-dev-facty.corpus.json"))
	if err != nil {
		t.Fatalf("ontology: %v", err)
	}
	return onto
}

func cache() *sense.Cache {
	return &sense.Cache{
		Dir:     filepath.Join("..", "..", "tests", "gate-corpus", ".cache-rs"),
		Backend: "pydantic",
	}
}

// A pull request is judged exactly as the same changeset is judged by hand: the
// verdict, the comment a reviewer reads, and a label that names it.
func TestAPullRequestIsJudgedLikeAChangeset(t *testing.T) {
	f := caseFake(t, "02-hollow-test")
	result, err := Gate(context.Background(), f, "owner/repo", 12, corpusOntology(t),
		Options{Comment: true, Label: true, Cache: cache()})
	if err != nil {
		t.Fatalf("gate: %v", err)
	}
	if result.Verdict != "blocked" {
		t.Fatalf("verdict = %q, want blocked", result.Verdict)
	}
	if len(result.Reasons) == 0 || result.Reasons[0] != "hollow-test" {
		t.Errorf("reasons = %v", result.Reasons)
	}
	if len(f.comments) != 1 || !strings.Contains(f.comments[0], "Merging is withheld") {
		t.Fatalf("the comment posted is %v", f.comments)
	}
	if !strings.Contains(f.comments[0], "owner/repo#12 at 0123456") {
		t.Errorf("the comment does not say what it judged:\n%s", f.comments[0])
	}
	if len(f.labels) != 1 || f.labels[0] != "facty:blocked" {
		t.Errorf("labels = %v", f.labels)
	}
	if result.Comment != f.comments[0] {
		t.Error("the result does not carry the comment that was posted")
	}
}

// Nothing is written back unless the caller allowed it: reading a pull request
// is not the same as commenting on it.
func TestNothingIsWrittenUnlessItIsAllowed(t *testing.T) {
	f := caseFake(t, "01-clean-feature")
	result, err := Gate(context.Background(), f, "owner/repo", 12, corpusOntology(t), Options{Cache: cache()})
	if err != nil {
		t.Fatalf("gate: %v", err)
	}
	if result.Verdict != "ready" {
		t.Errorf("verdict = %q, want ready", result.Verdict)
	}
	if len(f.comments) != 0 || len(f.labels) != 0 {
		t.Errorf("the gate wrote back without being asked: %v %v", f.comments, f.labels)
	}
	if result.Comment != "" || result.Label != "" {
		t.Errorf("the result claims a write: %+v", result)
	}
}

// A pull request that is already closed has nothing to gate.
func TestAClosedPullRequestHasNothingToGate(t *testing.T) {
	f := caseFake(t, "01-clean-feature")
	f.pull.State = "closed"
	if _, err := Gate(context.Background(), f, "owner/repo", 12, corpusOntology(t), Options{}); err == nil {
		t.Fatal("a closed pull request was gated")
	} else if !strings.Contains(err.Error(), "closed") {
		t.Errorf("the refusal does not say why: %v", err)
	}
}

// The GitHub adapter is the same three endpoints: read the pull, read its diff,
// write a comment. A test's server stands in for GitHub.
func TestTheAdapterSpeaksToTheApi(t *testing.T) {
	calls := map[string]string{}
	server := newServer(t, func(method, path, accept, body string) (int, string) {
		calls[method+" "+path] = accept + "|" + body
		switch {
		case strings.HasSuffix(path, "/pulls/12") && accept == "application/vnd.github.v3.diff":
			return 200, "diff --git a/x b/x\n"
		case strings.HasSuffix(path, "/pulls/12"):
			return 200, `{"number":12,"state":"open","title":"t","body":"b","head":{"sha":"abc"},"base":{"ref":"main"}}`
		}
		return 200, "{}"
	})
	github := &forge.GitHub{Token: "token", Base: server}
	pull, err := github.Pull(context.Background(), "owner/repo", 12)
	if err != nil || pull.Title != "t" || pull.HeadSHA != "abc" {
		t.Fatalf("pull = %+v, err = %v", pull, err)
	}
	diff, err := github.Diff(context.Background(), "owner/repo", 12)
	if err != nil || !strings.Contains(diff, "diff --git") {
		t.Fatalf("diff = %q, err = %v", diff, err)
	}
	if err := github.Comment(context.Background(), "owner/repo", 12, "hello"); err != nil {
		t.Fatalf("comment: %v", err)
	}
	if err := github.Label(context.Background(), "owner/repo", 12, "facty:blocked"); err != nil {
		t.Fatalf("label: %v", err)
	}
	if _, ok := calls["POST /repos/owner/repo/issues/12/comments"]; !ok {
		t.Errorf("the comment went somewhere else: %v", calls)
	}
	if _, ok := calls["POST /repos/owner/repo/issues/12/labels"]; !ok {
		t.Errorf("the label went somewhere else: %v", calls)
	}
}

// A repository that is not `owner/repo` is refused before a call is made.
func TestARepositoryThatIsNotOwnerSlashNameIsRefused(t *testing.T) {
	github := &forge.GitHub{Token: "token"}
	if _, err := github.Pull(context.Background(), "not-a-repo", 12); err == nil {
		t.Fatal("a repository name with no owner was accepted")
	}
	if _, err := forge.Number("twelve"); err == nil {
		t.Error("a pull request number that is not a number was accepted")
	}
}

// A calibration measures the gate against work that shipped: every pull request
// in the sample was merged, so a block is a false rejection, and the number of
// them is what decides whether merging may be turned on at all.
func TestCalibratingCountsFalseRejectionsOverShippedWork(t *testing.T) {
	blocked := caseFake(t, "02-hollow-test")
	ready := caseFake(t, "01-clean-feature")
	f := &fake{
		history: []forge.PullRequest{
			{Number: 12, State: "closed", Title: blocked.pull.Title, Body: blocked.pull.Body,
				MergedAt: "2026-11-02T10:00:00Z"},
			{Number: 13, State: "closed", Title: ready.pull.Title, Body: ready.pull.Body,
				MergedAt: "2026-12-01T10:00:00Z"},
		},
		diffs: map[int]string{12: blocked.diff, 13: ready.diff},
	}
	calibration, err := Calibrate(context.Background(), f, "owner/repo", 10, corpusOntology(t),
		Options{Cache: cache()})
	if err != nil {
		t.Fatalf("calibrate: %v", err)
	}
	if calibration.Sampled != 2 || calibration.Ready != 1 {
		t.Fatalf("calibration = %+v", calibration)
	}
	if len(calibration.FalseRejections) != 1 || calibration.FalseRejections[0].Number != 12 {
		t.Fatalf("false rejections = %+v", calibration.FalseRejections)
	}
	if !strings.Contains(calibration.FalseRejections[0].Why, "hollow-test") {
		t.Errorf("the rejection does not say why: %q", calibration.FalseRejections[0].Why)
	}
	if calibration.Clean() {
		t.Error("a calibration with a false rejection called itself clean")
	}
	if !strings.Contains(calibration.Headline(), "1 false rejection") {
		t.Errorf("headline = %q", calibration.Headline())
	}
	if calibration.FirstMerged != "2026-11-02T10:00:00Z" || calibration.LastMerged != "2026-12-01T10:00:00Z" {
		t.Errorf("the sample is not bounded in time: %q .. %q",
			calibration.FirstMerged, calibration.LastMerged)
	}
	if len(f.comments) != 0 || len(f.labels) != 0 {
		t.Errorf("calibrating wrote back to the forge: %v %v", f.comments, f.labels)
	}
	root := t.TempDir()
	path, err := SaveCalibration(CalibrationPath(root), calibration)
	if err != nil {
		t.Fatalf("save: %v", err)
	}
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read: %v", err)
	}
	if !strings.Contains(string(raw), `"falseRejections"`) ||
		!strings.Contains(string(raw), `"sampled": 2`) {
		t.Errorf("the calibration on disk is not the calibration:\n%s", raw)
	}
}
