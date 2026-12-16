// Package questions is what the gate could not settle, put to a person who can.
//
// A claim whose falsifier nobody evaluated is `unproven`, and `unproven` is a
// refusal to pretend rather than an answer. The step it needs is a question —
// one claim, one audience, and a stated answer. A gate that can only say "I
// could not read this" is a linter with good manners; a gate where a person can
// settle the claim and be named for it is the loop the architecture is built
// around. So an answer becomes a fact with a source, and the next decision reads
// it the way it reads a measurement.
package questions

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/reasons"
)

// Status is where a question is in its life.
//
//	open ──▶ asked ──▶ answered
//	           │  ├──▶ declined   (a person said no, and said why)
//	           │  └──▶ superseded (a later decision asked again)
//	           └─────▶ expired    (nobody came)
type Status string

// The states a question moves through.
const (
	// Open is raised and not yet put to anybody: it sits in the inbox unread.
	Open Status = "open"
	// Asked is somebody having been told it is theirs.
	Asked Status = "asked"
	// Answered is an answer that is now a fact.
	Answered Status = "answered"
	// Declined is a person saying it cannot be answered, and saying why. Visible,
	// not missing.
	Declined Status = "declined"
	// Superseded is a later decision asking the same question again.
	Superseded Status = "superseded"
	// Expired is nobody coming. A question that expired is not a pass.
	Expired Status = "expired"
)

// WantsAPerson says whether this question still needs somebody. An answered or
// declined question is settled: it stays on the page and stops appearing in the
// queue.
func (s Status) WantsAPerson() bool { return s == Open || s == Asked }

// Answer is what a person said, and that it was them.
type Answer struct {
	// Held is whether the claim held: true means the condition was satisfied.
	Held bool `json:"held"`
	// Because is what they said, in their own words, ideally with the evidence.
	Because string `json:"because"`
	By      string `json:"by"`
	At      string `json:"at"`
}

// Question is one claim the gate could not settle, put to a person.
//
// ID is derived from the claim, so the same question about the same change is
// one question: asking again is a `superseded` link rather than a duplicate.
type Question struct {
	ID string `json:"id"`
	// Claim is the slug the question is about, which is what the answer settles.
	Claim string `json:"claim"`
	// Text is the claim in the words a person reads: the registry's condition.
	Text string `json:"text"`
	// Falsifier is what would settle it, in evidence terms.
	Falsifier string `json:"falsifier"`
	Status    Status `json:"status"`
	// RaisedBy is who or what raised it: the gate, the model, a person.
	RaisedBy string `json:"raisedBy"`
	At       string `json:"at"`
	// Answer is the answer, when there is one. Absent while open.
	Answer *Answer `json:"answer,omitempty"`
	// DeclinedBecause is why a person declined. Required for a decline, which is
	// what makes it visible rather than a silence.
	DeclinedBecause string `json:"declinedBecause,omitempty"`
}

// Slug is a claim name as a filename can hold it: lowercase, and only what a
// path may carry.
func Slug(claim string) string {
	var out strings.Builder
	for _, character := range strings.ToLower(claim) {
		switch {
		case character >= 'a' && character <= 'z', character >= '0' && character <= '9', character == '-':
			out.WriteRune(character)
		default:
			out.WriteRune('-')
		}
	}
	return strings.Trim(out.String(), "-")
}

// ID is the name a question is known by, derived from its claim.
func ID(claim string) string { return "q:" + Slug(claim) }

// Raised is the question a claim the gate could not settle becomes.
func Raised(claim, at string) Question {
	return Question{
		ID:        ID(claim),
		Claim:     claim,
		Text:      reasons.Condition(claim),
		Falsifier: reasons.Falsifier(claim),
		Status:    Open,
		RaisedBy:  "gate",
		At:        at,
	}
}

// Sentence is the question as a person reads it: the claim, and what would
// settle it.
func (q Question) Sentence() string {
	if q.Falsifier == "" {
		return fmt.Sprintf("Could you settle whether %s?", lowerFirst(q.Text))
	}
	return fmt.Sprintf("Could you settle whether %s? It would take %s.", lowerFirst(q.Text), q.Falsifier)
}

// WantsAPerson says whether a person can still do anything about it.
func (q Question) WantsAPerson() bool { return q.Status.WantsAPerson() }

// Settled is the question with the answer that settles it, which becomes a fact.
func (q Question) Settled(held bool, because, by, at string) Question {
	q.Status = Answered
	q.Answer = &Answer{Held: held, Because: because, By: by, At: at}
	q.DeclinedBecause = ""
	return q
}

// DeclinedBy is a different state and not an empty answer: "nobody could check"
// is a result a reader needs, and hiding it behind an absent field is how a
// queue grows a hole nobody can see.
func (q Question) DeclinedBy(because, at string) Question {
	q.Status = Declined
	q.DeclinedBecause = because
	q.Answer = nil
	q.At = at
	return q
}

// Fact is the question as the next decision reads it: `settles(claim)` with the
// answer, a source that names the person, and confidence 1.0 because a person
// said it rather than a model guessing it.
//
// A declined question produces no fact, which is the point — a decline settles
// nothing.
func (q Question) Fact() (model.Fact, bool) {
	if q.Answer == nil || q.Status != Answered {
		return model.Fact{}, false
	}
	held := q.Answer.Held
	said := "answered by " + q.Answer.By
	if q.Answer.Because != "" {
		said += ": " + q.Answer.Because
	}
	source := "answered by " + q.Answer.By
	at := q.Answer.At
	return model.Fact{
		Type:        "answer",
		ID:          "answer:" + Slug(q.Claim),
		Subject:     q.Claim,
		Predicate:   "settles",
		ValueBool:   &held,
		ValueString: &said,
		Confidence:  number(1.0),
		Source:      &source,
		ObservedAt:  &at,
	}, true
}

// RaisedBy is the questions one decision leaves behind.
//
// A claim nobody evaluated is a question, and so is a richness finding: both
// say the same thing — the evidence could not carry the claim — and both need a
// person. A claim that held asks nothing, because there is nothing left to ask.
func RaisedBy(decision *judgment.Decision, at string) []Question {
	var out []Question
	for _, check := range decision.Checks {
		if check.Evaluated {
			continue
		}
		out = append(out, Raised(claimOf(check.Rule), at))
	}
	for _, finding := range decision.Findings {
		if finding.Claim == "" {
			continue
		}
		out = append(out, Raised(claimOf(finding.Claim), at))
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ID < out[j].ID })
	unique := out[:0]
	for i, question := range out {
		if i > 0 && question.ID == out[i-1].ID {
			continue
		}
		unique = append(unique, question)
	}
	return unique
}

// claimOf is the slug behind a claim, so an answer keyed on one decision settles
// the same claim in the next.
func claimOf(claim string) string {
	for _, slug := range reasons.Slugs() {
		if reasons.Condition(slug) == claim {
			return slug
		}
	}
	return claim
}

// ── the queue on disk ───────────────────────────────────────────────────────

// Dir is where the queue lives, relative to a checkout.
func Dir(root string) string { return filepath.Join(root, ".facty", "questions") }

// Path is one question's file. The colon in an id is not a filename, so the
// slug carries the name.
func Path(root, id string) string {
	return filepath.Join(Dir(root), Slug(id)+".json")
}

// Save writes one question, in a fixed shape with a trailing newline.
func Save(root string, question Question) error {
	if err := os.MkdirAll(Dir(root), 0o755); err != nil {
		return fmt.Errorf("%s is not writable: %w", Dir(root), err)
	}
	raw, err := json.MarshalIndent(question, "", "  ")
	if err != nil {
		return err
	}
	path := Path(root, question.ID)
	if err := os.WriteFile(path, append(raw, '\n'), 0o644); err != nil {
		return fmt.Errorf("%s is not writable: %w", path, err)
	}
	return nil
}

// Load reads one question by id.
func Load(root, id string) (Question, error) {
	path := Path(root, id)
	raw, err := os.ReadFile(path)
	if err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return Question{}, fmt.Errorf("no question %s: read `facty inbox` for the queue", id)
		}
		return Question{}, fmt.Errorf("%s is not readable: %w", path, err)
	}
	var question Question
	if err := json.Unmarshal(raw, &question); err != nil {
		return Question{}, fmt.Errorf("%s is not a question: %w", path, err)
	}
	if question.Status == "" {
		question.Status = Open
	}
	return question, nil
}

// List reads the queue, in id order. A file that will not parse is skipped
// rather than reported as a question nobody raised.
func List(root string) []Question {
	entries, err := os.ReadDir(Dir(root))
	if err != nil {
		return nil
	}
	var out []Question
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".json") {
			continue
		}
		raw, err := os.ReadFile(filepath.Join(Dir(root), entry.Name()))
		if err != nil {
			continue
		}
		var question Question
		if err := json.Unmarshal(raw, &question); err != nil {
			continue
		}
		if question.Status == "" {
			question.Status = Open
		}
		out = append(out, question)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ID < out[j].ID })
	return out
}

// Waiting is the questions that still want a person, in id order.
func Waiting(root string) []Question {
	var out []Question
	for _, question := range List(root) {
		if question.WantsAPerson() {
			out = append(out, question)
		}
	}
	return out
}

func lowerFirst(text string) string {
	if text == "" {
		return ""
	}
	return strings.ToLower(text[:1]) + text[1:]
}

func number(value float64) *float64 { return &value }
