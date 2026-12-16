// Package keys is the local key store: the Ed25519 keys this machine signs
// packs with.
//
// The format that matters is the one a bundle carries: `manifest.publicKey` is
// the raw Ed25519 public key in base64, and `crypto/ed25519` in the standard
// library checks the signature over the canonical manifest. A key file is the
// standard library's own PKCS#8 PEM — nothing here invents a format.
//
// Keys live outside the tree: ~/.facty/keys, or FACTY_KEYS_DIR. A key that is
// committed is not a key.
package keys

import (
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"crypto/x509"
	"encoding/base64"
	"encoding/hex"
	"encoding/pem"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// Dir is where keys live: FACTY_KEYS_DIR, or ~/.facty/keys.
func Dir() string {
	if dir := os.Getenv("FACTY_KEYS_DIR"); dir != "" {
		return dir
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return ".facty/keys"
	}
	return filepath.Join(home, ".facty", "keys")
}

// Fingerprint is the name a key is cited by: the first sixteen hex characters
// of the sha256 of the raw public key. Short enough to print, long enough that
// two keys in one repository do not collide.
func Fingerprint(public ed25519.PublicKey) string {
	sum := sha256.Sum256(public)
	return hex.EncodeToString(sum[:])[:16]
}

// Create writes a new keypair and returns its fingerprint. The private key is a
// PKCS#8 PEM with owner-only permissions; the public key is the same base64
// string a manifest carries.
func Create(dir string) (string, error) {
	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		return "", err
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		return "", err
	}
	encoded, err := x509.MarshalPKCS8PrivateKey(private)
	if err != nil {
		return "", err
	}
	fingerprint := Fingerprint(public)
	privatePEM := pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: encoded})
	if err := os.WriteFile(filepath.Join(dir, fingerprint+".pem"), privatePEM, 0o600); err != nil {
		return "", err
	}
	publicText := base64.StdEncoding.EncodeToString(public)
	if err := os.WriteFile(filepath.Join(dir, fingerprint+".pub"), []byte(publicText+"\n"), 0o644); err != nil {
		return "", err
	}
	return fingerprint, nil
}

// List is the keys in the store, in fingerprint order, with the public key each
// one shows.
func List(dir string) ([]string, error) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		if os.IsNotExist(err) {
			return nil, nil // no store is an empty store, not a failure
		}
		return nil, err
	}
	var fingerprints []string
	for _, entry := range entries {
		if name, ok := strings.CutSuffix(entry.Name(), ".pub"); ok {
			fingerprints = append(fingerprints, name)
		}
	}
	sort.Strings(fingerprints)
	return fingerprints, nil
}

// PublicOf is the public key a fingerprint names, or an error naming the store.
func PublicOf(dir, fingerprint string) (ed25519.PublicKey, error) {
	raw, err := os.ReadFile(filepath.Join(dir, fingerprint+".pub"))
	if err != nil {
		return nil, fmt.Errorf("no key %s in %s: %w", fingerprint, dir, err)
	}
	decoded, err := base64.StdEncoding.DecodeString(strings.TrimSpace(string(raw)))
	if err != nil {
		return nil, fmt.Errorf("%s: the public key is not base64: %w", fingerprint, err)
	}
	if len(decoded) != ed25519.PublicKeySize {
		return nil, fmt.Errorf("%s: the public key is %d bytes, expected %d", fingerprint, len(decoded), ed25519.PublicKeySize)
	}
	return ed25519.PublicKey(decoded), nil
}

// PrivateOf is the signing key a fingerprint names.
func PrivateOf(dir, fingerprint string) (ed25519.PrivateKey, error) {
	raw, err := os.ReadFile(filepath.Join(dir, fingerprint+".pem"))
	if err != nil {
		return nil, fmt.Errorf("no private key %s in %s: %w", fingerprint, dir, err)
	}
	block, _ := pem.Decode(raw)
	if block == nil {
		return nil, fmt.Errorf("%s: the private key is not PEM", fingerprint)
	}
	parsed, err := x509.ParsePKCS8PrivateKey(block.Bytes)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", fingerprint, err)
	}
	private, ok := parsed.(ed25519.PrivateKey)
	if !ok {
		return nil, fmt.Errorf("%s: the file holds a %T, not an Ed25519 key", fingerprint, parsed)
	}
	return private, nil
}
