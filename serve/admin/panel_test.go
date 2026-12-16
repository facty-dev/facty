package admin

import (
	"testing"

	"facty.dev/facty/internal/strategy"
)

// TestThePanelBoots fails on anything that would stop the panel from booting.
// It is Halogen's own boot check: the resources' declarations against the
// models they bind to, before a request is ever made.
func TestThePanelBoots(t *testing.T) {
	panel := Panel()
	if err := panel.Check(); err != nil {
		t.Fatalf("the panel does not boot: %v", err)
	}
}

// An edit is the tree's: restating a node writes it there, through the same
// operation `facty strategy node-update` calls, and a refusal leaves the tree
// as it was.
func TestRestatingANodeWritesTheTree(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("FACTY_ROOT", dir)
	tree := &strategy.Tree{
		Goal:          strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Status: "active"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff", Status: "supported"}},
	}
	if err := tree.Save(dir); err != nil {
		t.Fatalf("save: %v", err)
	}
	if err := restate("OPP-1", "nobody reads the diff, or so they say", "validated"); err != nil {
		t.Fatalf("restate: %v", err)
	}
	reloaded, err := strategy.Load(dir)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if reloaded.Opportunities[0].Statement != "nobody reads the diff, or so they say" {
		t.Errorf("statement = %q", reloaded.Opportunities[0].Statement)
	}
	if reloaded.Opportunities[0].Status != "validated" {
		t.Errorf("status = %q", reloaded.Opportunities[0].Status)
	}
	if err := restate("OPP-9", "a problem the tree never had", ""); err == nil {
		t.Fatal("a node the tree does not know was restated")
	}
	after, err := strategy.Load(dir)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if len(after.Opportunities) != 1 || after.Opportunities[0].ID != "OPP-1" {
		t.Errorf("a refused restatement changed the tree: %+v", after.Opportunities)
	}
}

// A goal's measure is written by the operation that owns the outcome, not by a
// restatement: the same statement again is a fill, and a refusal is loud rather
// than a silent revert on the next projection.
func TestAMeasureIsFilledByTheOperationThatOwnsIt(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("FACTY_ROOT", dir)
	tree := &strategy.Tree{Goal: strategy.Goal{ID: "GOAL-1", Statement: "ship the gate", Status: "active"}}
	if err := tree.Save(dir); err != nil {
		t.Fatalf("save: %v", err)
	}
	if _, err := tree.SetGoal("ship the gate", "a blocked change is caught", ""); err != nil {
		t.Fatalf("fill: %v", err)
	}
	if err := tree.Save(dir); err != nil {
		t.Fatalf("save: %v", err)
	}
	reloaded, err := strategy.Load(dir)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if reloaded.Goal.Measure != "a blocked change is caught" {
		t.Errorf("measure = %q", reloaded.Goal.Measure)
	}
	if err := restate("GOAL-1", "ship the gate", ""); err != nil {
		t.Errorf("a restatement of the outcome was refused: %v", err)
	}
}

// The panel carries the OST the tree holds, one resource per node type.
func TestThePanelCarriesEveryOSTEntity(t *testing.T) {
	if Goals() == nil || Opportunities() == nil || Solutions() == nil ||
		Experiments() == nil || Evidence() == nil {
		t.Fatal("a resource builder returned nothing")
	}
}
