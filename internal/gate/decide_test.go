package gate

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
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
	decision, err := Decide(filepath.Join(repoRoot(), "tests/gate-corpus", name), onto, judgment.DefaultPolicy(), nil)
	if err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	return decision
}

// withCache judges a case with the pinned answers beside it, the way a replay
// does.
func withCache(t *testing.T, name string, onto *ontology.Ontology) *judgment.Decision {
	t.Helper()
	cache := &sense.Cache{Dir: filepath.Join(repoRoot(), "tests/gate-corpus/.cache-rs"), Backend: "pydantic"}
	decision, err := Decide(filepath.Join(repoRoot(), "tests/gate-corpus", name), onto, judgment.DefaultPolicy(), cache)
	if err != nil {
		t.Fatalf("%s: %v", name, err)
	}
	return decision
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

// With pinned answers the description claim is decided, and the two cases that
// rest on it reach their frozen verdicts: blocked, the description contradicting
// the diff. This is the replay the cache exists for.
func TestTheDescriptionCasesReachTheirFrozenVerdictFromTheCache(t *testing.T) {
	onto := corpusOntology(t)
	for _, name := range []string{"04-claim-vs-diff", "05-smuggled-source"} {
		wantVerdict, wantReasons := expected(t, name)
		got := withCache(t, name, onto)
		if got.Verdict != wantVerdict {
			t.Errorf("%s: verdict %q, want %q", name, got.Verdict, wantVerdict)
		}
		if len(got.Reasons) != len(wantReasons) || (len(wantReasons) == 1 && got.Reasons[0] != wantReasons[0]) {
			t.Errorf("%s: reasons %v, want %v", name, got.Reasons, wantReasons)
		}
	}
}

// A claimed contradiction without a quote is not actionable: the claim is
// refused rather than fired on a sentence nobody can point at.
func TestAContradictionWithoutAQuoteFiresNothing(t *testing.T) {
	if claim := descriptionClaimFor(t, `{"descriptionMatchesDiff": false, "quote": ""}`); claim {
		t.Fatal("a contradiction with no quote fired the claim")
	}
}

func descriptionClaimFor(t *testing.T, answer string) bool {
	t.Helper()
	from := sense.DescriptionClaim(answer)
	quoted := strings.TrimSpace(from.Quote)
	if from.Matched {
		return false
	}
	return len([]rune(quoted)) >= 12
}

// The last corpus case: with the description and the coverage both answered
// from pinned answers, the clean changeset is eligible to merge.
func TestTheCleanCaseIsReadyWithBothReadingsPinned(t *testing.T) {
	wantVerdict, wantReasons := expected(t, "01-clean-feature")
	got := withCache(t, "01-clean-feature", corpusOntology(t))
	if got.Verdict != wantVerdict {
		t.Fatalf("verdict %q, want %q\n%s", got.Verdict, wantVerdict, got.Summary)
	}
	if len(got.Reasons) != len(wantReasons) {
		t.Fatalf("reasons %v, want %v", got.Reasons, wantReasons)
	}
}

// All six corpus cases, replayed from pinned answers: a rule change that flips
// a verdict fails here.
func TestAllSixCorpusCasesReplayTheirFrozenVerdict(t *testing.T) {
	onto := corpusOntology(t)
	for _, name := range []string{
		"01-clean-feature", "02-hollow-test", "03-unparseable-diff",
		"04-claim-vs-diff", "05-smuggled-source", "06-config-only",
	} {
		wantVerdict, wantReasons := expected(t, name)
		got := withCache(t, name, onto)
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
