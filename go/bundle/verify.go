// Package bundle probes cross-language interop on the real artifacts: it
// re-derives the bytes facty-rust signs and verifies the Ed25519 signature with
// Go's standard library alone.
package bundle

import (
	"bytes"
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
)

// Manifest is the signed document, read loosely so nothing is lost on the way in.
type Manifest map[string]any

// Sig is bundle.sig: who signed, and the signature over the canonical manifest.
type Sig struct {
	Fingerprint string `json:"fingerprint"`
	Signature   string `json:"signature"`
}

// Canonical reproduces the bytes the Rust signer covers: the manifest with keys
// sorted and no incidental whitespace. Go sorts map keys in Marshal, so the only
// adjustments are the number literals and HTML escaping.
func Canonical(manifest Manifest) ([]byte, error) {
	var buffer bytes.Buffer
	encoder := json.NewEncoder(&buffer)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(manifest); err != nil {
		return nil, err
	}
	return bytes.TrimRight(buffer.Bytes(), "\n"), nil
}

// Verify checks one bundle directory. It fails loudly rather than returning a
// verdict document: a spike only needs to know whether the bytes agree.
func Verify(dir string) error {
	var manifest Manifest
	if err := readJSON(filepath.Join(dir, "manifest.json"), &manifest); err != nil {
		return err
	}
	var sig Sig
	if err := readJSON(filepath.Join(dir, "bundle.sig"), &sig); err != nil {
		return err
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
		return fmt.Errorf("%s: public key is %d bytes, expected %d", dir, len(rawKey), ed25519.PublicKeySize)
	}

	canonical, err := Canonical(manifest)
	if err != nil {
		return fmt.Errorf("%s: cannot canonicalise: %w", dir, err)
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
	return nil
}

// Bundles lists the bundle directories under a checkout.
func Bundles(root string) ([]string, error) {
	matches, err := filepath.Glob(filepath.Join(root, "bundles", "*", "manifest.json"))
	if err != nil {
		return nil, err
	}
	dirs := make([]string, 0, len(matches))
	for _, match := range matches {
		dirs = append(dirs, filepath.Dir(match))
	}
	return dirs, nil
}

func readJSON(path string, out any) error {
	file, err := os.Open(path)
	if err != nil {
		return err
	}
	defer file.Close()
	decoder := json.NewDecoder(file)
	decoder.UseNumber()
	return decoder.Decode(out)
}
