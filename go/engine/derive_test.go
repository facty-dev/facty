package engine

import "testing"

func sampleFacts() []Fact {
	return []Fact{
		{ID: "f-1", Value: "alpha"},
		{ID: "f-2", Value: "bravo"},
		{ID: "f-3", Value: "charlie"},
		{ID: "f-4", Value: "delta"},
		{ID: "f-5", Value: "echo"},
		{ID: "f-6", Value: "foxtrot"},
	}
}

// TestUnsortedRenderIsNotStable measures the hazard rather than asserting it:
// the same derivation set, rendered from a map, disagrees with itself.
func TestUnsortedRenderIsNotStable(t *testing.T) {
	const runs = 200
	seen := make(map[string]struct{}, runs)
	for i := 0; i < runs; i++ {
		seen[RenderUnsorted(Derive(sampleFacts()))] = struct{}{}
	}
	t.Logf("unsorted render produced %d distinct outputs across %d runs", len(seen), runs)
	if len(seen) == 1 {
		t.Skip("map order did not vary here; the runtime is free to make it vary")
	}
}

// TestSortedRenderIsByteIdentical is the invariant the product claims: same
// artifacts in, same bytes out, every time.
func TestSortedRenderIsByteIdentical(t *testing.T) {
	first := RenderSorted(Derive(sampleFacts()))
	for i := 0; i < 200; i++ {
		if got := RenderSorted(Derive(sampleFacts())); got != first {
			t.Fatalf("run %d differed:\n%s\nversus\n%s", i, first, got)
		}
	}
}
