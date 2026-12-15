package gate

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"

	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
)

func expected(t *testing.T, name string) (string, []string) {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(repoRoot(), "tests/gate-corpus", name, "expected.json"))
	if err != nil {
		t.Fatalf("expected.json for %s: %v", name, err)
	}
	var doc struct {
		Verdict string   `json:"verdict"`
		Reasons []string `json:"reasons"`
	}
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	return doc.Verdict, doc.Reasons
}

func decideCase(t *testing.T, name string, onto *ontology.Ontology) *judgment.Decision {
	t.Helper()
	dir := filepath.Join(repoRoot(), "tests/gate-corpus", name, "evidence")
	diff, err := os.ReadFile(filepath.Join(dir, "diff.patch"))
	if err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	title, _ := os.ReadFile(filepath.Join(dir, "title.txt"))
	body, _ := os.ReadFile(filepath.Join(dir, "body.md"))
	return Decide(string(diff), string(title), string(body), onto, judgment.DefaultPolicy())
}

// The three corpus cases whose claims are all mechanical must reach the frozen
// verdict with no model read at all.
func TestTheMechanicalCorpusCasesReachTheirFrozenVerdict(t *testing.T) {
	onto := corpusOntology(t)
	for _, name := range []string{"02-hollow-test", "03-unparseable-diff", "06-config-only"} {
		wantVerdict, wantReasons := expected(t, name)
		got := decideCase(t, name, onto)
		if got.Verdict != wantVerdict {
			t.Errorf("%s: verdict %q, want %q", name, got.Verdict, wantVerdict)
		}
		if len(got.Reasons) != len(wantReasons) {
			t.Errorf("%s: reasons %v, want %v", name, got.Reasons, wantReasons)
			continue
		}
		for i := range wantReasons {
			if got.Reasons[i] != wantReasons[i] {
				t.Errorf("%s: reasons %v, want %v", name, got.Reasons, wantReasons)
			}
		}
	}
}

// An unparseable patch is not judged at all: it settles the run before any
// other claim is spent.
func TestAnUnparseablePatchSettlesTheRun(t *testing.T) {
	got := decideCase(t, "03-unparseable-diff", corpusOntology(t))
	if len(got.Checks) != 1 {
		t.Fatalf("evaluated %d claims, want 1: %v", len(got.Checks), got.Checks)
	}
	if got.Checks[0].Rule != "unparseable-changeset" {
		t.Fatalf("the claim evaluated was %s", got.Checks[0].Rule)
	}
}

// A config-only changeset is exempt: no claim applies, and the summary says so
// in those words.
func TestAConfigOnlyChangesetIsExempt(t *testing.T) {
	got := decideCase(t, "06-config-only", corpusOntology(t))
	if got.Summary != "Ready — config-only changes, no rules apply." {
		t.Fatalf("summary is %q", got.Summary)
	}
}

// Without a reading the two claims that need one are unevaluated, not passed.
// The verdict is `unproven`, which is the honest middle rather than a guess.
func TestWithoutAReadingTheVerdictIsUnproven(t *testing.T) {
	got := decideCase(t, "01-clean-feature", corpusOntology(t))
	if got.Verdict != "unproven" {
		t.Fatalf("verdict %q, want unproven", got.Verdict)
	}
	unevaluated := 0
	for _, check := range got.Checks {
		if !check.Evaluated {
			unevaluated++
		}
	}
	if unevaluated != 2 {
		t.Fatalf("%d claims were unevaluated, want 2: %v", unevaluated, got.Checks)
	}
}
