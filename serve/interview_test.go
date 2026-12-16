package serve

import (
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// A checkout with no tree is asked for its outcome, and the answer lands in the
// tree through the operation that owns it: the screen renders the chain, it
// does not choose the order.
func TestTheTreeInterviewAsksAndWritesAnOutcome(t *testing.T) {
	dir := t.TempDir()
	page := interviewPage(t, dir, "/strategy/interview")
	if !strings.Contains(page, "What outcome does this project serve") {
		t.Fatalf("the screen does not ask for the outcome:\n%s", page)
	}
	posted := answerFormPost(t, dir, "/strategy/interview", "goal.statement", "ship the gate")
	if posted.Code != http.StatusSeeOther && posted.Code != http.StatusFound {
		t.Fatalf("the answer answered %d: %s", posted.Code, posted.Body.String())
	}
	tree, err := strategy.Load(dir)
	if err != nil {
		t.Fatalf("the answer wrote no tree: %v", err)
	}
	if tree.Goal.Statement != "ship the gate" {
		t.Errorf("goal = %q", tree.Goal.Statement)
	}
	// The measure comes next: the outcome is stated and its measure is not.
	if next := interviewPage(t, dir, "/strategy/interview"); !strings.Contains(next, "How would you recognise that outcome") {
		t.Fatalf("the screen did not move on to the measure:\n%s", next)
	}
}

// A slot the screen does not write says where its answer goes: a screen that
// invented a row would bypass the validation the tree does on write.
func TestTheTreeInterviewNamesTheOperationForASlotItDoesNotWrite(t *testing.T) {
	dir := t.TempDir()
	tree := &strategy.Tree{
		Goal:          strategy.Goal{Statement: "ship the gate", Measure: "a blocked change is caught"},
		Opportunities: []strategy.Opportunity{{ID: "OPP-1", Statement: "nobody reads the diff"}},
	}
	if err := os.MkdirAll(filepath.Join(dir, "strategy"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := tree.Save(dir); err != nil {
		t.Fatal(err)
	}
	page := interviewPage(t, dir, "/strategy/interview")
	if !strings.Contains(page, "Which problem will you work on first") {
		t.Fatalf("the screen did not ask the choice:\n%s", page)
	}
	if strings.Contains(page, "<form") {
		t.Errorf("the screen drew a form for a slot it cannot write:\n%s", page)
	}
	if !strings.Contains(page, "facty strategy solution-create") {
		t.Errorf("the screen did not name the operation:\n%s", page)
	}
}

// The ontology's answers are the document's, and a checkout that never adopted
// one can still be asked: answering creates the document it is about.
func TestTheOntologyInterviewWritesTheDocument(t *testing.T) {
	dir := t.TempDir()
	page := interviewPage(t, dir, "/interview/ontology")
	if !strings.Contains(page, "Which paths hold the code") {
		t.Fatalf("the screen does not ask for the source tree:\n%s", page)
	}
	answerFormPost(t, dir, "/interview/ontology", "source.paths", "internal/**")
	onto, err := ontology.Load(filepath.Join(dir, ".facty", "ontology.json"))
	if err != nil {
		t.Fatalf("the answer wrote no document: %v", err)
	}
	if onto.Source.PathPattern != "internal/**" {
		t.Errorf("source pattern = %q", onto.Source.PathPattern)
	}
	if next := interviewPage(t, dir, "/interview/ontology"); strings.Contains(next, "Which paths hold the code") {
		t.Fatalf("the answered slot was asked again:\n%s", next)
	}
}

// A refusal comes back on the same screen with its reason beside the question:
// the question is still the one to answer.
func TestARefusedAnswerStaysOnTheQuestion(t *testing.T) {
	dir := t.TempDir()
	posted := answerFormPost(t, dir, "/strategy/interview", "slice.signal", "reviews:blocked")
	if posted.Code != http.StatusOK {
		t.Fatalf("a refusal answered %d", posted.Code)
	}
	body := posted.Body.String()
	if !strings.Contains(body, "What outcome does this project serve") {
		t.Errorf("the refusal lost the question:\n%s", body)
	}
	if !strings.Contains(body, "strategy") {
		t.Errorf("the refusal did not say why:\n%s", body)
	}
}

// interviewPage drives the handler for one screen.
func interviewPage(t *testing.T, dir, path string) string {
	t.Helper()
	handler, err := Handler(dir)
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, request(http.MethodGet, path))
	if recorder.Code != http.StatusOK {
		t.Fatalf("%s answered %d: %s", path, recorder.Code, recorder.Body.String())
	}
	return recorder.Body.String()
}

// answerFormPost posts one answer to a screen.
func answerFormPost(t *testing.T, dir, path, slot, value string) *httptest.ResponseRecorder {
	t.Helper()
	handler, err := Handler(dir)
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	form := url.Values{"slot": {slot}, "value": {value}}
	r := httptest.NewRequest(http.MethodPost, path, strings.NewReader(form.Encode()))
	r.Host = "localhost"
	r.Header.Set("Content-Type", "application/x-www-form-urlencoded")
	recorder := httptest.NewRecorder()
	handler.ServeHTTP(recorder, r)
	return recorder
}
