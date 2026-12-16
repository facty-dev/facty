package admin

import "testing"

// TestThePanelBoots fails on anything that would stop the panel from booting.
// It is Halogen's own boot check: the resources' declarations against the
// models they bind to, before a request is ever made.
func TestThePanelBoots(t *testing.T) {
	panel := Panel()
	if err := panel.Check(); err != nil {
		t.Fatalf("the panel does not boot: %v", err)
	}
}

// The panel carries the OST the tree holds, one resource per node type.
func TestThePanelCarriesEveryOSTEntity(t *testing.T) {
	if Goals() == nil || Opportunities() == nil || Solutions() == nil ||
		Experiments() == nil || Evidence() == nil {
		t.Fatal("a resource builder returned nothing")
	}
}
