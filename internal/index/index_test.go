package index

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"

	"facty.dev/facty/internal/ontology"
)

func repo() (string, *ontology.Ontology) {
	root := filepath.Join("..", "..")
	onto, err := ontology.Load(filepath.Join(root, ".facty/ontology.json"))
	if err != nil {
		panic(err)
	}
	return root, onto
}

// The index parses this repository and says what it read.
func TestTheIndexReadsThisRepository(t *testing.T) {
	root, onto := repo()
	built, err := Build(root, onto)
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	if built.Census.Files == 0 {
		t.Fatal("the index found no Go file")
	}
	if built.Census.Parsed != built.Census.Files {
		t.Fatalf("parsed %d of %d files: %v", built.Census.Parsed, built.Census.Files, built.Census.Unread)
	}
	predicates := map[string]int{}
	for _, fact := range built.Facts {
		predicates[fact.Predicate]++
	}
	for _, want := range []string{"package", "test", "span", "asserts", "imports", "files", "parsed"} {
		if predicates[want] == 0 {
			t.Errorf("no %q fact: %v", want, predicates)
		}
	}
	if predicates["asserts"] == 0 {
		t.Error("no test function was seen to assert anything")
	}
}

// Two runs over one tree produce the same bytes: no clock, no map order, no
// machine in a value.
func TestTwoRunsAreByteIdentical(t *testing.T) {
	root, onto := repo()
	first, err := Build(root, onto)
	if err != nil {
		t.Fatal(err)
	}
	second, err := Build(root, onto)
	if err != nil {
		t.Fatal(err)
	}
	a, _ := json.Marshal(first)
	b, _ := json.Marshal(second)
	if string(a) != string(b) {
		t.Fatal("two runs over one tree produced different bytes")
	}
}

func writeFile(path, content string) error {
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	return os.WriteFile(path, []byte(content), 0o644)
}

// A file the parser cannot read is a gap, and an absence claim over it stays
// unproven rather than becoming a clean result.
func TestAFileThatCannotParseIsAGap(t *testing.T) {
	dir := t.TempDir()
	if err := writeFile(filepath.Join(dir, "broken.go"), "package broken\nfunc oops( {\n"); err != nil {
		t.Fatal(err)
	}
	onto := &ontology.Ontology{
		Source: ontology.SourceTree{PathPattern: "{cmd/**,internal/**}", Language: "go"},
		Tests:  ontology.TestTree{PathPattern: "**/*_test.go", Framework: "go test"},
	}
	if err := writeFile(filepath.Join(dir, "internal", "broken.go"), "package broken\nfunc oops( {\n"); err != nil {
		t.Fatal(err)
	}
	built, err := Build(dir, onto)
	if err != nil {
		t.Fatal(err)
	}
	if len(built.Census.Unread) != 1 {
		t.Fatalf("the unreadable file is not a gap: %v", built.Census)
	}
	if built.Census.Parsed != 0 {
		t.Fatalf("parsed %d files, want 0", built.Census.Parsed)
	}
}
