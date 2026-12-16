package spec

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

func tree() *strategy.Tree {
	atMost := 0.0
	return &strategy.Tree{
		Goal:          strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff"}},
		Solutions: []strategy.Solution{{
			ID: "SOL-1", Opportunity: "OPP-1", Statement: "comment on the pull request", Bet: "reviewers see it",
		}},
		Experiments: []strategy.Experiment{{
			ID: "EXP-1", Solution: "SOL-1", Statement: "the comment appears",
			Journey: "open a pull request and read the comment",
			PassSignal: strategy.PassSignal{
				Measure: "blocked verdicts", Source: "reviews:blocked",
				Threshold: strategy.Threshold{AtMost: &atMost},
			},
			Stage: "spike", Mode: "diverge",
		}},
	}
}

func ontologyDoc() *ontology.Ontology {
	return &ontology.Ontology{
		Source: ontology.SourceTree{PathPattern: "{cmd/**,internal/**}", Language: "go"},
		Tests: ontology.TestTree{
			PathPattern: "**/*_test.go", Framework: "go test",
			AssertionTokens: []string{"t.Errorf", "t.Fatal"},
		},
		Other: []string{"packs/**"},
	}
}

// The spec states the slice, the bet under it and the measurement, and it says
// what nobody has decided yet rather than inventing it.
func TestTheSpecStatesTheSliceAndWhatIsUndecided(t *testing.T) {
	text, err := Render(tree(), "EXP-1", ontologyDoc())
	if err != nil {
		t.Fatalf("render: %v", err)
	}
	for _, want := range []string{
		"# EXP-1 — the comment appears",
		"**OPP-1 — nobody reads the diff**",
		"It bets that reviewers see it",
		"A person walks this path: open a pull request and read the comment",
		"At most 0 blocked verdicts. The value is read from `reviews:blocked`.",
		"source lives in `{cmd/**,internal/**}` (go)",
		"tests live in `**/*_test.go` and run with `go test`",
		"an assertion reads as one of `t.Errorf`, `t.Fatal`",
		"the repository also holds `packs/**`",
		"## Still to decide",
		"the contract test's name",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("the spec is missing %q:\n%s", want, text)
		}
	}
}

// A slice with no happy path shows nothing working, so the spec is refused and
// says which sentence is missing.
func TestASliceWithNoJourneyIsRefused(t *testing.T) {
	broken := tree()
	broken.Experiments[0].Journey = ""
	_, err := Render(broken, "EXP-1", ontologyDoc())
	if err == nil {
		t.Fatal("a slice with no happy path produced a spec")
	}
	if !strings.Contains(err.Error(), "EXP-1") || !strings.Contains(err.Error(), "happy path") {
		t.Errorf("the refusal does not say what is missing: %v", err)
	}
}

// Deriving writes the spec where the tree says it lives and records the path on
// the node, so the screen and the tree agree about where it is.
func TestDerivingWritesTheSpecAndRecordsIt(t *testing.T) {
	root := t.TempDir()
	if err := os.MkdirAll(filepath.Join(root, ".facty"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := tree().Save(root); err != nil {
		t.Fatal(err)
	}
	document := `{"version":"1","repo":"r","source":{"path_pattern":"internal/**","language":"go"},
		"tests":{"path_pattern":"**/*_test.go","framework":"go test","assertion_tokens":["t.Errorf"]},
		"config":{"path_patterns":[]}}`
	if err := os.WriteFile(filepath.Join(root, ".facty", "ontology.json"), []byte(document), 0o644); err != nil {
		t.Fatal(err)
	}
	out, err := Derive(root, "EXP-1", filepath.Join(root, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("derive: %v", err)
	}
	if !strings.Contains(out, "strategy/specs/EXP-1.md") {
		t.Errorf("derive said %q", out)
	}
	raw, err := os.ReadFile(filepath.Join(root, "strategy", "specs", "EXP-1.md"))
	if err != nil {
		t.Fatalf("the spec was not written: %v", err)
	}
	if !strings.Contains(string(raw), "# EXP-1 — the comment appears") {
		t.Errorf("the spec on disk is not the spec:\n%s", raw)
	}
	reloaded, err := strategy.Load(root)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if reloaded.Experiments[0].Spec != "strategy/specs/EXP-1.md" {
		t.Errorf("the tree does not record where the spec lives: %q", reloaded.Experiments[0].Spec)
	}
}
