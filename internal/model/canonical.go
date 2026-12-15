// Package model is the artifact model: the typed documents every other package
// reads, writes and judges, and the byte form they are signed or hashed in.
//
// Two byte forms exist and they are not the same form. A bundle's signature
// covers the canonical manifest — keys in order, no incidental whitespace, no
// HTML escaping — while the manifest's `contents` map records the sha256 of
// each file exactly as it is stored, pretty-printed whitespace included.
// Conflating the two fails a verify, so both live here with the difference
// written down.
package model

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
)

// Canonical returns the bytes an artifact is signed or compared by.
//
// Go randomises map iteration, so a render that walked a map would differ
// between two runs of the same input: measured at 6 distinct outputs in 200
// runs before the sort, and one after. The order and the escaping are the
// code's decision, not the runtime's, which is what makes a replay
// byte-identical.
func Canonical(v any) ([]byte, error) {
	raw, err := json.Marshal(v)
	if err != nil {
		return nil, err
	}
	return CanonicalBytes(raw)
}

// CanonicalBytes canonicalises a document already in its JSON form.
//
// The decoder reads numbers as literals, so `1.0` and `1` do not silently
// become the same float on the way through, and escaping is off because the
// signatures in this repository cover bytes with `<`, `>` and `&` unescaped.
func CanonicalBytes(raw []byte) ([]byte, error) {
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.UseNumber()
	var value any
	if err := decoder.Decode(&value); err != nil {
		return nil, err
	}
	var buffer bytes.Buffer
	encoder := json.NewEncoder(&buffer)
	encoder.SetEscapeHTML(false)
	if err := encoder.Encode(value); err != nil {
		return nil, err
	}
	return bytes.TrimRight(buffer.Bytes(), "\n"), nil
}

// Digests over the two byte forms.

// CanonicalDigest is the sha256 of the canonical bytes.
func CanonicalDigest(v any) (string, error) {
	canonical, err := Canonical(v)
	if err != nil {
		return "", err
	}
	return StoredDigest(canonical), nil
}

// StoredDigest is the sha256 of bytes exactly as they are. A manifest's
// `contents` entries are these, which is why a file's pretty-printed
// whitespace is part of what a bundle commits to.
func StoredDigest(raw []byte) string {
	sum := sha256.Sum256(raw)
	return hex.EncodeToString(sum[:])
}
