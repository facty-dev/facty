package ontology

import (
	"encoding/json"
	"os"
	"path/filepath"
	"testing"
)

// Two readings of one tree are the same document: nothing here reads a clock,
// a map's order or the machine it runs on.
func TestInductionIsDeterministic(t *testing.T) {
	root := filepath.Join("..", "..")
	first, err := Induce(root)
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	second, err := Induce(root)
	if err != nil {
		t.Fatalf("induce again: %v", err)
	}
	a, _ := json.Marshal(first)
	b, _ := json.Marshal(second)
	if string(a) != string(b) {
		t.Fatalf("induction varied between runs:\n%s\n%s", a, b)
	}
}

// The reading places this repository's own files: a package is source, the
// file beside it that tests it is a test, and the language is Go.
func TestThisRepositorysFilesArePlaced(t *testing.T) {
	onto, err := Induce(filepath.Join("..", ".."))
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	if onto.Source.Language != "go" {
		t.Errorf("language = %q, want go", onto.Source.Language)
	}
	if !onto.Source.Touches([]string{"internal/ontology/induce.go"}) {
		t.Errorf("source %q claims no source file", onto.Source.PathPattern)
	}
	if !onto.Tests.Touches([]string{"internal/ontology/induce_test.go"}) {
		t.Errorf("tests %q claims no test file", onto.Tests.PathPattern)
	}
	if onto.Tests.Framework != "go test" {
		t.Errorf("framework = %q, want go test", onto.Tests.Framework)
	}
	if !hasToken(onto.Tests.AssertionTokens, "t.Errorf") {
		t.Errorf("no Go assertion token: %v", onto.Tests.AssertionTokens)
	}
	if issues := onto.Problems(); len(issues) > 0 {
		t.Errorf("a fresh reading of this repository has problems: %v", issues)
	}
}

// A manifest outranks a file count: an engine with a larger frontend beside it
// is the engine's repository, and both vocabularies survive, because a test in
// either language has to be able to fail.
func TestAManifestOutranksFileCount(t *testing.T) {
	dir := t.TempDir()
	write(t, filepath.Join(dir, "go.mod"), "module example.com/mixed\n")
	write(t, filepath.Join(dir, "internal", "one.go"), "package internal\n")
	for _, page := range []string{"app", "store", "utils", "view"} {
		write(t, filepath.Join(dir, "web", page+".ts"), "export const x = 1;\n")
	}
	onto, err := Induce(dir)
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	if onto.Source.Language != "go" {
		t.Fatalf("language = %q, want go: a go.mod states what the project is", onto.Source.Language)
	}
	for _, want := range []string{"t.Errorf", "expect("} {
		if !hasToken(onto.Tests.AssertionTokens, want) {
			t.Errorf("token %q is missing: %v", want, onto.Tests.AssertionTokens)
		}
	}
	if !onto.Source.Touches([]string{"internal/one.go"}) {
		t.Errorf("source %q claims no Go file", onto.Source.PathPattern)
	}
}

// A tree with no tests says so rather than guessing: the document names the
// shape a test would have, and the reading states no assertion vocabulary it
// did not see.
func TestATreeWithNoTestsStillStatesItsShape(t *testing.T) {
	dir := t.TempDir()
	write(t, filepath.Join(dir, "pyproject.toml"), "[project]\nname = \"bare\"\n")
	write(t, filepath.Join(dir, "src", "one.py"), "def one():\n    return 1\n")
	onto, err := Induce(dir)
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	if onto.Tests.PathPattern == "" {
		t.Error("the document says nothing about where tests would live")
	}
	if onto.Tests.Touches([]string{"src/one.py"}) {
		t.Errorf("test pattern %q claimed a source file", onto.Tests.PathPattern)
	}
	if len(onto.Tests.AssertionTokens) == 0 {
		t.Error("a Python tree has a known assertion vocabulary and it was not stated")
	}
}

// A test named like a test is one wherever it sits, and a test directory that
// is not a test's is not: `examples/` holds code that happens to run.
func TestATestIsNamedOrIsInATestTree(t *testing.T) {
	if !isTestPath("internal/engine/engine_test.go") {
		t.Error("a _test.go file is a test")
	}
	if !isTestPath("crates/facty-gate/tests/go_layer.rs") {
		t.Error("a file under a tests directory is a test")
	}
	if !isTestPath("web/src/app.spec.ts") {
		t.Error("a .spec.ts file is a test")
	}
	if isTestPath("internal/engine/engine.go") {
		t.Error("a package file is not a test")
	}
}

func TestThePatternCoversEveryRootItRead(t *testing.T) {
	pattern := patternFor([]string{"src/a.py", "tools/b.py", "lib/c.py", "main.py", "notes.py"}, true)
	want := "{lib/**,src/**,main.py}"
	if pattern != want {
		t.Errorf("pattern = %q, want %q: tools is not the library, the entry point is named, "+
			"and a root file that is not one is left alone", pattern, want)
	}
}

func TestTestPatternsSeparateShapesFromDirectories(t *testing.T) {
	primary, extras := testPatternsFor([]string{
		"internal/a/a_test.go",
		"packs/one/b_test.go",
		"tests/end_to_end.py",
	})
	if primary != "**/*_test.go" {
		t.Errorf("primary = %q, want the shape a repository names its tests by", primary)
	}
	if len(extras) != 1 || extras[0] != "tests/**" {
		t.Errorf("extras = %v, want the test directory", extras)
	}
}

func hasToken(tokens []string, want string) bool {
	for _, token := range tokens {
		if token == want {
			return true
		}
	}
	return false
}

func write(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatalf("mkdir: %v", err)
	}
	if err := os.WriteFile(path, []byte(content), 0o644); err != nil {
		t.Fatalf("write %s: %v", path, err)
	}
}
