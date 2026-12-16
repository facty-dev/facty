package questions

import (
	"testing"

	"facty.dev/facty/internal/judgment"
)

// An unevaluated claim raises one question, and the question says what would
// settle it — the registry's falsifier, not prose invented here.
func TestAnUnevaluatedClaimRaisesOneQuestion(t *testing.T) {
	decision := &judgment.Decision{Checks: []judgment.Check{
		{Rule: "description-mismatch", Evaluated: false, Detail: "no API key, so the description was not read"},
	}}
	raised := RaisedBy(decision, "2026-12-15T06:00:00Z")
	if len(raised) != 1 {
		t.Fatalf("raised %d questions: %+v", len(raised), raised)
	}
	question := raised[0]
	if question.Claim != "description-mismatch" || question.Status != Open {
		t.Errorf("question = %+v", question)
	}
	if question.Text != "Description matches the diff" {
		t.Errorf("text = %q", question.Text)
	}
	if question.Sentence() == "" || !question.WantsAPerson() {
		t.Errorf("the question is not one a person can act on: %+v", question)
	}
}

// A claim that held asks nothing: there is nothing left to ask.
func TestASettledClaimRaisesNoQuestion(t *testing.T) {
	decision := &judgment.Decision{Checks: []judgment.Check{
		{Rule: "description-mismatch", Evaluated: true, Detail: "description matches the diff"},
	}}
	if raised := RaisedBy(decision, "2026-12-15T06:00:00Z"); len(raised) != 0 {
		t.Fatalf("a settled claim raised %+v", raised)
	}
}

// The same claim on two decisions is one question, not two: the id is derived
// from the claim.
func TestTheSameClaimIsOneQuestion(t *testing.T) {
	decision := &judgment.Decision{
		Checks: []judgment.Check{{Rule: "hollow-test"}},
		Findings: []judgment.Finding{
			{Claim: "Tests have real assertions"},
		},
	}
	raised := RaisedBy(decision, "2026-12-15T06:00:00Z")
	if len(raised) != 1 {
		t.Fatalf("a finding and a check on one claim raised %d questions: %+v", len(raised), raised)
	}
	if raised[0].ID != "q:hollow-test" {
		t.Errorf("id = %q, want the claim's slug", raised[0].ID)
	}
}

// An answer becomes a fact that names who gave it, and a decline settles
// nothing: a decline is visible, not missing.
func TestAnAnswerBecomesAFactAndADeclineSettlesNothing(t *testing.T) {
	question := Raised("description-mismatch", "2026-12-15T06:00:00Z")
	settled := question.Settled(true, "the body says which files change", "chart", "2026-12-15T07:00:00Z")
	fact, ok := settled.Fact()
	if !ok {
		t.Fatal("an answered question produced no fact")
	}
	if fact.Subject != "description-mismatch" || fact.Predicate != "settles" {
		t.Errorf("fact = %+v", fact)
	}
	if fact.ValueBool == nil || !*fact.ValueBool {
		t.Errorf("the answer is not the boolean that settles the claim: %+v", fact.ValueBool)
	}
	if fact.Source == nil || *fact.Source != "answered by chart" {
		t.Errorf("the fact does not name the person: %v", fact.Source)
	}
	if settled.WantsAPerson() {
		t.Error("an answered question still wants a person")
	}
	declined := question.DeclinedBy("the diff is generated", "2026-12-15T07:00:00Z")
	if declined.Status != Declined || declined.DeclinedBecause == "" {
		t.Errorf("decline = %+v", declined)
	}
	if _, ok := declined.Fact(); ok {
		t.Error("a decline produced a fact, so it settled something")
	}
}

// The queue is the record: a question written is a question read back, and the
// waiting list is the ones that still want a person.
func TestTheQueueReadsBackAndWaitingIsTheUnsettled(t *testing.T) {
	root := t.TempDir()
	open := Raised("hollow-test", "2026-12-15T06:00:00Z")
	answered := Raised("description-mismatch", "2026-12-15T06:00:00Z").
		Settled(false, "the tests assert", "chart", "2026-12-15T07:00:00Z")
	for _, question := range []Question{open, answered} {
		if err := Save(root, question); err != nil {
			t.Fatalf("save: %v", err)
		}
	}
	listed := List(root)
	if len(listed) != 2 {
		t.Fatalf("the queue holds %d questions: %+v", len(listed), listed)
	}
	waiting := Waiting(root)
	if len(waiting) != 1 || waiting[0].ID != open.ID {
		t.Fatalf("waiting = %+v, want only the open one", waiting)
	}
	loaded, err := Load(root, open.ID)
	if err != nil {
		t.Fatalf("load: %v", err)
	}
	if loaded.Claim != open.Claim || loaded.Status != Open {
		t.Errorf("the question read back as %+v", loaded)
	}
	if _, err := Load(root, "q:nothing-raised-this"); err == nil {
		t.Error("a question nobody raised was loaded")
	}
}
