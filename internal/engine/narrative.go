package engine

import (
	"fmt"
	"sort"
	"strconv"

	"facty.dev/facty/internal/model"
)

// Explanation is one line of the human-readable trace: a rule, what it
// concluded, why, and the facts it rested on.
type Explanation struct {
	Rule      string   `json:"rule"`
	Statement string   `json:"statement"`
	Because   string   `json:"because,omitempty"`
	Premises  []string `json:"premises"`
}

// Narrative is the derivation graph in causal order, in prose a person can read
// without knowing what a rule sheet looks like.
//
// Order is dependency depth, then derivation id: a conclusion always appears
// after the premises it rests on, and two runs over the same artifacts produce
// the same list.
func Narrative(pack Pack, state *State) []Explanation {
	type entry struct {
		depth int
		id    string
		line  Explanation
	}
	ids := make([]string, 0, len(state.Derivations))
	for id := range state.Derivations {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	memo := map[string]int{}
	entries := make([]entry, 0, len(ids))
	for _, id := range ids {
		derivation := state.Derivations[id]
		depth := derivationDepth(derivation.Fact, state, memo, map[string]bool{})
		statement := "rule " + derivation.Rule
		because := ""
		if rule := ruleByID(pack, derivation.Rule); rule != nil {
			if rule.Label != "" {
				statement = rule.Label
			}
			because = rule.Because
		}
		premises := make([]string, 0, len(derivation.Via))
		for _, premise := range derivation.Via {
			if fact, ok := state.Facts[premise]; ok {
				premises = append(premises, DescribeFact(fact))
			}
		}
		entries = append(entries, entry{depth: depth, id: id, line: Explanation{
			Rule: derivation.Rule, Statement: statement, Because: because, Premises: premises,
		}})
	}
	sort.SliceStable(entries, func(i, j int) bool {
		if entries[i].depth != entries[j].depth {
			return entries[i].depth < entries[j].depth
		}
		return entries[i].id < entries[j].id
	})
	out := make([]Explanation, 0, len(entries))
	for _, item := range entries {
		out = append(out, item.line)
	}
	return out
}

// derivationDepth is how far a fact sits from the raw evidence: evidence is 0, a
// conclusion resting on evidence is 1, and so on. A cycle returns 0 rather than
// looping.
func derivationDepth(factID string, state *State, memo map[string]int, seen map[string]bool) int {
	if depth, ok := memo[factID]; ok {
		return depth
	}
	if seen[factID] {
		return 0
	}
	seen[factID] = true
	defer delete(seen, factID)
	depth := 0
	for _, derivation := range state.Derivations {
		if derivation.Fact != factID {
			continue
		}
		deepest := 0
		for _, premise := range derivation.Via {
			if candidate := derivationDepth(premise, state, memo, seen); candidate > deepest {
				deepest = candidate
			}
		}
		depth = 1 + deepest
		break
	}
	memo[factID] = depth
	return depth
}

// ConditionDiagnosis is one condition of one rule and how many facts matched it.
type ConditionDiagnosis struct {
	Index     int    `json:"index"`
	Subject   string `json:"subject"`
	Predicate string `json:"predicate"`
	Matched   int    `json:"matched"`
}

// RuleDiagnosis is one rule and whether it fired, with its conditions counted.
type RuleDiagnosis struct {
	Rule       string               `json:"rule"`
	Fired      bool                 `json:"fired"`
	Conditions []ConditionDiagnosis `json:"conditions"`
}

// Diagnose is the near-miss reading: for every rule, how many facts matched each
// of its conditions.
//
// This is the feedback an authoring loop needs: "missing d3" says nothing;
// "condition 2 matched no facts" says why.
func Diagnose(pack Pack, state *State) []RuleDiagnosis {
	out := make([]RuleDiagnosis, 0, len(pack.Rules))
	for _, rule := range pack.Rules {
		conditions := make([]ConditionDiagnosis, 0, len(whenOf(rule)))
		fired := true
		for index, condition := range whenOf(rule) {
			matched := len(candidateIDs(condition, state))
			if matched == 0 {
				fired = false
			}
			conditions = append(conditions, ConditionDiagnosis{
				Index: index, Subject: condition.Subject,
				Predicate: condition.Predicate, Matched: matched,
			})
		}
		out = append(out, RuleDiagnosis{Rule: rule.ID, Fired: fired, Conditions: conditions})
	}
	return out
}

// DescribeFact is one fact as a sentence a person reads: subject, predicate, and
// the value when it has one.
func DescribeFact(fact model.Fact) string {
	value, ok := factValue(fact)
	if !ok {
		return fact.Subject + " " + fact.Predicate
	}
	return fact.Subject + " " + fact.Predicate + " " + renderValue(value)
}

func renderValue(given value) string {
	switch given.kind {
	case "valueString":
		return given.text
	case "valueBool":
		return strconv.FormatBool(given.flag)
	case "valueNum":
		return strconv.FormatFloat(given.num, 'f', -1, 64)
	}
	return fmt.Sprint(given)
}

func ruleByID(pack Pack, id string) *model.Rule {
	for i := range pack.Rules {
		if pack.Rules[i].ID == id {
			return &pack.Rules[i]
		}
	}
	return nil
}
