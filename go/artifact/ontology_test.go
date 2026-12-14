package artifact

import (
	"encoding/json"
	"testing"
)

// TestNaiveCollapsesAbsentAndEmpty is the hazard, measured on the shape people
// write first: an unstated runner and an empty runner are the same value.
func TestNaiveCollapsesAbsentAndEmpty(t *testing.T) {
	var absent, empty NaiveOntology
	if err := json.Unmarshal([]byte(`{}`), &absent); err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal([]byte(`{"runner":""}`), &empty); err != nil {
		t.Fatal(err)
	}
	// The struct holds a slice, so it cannot be compared whole; comparing the
	// fields says the same thing and says where the collapse happens.
	if absent.Runner != empty.Runner {
		t.Fatalf("expected the two runners to be indistinguishable, got %q and %q", absent.Runner, empty.Runner)
	}
	if absent.Paths != nil || empty.Paths != nil {
		t.Fatalf("expected both paths to be unset, got %v and %v", absent.Paths, empty.Paths)
	}
	t.Logf("naive shape: runner %q for both documents, so 'not stated' cannot be reported", absent.Runner)
}

// TestPointerKeepsTheDistinction is the same pair of documents on the shape that
// survives, and shows where the difference is visible to a caller.
func TestPointerKeepsTheDistinction(t *testing.T) {
	var absent, empty Ontology
	if err := json.Unmarshal([]byte(`{}`), &absent); err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal([]byte(`{"runner":""}`), &empty); err != nil {
		t.Fatal(err)
	}
	if absent.Runner != nil {
		t.Fatalf("unstated runner decoded as %q", *absent.Runner)
	}
	if empty.Runner == nil || *empty.Runner != "" {
		t.Fatalf("stated-but-empty runner decoded as %+v", empty.Runner)
	}
	if absent.KnowsTheShape() || empty.KnowsTheShape() {
		t.Fatal("neither document should know the shape")
	}
}

// TestNestedSourceStaysDistinct checks the same property one level down, where
// the pointer has to be on the struct rather than a leaf.
func TestNestedSourceStaysDistinct(t *testing.T) {
	var absent, stated Ontology
	if err := json.Unmarshal([]byte(`{"runner":"cargo test"}`), &absent); err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal([]byte(`{"runner":"cargo test","source":{}}`), &stated); err != nil {
		t.Fatal(err)
	}
	if absent.Source != nil {
		t.Fatal("an absent source decoded as present")
	}
	if stated.Source == nil {
		t.Fatal("a stated source decoded as absent")
	}
	if len(stated.Source.Paths) != 0 {
		t.Fatalf("expected no paths, got %v", stated.Source.Paths)
	}
}
