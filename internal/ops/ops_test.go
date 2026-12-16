package ops

import (
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/questions"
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

// The inbox is a sentence when nothing waits and the question when one does;
// a settled question stops appearing in it.
func TestTheInboxSaysWhatIsWaiting(t *testing.T) {
	empty := t.TempDir()
	if got := InboxText(empty); !strings.Contains(got, "nothing is waiting") {
		t.Fatalf("an empty inbox says %q", got)
	}
	dir := t.TempDir()
	raised := questions.Raised("hollow-test", "2026-12-16T02:00:00Z")
	if err := questions.Save(dir, raised); err != nil {
		t.Fatalf("save: %v", err)
	}
	got := InboxText(dir)
	if !strings.Contains(got, raised.ID) || !strings.Contains(got, "tests have real assertions") {
		t.Fatalf("the inbox says %q", got)
	}
	settled := raised.Settled(true, "the tests assert", "chart", "2026-12-16T03:00:00Z")
	if err := questions.Save(dir, settled); err != nil {
		t.Fatalf("save settled: %v", err)
	}
	if got := InboxText(dir); !strings.Contains(got, "nothing is waiting") {
		t.Fatalf("an answered question is still in the queue: %q", got)
	}
}
