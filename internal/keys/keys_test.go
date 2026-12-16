package keys

import (
	"crypto/ed25519"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// A key made here signs what the manifest's public key verifies: that is the
// only property the store exists for.
func TestAKeyCreatedHereSignsWhatItsPublicKeyVerifies(t *testing.T) {
	dir := t.TempDir()
	fingerprint, err := Create(dir)
	if err != nil {
		t.Fatalf("create: %v", err)
	}
	if len(fingerprint) != 16 {
		t.Fatalf("the fingerprint is %d characters, want 16", len(fingerprint))
	}
	public, err := PublicOf(dir, fingerprint)
	if err != nil {
		t.Fatalf("public: %v", err)
	}
	private, err := PrivateOf(dir, fingerprint)
	if err != nil {
		t.Fatalf("private: %v", err)
	}
	message := []byte("the canonical manifest")
	signature := ed25519.Sign(private, message)
	if !ed25519.Verify(public, message, signature) {
		t.Fatal("the signature does not verify with the public key beside it")
	}
	if Fingerprint(public) != fingerprint {
		t.Fatalf("the fingerprint of the key is not its name")
	}
}

// The private key is not readable by anyone else, and the store is not in the
// tree: a key that is committed is not a key.
func TestThePrivateKeyIsOwnerOnly(t *testing.T) {
	dir := t.TempDir()
	fingerprint, err := Create(dir)
	if err != nil {
		t.Fatal(err)
	}
	info, err := os.Stat(filepath.Join(dir, fingerprint+".pem"))
	if err != nil {
		t.Fatal(err)
	}
	if info.Mode().Perm() != 0o600 {
		t.Fatalf("the private key is %v, want 0600", info.Mode().Perm())
	}
	if dir := Dir(); !strings.Contains(dir, "keys") {
		t.Fatalf("the key directory is %q", dir)
	}
}

// An empty or missing store is an empty list, not a failure; a key that is not
// there is an error that says which.
func TestAnEmptyStoreAndAMissingKey(t *testing.T) {
	list, err := List(t.TempDir())
	if err != nil || len(list) != 0 {
		t.Fatalf("an empty store returned %v, %v", list, err)
	}
	missing := filepath.Join(t.TempDir(), "nowhere")
	if list, err := List(missing); err != nil || len(list) != 0 {
		t.Fatalf("a missing store returned %v, %v", list, err)
	}
	if _, err := PublicOf(t.TempDir(), "deadbeefdeadbeef"); err == nil {
		t.Fatal("a fingerprint that is not in the store returned a key")
	}
}
