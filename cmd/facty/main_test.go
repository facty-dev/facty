package main

import (
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// runCaptured runs one command and returns what it printed.
func runCaptured(t *testing.T, args ...string) string {
	t.Helper()
	old := os.Stdout
	reader, writer, err := os.Pipe()
	if err != nil {
		t.Fatalf("pipe: %v", err)
	}
	os.Stdout = writer
	runErr := run(args)
	if err := writer.Close(); err != nil {
		t.Fatalf("close: %v", err)
	}
	os.Stdout = old
	out, _ := io.ReadAll(reader)
	if runErr != nil {
		t.Fatalf("run %v: %v", args, runErr)
	}
	return string(out)
}

func corpus(t *testing.T, name string) (caseDir, ontology string) {
	t.Helper()
	root := filepath.Join("..", "..")
	return filepath.Join(root, "tests/gate-corpus", name),
		filepath.Join(root, ".facty/ontologies/facty-dev-facty.corpus.json")
}

// The binary judges a case and prints the document a person reads: ten
// numbered sections, with the verdict in the seventh and what follows in the
// eighth.
func TestTheGateCommandPrintsTheJudgment(t *testing.T) {
	caseDir, ontology := corpus(t, "02-hollow-test")
	out := runCaptured(t, "gate", caseDir, "--ontology", ontology)
	for _, want := range []string{
		"1 Summary", "2 What I found", "3 What I had to decide", "4 The reasoning",
		"5 What I believed", "6 What came before", "7 The verdict", "8 What follows",
		"9 What it cost", "10 The trace",
		"Merging is withheld",
		"Tests have real assertions — the remedy",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("the judgment is missing %q:\n%s", want, out)
		}
	}
}

// A config-only changeset is exempt, and the document says so rather than
// reporting that nothing was checked.
func TestTheGateCommandReportsAnExemption(t *testing.T) {
	caseDir, ontology := corpus(t, "06-config-only")
	out := runCaptured(t, "gate", caseDir, "--ontology", ontology)
	if !strings.Contains(out, "Ready — config-only changes, no rules apply.") {
		t.Fatalf("the exemption is not stated:\n%s", out)
	}
}

// The acceptance command: seven PASS lines and the sentence that says what was
// proved. It reads the bundles from disk and never reaches a provider.
func TestSelftestReplaysEverySignedBundle(t *testing.T) {
	out := runCaptured(t, "selftest", "--bundles", filepath.Join("..", "..", "bundles"))
	passes := 0
	for _, line := range strings.Split(out, "\n") {
		if strings.HasPrefix(line, "PASS ") {
			passes++
		}
	}
	if passes != 7 {
		t.Fatalf("expected 7 PASS lines, got %d:\n%s", passes, out)
	}
	if !strings.Contains(out, "SELFTEST PASS") {
		t.Fatalf("the run did not say what it proved:\n%s", out)
	}
}

func TestVersionAndHelpAnswer(t *testing.T) {
	if got := strings.TrimSpace(runCaptured(t, "version")); got != version {
		t.Fatalf("version printed %q", got)
	}
	if got := runCaptured(t, "help"); !strings.Contains(got, "facty gate") {
		t.Fatalf("help does not name the gate command:\n%s", got)
	}
}

// A command this build does not have is refused by name rather than ignored.
func TestAnUnknownCommandIsRefused(t *testing.T) {
	if err := run([]string{"frobnicate"}); err == nil {
		t.Fatal("an unknown command was accepted")
	}
}

// The registry as a person reads it: one row per operation, saying whether a
// model may call it and whether it may spend.
func TestOpsPrintsTheRegistry(t *testing.T) {
	out := runCaptured(t, "ops")
	if !strings.Contains(out, "gate\ttrue\ttrue\tgate") {
		t.Fatalf("the table does not carry the gate operation:\n%s", out)
	}
	if !strings.Contains(runCaptured(t, "ops", "--json"), `"name": "gate"`) {
		t.Fatal("the JSON table does not carry the gate operation")
	}
}
