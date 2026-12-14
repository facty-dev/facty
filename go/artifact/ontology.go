// Package artifact probes the ontology rule that Go's type system does not give
// you for free: a field that is absent is a field nobody stated. Each optional
// field costs a pointer, and every reader costs a nil check.
package artifact

// NaiveOntology is the shape a Go programmer writes first. Two documents that
// mean different things decode to the same value, because a struct field cannot
// distinguish "not stated" from "stated as empty".
type NaiveOntology struct {
	Version string
	Runner  string
	Paths   []string
}

// Ontology keeps the distinction. The price is that every optional field is a
// pointer and no reader can use it without deciding what nil means.
type Ontology struct {
	Version string  `json:"version"`
	Runner  *string `json:"runner,omitempty"`
	Source  *Source `json:"source,omitempty"`
}

// Source is facty's source tree: paths, and whether anyone said what they are.
type Source struct {
	Paths []string `json:"paths"`
}

// KnowsTheShape reports whether the document states the three things a
// judgement needs, which is facty's own admission rule.
func (o Ontology) KnowsTheShape() bool {
	return o.Runner != nil && o.Source != nil && len(o.Source.Paths) > 0
}
