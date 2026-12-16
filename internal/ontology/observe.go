package ontology

import (
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// TopLevel is one directory of the tree and how much code and how many tests
// live under it.
type TopLevel struct {
	Name  string `json:"name"`
	Code  int    `json:"code"`
	Tests int    `json:"tests"`
}

// Marker is one file that says what the repository is built with.
type Marker struct {
	Kind string `json:"kind"`
	Path string `json:"path"`
}

// Observation is what a tree shows before any document exists: how much code,
// in what languages, where the tests are, which frameworks run them, which
// files carry the repository's own written conventions.
type Observation struct {
	Repo           string         `json:"repo"`
	Files          int            `json:"files"`
	CodeFiles      int            `json:"codeFiles"`
	TestFiles      int            `json:"testFiles"`
	Languages      map[string]int `json:"languages"`
	TopLevel       []TopLevel     `json:"topLevel"`
	TestFrameworks []string       `json:"testFrameworks"`
	Markers        []Marker       `json:"markers"`
	Conventions    []string       `json:"conventions"`
	HasGit         bool           `json:"hasGit"`
}

// conventionFiles are the names a repository's written rules travel under.
var conventionFiles = []string{
	"AGENTS.md", "CONTRIBUTING", "CONVENTIONS", "CODE_OF_CONDUCT",
	"SECURITY", "CODEOWNERS", "PULL_REQUEST_TEMPLATE", "ARCHITECTURE",
}

// markerFiles are the files that say what a repository is built with.
var markerFiles = [][2]string{
	{"python", "pyproject.toml"},
	{"python", "setup.py"},
	{"node", "package.json"},
	{"go", "go.mod"},
	{"rust", "Cargo.toml"},
	{"make", "Makefile"},
	{"docker", "Dockerfile"},
	{"github-actions", ".github/workflows"},
}

// Observe reads a tree and reports what it shows. Nothing is inferred: a file is
// counted or it is not.
func Observe(root string) (Observation, error) {
	absolute, err := filepath.Abs(root)
	if err != nil {
		return Observation{}, err
	}
	paths, err := walkPaths(absolute)
	if err != nil {
		return Observation{}, err
	}
	observation := Observation{
		Repo: filepath.Base(absolute), Files: len(paths),
		Languages: map[string]int{}, TopLevel: []TopLevel{},
		TestFrameworks: []string{}, Markers: []Marker{}, Conventions: []string{},
	}
	counted := map[string]*TopLevel{}
	for _, path := range paths {
		suffix := extension(path)
		if suffix == "" {
			continue
		}
		observation.CodeFiles++
		observation.Languages[suffix]++
		top, _, nested := strings.Cut(path, "/")
		if !nested {
			continue
		}
		entry, ok := counted[top]
		if !ok {
			entry = &TopLevel{Name: top}
			counted[top] = entry
		}
		if isTestPath(path) {
			entry.Tests++
			observation.TestFiles++
		} else {
			entry.Code++
		}
	}
	for _, entry := range counted {
		observation.TopLevel = append(observation.TopLevel, *entry)
	}
	sort.Slice(observation.TopLevel, func(i, j int) bool {
		left, right := observation.TopLevel[i], observation.TopLevel[j]
		if left.Code+left.Tests != right.Code+right.Tests {
			return left.Code+left.Tests > right.Code+right.Tests
		}
		return left.Name < right.Name
	})
	observation.TestFrameworks = frameworksIn(paths)
	observation.Markers = markersIn(paths)
	observation.Conventions = conventionsIn(paths)
	if _, err := os.Stat(filepath.Join(absolute, ".git")); err == nil {
		observation.HasGit = true
	}
	return observation, nil
}

// frameworksIn is the test runners the shapes of the test files name.
func frameworksIn(paths []string) []string {
	found := map[string]bool{}
	for _, path := range paths {
		if !isTestPath(path) {
			continue
		}
		switch {
		case strings.HasSuffix(path, ".py"):
			found["pytest"] = true
		case strings.Contains(path, ".test."), strings.Contains(path, ".spec."):
			found["mocha/jest"] = true
		case strings.HasSuffix(path, "_test.go"):
			found["go test"] = true
		case strings.HasSuffix(path, ".rs"):
			found["cargo test"] = true
		}
	}
	out := make([]string, 0, len(found))
	for name := range found {
		out = append(out, name)
	}
	sort.Strings(out)
	return out
}

// markersIn is the build files the tree holds.
func markersIn(paths []string) []Marker {
	out := []Marker{}
	for _, marker := range markerFiles {
		for _, path := range paths {
			if path == marker[1] || strings.HasPrefix(path, marker[1]+"/") {
				out = append(out, Marker{Kind: marker[0], Path: marker[1]})
				break
			}
		}
	}
	return out
}

// conventionsIn is the files a repository's written rules travel under.
func conventionsIn(paths []string) []string {
	out := []string{}
	for _, path := range paths {
		if isTestPath(path) {
			continue
		}
		name := path
		if slash := strings.LastIndex(path, "/"); slash >= 0 {
			name = path[slash+1:]
		}
		upper := strings.ToUpper(name)
		for _, convention := range conventionFiles {
			if strings.Contains(upper, strings.ToUpper(convention)) {
				out = append(out, path)
				break
			}
		}
	}
	sort.Strings(out)
	return out
}

// Drift is how a document diverges from what the tree now shows. An empty
// report means the document still describes the repository; anything else is
// the re-discovery prompt, produced as the repository evolves.
type Drift struct {
	// UnmatchedCode is code outside every tree the document knows.
	UnmatchedCode []string `json:"unmatchedCode"`
	// UnmatchedTests is a test the document does not place.
	UnmatchedTests []string `json:"unmatchedTests"`
	// MissingLiterals is a name the document claims that the tree no longer holds.
	MissingLiterals []string `json:"missingLiterals"`
	// NewTopLevel is a top-level directory no pattern names.
	NewTopLevel []string `json:"newTopLevel"`
}

// Empty says whether the document still describes the tree.
func (d Drift) Empty() bool {
	return len(d.UnmatchedCode) == 0 && len(d.UnmatchedTests) == 0 &&
		len(d.MissingLiterals) == 0 && len(d.NewTopLevel) == 0
}

// ReportDrift reads the tree and says where a document has stopped describing
// it.
func ReportDrift(onto *Ontology, root string) (Drift, error) {
	absolute, err := filepath.Abs(root)
	if err != nil {
		return Drift{}, err
	}
	paths, err := walkPaths(absolute)
	if err != nil {
		return Drift{}, err
	}
	report := Drift{
		UnmatchedCode: []string{}, UnmatchedTests: []string{},
		MissingLiterals: []string{}, NewTopLevel: []string{},
	}
	tops := map[string]bool{}
	for _, path := range paths {
		if extension(path) == "" {
			continue
		}
		if isTestPath(path) {
			if !onto.Tests.Touches([]string{path}) {
				report.UnmatchedTests = append(report.UnmatchedTests, path)
			}
		} else if !onto.Knows(path) {
			// samples, tools and fixtures are known trees; code outside all of
			// them is what drift is about.
			report.UnmatchedCode = append(report.UnmatchedCode, path)
		}
		if top, _, nested := strings.Cut(path, "/"); nested {
			tops[top] = true
		}
	}
	known := []string{onto.Source.PathPattern, onto.Tests.PathPattern}
	known = append(known, onto.Tests.ExtraPatterns...)
	known = append(known, onto.Other...)
	for top := range tops {
		named := false
		for _, pattern := range known {
			if namesTop(pattern, top) {
				named = true
				break
			}
		}
		if !named {
			report.NewTopLevel = append(report.NewTopLevel, top)
		}
	}
	joined := strings.Join(known, " ")
	for _, pattern := range onto.Config.PathPatterns {
		if strings.Contains(pattern, "*") || strings.Contains(joined, pattern) {
			continue
		}
		if !contains(paths, pattern) {
			report.MissingLiterals = append(report.MissingLiterals, pattern)
		}
	}
	sort.Strings(report.UnmatchedCode)
	sort.Strings(report.UnmatchedTests)
	sort.Strings(report.NewTopLevel)
	sort.Strings(report.MissingLiterals)
	return report, nil
}

// namesTop says whether a brace-expanded pattern names one directory as a root.
func namesTop(pattern, top string) bool {
	for _, segment := range strings.FieldsFunc(pattern, func(r rune) bool {
		return r == '/' || r == '{' || r == '}' || r == ','
	}) {
		if segment == top {
			return true
		}
	}
	return false
}
