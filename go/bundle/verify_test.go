package bundle

import (
	"path/filepath"
	"testing"
)

// TestEverySignedBundleVerifies is the interop claim: signatures written by
// facty-rust verify in Go, over bytes Go re-derived itself.
func TestEverySignedBundleVerifies(t *testing.T) {
	root, err := filepath.Abs("../..")
	if err != nil {
		t.Fatal(err)
	}
	dirs, err := Bundles(root)
	if err != nil {
		t.Fatal(err)
	}
	if len(dirs) == 0 {
		t.Skip("no bundles in this checkout")
	}
	failures := 0
	for _, dir := range dirs {
		if err := Verify(dir); err != nil {
			failures++
			t.Errorf("%s", err)
			continue
		}
		t.Logf("verified %s", filepath.Base(dir))
	}
	t.Logf("%d of %d signed bundles verified with crypto/ed25519 and no third-party dependency", len(dirs)-failures, len(dirs))
}

// TestCanonicalIsStable pins the property the signature depends on: the same
// document canonicalises to the same bytes however the map was populated.
func TestCanonicalIsStable(t *testing.T) {
	first, err := Canonical(Manifest{"id": "a", "version": "1", "kind": "poc"})
	if err != nil {
		t.Fatal(err)
	}
	second, err := Canonical(Manifest{"kind": "poc", "version": "1", "id": "a"})
	if err != nil {
		t.Fatal(err)
	}
	if string(first) != string(second) {
		t.Fatalf("insertion order changed the bytes:\n%s\n%s", first, second)
	}
	const expected = `{"id":"a","kind":"poc","version":"1"}`
	if string(first) != expected {
		t.Fatalf("canonical form is %s, expected %s", first, expected)
	}
}
