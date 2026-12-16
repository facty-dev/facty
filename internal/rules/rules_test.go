package rules

import (
	"os"
	"path/filepath"
	"testing"

	"facty.dev/facty/internal/index"
	"facty.dev/facty/internal/ontology"
)

func onto() *ontology.Ontology {
	return &ontology.Ontology{
		Source: ontology.SourceTree{PathPattern: "internal/**", Language: "go"},
		Tests:  ontology.TestTree{PathPattern: "**/*_test.go", Framework: "go test"},
	}
}

func tree(t *testing.T) string {
	t.Helper()
	dir := t.TempDir()
	files := map[string]string{
		"internal/lib/lib.go":      "package lib\n\nfunc Work() int {\n\treturn 1\n}\n",
		"internal/lib/lib_test.go": "package lib_test\n\nimport \"testing\"\n\nfunc TestWork(t *testing.T) {\n\tif Work() != 1 {\n\t\tt.Fatal(\"no\")\n\t}\n}\n",
		"internal/alone/alone.go":  "package alone\n\nfunc Solo() int {\n\treturn 1\n}\n",
	}
	for name, content := range files {
		full := filepath.Join(dir, filepath.FromSlash(name))
		if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	return dir
}

func diffFor(path string) string {
	return "diff --git a/" + path + " b/" + path + "\n--- a/" + path + "\n+++ b/" + path +
		"\n@@ -1,5 +1,5 @@\n package x\n \n func F() int {\n-\treturn 1\n+\treturn 2\n }\n"
}

// A changed symbol no test reaches is a soft finding — and the same change in a
// package a test imports is not.
func TestAnUntestedChangeIsAFindingAndACoveredOneIsNot(t *testing.T) {
	dir := tree(t)
	built, err := index.Build(dir, onto())
	if err != nil {
		t.Fatal(err)
	}

	covered := Findings(diffFor("internal/lib/lib.go"), built, onto())
	for _, finding := range covered {
		if finding.Claim == "untested-change" {
			t.Fatalf("a package a test imports was called untested: %v", finding)
		}
	}

	alone := Findings(diffFor("internal/alone/alone.go"), built, onto())
	found := false
	for _, finding := range alone {
		if finding.Claim == "untested-change" && finding.Kind == "soft" {
			found = true
			if finding.Statement == "" {
				t.Error("the finding says nothing")
			}
		}
	}
	if !found {
		t.Fatalf("a symbol no test reaches was not reported: %v", alone)
	}
}

// A repository with no test file is a richness finding, not a clean result: the
// difference between "the tests pass" and "there are no tests".
func TestARepositoryWithNoSuiteIsUnprovenNotClean(t *testing.T) {
	dir := t.TempDir()
	if err := os.MkdirAll(filepath.Join(dir, "internal", "x"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "internal", "x", "x.go"), []byte("package x\n\nfunc F() {}\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	built, err := index.Build(dir, onto())
	if err != nil {
		t.Fatal(err)
	}
	found := false
	for _, finding := range Findings(diffFor("internal/x/x.go"), built, onto()) {
		if finding.Claim == "no-suite" && finding.Kind == "richness" {
			found = true
		}
	}
	if !found {
		t.Fatal("a repository with no test file was not reported as having no suite")
	}
}

// A change to a package many files import is a blast radius, and the count of
// importers is stated rather than felt.
func TestAPackageManyFilesImportIsABlastRadius(t *testing.T) {
	dir := t.TempDir()
	write := func(name, content string) {
		full := filepath.Join(dir, filepath.FromSlash(name))
		if err := os.MkdirAll(filepath.Dir(full), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(full, []byte(content), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	write("internal/core/core.go", "package core\n\nfunc Do() int {\n\treturn 1\n}\n")
	for _, name := range []string{"a", "b", "c"} {
		write("internal/"+name+"/"+name+".go",
			"package "+name+"\n\nimport \"facty.dev/facty/internal/core\"\n\nfunc Use() { core.Do() }\n")
	}
	built, err := index.Build(dir, onto())
	if err != nil {
		t.Fatal(err)
	}
	found := false
	for _, finding := range Findings(diffFor("internal/core/core.go"), built, onto()) {
		if finding.Claim == "blast-radius" {
			found = true
			if finding.Statement == "" {
				t.Error("the blast radius says nothing")
			}
		}
	}
	if !found {
		t.Fatal("a package three files import was not reported as a blast radius")
	}
}

// No index means no finding: "we did not look" is not "there is nothing there".
func TestNoIndexMakesNoFinding(t *testing.T) {
	if findings := Findings(diffFor("internal/x/x.go"), index.Index{}, onto()); len(findings) != 0 {
		t.Fatalf("an empty index produced %v", findings)
	}
}
