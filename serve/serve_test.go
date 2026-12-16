package serve

import (
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
)

// ontologyDoc is the ontology package's type, named here for the test above.
type ontologyDoc = ontology.Ontology

func root() string { return filepath.Join("..") }

func request(method, path string) *http.Request {
	r := httptest.NewRequest(method, path, nil)
	r.Host = "localhost"
	return r
}

// The page shows what the gate decided, one row per case, without asking a
// model: every verdict was reached from the corpus and the pinned answers.
func TestThePageShowsTheVerdictsTheGateReached(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	// The framework trusts named hosts; a request from nowhere is a 400.
	handler.ServeHTTP(recorder, request(http.MethodGet, "/"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the page answered %d", recorder.Code)
	}
	body := recorder.Body.String()
	for _, want := range []string{
		"03-unparseable-diff", "blocked", "unparseable-changeset",
		"01-clean-feature", "ready",
	} {
		if !strings.Contains(body, want) {
			t.Errorf("the page is missing %q:\n%s", want, body)
		}
	}
}

func TestTheHealthEndpointAnswers(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/up"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("health answered %d", recorder.Code)
	}
}

// The review card is the judgement document itself: ten sections, the empty
// ones saying they are empty, so the page cannot disagree with the CLI.
func TestTheReviewCardRendersTheJudgement(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/reviews/03-unparseable-diff"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the card answered %d", recorder.Code)
	}
	body := recorder.Body.String()
	for _, want := range []string{
		"1 Summary", "7 The verdict", "10 The trace",
		"Merging is withheld",
		"Changeset parses — the remedy",
		"none cited",
	} {
		if !strings.Contains(body, want) {
			t.Errorf("the card is missing %q", want)
		}
	}
}

// A case that does not exist is a 404, not an empty page.
func TestAnUnknownCaseIsNotFound(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/reviews/no-such-case"))
	if recorder.Code != http.StatusNotFound {
		t.Fatalf("an unknown case answered %d, want 404", recorder.Code)
	}
}

// The ontology page shows the document the gate judges with, and its own list
// of what the document is missing.
func TestTheOntologyPageShowsTheDocumentAndItsProblems(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/ontology"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the page answered %d", recorder.Code)
	}
	body := recorder.Body.String()
	for _, want := range []string{"crates/**", "internal/**", "cargo test", "No problems"} {
		if !strings.Contains(body, want) {
			t.Errorf("the page is missing %q:\n%s", want, body)
		}
	}
}

// A document that says nothing reports what it is missing rather than looking
// complete.
func TestAnEmptyOntologyReportsItsProblems(t *testing.T) {
	empty := &ontologyDoc{}
	page := OntologyPage(empty)
	for _, want := range []string{"nothing says where the source lives", "nothing says where the tests live"} {
		if !strings.Contains(page, want) {
			t.Errorf("the page does not say %q:\n%s", want, page)
		}
	}
}

// The catalog lists every signed pack and says whether it verifies. A pack that
// did not would be shown with the reason, not as signed.
func TestTheBundleCatalogVerifiesEveryPack(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/bundles"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the page answered %d", recorder.Code)
	}
	body := recorder.Body.String()
	for _, want := range []string{"triage-alert-flood", "epli-coverage-demand", "verified", "<td>yes</td>"} {
		if !strings.Contains(body, want) {
			t.Errorf("the catalog is missing %q", want)
		}
	}
	if strings.Contains(body, "no —") {
		t.Errorf("a bundle in this repository does not verify:\n%s", body)
	}
	rows := Bundles(root())
	if len(rows) != 9 {
		t.Fatalf("the catalog has %d rows, want 9", len(rows))
	}
}

// The policy screen says what this system may do here and who said so. With no
// auto-merge file it says merging is fail-closed, and no pack may license a
// merge.
func TestThePolicyPageReadsEveryLayer(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/policy"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the page answered %d", recorder.Code)
	}
	body := recorder.Body.String()
	for _, want := range []string{
		"what a finding obliges", "which verbs a pack may license",
		"whether this repository merges", "what each evidence class may do",
		"no pack may license it", "no file, so no licence", "may establish, may not eliminate",
	} {
		if !strings.Contains(body, want) {
			t.Errorf("the policy page is missing %q", want)
		}
	}
}

// A stated disposition is read from the document; `hard` is refused whoever
// states it, because a falsified invariant is not a risk appetite.
func TestAStatedDispositionIsReadAndHardCannotBeMoved(t *testing.T) {
	o := &ontologyDoc{Dispositions: map[string]string{"soft": "nothing", "hard": "comment"}}
	rows := PolicyRows(root(), o)
	sawSoft, sawHard := false, false
	for _, row := range rows {
		if row.Layer != "what a finding obliges" {
			continue
		}
		if row.Item == "soft" && row.Says == "nothing" && strings.Contains(row.Source, "stated in") {
			sawSoft = true
		}
		if row.Item == "hard" {
			sawHard = row.Says == "withhold" && strings.Contains(row.Source, "refused")
		}
	}
	if !sawSoft {
		t.Error("a stated soft disposition was not read from the document")
	}
	if !sawHard {
		t.Error("`hard` was moved")
	}
}

// Every screen renders inside the shell: the rail, the stylesheet link, and the
// skip link, so the console reads as an application rather than a debug dump.
func TestEveryScreenIsWrappedInTheShell(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	for _, path := range []string{"/", "/bundles", "/policy", "/ontology", "/reviews/03-unparseable-diff"} {
		recorder := httptest.NewRecorder()
		handler.ServeHTTP(recorder, request(http.MethodGet, path))
		body := recorder.Body.String()
		for _, want := range []string{
			"<link rel=\"stylesheet\" href=\"/app.css\">",
			"class=\"rail\"", "aria-label=\"Sections\"",
			"Skip to content",
			"what the gate judged", "what this repository knows",
		} {
			if !strings.Contains(body, want) {
				t.Errorf("%s is missing %q", path, want)
			}
		}
	}
	// The stylesheet is served, and it is the dashboard's own.
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/app.css"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("/app.css answered %d", recorder.Code)
	}
	if ct := recorder.Header().Get("Content-Type"); !strings.HasPrefix(ct, "text/css") {
		t.Errorf("/app.css is served as %q", ct)
	}
	if recorder.Body.Len() < 1000 {
		t.Errorf("/app.css is only %d bytes", recorder.Body.Len())
	}
}

// The inbox is the questions the gate could not read. Nothing waiting is a
// sentence, never a blank table.
func TestTheInboxShowsTheQuestionsWaiting(t *testing.T) {
	handler, err := Handler(root())
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, "/inbox"))
	if recorder.Code != http.StatusOK {
		t.Fatalf("the page answered %d", recorder.Code)
	}
	if !strings.Contains(recorder.Body.String(), "Nothing is waiting") {
		t.Errorf("an empty inbox does not say it is empty:\n%s", recorder.Body.String())
	}

	// And one with a question in it lists the question.
	dir := t.TempDir()
	questions := filepath.Join(dir, ".facty", "questions")
	if err := os.MkdirAll(questions, 0o755); err != nil {
		t.Fatal(err)
	}
	err = os.WriteFile(filepath.Join(questions, "q1.json"),
		[]byte(`{"id":"q1","slot":"noticeDate","text":"On what date did you notify the insurer?","status":"open"}`), 0o644)
	if err != nil {
		t.Fatal(err)
	}
	rows := Inbox(dir)
	if len(rows) != 1 || rows[0].ID != "q1" || rows[0].Slot != "noticeDate" {
		t.Fatalf("the inbox read %v", rows)
	}
	if page := InboxPage(rows); !strings.Contains(page, "On what date did you notify the insurer?") {
		t.Fatalf("the page does not carry the question:\n%s", page)
	}
}
