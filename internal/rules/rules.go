// Package rules is what the index's facts say about a change.
//
// These read the facts the index produced and nothing else — no file is opened
// here and no model is asked. That is the point of materialising the index: a
// question about "is this tested" is a query over spans, imports and test files,
// and it can be replayed from the facts alone.
//
// What they may not do is conclude from silence. A rule that says "nothing
// tests this" has to know the index could see what it is missing, so the
// richness rules run first and an absence claim inherits their answer.
package rules

import (
	"fmt"
	"path"
	"strconv"
	"strings"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/index"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/ontology"
)

// reachedByMany is the point at which a change stops being reviewable alone.
const reachedByMany = 3

// reviewable are the symbol kinds a reader reviews: a package clause is a
// file, not a thing to read.
var reviewable = map[string]bool{"fn": true, "method": true, "struct": true, "interface": true}

// Findings is every finding the index supports for this change. No index built
// means no finding: "we did not look" is not "there is nothing there".
func Findings(diff string, built index.Index, onto *ontology.Ontology) []judgment.Finding {
	if count(built.Facts, "files") == 0 {
		return nil
	}
	findings := coverage(built)
	if unread(built) > 0 {
		// An absence claim over a partial index is unproven, so it is not made
		// at all: the richness finding above says why.
		return findings
	}
	touched := gate.TouchedLines(diff)
	findings = append(findings, untested(touched, built, onto)...)
	findings = append(findings, blastRadius(touched, built)...)
	return findings
}

// coverage is the index's own answer about whether it could see.
func coverage(built index.Index) []judgment.Finding {
	var findings []judgment.Finding
	if missing := unread(built); missing > 0 {
		findings = append(findings, judgment.Finding{
			Kind:   judgment.KindRichness,
			Claim:  "partial-index",
			Source: "index",
			Statement: fmt.Sprintf("%d file(s) could not be read, so nothing can be concluded "+
				"from what the index does not contain", missing),
		})
	}
	// A repository with no suite is not a repository whose changes are tested:
	// the difference between "the tests pass" and "there are no tests" is the
	// difference between a pass and unproven.
	if count(built.Facts, "test") == 0 {
		findings = append(findings, judgment.Finding{
			Kind:   judgment.KindRichness,
			Claim:  "no-suite",
			Source: "index",
			Statement: fmt.Sprintf("no test file was indexed among %d file(s), so whether this change "+
				"is tested is unknown rather than false", count(built.Facts, "files")),
		})
	}
	return findings
}

// untested is a changed symbol no test reaches. The reach comes from an import
// edge, not from a name looking similar: a test exercises a symbol when it
// imports the package that defines it. A name match would fire on `render` in
// one package and `render` in another.
func untested(touched []gate.Touched, built index.Index, onto *ontology.Ontology) []judgment.Finding {
	var findings []judgment.Finding
	for _, subject := range touchedSymbols(touched, built.Facts) {
		symbolPath := pathOf(subject)
		if symbolPath == "" {
			continue
		}
		if onto.Tests.Touches([]string{symbolPath}) || reachesTest(symbolPath, built.Facts) {
			continue
		}
		findings = append(findings, judgment.Finding{
			Kind:   judgment.KindSoft,
			Claim:  "untested-change",
			Source: "index",
			Statement: fmt.Sprintf("%s changed, and no test reaches it: nothing imports %s "+
				"or names the package it belongs to", subject, symbolPath),
		})
	}
	return findings
}

// blastRadius is a change to a symbol many files import: a reader cannot review
// it alone.
func blastRadius(touched []gate.Touched, built index.Index) []judgment.Finding {
	var findings []judgment.Finding
	for _, subject := range touchedSymbols(touched, built.Facts) {
		symbolPath := pathOf(subject)
		pkg := path.Dir(symbolPath)
		importers := 0
		for _, fact := range built.Facts {
			if fact.Predicate == "imports" && fact.ValueString != nil && *fact.ValueString == pkg {
				importers++
			}
		}
		if importers < reachedByMany {
			continue
		}
		findings = append(findings, judgment.Finding{
			Kind:   judgment.KindSoft,
			Claim:  "blast-radius",
			Source: "index",
			Statement: fmt.Sprintf("%s changed, and %d file(s) import %s: this needs a reader who "+
				"knows the callers", subject, importers, pkg),
		})
	}
	return findings
}

// touchedSymbols are the symbols whose span a patch's added lines fall inside.
func touchedSymbols(touched []gate.Touched, facts []model.Fact) []string {
	kinds := map[string]string{}
	for _, fact := range facts {
		if fact.Predicate == "kind" && fact.ValueString != nil {
			kinds[fact.Subject] = *fact.ValueString
		}
	}
	var out []string
	for _, file := range touched {
		for _, fact := range facts {
			if fact.Predicate != "span" || fact.ValueString == nil {
				continue
			}
			symbolPath, symbol, ok := strings.Cut(fact.Subject, ":")
			if !ok || symbolPath != file.Path {
				continue
			}
			start, end, ok := parseSpan(*fact.ValueString)
			if !ok || !file.Touches(start, end) {
				continue
			}
			if reviewable[kinds[fact.Subject]] {
				out = append(out, symbolPath+"#"+symbol)
			}
		}
	}
	return out
}

// reachesTest says whether any test file reaches the package the file is in.
//
// Two edges count. A test that imports the package reaches it — the Rust tree's
// edge. And in Go a test file in the same directory exercises its package
// without importing it at all: the test package is `lib` or `lib_test` beside
// the code. Missing that edge would call every Go package untested.
func reachesTest(symbolPath string, facts []model.Fact) bool {
	pkg := path.Dir(symbolPath)
	tests := map[string]bool{}
	for _, fact := range facts {
		if fact.Predicate == "test" {
			tests[fact.Subject] = true
			if path.Dir(fact.Subject) == pkg {
				return true
			}
		}
	}
	for _, fact := range facts {
		if fact.Predicate == "imports" && fact.ValueString != nil && *fact.ValueString == pkg {
			if tests[fact.Subject] {
				return true
			}
		}
	}
	return false
}

// pathOf is the file a `path#Symbol` subject names.
func pathOf(subject string) string {
	file, _, ok := strings.Cut(subject, "#")
	if !ok {
		return ""
	}
	return file
}

func parseSpan(value string) (int, int, bool) {
	start, rest, ok := strings.Cut(value, "-")
	if !ok {
		return 0, 0, false
	}
	first, err := strconv.Atoi(start)
	if err != nil {
		return 0, 0, false
	}
	second, err := strconv.Atoi(rest)
	if err != nil {
		return 0, 0, false
	}
	return first, second, true
}

// count is how many facts a predicate has. The census counts its own in a
// value; a `test` fact is one per file, so the count is the facts themselves.
func count(facts []model.Fact, predicate string) int {
	total := 0
	for _, fact := range facts {
		if fact.Predicate != predicate {
			continue
		}
		if fact.Subject == "census" && fact.ValueString != nil {
			if n, err := strconv.Atoi(*fact.ValueString); err == nil {
				return n
			}
		}
		total++
	}
	return total
}

func unread(built index.Index) int { return len(built.Census.Unread) }
