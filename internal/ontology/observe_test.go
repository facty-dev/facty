package ontology

import (
	"os"
	"path/filepath"
	"testing"
)

// What a tree shows before any document exists: code, tests, languages,
// frameworks, the build files, the written rules.
func TestObservingATreeCountsWhatItShows(t *testing.T) {
	dir := t.TempDir()
	for _, file := range []string{
		"go.mod", "AGENTS.md", "internal/a/a.go", "internal/a/a_test.go", "internal/b/b.go",
	} {
		write(t, filepath.Join(dir, file), "package a\n")
	}
	observation, err := Observe(dir)
	if err != nil {
		t.Fatalf("observe: %v", err)
	}
	if observation.CodeFiles != 3 || observation.TestFiles != 1 {
		t.Errorf("code %d, tests %d, want 3 and 1", observation.CodeFiles, observation.TestFiles)
	}
	if observation.Languages["go"] != 3 {
		t.Errorf("languages = %v", observation.Languages)
	}
	if len(observation.TestFrameworks) != 1 || observation.TestFrameworks[0] != "go test" {
		t.Errorf("frameworks = %v", observation.TestFrameworks)
	}
	if len(observation.Markers) != 1 || observation.Markers[0].Kind != "go" {
		t.Errorf("markers = %v", observation.Markers)
	}
	if len(observation.Conventions) != 1 || observation.Conventions[0] != "AGENTS.md" {
		t.Errorf("conventions = %v", observation.Conventions)
	}
	if observation.HasGit {
		t.Error("a directory that is not a repository says it is one")
	}
	if len(observation.TopLevel) != 1 || observation.TopLevel[0].Name != "internal" {
		t.Errorf("top level = %v", observation.TopLevel)
	}
}

// A fresh induction still describes the tree it was read from: the drift report
// is empty, which is what makes a non-empty one worth reading.
func TestAFreshInductionHasNoDrift(t *testing.T) {
	root := filepath.Join("..", "..")
	fresh, err := Induce(root)
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	report, err := ReportDrift(fresh, root)
	if err != nil {
		t.Fatalf("drift: %v", err)
	}
	if !report.Empty() {
		t.Errorf("a fresh reading drifted from the tree: %+v", report)
	}
}

// A tree that grew a directory no pattern names is the report's whole point.
func TestDriftNamesACodeFileOutsideEveryTree(t *testing.T) {
	dir := t.TempDir()
	write(t, filepath.Join(dir, "internal/a/a.go"), "package a\n")
	write(t, filepath.Join(dir, "web/page.go"), "package web\n")
	onto, err := Induce(dir)
	if err != nil {
		t.Fatalf("induce: %v", err)
	}
	// A document whose source tree names only internal/ stops knowing web/.
	onto.Source.PathPattern = "internal/**"
	onto.Other = nil
	report, err := ReportDrift(onto, dir)
	if err != nil {
		t.Fatalf("drift: %v", err)
	}
	if len(report.UnmatchedCode) != 1 || report.UnmatchedCode[0] != "web/page.go" {
		t.Errorf("unmatched code = %v", report.UnmatchedCode)
	}
	if len(report.NewTopLevel) != 1 || report.NewTopLevel[0] != "web" {
		t.Errorf("new top level = %v", report.NewTopLevel)
	}
	if report.Empty() {
		t.Error("a tree the document does not describe reported no drift")
	}
	if _, err := os.Stat(filepath.Join(dir, "web", "page.go")); err != nil {
		t.Fatalf("fixture: %v", err)
	}
}
