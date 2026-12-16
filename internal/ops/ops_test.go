package ops

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/questions"
	"facty.dev/facty/internal/strategy"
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

// Why a slice exists is read from the artifacts: the chain above it, what it
// measures, and what has been tried. The evaluation reads the signal the slice
// names and records what it concluded.
func TestTheSliceReadsAnswerWhyItExists(t *testing.T) {
	dir := t.TempDir()
	atMost := 0.0
	tree := &strategy.Tree{
		Goal:          strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff"}},
		Solutions:     []strategy.Solution{{ID: "SOL-1", Opportunity: "OPP-1", Statement: "comment on it", Bet: "reviewers see it"}},
		Experiments: []strategy.Experiment{{
			ID: "EXP-1", Solution: "SOL-1", Statement: "the comment appears",
			Journey: "open a pull request and read the comment",
			PassSignal: strategy.PassSignal{
				Measure: "misses", Source: "json:report.json#/misses",
				Threshold: strategy.Threshold{AtMost: &atMost},
			},
		}},
	}
	if err := tree.Save(dir); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "report.json"), []byte(`{"misses": 3}`), 0o644); err != nil {
		t.Fatal(err)
	}

	whole, err := TreeText(dir)
	if err != nil || !strings.Contains(whole, `"EXP-1"`) {
		t.Fatalf("the tree read %q, err %v", whole, err)
	}
	doc, err := SliceDoc(dir, "EXP-1")
	if err != nil {
		t.Fatalf("slice: %v", err)
	}
	for _, want := range []string{`"SOL-1"`, `"OPP-1"`, `"at most 0"`, `"EXP-1"`} {
		if !strings.Contains(doc, want) {
			t.Errorf("the slice document is missing %q:\n%s", want, doc)
		}
	}

	out, err := evaluate(dir, "EXP-1", "2026-12-16T00:00:00Z")
	if err != nil {
		t.Fatalf("evaluate: %v", err)
	}
	if !strings.Contains(out, "missed") || !strings.Contains(out, "Measured 3") {
		t.Fatalf("evaluate said %q", out)
	}
	if err := os.WriteFile(filepath.Join(dir, "report.json"), []byte(`{"misses": 0}`), 0o644); err != nil {
		t.Fatal(err)
	}
	if out, err := evaluate(dir, "EXP-1", "2026-12-16T01:00:00Z"); err != nil || !strings.Contains(out, "met") {
		t.Fatalf("evaluate said %q, err %v", out, err)
	}
	reloaded, err := strategy.Load(dir)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if reloaded.Experiments[0].Outcome == nil || reloaded.Experiments[0].Outcome.Status != "met" {
		t.Errorf("the conclusion is not on the node: %+v", reloaded.Experiments[0].Outcome)
	}

	// A signal nobody can read is inconclusive, never missed.
	if err := os.Remove(filepath.Join(dir, "report.json")); err != nil {
		t.Fatal(err)
	}
	if out, err := evaluate(dir, "EXP-1", "2026-12-16T02:00:00Z"); err != nil || !strings.Contains(out, "inconclusive") {
		t.Fatalf("evaluate said %q, err %v", out, err)
	}
}

// The reasoning the engine reached, in sentences: the ranking, the chain that
// produced it, and what is worth asking next. And the diagnosis for a rule that
// never fired.
func TestWhyAndDiagnoseReadAPack(t *testing.T) {
	dir := filepath.Join("..", "..", "packs", "attribution-silver-blaze")
	args := map[string]any{"case": dir}

	why, err := WhyText(args)
	if err != nil {
		t.Fatalf("why: %v", err)
	}
	for _, want := range []string{
		"Case attribution-silver-blaze, phase 1",
		"Undecided — 2 explanation(s) still fit the evidence.",
		"How the explanations rank",
		"0.740",
		"(eliminated)",
		"What the evidence establishes",
		"Worth asking next",
		"splits 2 explanation(s)",
	} {
		if !strings.Contains(why, want) {
			t.Errorf("why is missing %q:\n%s", want, why)
		}
	}
	if again, err := WhyText(args); err != nil || again != why {
		t.Errorf("two runs of one case printed different words:\n%s\n%s", why, again)
	}

	diagnosis, err := DiagnoseText(args)
	if err != nil {
		t.Fatalf("diagnose: %v", err)
	}
	for _, want := range []string{
		"rule(s):", "did not", "Rules that did not fire", "condition 1:",
	} {
		if !strings.Contains(diagnosis, want) {
			t.Errorf("diagnose is missing %q:\n%s", want, diagnosis)
		}
	}

	// A second fixture, when the caller names one, is the second phase's.
	second, err := WhyText(map[string]any{
		"case": dir, "phase": "2", "facts": filepath.Join(dir, "fixtures", "facts-ledger.json"),
	})
	if err != nil {
		t.Fatalf("why phase 2: %v", err)
	}
	if !strings.Contains(second, "phase 2") || !strings.Contains(second, "Worth asking next") {
		t.Errorf("phase 2 did not render:\n%s", second)
	}
	if _, err := WhyText(map[string]any{}); err == nil {
		t.Error("why without a case was accepted")
	}
}
