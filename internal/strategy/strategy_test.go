package strategy

import (
	"os"
	"path/filepath"
	"testing"
)

func copyTree(t *testing.T) string {
	t.Helper()
	root := t.TempDir()
	raw, err := os.ReadFile(filepath.Join("..", "..", TreePath))
	if err != nil {
		t.Fatalf("read the tree: %v", err)
	}
	if err := os.MkdirAll(filepath.Join(root, "strategy"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(root, TreePath), raw, 0o644); err != nil {
		t.Fatal(err)
	}
	return root
}

// A solution names a problem that has to exist.
func TestASolutionToAProblemThatDoesNotExistIsRefused(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := tree.AddSolution("OPP-999", "a bet", ""); err == nil {
		t.Fatal("a solution to a problem that does not exist was accepted")
	}
}

// The next id is the highest taken across the tree plus one, per kind.
func TestANewNodeTakesTheNextFreeId(t *testing.T) {
	root := copyTree(t)
	tree, err := Load(root)
	if err != nil {
		t.Fatal(err)
	}
	before := len(tree.Opportunities)
	id, err := tree.AddOpportunity("a new problem", "", "")
	if err != nil {
		t.Fatal(err)
	}
	// Children carry a suffix (OPP-1a), so the rule is the highest number in
	// the tree plus one, not the count of problems.
	if id != "OPP-8" {
		t.Fatalf("the new problem took %s, want OPP-8", id)
	}
	if err := tree.Save(root); err != nil {
		t.Fatal(err)
	}
	again, err := Load(root)
	if err != nil {
		t.Fatal(err)
	}
	if len(again.Opportunities) != before+1 {
		t.Fatalf("the tree has %d problems after saving, want %d", len(again.Opportunities), before+1)
	}
}

// Evidence attaches to a node that has to exist, and needs something a reader
// can follow.
func TestEvidenceNeedsANodeAndAReference(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := tree.AttachEvidence("OPP-999", "metric", "x", ""); err == nil {
		t.Fatal("evidence on a node that does not exist was accepted")
	}
	if _, err := tree.AttachEvidence("OPP-1", "metric", "", ""); err == nil {
		t.Fatal("evidence with no reference was accepted")
	}
	if _, err := tree.AttachEvidence("OPP-1", "metric", "reviews:blocked", "this is what it showed"); err != nil {
		t.Fatalf("evidence on a real node was refused: %v", err)
	}
}

// One goal per tree: stating a second refuses rather than replacing the outcome
// the work serves. The same statement again is a fill, so an outcome that
// arrived without a measure can be completed and nothing else about it moves.
func TestTheOutcomeIsStatedOnce(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := tree.SetGoal("another outcome", "", ""); err == nil {
		t.Fatal("a second outcome replaced the first")
	}
	before := tree.Goal.Statement
	tree.Goal.Measure = "" // the outcome as the interview can leave it: stated, with no measure
	if _, err := tree.SetGoal(before, "a blocked change is caught", ""); err != nil {
		t.Fatalf("the measure was refused as a fill: %v", err)
	}
	if tree.Goal.Measure != "a blocked change is caught" {
		t.Errorf("measure = %q", tree.Goal.Measure)
	}
	if tree.Goal.Statement != before {
		t.Errorf("the fill moved the outcome from %q to %q", before, tree.Goal.Statement)
	}
	if _, err := tree.SetGoal(before, "something else", ""); err == nil {
		t.Fatal("a stated measure was rewritten")
	}
}

// A slice needs a measure, because a slice with nothing that could fail it is
// not a test.
func TestASliceNeedsAMeasure(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := tree.AddExperiment("SOL-1", "a slice", "the path", "", "", 0); err == nil {
		t.Fatal("a slice with no measure was accepted")
	}
	id, err := tree.AddExperiment("SOL-1", "a slice", "the path", "blocked verdicts", "reviews:blocked", 0)
	if err != nil {
		t.Fatalf("a stated slice was refused: %v", err)
	}
	if id != "EXP-9" {
		t.Fatalf("the new slice took %s, want EXP-9", id)
	}
}

// Retiring a node records the status and keeps the node: a verdict that relied
// on it must still be able to explain itself.
func TestRetiringANodeKeepsIt(t *testing.T) {
	root := copyTree(t)
	tree, err := Load(root)
	if err != nil {
		t.Fatal(err)
	}
	before := len(tree.Opportunities)
	if err := tree.SetStatus("OPP-1", "retired"); err != nil {
		t.Fatalf("retire: %v", err)
	}
	if len(tree.Opportunities) != before {
		t.Fatal("retiring removed the node")
	}
	if tree.Opportunities[0].Status != "retired" {
		t.Fatalf("OPP-1 stands at %q", tree.Opportunities[0].Status)
	}
	if err := tree.SetStatus("OPP-999", "retired"); err == nil {
		t.Fatal("a node that does not exist was given a status")
	}
	if err := tree.SetStatus("OPP-1", " "); err == nil {
		t.Fatal("an empty status was accepted")
	}
}

// A statement can be restated, and an empty one is refused: it says nothing.
func TestAStatementCanBeRestated(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if err := tree.SetStatement("SOL-1", "the bet, said in different words"); err != nil {
		t.Fatalf("restate: %v", err)
	}
	if tree.Solutions[0].Statement != "the bet, said in different words" {
		t.Fatalf("the solution reads %q", tree.Solutions[0].Statement)
	}
	if err := tree.SetStatement("SOL-1", "  "); err == nil {
		t.Fatal("an empty statement was accepted")
	}
	if err := tree.SetStatement("SOL-999", "x"); err == nil {
		t.Fatal("a node that does not exist was restated")
	}
}

// A threshold is a closed grammar: a slice with a sentence in that field is a
// slice nobody can evaluate, so it is refused when it is stated.
func TestAThresholdIsAStatedLineOrNothing(t *testing.T) {
	atLeast, err := ParseThreshold("at least 1")
	if err != nil || atLeast.AtLeast == nil || *atLeast.AtLeast != 1 {
		t.Fatalf("at least 1 = %+v, err %v", atLeast, err)
	}
	atMost, err := ParseThreshold("at most 0")
	if err != nil || atMost.AtMost == nil || *atMost.AtMost != 0 {
		t.Fatalf("at most 0 = %+v, err %v", atMost, err)
	}
	for _, sentence := range []string{"", "roughly none", "at least plenty"} {
		if _, err := ParseThreshold(sentence); err == nil {
			t.Errorf("%q was accepted as a threshold", sentence)
		}
	}
}

// A slice stated with the whole signal it will be judged by needs the pieces
// that make it evaluable: a statement, a measure, a threshold and a source.
func TestASliceNeedsASignalItCanBeJudgedBy(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	limit := 0.0
	good := PassSignal{
		Measure:   "misses",
		Threshold: Threshold{AtMost: &limit},
		Source:    "json:r.json#/x",
	}
	noSource := good
	noSource.Source = ""
	if _, err := tree.AddSlice("SOL-1", "a slice", "a path", noSource); err == nil {
		t.Error("a slice with no source was accepted")
	}
	noThreshold := good
	noThreshold.Threshold = Threshold{}
	if _, err := tree.AddSlice("SOL-1", "a slice", "a path", noThreshold); err == nil {
		t.Error("a slice with no threshold was accepted")
	}
	if _, err := tree.AddSlice("SOL-1", "a slice", "a path", good); err != nil {
		t.Fatalf("a stated slice was refused: %v", err)
	}
}
