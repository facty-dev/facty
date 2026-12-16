package pack

import (
	"encoding/json"
	"facty.dev/facty/internal/keys"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func repoRoot() string { return filepath.Join("..", "..") }

// Every pack in the repository verifies with the standard library alone: the
// signature over the canonical manifest, and every contents hash over the file
// as stored. The spike measured 9 of 9 with no dependency; this holds it.
func TestEveryPackInTheRepositoryVerifies(t *testing.T) {
	dirs, err := Packs(repoRoot())
	if err != nil {
		t.Fatalf("packs: %v", err)
	}
	if len(dirs) != 9 {
		t.Fatalf("found %d packs, expected 9", len(dirs))
	}
	for _, dir := range dirs {
		if err := Verify(dir); err != nil {
			t.Errorf("%s: %v", dir, err)
		}
	}
}

// A file that changed after it was signed is refused, and the refusal names the
// file rather than the pack as a whole.
func TestAChangedFileIsRefusedByName(t *testing.T) {
	dirs, err := Packs(repoRoot())
	if err != nil || len(dirs) == 0 {
		t.Fatalf("packs: %v", err)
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
		t.Fatal("a pack with a changed file verified")
	}
	if !strings.Contains(err.Error(), "bundle.json") {
		t.Fatalf("the refusal does not name the file: %v", err)
	}
}

// The manifest's own bytes are what the signature covers, so editing the
// manifest after signing is refused even though every listed hash still holds.
func TestAnEditedManifestIsRefused(t *testing.T) {
	dirs, err := Packs(repoRoot())
	if err != nil || len(dirs) == 0 {
		t.Fatalf("packs: %v", err)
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

// A pack signed here verifies with the key that signed it: the loop from a key
// to a signature to a check closes.
func TestAPackSignedHereVerifies(t *testing.T) {
	dirs, err := Packs(repoRoot())
	if err != nil || len(dirs) == 0 {
		t.Fatalf("packs: %v", err)
	}
	copied := t.TempDir()
	if err := copyTree(dirs[0], copied); err != nil {
		t.Fatalf("copy: %v", err)
	}
	keyDir := t.TempDir()
	fingerprint, err := keys.Create(keyDir)
	if err != nil {
		t.Fatalf("key: %v", err)
	}
	if err := Sign(copied, keyDir, fingerprint); err != nil {
		t.Fatalf("sign: %v", err)
	}
	if err := Verify(copied); err != nil {
		t.Fatalf("a pack signed here did not verify: %v", err)
	}
	// Change a file after signing: the contents hash no longer holds.
	victim := filepath.Join(copied, "bundle.json")
	raw, err := os.ReadFile(victim)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(victim, append(raw, ' '), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := Verify(copied); err == nil {
		t.Fatal("a change made after signing verified")
	}
}

// A key that is not in the store is an error that says so, not a signature over
// nothing.
func TestSigningNeedsAKey(t *testing.T) {
	dirs, _ := Packs(repoRoot())
	copied := t.TempDir()
	if err := copyTree(dirs[0], copied); err != nil {
		t.Fatal(err)
	}
	if err := Sign(copied, t.TempDir(), "deadbeefdeadbeef"); err == nil {
		t.Fatal("signing with a key that does not exist succeeded")
	}
}
