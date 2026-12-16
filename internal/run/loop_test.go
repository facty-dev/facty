package run

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// repo is a checkout with a tree, an ontology and one commit, so a worktree can
// be opened on it.
func repo(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	if err := os.MkdirAll(filepath.Join(dir, "strategy"), 0o755); err != nil {
		t.Fatal(err)
	}
	tree := tree()
	if err := tree.Save(dir); err != nil {
		t.Fatalf("save tree: %v", err)
	}
	if err := os.MkdirAll(filepath.Join(dir, ".facty"), 0o755); err != nil {
		t.Fatal(err)
	}
	document := `{"version":"1","repo":"r","source":{"path_pattern":"**","language":"go"},
		"tests":{"path_pattern":"**/*_test.go","framework":"go test","assertion_tokens":["t.Errorf"]},
		"config":{"path_patterns":[]},"build":{"test_command":"test -f ok.txt"}}`
	if err := os.WriteFile(filepath.Join(dir, ".facty", "ontology.json"), []byte(document), 0o644); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{
		{"init", "-q", "."},
		{"add", "-A"},
		{"commit", "-q", "-m", "the checkout"},
	} {
		cmd := exec.Command("git", args...)
		cmd.Dir = dir
		cmd.Env = append(gitEnv(), "GIT_AUTHOR_NAME=t", "GIT_AUTHOR_EMAIL=t@example.com",
			"GIT_COMMITTER_NAME=t", "GIT_COMMITTER_EMAIL=t@example.com")
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
	}
	return dir
}

// A proposer that writes what the tests want is a run that goes green on the
// first attempt, and the record says where the worktree is.
func TestARunGoesGreenWhenTheProposerWritesWhatTheTestsWant(t *testing.T) {
	dir := repo(t)
	record, err := Run(Options{
		Root: dir, Experiment: "EXP-1",
		Proposer: `echo "the slice" > ok.txt`, Test: "test -f ok.txt",
		MaxAttempts: 2, ProposerTimeout: 20 * time.Second, TestTimeout: 20 * time.Second,
	})
	if err != nil {
		t.Fatalf("run: %v", err)
	}
	if !record.Green || record.Attempts != 1 {
		t.Fatalf("record = %+v", record)
	}
	if record.Branch != "facty/EXP-1" {
		t.Errorf("branch = %q", record.Branch)
	}
	if _, err := os.Stat(filepath.Join(record.Worktree, "ok.txt")); err != nil {
		t.Errorf("the proposer did not run in the worktree: %v", err)
	}
	raw, err := os.ReadFile(filepath.Join(dir, ".facty", "runs", "EXP-1.json"))
	if err != nil {
		t.Fatalf("the run left no record: %v", err)
	}
	if !strings.Contains(string(raw), `"green": true`) {
		t.Errorf("the record on disk is not the record:\n%s", raw)
	}
}

// A proposer that writes nothing is a failed attempt, not a success: the
// failure is handed back and the loop stops at its bound.
func TestARunThatNeverSatisfiesTheTestsStopsAtItsBound(t *testing.T) {
	dir := repo(t)
	record, err := Run(Options{
		Root: dir, Experiment: "EXP-1",
		Proposer: "true", Test: "false",
		MaxAttempts: 2, ProposerTimeout: 20 * time.Second, TestTimeout: 20 * time.Second,
	})
	if err != nil {
		t.Fatalf("run: %v", err)
	}
	if record.Green {
		t.Fatalf("a run with a failing suite went green: %+v", record)
	}
	if record.Attempts != 2 || len(record.Failures) != 2 {
		t.Fatalf("attempts = %d, failures = %v", record.Attempts, record.Failures)
	}
	if !strings.Contains(record.Failures[0], "attempt 1") {
		t.Errorf("the failure does not say which attempt it was: %q", record.Failures[0])
	}
	if record.Stopped == "" {
		t.Error("the record does not say why the loop stopped")
	}
}

// A proposer that hangs is killed at its deadline rather than retried: retrying
// a hang is how a run spends an hour learning nothing.
func TestAProposerThatHangsIsStoppedAtItsDeadline(t *testing.T) {
	dir := repo(t)
	start := time.Now()
	record, err := Run(Options{
		Root: dir, Experiment: "EXP-1",
		Proposer: "sleep 30", Test: "true",
		MaxAttempts: 1, ProposerTimeout: 300 * time.Millisecond, TestTimeout: 20 * time.Second,
	})
	if err != nil {
		t.Fatalf("run: %v", err)
	}
	if elapsed := time.Since(start); elapsed > 10*time.Second {
		t.Fatalf("the deadline did not stop the proposer: %v", elapsed)
	}
	if record.Green {
		t.Fatalf("a proposal that never finished was counted as one: %+v", record)
	}
	if len(record.Failures) != 1 || !strings.Contains(record.Failures[0], "deadline") {
		t.Fatalf("the failure does not name the deadline: %v", record.Failures)
	}
}

// A run needs a proposer and a slice the tree holds: neither is guessed.
func TestARunNeedsAProposerAndAKnownSlice(t *testing.T) {
	dir := repo(t)
	if _, err := Run(Options{Root: dir, Experiment: "EXP-1"}); err == nil {
		t.Error("a run with no proposer was accepted")
	}
	if _, err := Run(Options{Root: dir, Experiment: "EXP-9", Proposer: "true"}); err == nil {
		t.Error("a run on a slice the tree does not hold was accepted")
	}
}
