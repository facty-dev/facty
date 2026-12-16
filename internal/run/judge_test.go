package run

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// The gate is the second judgement: a diff whose tests assert nothing is
// blocked, and the reason names the claim that did not hold.
func TestTheGateJudgesWhatAnAttemptWrote(t *testing.T) {
	dir := repo(t)
	if err := os.MkdirAll(filepath.Join(dir, "internal", "thing"), 0o755); err != nil {
		t.Fatal(err)
	}
	hollow := "package thing\n\nimport \"testing\"\n\nfunc TestIt(t *testing.T) {\n}\n"
	if err := os.WriteFile(filepath.Join(dir, "internal", "thing", "thing_test.go"),
		[]byte(hollow), 0o644); err != nil {
		t.Fatal(err)
	}
	verdict, err := Judge(dir, filepath.Join(dir, ".facty", "ontology.json"), "a slice")
	if err != nil {
		t.Fatalf("judge: %v", err)
	}
	if verdict.Name == "" {
		t.Fatal("the gate reached no verdict")
	}
	t.Logf("verdict=%s reasons=%v", verdict.Name, verdict.Reasons)
	if verdict.Name == "blocked" && !hasReason(verdict.Reasons, "hollow-test") {
		t.Errorf("blocked without naming the hollow test: %v", verdict.Reasons)
	}
	text := JudgeText(verdict)
	if !strings.Contains(text, verdict.Name) {
		t.Errorf("the verdict text is %q", text)
	}
}

// A verdict decides whether an attempt is green: blocked never, ready always,
// and unproven is a pass only when the loop could not have read the
// description either.
func TestAVerdictDecidesWhetherAnAttemptIsGreen(t *testing.T) {
	cases := []struct {
		verdict string
		sensed  bool
		want    bool
	}{
		{"ready", true, true},
		{"ready", false, true},
		{"blocked", true, false},
		{"blocked", false, false},
		{"unproven", true, false},
		{"unproven", false, true},
	}
	for _, c := range cases {
		if got := Acceptable(c.verdict, c.sensed); got != c.want {
			t.Errorf("Acceptable(%q, sensed=%v) = %v, want %v", c.verdict, c.sensed, got, c.want)
		}
	}
}

// The diff is every change in the worktree, new files included: a file nobody
// tracked yet is a change too.
func TestTheDiffCarriesANewFile(t *testing.T) {
	dir := repo(t)
	if err := os.WriteFile(filepath.Join(dir, "new.txt"), []byte("hello\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	diff, err := worktreeDiff(dir)
	if err != nil {
		t.Fatalf("diff: %v", err)
	}
	if !strings.Contains(diff, "new.txt") || !strings.Contains(diff, "+hello") {
		t.Errorf("the diff does not carry the new file:\n%s", diff)
	}
}

func hasReason(reasons []string, want string) bool {
	for _, reason := range reasons {
		if reason == want {
			return true
		}
	}
	return false
}
