package main

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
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

// A pull request is judged through the forge: the same gate a terminal asks,
// and the comment a reviewer reads lands where the forge puts it.
func TestGatePrJudgesAPullRequestThroughTheForge(t *testing.T) {
	caseDir, ontologyPath := corpus(t, "02-hollow-test")
	evidence := filepath.Join(caseDir, "evidence")
	read := func(name string) string {
		raw, err := os.ReadFile(filepath.Join(evidence, name))
		if err != nil {
			t.Fatalf("read %s: %v", name, err)
		}
		return string(raw)
	}
	var commented string
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case strings.HasSuffix(r.URL.Path, "/comments"):
			raw, _ := io.ReadAll(r.Body)
			var body struct {
				Body string `json:"body"`
			}
			if err := json.Unmarshal(raw, &body); err != nil {
				t.Errorf("the comment did not parse: %v", err)
			}
			commented = body.Body
			_, _ = w.Write([]byte("{}"))
		case r.Header.Get("Accept") == "application/vnd.github.v3.diff":
			_, _ = w.Write([]byte(read("diff.patch")))
		default:
			payload, _ := json.Marshal(map[string]any{
				"number": 12, "state": "open", "title": read("title.txt"), "body": read("body.md"),
				"head": map[string]string{"sha": "0123456789abcdef"}, "base": map[string]string{"ref": "main"},
			})
			_, _ = w.Write(payload)
		}
	}))
	defer server.Close()
	t.Setenv("GITHUB_TOKEN", "a-token")
	t.Setenv("FACTY_FORGE_BASE", server.URL)

	out := runCaptured(t, "gate-pr", "owner/repo", "12", "--ontology", ontologyPath,
		"--cache", filepath.Join("..", "..", "tests", "gate-corpus", ".cache-rs"), "--comment",
		"--repo-dir", t.TempDir())
	if !strings.Contains(out, "owner/repo#12: blocked") {
		t.Fatalf("gate-pr said %q", out)
	}
	if !strings.Contains(commented, "Merging is withheld") {
		t.Fatalf("the comment posted is %q", commented)
	}
}

// A calibration samples the repository's merged pull requests and names the
// number that decides whether merging may be turned on: false rejections.
func TestCalibratePrsMeasuresTheGateAgainstMergedWork(t *testing.T) {
	blockedDir, ontologyPath := corpus(t, "02-hollow-test")
	readyDir, _ := corpus(t, "01-clean-feature")
	evidence := func(dir, name string) string {
		raw, err := os.ReadFile(filepath.Join(dir, "evidence", name))
		if err != nil {
			t.Fatalf("read %s: %v", name, err)
		}
		return string(raw)
	}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		which := blockedDir
		if strings.HasSuffix(r.URL.Path, "/13") {
			which = readyDir
		}
		switch {
		case strings.HasSuffix(r.URL.Path, "/pulls"):
			_, _ = w.Write([]byte(`[{"number":12,"state":"closed","merged_at":"2026-11-02T10:00:00Z"},
				{"number":13,"state":"closed","merged_at":"2026-12-01T10:00:00Z"}]`))
		case r.Header.Get("Accept") == "application/vnd.github.v3.diff":
			_, _ = w.Write([]byte(evidence(which, "diff.patch")))
		default:
			payload, _ := json.Marshal(map[string]any{
				"number": 12, "state": "closed", "merged_at": "2026-11-02T10:00:00Z",
				"title": evidence(which, "title.txt"), "body": evidence(which, "body.md"),
				"head": map[string]string{"sha": "0123456789abcdef"}, "base": map[string]string{"ref": "main"},
			})
			_, _ = w.Write(payload)
		}
	}))
	defer server.Close()
	t.Setenv("GITHUB_TOKEN", "a-token")
	t.Setenv("FACTY_FORGE_BASE", server.URL)

	outPath := filepath.Join(t.TempDir(), "calibration.json")
	out := runCaptured(t, "calibrate-prs", "owner/repo", "--ontology", ontologyPath,
		"--cache", filepath.Join("..", "..", "tests", "gate-corpus", ".cache-rs"),
		"--limit", "2", "--out", outPath)
	if !strings.Contains(out, "2 merged pull requests sampled, 1 false rejection(s)") {
		t.Fatalf("calibrate-prs said %q", out)
	}
	raw, err := os.ReadFile(outPath)
	if err != nil {
		t.Fatalf("the calibration was not written: %v", err)
	}
	if !strings.Contains(string(raw), `"number": 12`) || !strings.Contains(string(raw), "hollow-test") {
		t.Errorf("the calibration on disk does not name the rejection:\n%s", raw)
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

// Merging happens only when the repository wrote the licence and its checks are
// green: the flag is not the permission, the file is.
func TestGatePrMergesOnlyWithTheLicenceAndGreenChecks(t *testing.T) {
	caseDir, ontologyPath := corpus(t, "01-clean-feature")
	evidence := filepath.Join(caseDir, "evidence")
	read := func(name string) string {
		raw, err := os.ReadFile(filepath.Join(evidence, name))
		if err != nil {
			t.Fatalf("read %s: %v", name, err)
		}
		return string(raw)
	}
	var merged bool
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.Method == http.MethodPut && strings.HasSuffix(r.URL.Path, "/merge"):
			merged = true
			_, _ = w.Write([]byte(`{"merged": true}`))
		case strings.Contains(r.URL.Path, "/check-runs"):
			_, _ = w.Write([]byte(`{"check_runs":[{"name":"build","status":"completed","conclusion":"success"}]}`))
		case r.Header.Get("Accept") == "application/vnd.github.v3.diff":
			_, _ = w.Write([]byte(read("diff.patch")))
		default:
			payload, _ := json.Marshal(map[string]any{
				"number": 12, "state": "open", "title": read("title.txt"), "body": read("body.md"),
				"head": map[string]string{"sha": "0123456789abcdef"}, "base": map[string]string{"ref": "main"},
			})
			_, _ = w.Write(payload)
		}
	}))
	defer server.Close()
	t.Setenv("GITHUB_TOKEN", "a-token")
	t.Setenv("FACTY_FORGE_BASE", server.URL)
	cacheDir := filepath.Join("..", "..", "tests", "gate-corpus", ".cache-rs")

	checkout := t.TempDir()
	if err := run([]string{"gate-pr", "owner/repo", "12", "--ontology", ontologyPath,
		"--cache", cacheDir, "--merge", "--repo-dir", checkout}); err == nil {
		t.Fatal("a repository that never wrote the licence merged")
	} else if !strings.Contains(err.Error(), "no licence") {
		t.Fatalf("the refusal does not name the licence: %v", err)
	}
	if merged {
		t.Fatal("the merge was called without a licence")
	}

	licence := filepath.Join(checkout, ".facty", "auto-merge.json")
	if err := os.MkdirAll(filepath.Dir(licence), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(licence, []byte(`{"enabled": true, "by": "chart"}`), 0o644); err != nil {
		t.Fatal(err)
	}
	out := runCaptured(t, "gate-pr", "owner/repo", "12", "--ontology", ontologyPath,
		"--cache", cacheDir, "--merge", "--repo-dir", checkout)
	if !strings.Contains(out, "merged owner/repo#12") {
		t.Fatalf("gate-pr said %q", out)
	}
	if !merged {
		t.Fatal("a licensed ready pull request was not merged")
	}
}
