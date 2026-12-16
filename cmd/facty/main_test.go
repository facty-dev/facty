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
// proved. It reads the packs from disk and never reaches a provider.
func TestSelftestReplaysEverySignedPack(t *testing.T) {
	out := runCaptured(t, "selftest", "--packs", filepath.Join("..", "..", "packs"))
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

// Adopt reads a checkout from the command line and leaves the document the
// gate loads beside the report a maintainer reads.
func TestAdoptWritesTheDocumentAndTheReport(t *testing.T) {
	dir := t.TempDir()
	source := filepath.Join(dir, "internal", "one.go")
	if err := os.MkdirAll(filepath.Dir(source), 0o755); err != nil {
		t.Fatalf("mkdir: %v", err)
	}
	if err := os.WriteFile(source, []byte("package internal\n"), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	test := filepath.Join(dir, "internal", "one_test.go")
	if err := os.WriteFile(test, []byte("package internal\n"), 0o644); err != nil {
		t.Fatalf("write test: %v", err)
	}
	out := runCaptured(t, "adopt", dir)
	if !strings.Contains(out, "adopted "+dir) {
		t.Fatalf("adopt printed %q", out)
	}
	if !strings.Contains(out, "adopt-report.md") {
		t.Fatalf("adopt did not name the report: %q", out)
	}
	document, err := os.ReadFile(filepath.Join(dir, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("no document: %v", err)
	}
	if !strings.Contains(string(document), `"path_pattern": "{internal/**}"`) &&
		!strings.Contains(string(document), `"path_pattern": "internal/**"`) {
		t.Fatalf("the document does not name the source tree:\n%s", document)
	}
	if _, err := os.Stat(filepath.Join(dir, ".facty", "adopt-report.md")); err != nil {
		t.Fatalf("no report: %v", err)
	}
}

// The interview is asked from the command line and answered from it: the feed
// names the slot still open, and an answer moves it to the next one.
func TestTheInterviewCommandAsksAndAnswers(t *testing.T) {
	dir := t.TempDir()
	feed := runCaptured(t, "interview", "--kind", "ontology", "--root", dir)
	if !strings.Contains(feed, `"slot": "source.paths"`) {
		t.Fatalf("the feed does not ask for the source tree:\n%s", feed)
	}
	if !strings.Contains(feed, `"kind": "ontology"`) {
		t.Fatalf("the feed does not say which interview it is:\n%s", feed)
	}
	out := runCaptured(t, "interview", "answer", "source.paths", "{internal/**}", "--kind", "ontology", "--root", dir)
	if !strings.Contains(out, "source.paths") {
		t.Fatalf("the answer printed %q", out)
	}
	feed = runCaptured(t, "interview", "--kind", "ontology", "--root", dir)
	if strings.Contains(feed, `"slot": "source.paths"`) {
		t.Fatalf("the answered slot was asked again:\n%s", feed)
	}
}

// A claim nobody evaluated waits in the queue, and an answer settles it: the
// gate raises, the inbox lists, the person answers and the question leaves.
func TestTheGateRaisesAQuestionThatAnswerSettles(t *testing.T) {
	caseDir, ontology := corpus(t, "04-claim-vs-diff")
	dir := t.TempDir()
	runCaptured(t, "gate", caseDir, "--ontology", ontology, "--queue", dir)
	listing := runCaptured(t, "inbox", "--root", dir)
	if !strings.Contains(listing, "q:description-mismatch") {
		t.Fatalf("the gate raised nothing a person can see:\n%s", listing)
	}
	out := runCaptured(t, "answer", "q:description-mismatch", "true",
		"--because", "the body names the files", "--by", "chart", "--root", dir)
	if !strings.Contains(out, "answered") {
		t.Fatalf("the answer said %q", out)
	}
	if after := runCaptured(t, "inbox", "--root", dir); strings.Contains(after, "q:description-mismatch") {
		t.Fatalf("an answered question stayed in the queue:\n%s", after)
	}
}

// A slice's brief is printed without starting anything: the chain above it, the
// spec it entails, and which attempt this would be.
func TestRunPrintsTheBriefWithoutStartingAProposer(t *testing.T) {
	out := runCaptured(t, "run", "EXP-1", "--print-prompt", "--repo-dir", filepath.Join("..", ".."))
	for _, want := range []string{
		"## Where this slice sits", "The outcome it serves:",
		"## The slice", "A person walks this path:",
		"Attempt 1 of 1.",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("the brief is missing %q:\n%s", want, out)
		}
	}
	if err := run([]string{"run", "EXP-1"}); err == nil {
		t.Error("run without --print-prompt said nothing about the loop not being built")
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
