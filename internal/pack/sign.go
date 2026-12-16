package pack

import (
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"

	"facty.dev/facty/internal/keys"
	"facty.dev/facty/internal/model"
)

// Sign writes the signature over a pack's canonical manifest, with the private
// key a fingerprint names in the key store.
//
// The manifest names the public key that verifies it, so signing writes it
// there too: a signature nobody can find the key for is not a signature. The
// manifest is rewritten before the bytes are signed, because the bytes that get
// signed are the ones the file now holds.
func Sign(dir, keysDir, fingerprint string) error {
	raw, err := os.ReadFile(filepath.Join(dir, "manifest.json"))
	if err != nil {
		return err
	}
	var manifest Manifest
	if err := json.Unmarshal(raw, &manifest); err != nil {
		return fmt.Errorf("%s: manifest is not JSON: %w", dir, err)
	}
	private, err := keys.PrivateOf(keysDir, fingerprint)
	if err != nil {
		return err
	}
	public := private.Public().(ed25519.PublicKey)
	manifest["publicKey"] = base64.StdEncoding.EncodeToString(public)
	manifest["fingerprint"] = fingerprint

	stored, err := json.MarshalIndent(manifest, "", "  ")
	if err != nil {
		return err
	}
	if err := os.WriteFile(filepath.Join(dir, "manifest.json"), append(stored, '\n'), 0o644); err != nil {
		return err
	}
	canonical, err := model.Canonical(manifest)
	if err != nil {
		return fmt.Errorf("%s: cannot canonicalise the manifest: %w", dir, err)
	}
	signature := ed25519.Sign(private, canonical)
	encoded, err := json.MarshalIndent(Sig{
		Fingerprint: fingerprint,
		Signature:   base64.StdEncoding.EncodeToString(signature),
	}, "", "  ")
	if err != nil {
		return err
	}
	return os.WriteFile(filepath.Join(dir, "bundle.sig"), append(encoded, '\n'), 0o644)
}
