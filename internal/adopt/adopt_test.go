package adopt

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/prgate"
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

// A calibration the caller asked for is in the report, and a false rejection
// stops the celebration: the number is what makes enabling merging defensible.
func TestTheReportCarriesTheCalibration(t *testing.T) {
	adopted := Adopted{Dir: "/tmp/repo", Ontology: reading()}
	if text := adopted.Report(); !strings.Contains(text, "No calibration was run") {
		t.Errorf("a report with no calibration does not say so:\n%s", text)
	}
	if text := adopted.Summary(); !strings.Contains(text, "--remote") {
		t.Errorf("the summary does not name how to measure it: %q", text)
	}
	clean := &prgate.Calibration{Repo: "o/r", Sampled: 12, Ready: 12}
	adopted.Calibration = clean
	text := adopted.Report()
	for _, want := range []string{
		"sample: 12 merged pull requests", "passed: 12", "false rejections: 0",
	} {
		if !strings.Contains(text, want) {
			t.Errorf("the report is missing %q:\n%s", want, text)
		}
	}
	if !strings.Contains(adopted.Summary(), "12 merged pull requests sampled") {
		t.Errorf("the summary does not carry the numbers: %q", adopted.Summary())
	}
	dirty := &prgate.Calibration{Repo: "o/r", Sampled: 12, Ready: 11,
		FalseRejections: []prgate.Rejection{{Number: 7, Why: "hollow-test"}}}
	adopted.Calibration = dirty
	text = adopted.Report()
	if !strings.Contains(text, "#7: hollow-test") || !strings.Contains(text, "Do not enable merging") {
		t.Errorf("a false rejection did not stop the celebration:\n%s", text)
	}
}
