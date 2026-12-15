package model

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

func TestCanonicalSortsKeysAndKeepsNumberLiterals(t *testing.T) {
	got, err := CanonicalBytes([]byte(`{"b": 1.0, "a": {"d": true, "c": "<x>"}}`))
	if err != nil {
		t.Fatalf("canonical: %v", err)
	}
	want := `{"a":{"c":"<x>","d":true},"b":1.0}`
	if string(got) != want {
		t.Fatalf("canonical bytes are %s, want %s", got, want)
	}
}

// Go randomises map iteration, so the same input can render differently on two
// runs of one binary. The spike measured 6 distinct outputs in 200 runs before
// the sort. A verdict is byte-identical or it is not replayable.
func TestACanonicalRenderIsByteIdenticalOverManyRuns(t *testing.T) {
	value := map[string]any{}
	for i := 0; i < 12; i++ {
		value[fmt.Sprintf("key-%02d", i)] = map[string]any{
			"n": json.Number(fmt.Sprintf("%d.5", i)),
			"s": fmt.Sprintf("v%d", i),
		}
	}
	first, err := Canonical(value)
	if err != nil {
		t.Fatalf("canonical: %v", err)
	}
	for i := 0; i < 200; i++ {
		again, err := Canonical(value)
		if err != nil {
			t.Fatalf("canonical: %v", err)
		}
		if !bytes.Equal(first, again) {
			t.Fatalf("run %d rendered different bytes", i)
		}
	}
}

func TestAbsentIsNotZero(t *testing.T) {
	var bare, zero Fact
	base := `{"@type":"Fact","id":"f","subject":"s","predicate":"p"`
	if err := json.Unmarshal([]byte(base+`}`), &bare); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if err := json.Unmarshal([]byte(base+`,"confidence":0}`), &zero); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if bare.Confidence != nil {
		t.Fatal("a fact that stated no confidence decoded as if it had one")
	}
	if zero.Confidence == nil || *zero.Confidence != 0 {
		t.Fatalf("a stated confidence of 0 was lost: %v", zero.Confidence)
	}
	if reflect.DeepEqual(bare, zero) {
		t.Fatal(`{} and {"confidence":0} decoded to the same value`)
	}
}

func TestAStatedEmptyListIsNotAnAbsentOne(t *testing.T) {
	var bare, empty Hypothesis
	if err := json.Unmarshal([]byte(`{"@type":"Hypothesis","id":"H1"}`), &bare); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if err := json.Unmarshal([]byte(`{"@type":"Hypothesis","id":"H1","evidenceFor":[]}`), &empty); err != nil {
		t.Fatalf("decode: %v", err)
	}
	if bare.EvidenceFor != nil {
		t.Fatal("an unstated list decoded as a stated one")
	}
	if empty.EvidenceFor == nil || len(*empty.EvidenceFor) != 0 {
		t.Fatalf("a stated empty list was lost: %v", empty.EvidenceFor)
	}
}

func TestAFactWithTwoValuesIsRefused(t *testing.T) {
	yes, seven := true, 7.0
	fact := Fact{
		JSONType:  "Fact",
		ID:        "f",
		Subject:   "s",
		Predicate: "p",
		ValueBool: &yes,
		ValueNum:  &seven,
	}
	if err := fact.Validate(); err == nil {
		t.Fatal("a fact stating both a boolean and a number was accepted")
	}
}

// The bundles are the byte contract. Every artifact under them decodes into its
// typed value and re-encodes to the same document, with nothing invented and
// nothing dropped: a field missing from the model is a field the port would
// lose on the way in.
func TestEveryBundleArtifactSurvivesARoundTrip(t *testing.T) {
	checked := 0
	files := jsonFiles(t, filepath.Join("..", "..", "bundles"))
	if len(files) < 9 {
		t.Fatalf("found %d bundle files", len(files))
	}
	for _, file := range files {
		raw, err := os.ReadFile(file)
		if err != nil {
			t.Fatalf("%s: %v", file, err)
		}
		var walk func(path string, node any)
		walk = func(path string, node any) {
			switch typed := node.(type) {
			case map[string]any:
				if kind, ok := typed["@type"].(string); ok {
					if artifact, known := artifactOf(kind); known {
						document, err := json.Marshal(typed)
						if err != nil {
							t.Fatalf("%s: marshal %s: %v", path, kind, err)
						}
						if err := json.Unmarshal(document, artifact); err != nil {
							t.Fatalf("%s: decode %s into its type: %v", path, kind, err)
						}
						encoded, err := json.Marshal(artifact)
						if err != nil {
							t.Fatalf("%s: marshal %s: %v", path, kind, err)
						}
						var round any
						if err := decode(encoded, &round); err != nil {
							t.Fatalf("%s: decode %s: %v", path, kind, err)
						}
						if !equalJSON(typed, round) {
							t.Errorf("%s: %s did not survive a round trip\n  in:  %v\n  out: %v",
								path, kind, typed, round)
						}
						checked++
					}
				}
				for key, child := range typed {
					walk(path+"/"+key, child)
				}
			case []any:
				for i, child := range typed {
					walk(fmt.Sprintf("%s[%d]", path, i), child)
				}
			}
		}
		var document any
		if err := decode(raw, &document); err != nil {
			continue // evidence is text, not JSON
		}
		walk(file, document)
	}
	if checked < 200 {
		t.Fatalf("checked %d artifacts, which is too few to trust", checked)
	}
}

// artifactOf is the one place a @type is turned into the Go value it names.
// A kind this build does not model is reported as unknown rather than as a
// round trip that passes by being empty.
func artifactOf(kind string) (any, bool) {
	switch kind {
	case "Fact":
		return &Fact{}, true
	case "FactTemplate":
		return &FactTemplate{}, true
	case "Condition":
		return &Condition{}, true
	case "Action":
		return &Action{}, true
	case "Rule":
		return &Rule{}, true
	case "Hypothesis":
		return &Hypothesis{}, true
	case "Constraint":
		return &Constraint{}, true
	case "Question":
		return &Question{}, true
	}
	return nil, false
}

func jsonFiles(t *testing.T, root string) []string {
	t.Helper()
	var files []string
	err := filepath.Walk(root, func(path string, info os.FileInfo, err error) error {
		if err != nil {
			return err
		}
		if info.IsDir() || filepath.Ext(path) != ".json" {
			return nil
		}
		if info.Name() == "manifest.json" {
			return nil
		}
		files = append(files, path)
		return nil
	})
	if err != nil {
		t.Fatalf("walk %s: %v", root, err)
	}
	return files
}

func decode(raw []byte, out any) error {
	decoder := json.NewDecoder(bytes.NewReader(raw))
	decoder.UseNumber()
	return decoder.Decode(out)
}

// equalJSON compares two decoded documents, with numbers compared as numbers so
// that a literal written 1.0 and one written 1 are the same value.
func equalJSON(a, b any) bool {
	if an, aok := numberOf(a); aok {
		bn, bok := numberOf(b)
		return bok && an == bn
	}
	if _, bok := numberOf(b); bok {
		return false
	}
	switch av := a.(type) {
	case map[string]any:
		bv, ok := b.(map[string]any)
		if !ok || len(av) != len(bv) {
			return false
		}
		for key, left := range av {
			right, ok := bv[key]
			if !ok || !equalJSON(left, right) {
				return false
			}
		}
		return true
	case []any:
		bv, ok := b.([]any)
		if !ok || len(av) != len(bv) {
			return false
		}
		for i := range av {
			if !equalJSON(av[i], bv[i]) {
				return false
			}
		}
		return true
	default:
		return reflect.DeepEqual(a, b)
	}
}

func numberOf(v any) (float64, bool) {
	switch n := v.(type) {
	case json.Number:
		f, err := n.Float64()
		return f, err == nil
	case float64:
		return n, true
	case nil:
		return 0, false
	default:
		return 0, false
	}
}
