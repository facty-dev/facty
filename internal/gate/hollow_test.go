package gate

import (
	"os"
	"path/filepath"
	"testing"

	"facty.dev/facty/internal/ontology"
)

func repoRoot() string { return filepath.Join("..", "..") }

func corpusOntology(t *testing.T) *ontology.Ontology {
	t.Helper()
	onto, err := ontology.Load(filepath.Join(repoRoot(), ".facty/ontologies/facty-dev-facty.corpus.json"))
	if err != nil {
		t.Fatalf("load the corpus ontology: %v", err)
	}
	return onto
}

func corpusDiff(t *testing.T, name string) string {
	t.Helper()
	raw, err := os.ReadFile(filepath.Join(repoRoot(), "tests/gate-corpus", name, "evidence/diff.patch"))
	if err != nil {
		t.Fatalf("read %s: %v", name, err)
	}
	return string(raw)
}

// A test file that adds a name and nothing that could fail is hollow, and the
// facts say so before any model is asked.
func TestAHollowTestIsCountedAsHollow(t *testing.T) {
	stats := HollowTest(corpusDiff(t, "02-hollow-test"), corpusOntology(t))
	if stats.TestFiles != 1 {
		t.Fatalf("counted %d test files, want 1", stats.TestFiles)
	}
	if stats.AssertionCalls != 0 {
		t.Fatalf("counted %d assertion calls in a hollow test", stats.AssertionCalls)
	}
	if stats.TestScaffolding != 1 {
		t.Fatalf("counted %d scaffolding lines, want 1", stats.TestScaffolding)
	}
}

// The clean case earns its place: the same scan finds the assertions.
func TestACleanTestCarriesItsAssertions(t *testing.T) {
	stats := HollowTest(corpusDiff(t, "01-clean-feature"), corpusOntology(t))
	if stats.TestFiles != 1 {
		t.Fatalf("counted %d test files, want 1", stats.TestFiles)
	}
	if stats.AssertionCalls != 2 {
		t.Fatalf("counted %d assertion calls, want 2", stats.AssertionCalls)
	}
}

// A file the ontology does not call a test tree is not this rule's business,
// however it is written.
func TestANonTestFileIsNotScannedAsATest(t *testing.T) {
	diff := "diff --git a/src/facty/thing.py b/src/facty/thing.py\n" +
		"--- a/src/facty/thing.py\n+++ b/src/facty/thing.py\n@@ -0,0 +1,2 @@\n+def test_looking():\n+    pass\n"
	stats := HollowTest(diff, corpusOntology(t))
	if stats.TestFiles != 0 {
		t.Fatalf("scanned %d non-test files as tests", stats.TestFiles)
	}
}

// The paths are the post-patch paths, in the order the patch meets them.
func TestDiffPathsAreThePostPatchPaths(t *testing.T) {
	paths := DiffPaths(corpusDiff(t, "01-clean-feature"))
	want := []string{"src/facty/formatting.py", "tests/test_formatting.py"}
	if len(paths) != len(want) {
		t.Fatalf("found %v, want %v", paths, want)
	}
	for i := range want {
		if paths[i] != want[i] {
			t.Fatalf("found %v, want %v", paths, want)
		}
	}
}

// The repository's own document claims both source trees, which is what lets
// the gate judge the port it is part of.
func TestTheReposOwnOntologyClaimsBothTrees(t *testing.T) {
	onto, err := ontology.Load(filepath.Join(repoRoot(), ".facty/ontology.json"))
	if err != nil {
		t.Fatalf("load the repo's ontology: %v", err)
	}
	for _, source := range []string{"internal/engine/engine.go", "cmd/facty/main.go", "serve/serve.go"} {
		if !onto.Source.Touches([]string{source}) {
			t.Errorf("%s is not source: %s", source, onto.Source.PathPattern)
		}
		if !onto.Knows(source) {
			t.Errorf("%s is in no tree the document claims", source)
		}
	}
	if !onto.Tests.Touches([]string{"internal/engine/engine_test.go"}) {
		t.Errorf("a Go test file is not a test: %v", onto.Tests.ExtraPatterns)
	}
	// The Rust tree is gone; a path that used to be source is claimed by no
	// tree at all, so a change there is the gate's business rather than code's.
	if onto.Source.Touches([]string{"crates/facty-gate/src/lib.rs"}) {
		t.Errorf("the document still claims crates/: %s", onto.Source.PathPattern)
	}
	if !onto.KnowsTheShape() {
		t.Error("the document does not say enough to judge a change")
	}
}
