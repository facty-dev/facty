package ops

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Every signed pack is listed, and each one verifies: the catalogue reports what
// it read rather than trusting the directory names.
func TestCasesListsAndVerifiesEverySignedPack(t *testing.T) {
	rows := Cases(filepath.Join("..", ".."))
	if len(rows) != 9 {
		t.Fatalf("the catalogue has %d rows, want 9", len(rows))
	}
	for _, row := range rows {
		if !row.Verified {
			t.Errorf("%s did not verify: %s", row.ID, row.Reason)
		}
		if row.ID == "" || row.Kind == "" {
			t.Errorf("a row says nothing about itself: %+v", row)
		}
	}
	text := CasesText(rows)
	if strings.Contains(text, "NOT VERIFIED") {
		t.Errorf("the catalogue text marks a pack unverified:\n%s", text)
	}
}

// A decision document renders back as the ten sections: explain reads the same
// document the gate wrote.
func TestExplainRendersADecisionDocument(t *testing.T) {
	document := `{"verdict":"blocked","reasons":["hollow-test"],"checks":[{"rule":"hollow-test","fired":true,"detail":"1 test file(s), 0 assertion call(s)","evaluated":true}],"trace":["R1 examined the test files"]}`
	text, err := ExplainText([]byte(document))
	if err != nil {
		t.Fatalf("explain: %v", err)
	}
	for _, want := range []string{"1 Summary", "7 The verdict", "10 The trace", "Merging is withheld"} {
		if !strings.Contains(text, want) {
			t.Errorf("the rendering is missing %q:\n%s", want, text)
		}
	}
}

// A file that is not a decision says so rather than rendering an empty document.
func TestExplainRefusesAFileThatIsNotADecision(t *testing.T) {
	if _, err := ExplainText([]byte("not json")); err == nil {
		t.Fatal("a file that is not JSON was rendered as a decision")
	}
}

// Every operation the registry declares has a CLI path, a summary, and MCP
// operations keep merging off the list.
func TestTheRegistryIsWellFormed(t *testing.T) {
	seen := map[string]bool{}
	for _, op := range Registry {
		if op.Name == "" || len(op.CLI) == 0 || op.Summary == "" {
			t.Errorf("incomplete operation: %+v", op)
		}
		if seen[op.Name] {
			t.Errorf("two operations named %s", op.Name)
		}
		seen[op.Name] = true
		if op.MCP && strings.Contains(op.Name, "merge") {
			t.Errorf("%s may be called by a model", op.Name)
		}
	}
}

// The inbox is a sentence when nothing waits and the question when one does.
func TestTheInboxSaysWhatIsWaiting(t *testing.T) {
	empty := t.TempDir()
	if got := InboxText(empty); !strings.Contains(got, "nothing is waiting") {
		t.Fatalf("an empty inbox says %q", got)
	}
	dir := t.TempDir()
	if err := os.MkdirAll(filepath.Join(dir, ".facty", "questions"), 0o755); err != nil {
		t.Fatal(err)
	}
	question := `{"id":"q1","slot":"noticeDate","text":"When did you notify?","status":"open"}`
	if err := os.WriteFile(filepath.Join(dir, ".facty", "questions", "q1.json"), []byte(question), 0o644); err != nil {
		t.Fatal(err)
	}
	got := InboxText(dir)
	if !strings.Contains(got, "q1") || !strings.Contains(got, "When did you notify?") {
		t.Fatalf("the inbox says %q", got)
	}
}
