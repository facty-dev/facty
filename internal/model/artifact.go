package model

import (
	"errors"
	"fmt"
)

// Every optional field is a pointer, including the slices and the booleans.
//
// Two documents that mean different things must not decode to the same value:
// `{}` and `{"confidence":0}` carry different claims, and `{"evidenceFor":[]}`
// ("there is none") is not `{}` ("nobody stated"). A value field collapses each
// pair, and the ontology rule — a field that is absent is a field nobody
// stated — cannot survive that. The cost is a nil check in every reader, which
// is ceremony; the cost of the other shape is correctness.
//
// `@type` is the JSON-LD discriminator the packs carry. It is modelled on
// every type so a round trip cannot lose it, and so a document can say which
// shape it claims to be.

// Fact is one record of evidence: a claim about a subject, the predicate it
// holds, and where it came from.
type Fact struct {
	JSONType    string   `json:"@type"`
	ID          string   `json:"id"`
	Type        string   `json:"type,omitempty"`
	Subject     string   `json:"subject"`
	Predicate   string   `json:"predicate"`
	ValueBool   *bool    `json:"valueBool,omitempty"`
	ValueNum    *float64 `json:"valueNum,omitempty"`
	ValueString *string  `json:"valueString,omitempty"`
	Confidence  *float64 `json:"confidence,omitempty"`
	Source      *string  `json:"source,omitempty"`
	ObservedAt  *string  `json:"observedAt,omitempty"`
}

// FactTemplate is the fact a rule concludes: the same shape without the three
// fields only an observer can fill in.
type FactTemplate struct {
	JSONType    string   `json:"@type"`
	ID          string   `json:"id"`
	Type        string   `json:"type,omitempty"`
	Subject     string   `json:"subject"`
	Predicate   string   `json:"predicate"`
	ValueBool   *bool    `json:"valueBool,omitempty"`
	ValueNum    *float64 `json:"valueNum,omitempty"`
	ValueString *string  `json:"valueString,omitempty"`
	Confidence  *float64 `json:"confidence,omitempty"`
}

// Condition is one clause of a rule, a claim, a constraint or a question:
// this subject's predicate holds this value, or compares to that one.
type Condition struct {
	JSONType           string   `json:"@type"`
	Subject            string   `json:"subject,omitempty"`
	Predicate          string   `json:"predicate,omitempty"`
	ValueBool          *bool    `json:"valueBool,omitempty"`
	ValueNum           *float64 `json:"valueNum,omitempty"`
	ValueString        *string  `json:"valueString,omitempty"`
	Cmp                *string  `json:"cmp,omitempty"`
	CompareToSubject   *string  `json:"compareToSubject,omitempty"`
	CompareToPredicate *string  `json:"compareToPredicate,omitempty"`
	// ValueField names the column a comparison reads when the clause compares
	// against another fact rather than against a literal.
	ValueField *string `json:"valueField,omitempty"`
	// Var binds this clause to every other clause in the rule that names the
	// same variable: the two atoms join, which is what makes a recursive
	// relation expressible without function symbols (ADR-0029).
	Var *string `json:"var,omitempty"`
}

// Action is what a rule concludes when its conditions hold: something the
// engine may raise, derive or open.
type Action struct {
	JSONType   string        `json:"@type"`
	Op         string        `json:"op"`
	Hypotheses *[]string     `json:"hypotheses,omitempty"`
	Fact       *FactTemplate `json:"fact,omitempty"`
	Question   *Question     `json:"question,omitempty"`
}

// Rule is `when` these conditions hold, `then` these actions. The engine's unit.
type Rule struct {
	JSONType string       `json:"@type"`
	ID       string       `json:"id"`
	Version  string       `json:"version,omitempty"`
	Pack     string       `json:"pack,omitempty"`
	When     *[]Condition `json:"when,omitempty"`
	Then     *[]Action    `json:"then,omitempty"`
	Salience *float64     `json:"salience,omitempty"`
	// Label is what the rule concludes, in the words a person reads; an absent
	// label is a rule nobody wrote words for, never a guess.
	Label string `json:"label,omitempty"`
	// Because is why the rule holds, for the trace a reader follows.
	Because string `json:"because,omitempty"`
}

// Hypothesis is one explanation a case considers, with the claims it makes and
// the evidence both ways. `killer` names what would eliminate it; `horse_fate`
// records what happened to it.
type Hypothesis struct {
	JSONType            string       `json:"@type"`
	ID                  string       `json:"id"`
	Statement           string       `json:"statement"`
	Status              string       `json:"status,omitempty"`
	Prior               *float64     `json:"prior,omitempty"`
	Claims              *[]Condition `json:"claims,omitempty"`
	Mechanism           *string      `json:"mechanism,omitempty"`
	Killer              *string      `json:"killer,omitempty"`
	HorseFate           *string      `json:"horse_fate,omitempty"`
	EvidenceFor         *[]string    `json:"evidenceFor,omitempty"`
	EvidenceAgainst     *[]string    `json:"evidenceAgainst,omitempty"`
	DiscriminatingTests *[]string    `json:"discriminatingTests,omitempty"`
}

// Constraint prunes: when its conditions hold, the hypothesis is eliminated or
// supported. `field` names the field it reads, where the constraint is about
// one.
type Constraint struct {
	JSONType    string       `json:"@type"`
	ID          string       `json:"id"`
	Type        string       `json:"type,omitempty"`
	Hypothesis  string       `json:"hypothesis,omitempty"`
	Field       *string      `json:"field,omitempty"`
	ValueNum    *float64     `json:"valueNum,omitempty"`
	ValueString *string      `json:"valueString,omitempty"`
	When        *[]Condition `json:"when,omitempty"`
	Reason      *string      `json:"reason,omitempty"`
}

// Question is what the engine could not read, put to a person. Its lifecycle is
// open, asked, answered, declined, superseded, expired — and only a person may
// decline.
type Question struct {
	JSONType      string    `json:"@type"`
	ID            string    `json:"id"`
	Slot          string    `json:"slot,omitempty"`
	Text          string    `json:"text,omitempty"`
	Mandatory     *bool     `json:"mandatory,omitempty"`
	Priority      *float64  `json:"priority,omitempty"`
	Status        *string   `json:"status,omitempty"`
	RaisedBy      *string   `json:"raisedBy,omitempty"`
	Discriminates *[]string `json:"discriminates,omitempty"`
}

// Validate says what is wrong with a fact, in the words a person fixing it
// needs. One of the three value columns may be set, never two: a fact that is
// both true and 7 has no meaning the engine can act on.
func (f Fact) Validate() error {
	var set []string
	if f.ValueBool != nil {
		set = append(set, "valueBool")
	}
	if f.ValueNum != nil {
		set = append(set, "valueNum")
	}
	if f.ValueString != nil {
		set = append(set, "valueString")
	}
	if len(set) > 1 {
		return fmt.Errorf("fact %q states %d values (%s); a fact has one", f.ID, len(set), join(set))
	}
	if f.ID == "" {
		return errors.New("a fact with no id cannot be cited")
	}
	if f.Subject == "" || f.Predicate == "" {
		return fmt.Errorf("fact %q says nothing about a subject and predicate", f.ID)
	}
	return nil
}

func join(parts []string) string {
	out := ""
	for i, p := range parts {
		if i > 0 {
			out += ", "
		}
		out += p
	}
	return out
}
