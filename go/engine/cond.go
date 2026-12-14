// Package engine probes two of the invariants the evaluation doc attributes to
// Rust's type system: exhaustive handling of condition variants, and a verdict
// that is byte-identical across runs.
package engine

import (
	"fmt"
	"regexp"
)

// Kind is the variant tag of a condition. Go has no sum types, so this is a
// string and nothing ties the constants below to the switch in Eval.
type Kind string

const (
	KindEquals  Kind = "equals"
	KindMatches Kind = "matches"
	KindAbsent  Kind = "absent"
)

// Cond is one condition of a rule's `when` list.
type Cond struct {
	Kind  Kind   `json:"kind"`
	Field string `json:"field"`
	Value string `json:"value"`
}

// Eval answers one condition against a fact set. The default branch is the
// probe: a kind this switch does not know reaches it at runtime, and the
// compiler raises nothing when a fourth constant is added.
func Eval(c Cond, facts map[string]string) (bool, error) {
	switch c.Kind {
	case KindEquals:
		value, ok := facts[c.Field]
		return ok && value == c.Value, nil
	case KindMatches:
		value, ok := facts[c.Field]
		if !ok {
			return false, nil
		}
		pattern, err := regexp.Compile(c.Value)
		if err != nil {
			return false, fmt.Errorf("bad pattern %q: %w", c.Value, err)
		}
		return pattern.MatchString(value), nil
	case KindAbsent:
		_, ok := facts[c.Field]
		return !ok, nil
	default:
		return false, fmt.Errorf("unknown condition kind %q", c.Kind)
	}
}
