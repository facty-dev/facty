package adopt

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
)

func reading() *ontology.Ontology {
	return &ontology.Ontology{
		Repo:   "r",
		Source: ontology.SourceTree{PathPattern: "internal/**", Language: "go"},
		Tests: ontology.TestTree{
			PathPattern:     "**/*_test.go",
			ExtraPatterns:   []string{"tests/**"},
			Framework:       "go test",
			AssertionTokens: []string{"t.Errorf", ".Error("},
		},
		Other: []string{"web/**"},
	}
}

// The report names what the reading found and the exact command that uses it:
// a maintainer reads this instead of the document.
func TestTheReportNamesThePatternsAndTheNextCommand(t *testing.T) {
	text := Adopted{Dir: "/tmp/repo", Ontology: reading()}.Report()
	for _, want := range []string{
		"`internal/**`", "`**/*_test.go`", "`tests/**`", "`web/**`", "`t.Errorf`",
		"`/tmp/repo/.facty/ontology.json`",
		"git add -f /tmp/repo/.facty/ontology.json",
		"facty gate <case-dir> --ontology /tmp/repo/.facty/ontology.json",
		"auto-merge.json",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("the report does not say %q:\n%s", want, text)
		}
	}
}

// A reading that is missing something says what, rather than rendering a
// document that looks finished.
func TestTheReportNamesWhatTheReadingDoesNotKnow(t *testing.T) {
	bare := &ontology.Ontology{Repo: "r"}
	text := Adopted{Dir: "/tmp/repo", Ontology: bare}.Report()
	if !strings.Contains(text, "What this reading does not know") {
		t.Fatal("no section for what the reading does not know")
	}
	if !strings.Contains(text, "`source`") || !strings.Contains(text, "`tests.framework`") {
		t.Errorf("the report hid the problems:\n%s", text)
	}
}

// Two writes of one reading are the same bytes on disk, and the document
// written is the document the gate loads.
func TestOutputsLandOnDiskAndAreStable(t *testing.T) {
	dir := t.TempDir()
	adopted := Adopted{Dir: dir, Ontology: reading()}
	report, err := Write(adopted, dir)
	if err != nil {
		t.Fatalf("write: %v", err)
	}
	first, err := os.ReadFile(report)
	if err != nil {
		t.Fatalf("read report: %v", err)
	}
	if _, err := Write(adopted, dir); err != nil {
		t.Fatalf("write again: %v", err)
	}
	second, err := os.ReadFile(report)
	if err != nil {
		t.Fatalf("read report again: %v", err)
	}
	if string(first) != string(second) {
		t.Error("the report changed between two writes of the same reading")
	}
	onto, err := ontology.Load(filepath.Join(dir, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if onto.Source.PathPattern != "internal/**" || onto.Tests.Framework != "go test" {
		t.Errorf("the document on disk is not the reading: %+v", onto)
	}
	if len(onto.Problems()) != 0 {
		t.Errorf("a sound reading has problems: %v", onto.Problems())
	}
}
