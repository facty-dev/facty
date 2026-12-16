package serve

import (
	"net/http"
	"net/http/httptest"
	"path/filepath"
	"strings"
	"testing"
)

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
