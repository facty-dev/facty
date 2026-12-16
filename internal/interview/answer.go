package interview

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/ontology"
)

// ontologyPath is the document this kind is about.
func ontologyPath(root string) string {
	return filepath.Join(root, ".facty", "ontology.json")
}

// Answer hands one answer to the interview that asked for it.
//
// The ontology's shape slots write the document, and the document is created if
// the checkout never adopted one: a checkout that has no document can still be
// asked. A tree's answers take the other route on purpose — each is an operation
// with its own validation, so this returns the operation's name rather than
// writing.
func Answer(kind Kind, root, slot, value string) (string, error) {
	value = strings.TrimSpace(value)
	if kind != Ontology {
		return "", fmt.Errorf("%s", writesSentence(kind, slot))
	}
	onto, err := loadOntology(root)
	if err != nil {
		return "", err
	}
	if err := answerShape(onto, slot, value); err != nil {
		return "", err
	}
	if err := saveOntology(root, onto); err != nil {
		return "", err
	}
	return "Recorded `" + slot + "` in `.facty/ontology.json`.", nil
}

// answerShape is the five slots the gate reads a changeset against. Each lands
// in the document, and `Problems()` says if it contradicts something already
// stated.
func answerShape(onto *ontology.Ontology, slot, value string) error {
	switch slot {
	case "source.paths":
		onto.Source.PathPattern = value
	case "source.language":
		onto.Source.Language = value
	case "tests.paths":
		onto.Tests.PathPattern = value
	case "tests.runner":
		onto.Tests.Framework = value
	case "tests.assertions":
		onto.Tests.AssertionTokens = splitList(value)
	default:
		return fmt.Errorf("`%s` is not a slot this interview writes. "+
			"The tree's answers go through `facty strategy`, and the ontology's through "+
			"`facty interview --kind ontology --answer`", slot)
	}
	return nil
}

// saveOntology writes the document this kind owns.
func saveOntology(root string, onto *ontology.Ontology) error {
	path := ontologyPath(root)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return fmt.Errorf("%s is not writable: %w", filepath.Dir(path), err)
	}
	raw, err := json.MarshalIndent(onto, "", "  ")
	if err != nil {
		return err
	}
	if err := os.WriteFile(path, append(raw, '\n'), 0o644); err != nil {
		return fmt.Errorf("%s is not writable: %w", path, err)
	}
	return nil
}

// writesSentence says where an answer to a tree slot goes. Naming the operation
// is the difference between a refusal and a dead end.
func writesSentence(kind Kind, slot string) string {
	question, ok := find(Questions(kind), slot)
	if !ok {
		return fmt.Sprintf("`%s` is not a slot this interview asks for.", slot)
	}
	if question.CLI == "" {
		return fmt.Sprintf("`%s` has no operation that writes it in this build.", slot)
	}
	return fmt.Sprintf("`%s` is written by `%s`, which validates it on the way in. "+
		"Run that, or read `facty interview --next` and follow the `answer_with` field it carries.",
		slot, question.CLI)
}

// splitList is a list typed as one answer: commas or spaces, with `{a,b}` kept
// whole. A brace set is one glob that matches either alternative, and splitting
// inside it would turn one claim into two patterns that each match less.
func splitList(said string) []string {
	var out []string
	var current strings.Builder
	depth := 0
	flush := func() {
		if text := strings.TrimSpace(current.String()); text != "" {
			out = append(out, text)
		}
		current.Reset()
	}
	for _, character := range said {
		switch {
		case character == '{':
			depth++
			current.WriteRune(character)
		case character == '}':
			if depth > 0 {
				depth--
			}
			current.WriteRune(character)
		case (character == ',' || character == ' ' || character == '\t') && depth == 0:
			flush()
		default:
			current.WriteRune(character)
		}
	}
	flush()
	return out
}
