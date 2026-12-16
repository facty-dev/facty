// Package pack reads a signed pack and says whether it may be trusted.
//
// A pack is `manifest.json`, `bundle.json` and `bundle.sig`: the manifest
// lists the sha256 of every file it carries, and the signature covers the
// manifest's canonical bytes. Two byte forms, two checks, and a verify that
// conflates them fails on a file nobody touched.
//
// The two file names and the directory keep their older spelling inside the
// manifest, because a manifest's contents map names its files by path: renaming
// `bundle.json` would change the signed bytes and invalidate every signature
// already in the tree. The artifact is a pack; these three strings are data.
package pack

import (
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"

	"facty.dev/facty/internal/model"
)

// Sig is bundle.sig: who signed, and the signature over the canonical manifest.
type Sig struct {
	Fingerprint string `json:"fingerprint"`
	Signature   string `json:"signature"`
}

// Manifest is the signed document, read loosely so nothing is lost on the way
// in: it carries `contents`, `created`, `engine`, `publicKey` and `version`,
// and a reader that modelled only the fields it needed would not be able to
// re-derive the bytes the signature covers.
type Manifest map[string]any

// Verify checks one pack directory: the signature over the canonical
// manifest, the fingerprint it states, and every contents hash against the
// file as it is stored.
func Verify(dir string) error {
	rawManifest, err := os.ReadFile(filepath.Join(dir, "manifest.json"))
	if err != nil {
		return err
	}
	var manifest Manifest
	if err := json.Unmarshal(rawManifest, &manifest); err != nil {
		return fmt.Errorf("%s: manifest is not JSON: %w", dir, err)
	}
	var sig Sig
	rawSig, err := os.ReadFile(filepath.Join(dir, "bundle.sig"))
	if err != nil {
		return err
	}
	if err := json.Unmarshal(rawSig, &sig); err != nil {
		return fmt.Errorf("%s: bundle.sig is not JSON: %w", dir, err)
	}

	encodedKey, ok := manifest["publicKey"].(string)
	if !ok {
		return fmt.Errorf("%s: the manifest carries no publicKey", dir)
	}
	rawKey, err := base64.StdEncoding.DecodeString(encodedKey)
	if err != nil {
		return fmt.Errorf("%s: public key is not base64: %w", dir, err)
	}
	if len(rawKey) != ed25519.PublicKeySize {
		return fmt.Errorf("%s: public key is %d bytes, expected %d",
			dir, len(rawKey), ed25519.PublicKeySize)
	}

	canonical, err := model.Canonical(manifest)
	if err != nil {
		return fmt.Errorf("%s: cannot canonicalise the manifest: %w", dir, err)
	}
	signature, err := base64.StdEncoding.DecodeString(sig.Signature)
	if err != nil {
		return fmt.Errorf("%s: signature is not base64: %w", dir, err)
	}
	if !ed25519.Verify(ed25519.PublicKey(rawKey), canonical, signature) {
		return fmt.Errorf("%s: signature does not verify over %d canonical bytes", dir, len(canonical))
	}
	if stated, ok := manifest["fingerprint"].(string); ok && sig.Fingerprint != "" && stated != sig.Fingerprint {
		return fmt.Errorf("%s: fingerprint disagrees: manifest %q, signature %q", dir, stated, sig.Fingerprint)
	}

	return verifyContents(dir, manifest)
}

// verifyContents holds every file to the hash the manifest recorded for it.
// These are hashes of the stored bytes, whitespace included, which is a
// different form from the one the signature covers.
func verifyContents(dir string, manifest Manifest) error {
	contents, ok := manifest["contents"].(map[string]any)
	if !ok {
		return fmt.Errorf("%s: the manifest lists no contents", dir)
	}
	if len(contents) == 0 {
		return fmt.Errorf("%s: the manifest lists no contents", dir)
	}
	for name, want := range contents {
		wanted, ok := want.(string)
		if !ok {
			return fmt.Errorf("%s: contents[%q] is not a digest", dir, name)
		}
		raw, err := os.ReadFile(filepath.Join(dir, name))
		if err != nil {
			return fmt.Errorf("%s: contents lists %q, which cannot be read: %w", dir, name, err)
		}
		if got := model.StoredDigest(raw); got != wanted {
			return fmt.Errorf("%s: %s hashes to %s, and the manifest recorded %s", dir, name, got, wanted)
		}
	}
	return nil
}

// Packs lists the pack directories under a checkout, in a settled order so
// two runs report the same list.
func Packs(root string) ([]string, error) {
	matches, err := filepath.Glob(filepath.Join(root, "packs", "*", "manifest.json"))
	if err != nil {
		return nil, err
	}
	dirs := make([]string, 0, len(matches))
	for _, match := range matches {
		dirs = append(dirs, filepath.Dir(match))
	}
	return dirs, nil
}
