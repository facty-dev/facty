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
// the work serves.
func TestTheOutcomeIsStatedOnce(t *testing.T) {
	tree, err := Load(copyTree(t))
	if err != nil {
		t.Fatal(err)
	}
	if _, err := tree.SetGoal("another outcome", "", ""); err == nil {
		t.Fatal("a second outcome replaced the first")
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
