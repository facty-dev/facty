// Package ontology is what shape a repository is, and the document that states
// it.
//
// A field that is absent is a field nobody stated: every tree here is empty
// until a document fills it, and an empty source pattern claims no path rather
// than guessing a language. A document that guessed would make a repository
// look known.
package ontology

import (
	"encoding/json"
	"os"
	"path"
	"strings"
)

// SourceTree is where the code that behaves lives.
type SourceTree struct {
	PathPattern string `json:"path_pattern"`
	Language    string `json:"language"`
}

// TestTree is where the tests live and what an assertion looks like in this
// language. An empty assertion token list means the document did not say, and a
// test that asserts nothing is then a claim the gate cannot make.
type TestTree struct {
	PathPattern     string   `json:"path_pattern"`
	ExtraPatterns   []string `json:"extra_patterns"`
	Framework       string   `json:"framework"`
	AssertionTokens []string `json:"assertion_tokens"`
}

// ConfigTree is what is neither code nor test.
type ConfigTree struct {
	PathPatterns []string `json:"path_patterns"`
}

// Build is how the repository runs itself.
type Build struct {
	TestCommand string `json:"test_command,omitempty"`
}

// Ontology is the repository's document.
type Ontology struct {
	Version string     `json:"version,omitempty"`
	Repo    string     `json:"repo,omitempty"`
	Source  SourceTree `json:"source"`
	Tests   TestTree   `json:"tests"`
	Config  ConfigTree `json:"config"`
	Other   []string   `json:"other,omitempty"`
	Build   Build      `json:"build,omitempty"`
	// Dispositions is what this repository has decided a finding of each kind
	// obliges: note/soft/richness mapped to nothing, comment, ask or withhold.
	// Empty is the documented default, not a missing decision, and `hard`
	// cannot be moved — a falsified invariant is not a risk appetite.
	Dispositions map[string]string `json:"dispositions,omitempty"`
}

// DefaultDisposition is what a finding of each kind obliges when the document
// states nothing.
func DefaultDisposition(kind string) string {
	switch kind {
	case "hard":
		return "withhold"
	case "richness":
		return "ask"
	case "soft":
		return "comment"
	}
	return "nothing"
}

// Load reads a document from disk.
func Load(file string) (*Ontology, error) {
	raw, err := os.ReadFile(file)
	if err != nil {
		return nil, err
	}
	return FromJSON(raw)
}

// FromJSON reads a document already in memory.
func FromJSON(raw []byte) (*Ontology, error) {
	var onto Ontology
	if err := json.Unmarshal(raw, &onto); err != nil {
		return nil, err
	}
	return &onto, nil
}

// Touches says whether any changed path is source.
func (s SourceTree) Touches(paths []string) bool {
	return anyPath(paths, func(p string) bool { return GlobMatch(s.PathPattern, p) })
}

// Touches says whether any changed path sits in a test tree. A document that
// names no pattern claims no tests, so nothing touches it.
func (t TestTree) Touches(paths []string) bool {
	patterns := append([]string{t.PathPattern}, t.ExtraPatterns...)
	return anyPath(paths, func(p string) bool {
		for _, pattern := range patterns {
			if pattern != "" && GlobMatch(pattern, p) {
				return true
			}
		}
		return false
	})
}

// IsConfigOnly says whether every changed path is one this repository calls
// config.
func (c ConfigTree) IsConfigOnly(paths []string) bool {
	if len(paths) == 0 {
		return false
	}
	for _, p := range paths {
		matched := false
		for _, pattern := range c.PathPatterns {
			if GlobMatch(pattern, p) {
				matched = true
				break
			}
		}
		if !matched {
			return false
		}
	}
	return true
}

// Knows says whether any tree in this document claims the path.
func (o Ontology) Knows(p string) bool {
	if o.Source.Touches([]string{p}) || o.Tests.Touches([]string{p}) {
		return true
	}
	if o.Config.IsConfigOnly([]string{p}) {
		return true
	}
	for _, pattern := range o.Other {
		if GlobMatch(pattern, p) {
			return true
		}
	}
	return false
}

// KnowsTheShape is whether the document says enough to judge a change: the two
// trees and the runner.
func (o Ontology) KnowsTheShape() bool {
	return strings.TrimSpace(o.Source.PathPattern) != "" &&
		strings.TrimSpace(o.Tests.PathPattern) != "" &&
		strings.TrimSpace(o.Tests.Framework) != ""
}

func anyPath(paths []string, match func(string) bool) bool {
	for _, p := range paths {
		if match(p) {
			return true
		}
	}
	return false
}

// GlobMatch is path-aware: `**` crosses separators, `*` and `?` stay inside one
// segment, and braces are alternatives. That is what lets a document say both
// roots with one pattern.
func GlobMatch(pattern, p string) bool {
	if strings.TrimSpace(pattern) == "" {
		return false
	}
	for _, alternative := range expandBraces(pattern) {
		if matchOne(alternative, p) {
			return true
		}
	}
	return false
}

func expandBraces(pattern string) []string {
	open := strings.Index(pattern, "{")
	if open < 0 {
		return []string{pattern}
	}
	end := strings.Index(pattern[open:], "}")
	if end < 0 {
		return []string{pattern}
	}
	end += open
	head, tail := pattern[:open], pattern[end+1:]
	parts := strings.Split(pattern[open+1:end], ",")
	out := make([]string, 0, len(parts))
	for _, part := range parts {
		out = append(out, head+part+tail)
	}
	return out
}

// matchOne compares segment by segment, so a `*` cannot swallow a directory
// separator and a `**` can.
func matchOne(pattern, p string) bool {
	token, ok := firstPathToken(pattern)
	if !ok {
		return false
	}
	return matchSegments(strings.Split(token, "/"), strings.Split(p, "/"))
}

func matchSegments(pattern, segments []string) bool {
	if len(pattern) == 0 {
		return len(segments) == 0
	}
	if pattern[0] == "**" {
		for i := 0; i <= len(segments); i++ {
			if matchSegments(pattern[1:], segments[i:]) {
				return true
			}
		}
		return false
	}
	if len(segments) == 0 {
		return false
	}
	ok, err := path.Match(pattern[0], segments[0])
	if err != nil || !ok {
		return false
	}
	return matchSegments(pattern[1:], segments[1:])
}

// firstPathToken takes the first thing in a pattern that looks like a path. A
// condition written as prose ("src/** (plus the fixtures)") names its path
// first and explains itself after.
func firstPathToken(pattern string) (string, bool) {
	for _, junk := range []string{"(plus", "(unit", "(acceptance", "(with", "(when", "(but", "(and", "(or", "(if"} {
		if at := strings.Index(pattern, junk); at >= 0 {
			pattern = pattern[:at]
		}
	}
	if at := strings.Index(pattern, "("); at >= 0 {
		pattern = pattern[:at]
	}
	if at := strings.IndexAny(pattern, " \t"); at >= 0 {
		pattern = pattern[:at]
	}
	token := strings.TrimSpace(pattern)
	return token, token != ""
}

// Issue is one thing this document is missing or states inconsistently, in the
// words a person fixing it needs.
type Issue struct {
	Field  string
	Detail string
}

// Problems is soundness in one place: a pattern that cannot match, a runner
// that disagrees with the command that runs it, a document that says nothing
// about where the source lives. An empty list means the document says what it
// knows and nothing it says contradicts itself — not that it knows everything.
func (o Ontology) Problems() []Issue {
	var issues []Issue
	flag := func(field, detail string) {
		issues = append(issues, Issue{Field: field, Detail: detail})
	}
	if strings.TrimSpace(o.Repo) == "" {
		flag("repo", "nothing says which repository these conventions are for")
	}
	if strings.TrimSpace(o.Source.PathPattern) == "" {
		flag("source", "nothing says where the source lives, so no change can be called a source change")
	}
	if strings.TrimSpace(o.Tests.PathPattern) == "" {
		flag("tests", "nothing says where the tests live, so no change can be called a test change")
	}
	if strings.TrimSpace(o.Tests.Framework) == "" {
		flag("tests.framework", "no runner is named, and the command that runs the tests is what a loop executes")
	}
	if len(o.Tests.AssertionTokens) == 0 {
		flag("tests.assertion_tokens",
			"no assertion spelling is named, so a test that asserts nothing cannot be distinguished from one that does")
	}
	// A runner and a command that disagree mean one of them is wrong, and the
	// loop will execute the command.
	if command := strings.TrimSpace(o.Build.TestCommand); command != "" {
		framework := strings.TrimSpace(o.Tests.Framework)
		if framework != "" && !strings.Contains(strings.ToLower(command), strings.ToLower(framework)) {
			flag("build.test_command",
				"the command "+command+" does not run "+framework+", which is the runner the document names")
		}
	}
	return issues
}
