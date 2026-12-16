// Package gate is the review gate: what a changeset obliges, decided by
// mechanical facts first and by a reading only where a reading is needed.
package gate

import (
	"regexp"
	"strings"

	"facty.dev/facty/internal/ontology"
)

var (
	blockRe = regexp.MustCompile(`(?m)^diff --git a/\S+ b`)
	pathRe  = regexp.MustCompile(`^diff --git a/\S+ b/(\S+)$`)

	// The four shapes the test-file scan needs. Two things kept `#[test]` from
	// ever matching: a diff puts `+` before the attribute, and there is no word
	// boundary between two non-word characters, so `\b#` could not match; and
	// the line after the attribute also starts with `+`, so the trailing class
	// saw a `+` where it wanted a name. Both are allowed for here.
	scaffoldRe = regexp.MustCompile(`(?:\b(QUnit\.test|assert\.expect|testIframe|QUnit\.module|describe\(|it\(|test\(|def\s+test_|class\s+Test|@pytest\.mark|@pytest\.fixture|func\s+Test\w*\s*\(|t\.Run\(|mod\s+tests)|#\[(?:tokio::)?test\])\s*\+?\s*[(\w:]`)
	commentRe  = regexp.MustCompile(`^\s*(//|/\*|\*|#)`)
	funcRe     = regexp.MustCompile(`function\s*\(|=>\s*\{`)
	dataRe     = regexp.MustCompile(`^\s*[\w$.]+\s*:\s*`)
)

// HollowStats is what a test-bearing diff adds, and how much of it could fail.
type HollowStats struct {
	TestFiles       int
	AddedTestLines  int
	AddedTestAny    int
	TestDeletions   int
	AssertionCalls  int
	DataEntries     int
	TestScaffolding int
}

// HollowTest counts what a test-bearing diff adds, and how much of it could
// ever be wrong. Hollow means tests were touched and nothing in them could fail.
func HollowTest(diff string, onto *ontology.Ontology) HollowStats {
	var stats HollowStats
	for _, block := range testBlocks(diff) {
		countTestBlock(block, onto, &stats)
	}
	return stats
}

// testBlocks is the diff split at each file header.
func testBlocks(diff string) []string {
	bounds := blockRe.FindAllStringIndex(diff, -1)
	if len(bounds) == 0 {
		return nil
	}
	starts := make([]int, 0, len(bounds))
	for _, b := range bounds {
		starts = append(starts, b[0])
	}
	starts = append(starts, len(diff))
	blocks := make([]string, 0, len(starts)-1)
	for i := 0; i+1 < len(starts); i++ {
		blocks = append(blocks, diff[starts[i]:starts[i+1]])
	}
	return blocks
}

// countTestBlock is one file's worth of diff. A file the ontology does not call
// a test tree is not this rule's business.
func countTestBlock(block string, onto *ontology.Ontology, stats *HollowStats) {
	firstLine := block
	if at := strings.IndexByte(block, '\n'); at >= 0 {
		firstLine = block[:at]
	}
	filePath := ""
	if m := pathRe.FindStringSubmatch(firstLine); m != nil {
		filePath = m[1]
	}
	if !onto.Tests.Touches([]string{filePath}) {
		return
	}
	stats.TestFiles++
	if scaffoldRe.MatchString(block) {
		stats.TestScaffolding++
	}
	for _, line := range strings.Split(block, "\n") {
		countTestLine(line, onto, stats)
	}
}

// countTestLine is one diff line: a removal, or an addition that may carry an
// assertion.
func countTestLine(line string, onto *ontology.Ontology, stats *HollowStats) {
	if strings.HasPrefix(line, "-") && !strings.HasPrefix(line, "---") {
		stats.TestDeletions++
		return
	}
	if !strings.HasPrefix(line, "+") || strings.HasPrefix(line, "+++") {
		return
	}
	body := line[1:]
	if strings.TrimSpace(body) != "" {
		stats.AddedTestAny++
	}
	if isBoilerplate(body) {
		return
	}
	stats.AddedTestLines++
	for _, token := range onto.Tests.AssertionTokens {
		if strings.Contains(body, token) {
			stats.AssertionCalls++
			break
		}
	}
	if found := dataRe.FindString(body); found != "" && startsAValue(body[len(found):]) {
		stats.DataEntries++
	}
}

// isBoilerplate is a line that declares a test rather than asserting in one, or
// is blank.
func isBoilerplate(body string) bool {
	return commentRe.MatchString(body) ||
		funcRe.MatchString(body) ||
		scaffoldRe.MatchString(body) ||
		strings.TrimSpace(body) == ""
}

// startsAValue says whether what follows `key:` looks like a value rather than
// a function.
func startsAValue(rest string) bool {
	if strings.HasPrefix(rest, "function") {
		return false
	}
	if rest == "" {
		return false
	}
	switch rest[0] {
	case '[', '{':
		return true
	}
	c := rest[0]
	return c == '!' || c == '_' || (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')
}

// DiffPaths is every path the patch touches, in the order it meets them.
func DiffPaths(diff string) []string {
	var paths []string
	for _, line := range strings.Split(diff, "\n") {
		if m := pathRe.FindStringSubmatch(line); m != nil {
			paths = append(paths, m[1])
		}
	}
	return paths
}
