package senses

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// The analyzer prints log lines before its JSON: the first `{` starts the
// document and the last `}` ends it.
func TestLogLinesBeforeTheJSONAreIgnored(t *testing.T) {
	document, err := object("Analysis timeout set to 300 seconds\n{\"summary\": {\"total_files\": 3}}\n")
	if err != nil {
		t.Fatalf("object: %v", err)
	}
	summary, _ := document["summary"].(map[string]any)
	if summary["total_files"] != float64(3) {
		t.Errorf("total_files = %v", summary["total_files"])
	}
}

// Output without JSON is an error, not a clean tree: a sensor that cannot read
// the tree must not report it clean.
func TestOutputWithoutJSONIsAnErrorNotACleanTree(t *testing.T) {
	if _, err := object("no json here"); err == nil {
		t.Fatal("output with no JSON parsed as a document")
	}
}

// Subjects are repo-relative, whatever way the analyzer spelled the root.
func TestSubjectsAreRepoRelative(t *testing.T) {
	root := "/tmp/spike-root"
	for _, given := range []string{"/tmp/spike-root/src/a.py", "./src/a.py", "src/a.py"} {
		if got := relative(root, given); got != "src/a.py" {
			t.Errorf("relative(%q) = %q, want src/a.py", given, got)
		}
	}
}

// The mapping is the contract: a violation becomes a fact whose subject is the
// function, whose value is the count, and whose confidence is 1.0 because a
// program counted it. A rule this build does not know is ignored, never guessed.
func TestComplexityOutputBecomesFactsWithACensus(t *testing.T) {
	out := `{
	  "summary": {"total_files": 12},
	  "violations": [
	    {"file": "./internal/engine/engine.go", "function": "RunPhase", "rule": "cyclomatic-complexity", "value": 58},
	    {"file": "./internal/engine/engine.go", "function": "rank", "rule": "cognitive-complexity", "value": 71},
	    {"file": "./internal/engine/engine.go", "function": "unknown", "rule": "something-new", "value": 9}
	  ]
	}`
	facts, err := FactsFromComplexity("/tmp/repo", out, "pmat 3.47.1 complexity")
	if err != nil {
		t.Fatalf("facts: %v", err)
	}
	if len(facts) != 3 {
		t.Fatalf("got %d facts, want a census and two violations: %+v", len(facts), facts)
	}
	censusFact := facts[0]
	if censusFact.Predicate != "analysed_files" || censusFact.ValueNum == nil || *censusFact.ValueNum != 12 {
		t.Errorf("census = %+v", censusFact)
	}
	violation := facts[1]
	if violation.Subject != "internal/engine/engine.go#RunPhase" || violation.Predicate != "cyclomatic" {
		t.Errorf("violation = %+v", violation)
	}
	if violation.ValueNum == nil || *violation.ValueNum != 58 {
		t.Errorf("value = %v", violation.ValueNum)
	}
	if violation.Confidence == nil || *violation.Confidence != 1.0 {
		t.Errorf("confidence = %v, want 1.0 because a program counted it", violation.Confidence)
	}
	if violation.Source == nil || !strings.Contains(*violation.Source, "pmat") {
		t.Errorf("source = %v", violation.Source)
	}
	if violation.ObservedAt != nil {
		t.Error("a fact carries a clock, so two runs cannot be the same bytes")
	}
	if facts[2].Predicate != "cognitive" {
		t.Errorf("the second known rule = %q", facts[2].Predicate)
	}
}

// Debt comments carry the census too, including the files the analyzer declined
// to read: without that, "no debt" and "nobody looked" look the same.
func TestDebtOutputCarriesTheCensusAndTheLinesItRead(t *testing.T) {
	out := `{
	  "files_analyzed": 40,
	  "files_not_read": {"total": 3},
	  "violations": [
	    {"file": "./internal/ops/ops.go", "line": 61, "type": "TODO"}
	  ]
	}`
	facts, err := FactsFromSatd("/tmp/repo", out, "pmat 3.47.1 satd")
	if err != nil {
		t.Fatalf("facts: %v", err)
	}
	if len(facts) != 3 {
		t.Fatalf("got %d facts, want two census facts and one comment: %+v", len(facts), facts)
	}
	if facts[1].Predicate != "unread_files" || facts[1].ValueNum == nil || *facts[1].ValueNum != 3 {
		t.Errorf("the unread census = %+v", facts[1])
	}
	comment := facts[2]
	if comment.Subject != "internal/ops/ops.go:61" || comment.ValueString == nil || *comment.ValueString != "TODO" {
		t.Errorf("comment = %+v", comment)
	}
}

// An output that is not the documented shape is an error rather than an empty
// list of facts.
func TestAOutputWithNoViolationsArrayIsAnError(t *testing.T) {
	if _, err := FactsFromComplexity("/tmp/repo", `{"summary":{}}`, "src"); err == nil {
		t.Fatal("an output with no violations parsed as a clean tree")
	}
}

// A fake analyzer on disk drives the whole path: the binary is called in the
// analysed directory, its answers become facts, and two runs are byte-identical.
func TestTheAnalyzerIsCalledAndItsFactsAreStable(t *testing.T) {
	dir := t.TempDir()
	fake := filepath.Join(dir, "pmat")
	script := `#!/bin/sh
if [ "$1" = "--version" ]; then echo "pmat 0.0.1"; exit 0; fi
if [ "$1" = "analyze" ] && [ "$2" = "complexity" ]; then
  echo '{"summary":{"total_files":1},"violations":[{"file":"./a.go","function":"f","rule":"cyclomatic-complexity","value":11}]}'
  exit 0
fi
echo '{"files_analyzed":1,"violations":[]}'
`
	if err := os.WriteFile(fake, []byte(script), 0o755); err != nil {
		t.Fatalf("write fake: %v", err)
	}
	pmat := WithBin(fake)
	if !pmat.Available() {
		t.Fatal("the fake analyzer did not answer --version")
	}
	first, err := pmat.Facts(dir)
	if err != nil {
		t.Fatalf("facts: %v", err)
	}
	second, err := pmat.Facts(dir)
	if err != nil {
		t.Fatalf("facts again: %v", err)
	}
	a, _ := json.Marshal(first)
	b, _ := json.Marshal(second)
	if string(a) != string(b) {
		t.Fatalf("two runs over one tree produced different facts:\n%s\n%s", a, b)
	}
	if len(first) == 0 || first[0].Source == nil || *first[0].Source != "pmat 0.0.1 complexity" {
		t.Errorf("the facts do not cite the analyzer: %+v", first)
	}
}

// A binary that is not there is unavailable, not a clean tree.
func TestAMissingAnalyzerIsUnavailable(t *testing.T) {
	pmat := WithBin(filepath.Join(t.TempDir(), "not-installed"))
	if pmat.Available() {
		t.Fatal("a binary that does not exist answered --version")
	}
	if _, err := pmat.Facts(t.TempDir()); err == nil {
		t.Fatal("a missing analyzer produced facts")
	}
}

// A relative path with a directory component is pinned: the analyzer runs in
// another directory, so `./bin/pmat` would resolve inside the analysed tree.
func TestARelativeBinaryPathIsPinned(t *testing.T) {
	if pinned := pin("./bin/pmat"); !filepath.IsAbs(pinned) {
		t.Errorf("pin(./bin/pmat) = %q, want an absolute path", pinned)
	}
	if bare := pin("pmat"); bare != "pmat" {
		t.Errorf("pin(pmat) = %q, want a PATH lookup left alone", bare)
	}
}
