package engine

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"

	"facty.dev/facty/internal/model"
)

func bundlesRoot() string { return filepath.Join("..", "..", "bundles") }

// packAt reads a bundle's documents and builds the pack, the way the CLI loads
// a signed bundle before replaying it.
func packAt(dir string) (Pack, error) {
	raw, err := os.ReadFile(filepath.Join(dir, "bundle.json"))
	if err != nil {
		return Pack{}, err
	}
	var docs []json.RawMessage
	if err := json.Unmarshal(raw, &docs); err != nil {
		return Pack{}, err
	}
	return PackFromDocs(docs)
}

func factsAt(t *testing.T, path string) []model.Fact {
	t.Helper()
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read %s: %v", path, err)
	}
	var facts []model.Fact
	if err := json.Unmarshal(raw, &facts); err != nil {
		t.Fatalf("%s: %v", path, err)
	}
	return facts
}
