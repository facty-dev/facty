package interview

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
)

// Answers is the record: what a person stated that the artifact cannot hold.
//
// A document cannot say "never asked". An empty exemption list is what both
// "this repository lets nothing through" and "nobody looked" look like, so a
// question about it would be asked forever. The record turns the second into a
// decision a later reader can see. It holds answers only: once an answer
// belongs in the document, it is written there and cleared from here, and an
// answer that was refused stays in the record and is reported rather than
// silently dropped.
type Answers struct {
	DocType string            `json:"@type"`
	Kind    string            `json:"kind"`
	Said    map[string]string `json:"said"`
	None    []string          `json:"none"`
}

// RecordPath is where the record for one kind lives, relative to a checkout.
func RecordPath(kind Kind) string {
	return filepath.Join(".facty", "interviews", string(kind)+".json")
}

// NewAnswers is an empty record for one interview.
func NewAnswers(kind Kind) *Answers {
	return &Answers{DocType: "InterviewAnswers", Kind: string(kind), Said: map[string]string{}}
}

// LoadAnswers reads the record, or an empty one. A record that will not parse is
// an error rather than an empty start: it holds answers somebody gave.
func LoadAnswers(root string, kind Kind) (*Answers, error) {
	path := filepath.Join(root, RecordPath(kind))
	raw, err := os.ReadFile(path)
	if err != nil {
		if os.IsNotExist(err) {
			return NewAnswers(kind), nil
		}
		return nil, fmt.Errorf("%s is not readable: %w", path, err)
	}
	answers := NewAnswers(kind)
	if err := json.Unmarshal(raw, answers); err != nil {
		return nil, fmt.Errorf("%s is not an interview record: %w", path, err)
	}
	if answers.Said == nil {
		answers.Said = map[string]string{}
	}
	if answers.DocType == "" {
		answers.DocType = "InterviewAnswers"
	}
	if answers.Kind == "" {
		answers.Kind = string(kind)
	}
	return answers, nil
}

// Save writes the record, in a fixed key order and with a trailing newline, so
// two runs over the same answers are the same bytes.
func (a *Answers) Save(root string) error {
	path := filepath.Join(root, RecordPath(Kind(a.Kind)))
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return fmt.Errorf("%s is not writable: %w", filepath.Dir(path), err)
	}
	sort.Strings(a.None)
	document := struct {
		DocType string            `json:"@type"`
		Kind    string            `json:"kind"`
		Said    map[string]string `json:"said"`
		None    []string          `json:"none"`
	}{a.DocType, a.Kind, a.Said, a.None}
	raw, err := json.MarshalIndent(document, "", "  ")
	if err != nil {
		return err
	}
	if err := os.WriteFile(path, append(raw, '\n'), 0o644); err != nil {
		return fmt.Errorf("%s is not writable: %w", path, err)
	}
	return nil
}

// States says whether the record closes a slot: answered, or answered with
// "there is nothing to say".
func (a *Answers) States(slot string) bool {
	if _, ok := a.Said[slot]; ok {
		return true
	}
	for _, closed := range a.None {
		if closed == slot {
			return true
		}
	}
	return false
}

// Set records an answer for a slot.
func (a *Answers) Set(slot, value string) {
	a.drop(slot)
	if a.Said == nil {
		a.Said = map[string]string{}
	}
	a.Said[slot] = value
}

// SetNone closes a slot with "there is nothing to say".
func (a *Answers) SetNone(slot string) {
	a.drop(slot)
	a.None = append(a.None, slot)
}

// Clear removes answers that have landed in the artifact.
func (a *Answers) Clear(slots ...string) {
	for _, slot := range slots {
		a.drop(slot)
	}
}

func (a *Answers) drop(slot string) {
	delete(a.Said, slot)
	kept := a.None[:0]
	for _, closed := range a.None {
		if closed != slot {
			kept = append(kept, closed)
		}
	}
	a.None = kept
}
