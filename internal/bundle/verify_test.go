package bundle

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func repoRoot() string { return filepath.Join("..", "..") }

// Every bundle in the repository verifies with the standard library alone: the
// signature over the canonical manifest, and every contents hash over the file
// as stored. The spike measured 9 of 9 with no dependency; this holds it.
func TestEveryBundleInTheRepositoryVerifies(t *testing.T) {
	dirs, err := Bundles(repoRoot())
	if err != nil {
		t.Fatalf("bundles: %v", err)
	}
	if len(dirs) != 9 {
		t.Fatalf("found %d bundles, expected 9", len(dirs))
	}
	for _, dir := range dirs {
		if err := Verify(dir); err != nil {
			t.Errorf("%s: %v", dir, err)
		}
	}
}

// A file that changed after it was signed is refused, and the refusal names the
// file rather than the bundle as a whole.
func TestAChangedFileIsRefusedByName(t *testing.T) {
	dirs, err := Bundles(repoRoot())
	if err != nil || len(dirs) == 0 {
		t.Fatalf("bundles: %v", err)
	}
	source := dirs[0]
	copied := t.TempDir()
	if err := copyTree(source, copied); err != nil {
		t.Fatalf("copy: %v", err)
	}
	victim := filepath.Join(copied, "bundle.json")
	raw, err := os.ReadFile(victim)
	if err != nil {
		t.Fatalf("read: %v", err)
	}
	if err := os.WriteFile(victim, append(raw, ' '), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	err = Verify(copied)
	if err == nil {
		t.Fatal("a bundle with a changed file verified")
	}
	if !strings.Contains(err.Error(), "bundle.json") {
		t.Fatalf("the refusal does not name the file: %v", err)
	}
}

// The manifest's own bytes are what the signature covers, so editing the
// manifest after signing is refused even though every listed hash still holds.
func TestAnEditedManifestIsRefused(t *testing.T) {
	dirs, err := Bundles(repoRoot())
	if err != nil || len(dirs) == 0 {
		t.Fatalf("bundles: %v", err)
	}
	copied := t.TempDir()
	if err := copyTree(dirs[0], copied); err != nil {
		t.Fatalf("copy: %v", err)
	}
	manifestPath := filepath.Join(copied, "manifest.json")
	raw, err := os.ReadFile(manifestPath)
	if err != nil {
		t.Fatalf("read: %v", err)
	}
	var manifest map[string]any
	if err := json.Unmarshal(raw, &manifest); err != nil {
		t.Fatalf("manifest: %v", err)
	}
	manifest["created"] = "2026-12-15T00:00:00+00:00"
	edited, err := json.MarshalIndent(manifest, "", "  ")
	if err != nil {
		t.Fatalf("marshal: %v", err)
	}
	if err := os.WriteFile(manifestPath, edited, 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	if err := Verify(copied); err == nil {
		t.Fatal("a manifest edited after signing verified")
	} else if !strings.Contains(err.Error(), "signature") {
		t.Fatalf("the refusal is not about the signature: %v", err)
	}
}

func copyTree(from, to string) error {
	return filepath.Walk(from, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		rel, err := filepath.Rel(from, path)
		if err != nil {
			return err
		}
		target := filepath.Join(to, rel)
		if info.IsDir() {
			return os.MkdirAll(target, 0o755)
		}
		raw, err := os.ReadFile(path)
		if err != nil {
			return err
		}
		if err := os.MkdirAll(filepath.Dir(target), 0o755); err != nil {
			return err
		}
		return os.WriteFile(target, raw, info.Mode())
	})
}
