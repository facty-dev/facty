package interview

import (
	"facty.dev/facty/internal/engine"
	"facty.dev/facty/internal/model"
)

// slotSubject is what the interview asks about: one artifact, its slots.
const slotSubject = "artifact"

// slotFact is one `slot` fact: `<open|answered>:<slot>`.
//
// The negative is data. Conditions compare one subject, predicate and value and
// there is no negation, so no rule can say "this slot is empty". The caller
// states it instead, and the rule reads entirely positive. Putting the
// statement in the facts rather than in control flow is the pattern rule 13
// records.
func slotFact(value string) model.Fact {
	text := value
	return model.Fact{ID: value, Subject: slotSubject, Predicate: "slot", ValueString: &text}
}

func slotCondition(value string) model.Condition {
	text := value
	return model.Condition{Subject: slotSubject, Predicate: "slot", ValueString: &text}
}

// truth is the pointer a boolean and a number need in the artifact model.
func truth(value bool) *bool { return &value }

func number(value float64) *float64 { return &value }

// FirstUnanswered is the first question whose prerequisites are answered and
// whose slot is still empty, decided by the engine.
//
// One rule per row says an open slot whose prerequisites are answered opens that
// question; the engine forward-chains them and ranks what it opened by priority,
// which is the row's index. So the table's order is the order among the
// questions whose prerequisites are met, and adding a question is adding a row.
func FirstUnanswered(table []Question, answered []string) (Question, bool) {
	pack := engine.Pack{}
	state := engine.NewState()
	var facts []model.Fact
	for _, slot := range answered {
		facts = append(facts, slotFact("answered:"+slot))
	}
	for index, question := range table {
		if has(answered, question.Slot) {
			continue
		}
		facts = append(facts, slotFact("open:"+question.Slot))
		when := []model.Condition{slotCondition("open:" + question.Slot)}
		for _, required := range question.Requires {
			when = append(when, slotCondition("answered:"+required))
		}
		then := []model.Action{{
			Op: "open",
			Question: &model.Question{
				ID:        question.Slot,
				Slot:      question.Slot,
				Text:      question.Asks,
				Mandatory: truth(true),
				Priority:  number(float64(index)),
			},
		}}
		pack.Rules = append(pack.Rules, model.Rule{
			ID:   "ask-" + question.Slot,
			When: &when,
			Then: &then,
		})
	}
	state.InsertFacts(facts)
	run := engine.RunPhase(pack, state, "interview", "ask")
	if len(run.Questions) == 0 {
		return Question{}, false
	}
	return find(table, run.Questions[0].Slot)
}
