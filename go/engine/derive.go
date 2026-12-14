package engine

import (
	"sort"
	"strings"
)

// Fact is the input a derivation reads.
type Fact struct {
	ID    string
	Value string
}

// Derivation is one line of the trace: a fact and the rule that produced it.
type Derivation struct {
	Fact string
	Rule string
}

// Derive collects derivations into a map, which is how a forward chaining engine
// naturally accumulates them: keyed by fact, deduplicated as it goes.
func Derive(facts []Fact) map[string]Derivation {
	out := make(map[string]Derivation, len(facts))
	for _, fact := range facts {
		out[fact.ID] = Derivation{Fact: fact.ID, Rule: "r-" + fact.Value}
	}
	return out
}

// RenderUnsorted walks the map. Go randomises map iteration order on purpose, so
// two calls over the same derivation set produce different bytes.
func RenderUnsorted(derived map[string]Derivation) string {
	var builder strings.Builder
	for _, derivation := range derived {
		builder.WriteString(derivation.Fact)
		builder.WriteString(" <- ")
		builder.WriteString(derivation.Rule)
		builder.WriteString("\n")
	}
	return builder.String()
}

// RenderSorted is what a byte-identical verdict actually requires: a total order
// the code chooses, not one the runtime chooses for it.
func RenderSorted(derived map[string]Derivation) string {
	keys := make([]string, 0, len(derived))
	for key := range derived {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	var builder strings.Builder
	for _, key := range keys {
		derivation := derived[key]
		builder.WriteString(derivation.Fact)
		builder.WriteString(" <- ")
		builder.WriteString(derivation.Rule)
		builder.WriteString("\n")
	}
	return builder.String()
}
