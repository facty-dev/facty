package ontology

import (
	"os"
	"path/filepath"
	"sort"
	"strings"
)

// codeExtensions are the files this reading treats as code, by suffix.
var codeExtensions = map[string]bool{
	"py": true, "js": true, "mjs": true, "cjs": true, "ts": true, "tsx": true,
	"jsx": true, "go": true, "rs": true, "java": true, "rb": true, "php": true,
	"cs": true, "kt": true, "swift": true, "c": true, "cc": true, "cpp": true,
	"h": true, "hpp": true,
}

// skipDirs are neither read nor reported: a build directory's contents are
// derived from the tree beside them, and a cache is not a layout decision.
var skipDirs = map[string]bool{
	".git": true, "target": true, "node_modules": true, ".venv": true,
	"venv": true, "dist": true, "build": true, ".cache": true, ".agentic": true,
	".facty": true, "__pycache__": true, ".pytest_cache": true, "coverage": true,
}

// testSegments are directory names that mean "tests live under here".
var testSegments = map[string]bool{
	"test": true, "tests": true, "spec": true, "__tests__": true, "js_tests": true,
}

// nonSourceDirs hold code that is not the library: examples, benchmarks, tooling.
// Leaving them out is what keeps a repository with 43 examples and 6 library
// files naming its library.
var nonSourceDirs = map[string]bool{
	"examples": true, "example": true, "samples": true, "sample": true,
	"benchmark": true, "benchmarks": true, "bench": true, "docs": true,
	"doc": true, "scripts": true, "tools": true, "test": true, "tests": true,
	"spec": true, "__tests__": true, "fixtures": true, "vendor": true,
	"third_party": true, "demo": true, "demos": true, "integration": true,
}

// nonTestDirs hold test-shaped code that is not a suite: sample applications.
var nonTestDirs = map[string]bool{
	"examples": true, "example": true, "samples": true, "sample": true,
	"benchmark": true, "benchmarks": true, "bench": true, "docs": true,
	"demo": true, "demos": true,
}

// Induce walks a checkout and returns the document that describes its shape:
// where the code lives, where the tests live, what language the repository is,
// and the tokens that mean "this test can fail" in each language it holds.
//
// It is a reading, not a decision. The same tree reads the same way twice
// (every list is sorted), and nothing here says what a finding obliges: that is
// a convention, and a convention enters the document through a person's edit.
func Induce(root string) (*Ontology, error) {
	absolute, err := filepath.Abs(root)
	if err != nil {
		return nil, err
	}
	paths, err := walkPaths(absolute)
	if err != nil {
		return nil, err
	}
	var code, tests, source []string
	for _, p := range paths {
		if extension(p) == "" {
			continue
		}
		code = append(code, p)
		if isTestPath(p) {
			tests = append(tests, p)
		} else {
			source = append(source, p)
		}
	}
	counts := countLanguages(code)
	language := languageOf(paths, counts)
	sourcePattern := patternFor(source, true)
	testPattern, testExtras := testPatternsFor(tests)
	config := configPatterns(paths)
	other := otherPatterns(paths, sourcePattern, testPattern, testExtras, config)
	return &Ontology{
		Version: "1",
		Repo:    filepath.Base(absolute),
		Source: SourceTree{
			PathPattern: sourcePattern,
			Language:    languageName(language),
		},
		Tests: TestTree{
			PathPattern:     testPattern,
			ExtraPatterns:   testExtras,
			Framework:       frameworkFor(language),
			AssertionTokens: assertionTokens(language, counts),
		},
		Config: ConfigTree{PathPatterns: config},
		Other:  other,
		Build:  Build{TestCommand: testCommandFor(language)},
	}, nil
}

// walkPaths lists every file under root as a slash-separated relative path,
// sorted so two walks agree byte for byte.
func walkPaths(root string) ([]string, error) {
	var out []string
	var visit func(dir string) error
	visit = func(dir string) error {
		entries, err := os.ReadDir(dir)
		if err != nil {
			return err
		}
		for _, entry := range entries {
			path := filepath.Join(dir, entry.Name())
			if entry.IsDir() {
				if skipDirs[entry.Name()] {
					continue
				}
				if err := visit(path); err != nil {
					return err
				}
				continue
			}
			relative, err := filepath.Rel(root, path)
			if err != nil {
				return err
			}
			out = append(out, filepath.ToSlash(relative))
		}
		return nil
	}
	if err := visit(root); err != nil {
		return nil, err
	}
	sort.Strings(out)
	return out, nil
}

// extension is the file's code suffix, or "" when the file is not code.
func extension(path string) string {
	dot := strings.LastIndex(path, ".")
	if dot < 0 {
		return ""
	}
	suffix := path[dot+1:]
	if !codeExtensions[suffix] {
		return ""
	}
	return suffix
}

// isTestPath says whether a path is a test by where it sits or by how it is
// named.
// isTestPath says whether a path is a test by how it is named or by where it
// sits.
//
// The name is asked first, and for Go the name is the whole answer: a Go test
// lives beside the code it tests as `*_test.go`, so a package that happens to be
// called `spec` is a package, not a test tree. The directory rule is for the
// layouts where a test tree is a place — `tests/`, `__tests__/`, `spec/`.
func isTestPath(path string) bool {
	segments := strings.Split(path, "/")
	name := segments[len(segments)-1]
	switch {
	case strings.HasPrefix(name, "test_"):
		return true
	case strings.HasSuffix(name, "_test.py"), strings.HasSuffix(name, "_test.go"),
		strings.HasSuffix(name, "_test.rs"):
		return true
	case strings.Contains(name, ".test."), strings.Contains(name, ".spec."):
		return true
	}
	if strings.HasSuffix(name, ".go") {
		return false
	}
	for i := len(segments) - 2; i >= 0; i-- {
		if testSegments[segments[i]] {
			return true
		}
	}
	return false
}

// countLanguages counts code files by suffix.
func countLanguages(code []string) map[string]int {
	counts := map[string]int{}
	for _, path := range code {
		counts[extension(path)]++
	}
	return counts
}

// languageOf is what the repository is, judged by its strongest signal rather
// than its loudest one: a manifest outranks a file count, because an engine
// beside a larger dashboard is still an engine's repository, and counting files
// once gave a Rust workspace the dashboard's assertion vocabulary.
func languageOf(paths []string, counts map[string]int) string {
	manifest, manifestCount := "", 0
	for _, candidate := range manifests {
		if !hasFile(paths, candidate.file) || counts[candidate.suffix] == 0 {
			continue
		}
		if counts[candidate.suffix] > manifestCount {
			manifest, manifestCount = candidate.suffix, counts[candidate.suffix]
		}
	}
	if manifest != "" {
		return manifest
	}
	best, bestCount := "", 0
	suffixes := make([]string, 0, len(counts))
	for suffix := range counts {
		suffixes = append(suffixes, suffix)
	}
	sort.Strings(suffixes)
	for _, suffix := range suffixes {
		if counts[suffix] > bestCount {
			best, bestCount = suffix, counts[suffix]
		}
	}
	if best == "" {
		return "js"
	}
	return best
}

// manifests are the files that state what a project is, and the language each
// one states.
var manifests = []struct {
	file   string
	suffix string
}{
	{"go.mod", "go"},
	{"Cargo.toml", "rs"},
	{"pyproject.toml", "py"},
	{"setup.py", "py"},
}

// hasFile says whether the tree holds a file of that name at its root.
func hasFile(paths []string, name string) bool {
	for _, path := range paths {
		if path == name {
			return true
		}
	}
	return false
}

// languageName is the word a person reads for a suffix.
func languageName(suffix string) string {
	switch suffix {
	case "py":
		return "python"
	case "go":
		return "go"
	case "rs":
		return "rust"
	case "":
		return ""
	}
	return "javascript"
}

// frameworkFor is the runner a language's tests are usually run by.
func frameworkFor(language string) string {
	switch language {
	case "py":
		return "pytest"
	case "go":
		return "go test"
	case "rs":
		return "cargo test"
	case "ts", "tsx":
		return "jest/vitest"
	}
	return "mocha"
}

// testCommandFor is the command that runs the named framework, where one
// obvious command contains the framework's name. Empty means nobody said: a
// document that guessed a command would be a document the loop runs wrong.
func testCommandFor(language string) string {
	switch language {
	case "py":
		return "pytest"
	case "go":
		return "go test ./..."
	case "rs":
		return "cargo test"
	}
	return ""
}

// assertionTokens are the spellings that mean "this test can fail", for the
// repository's language and for every other language the tree holds: a Go test
// beside a TypeScript test should lose neither vocabulary.
func assertionTokens(language string, counts map[string]int) []string {
	base := assertionsFor(language)
	tokens := append([]string{}, base...)
	suffixes := make([]string, 0, len(counts))
	for suffix := range counts {
		suffixes = append(suffixes, suffix)
	}
	sort.Strings(suffixes)
	for _, suffix := range suffixes {
		for _, token := range assertionsFor(suffix) {
			if !contains(tokens, token) {
				tokens = append(tokens, token)
			}
		}
	}
	return tokens
}

// assertionsFor is one language's assertion vocabulary. A suffix that names no
// known vocabulary contributes nothing, rather than a guess.
func assertionsFor(language string) []string {
	switch language {
	case "py":
		return []string{"assert ", "assert(", "pytest.raises", "self.assert"}
	case "go":
		return []string{"t.Errorf", "t.Fatalf", "t.Fatal", ".Error("}
	case "rs":
		return []string{"assert!", "assert_eq!", "assert_ne!", "#[test]"}
	case "ts", "tsx":
		return []string{
			"expect(", "toBe(", "toEqual(", "toContain(", "assert", "===", "!==", "vi.fn(",
		}
	case "js", "jsx":
		return []string{"expect(", "toBe(", "toEqual(", "toContain(", "===", "!=="}
	}
	return nil
}

func contains(values []string, want string) bool {
	for _, value := range values {
		if value == want {
			return true
		}
	}
	return false
}

// patternFor is the pattern that covers the given paths: one root becomes
// `dir/**`, several become a brace group `{a,b}/**`, and files at the root are
// named — a root-level file is a literal, because a glob that covered the root
// would claim every file in the repository.
func patternFor(paths []string, excludeNonSource bool) string {
	dirs := map[string]int{}
	var rootFiles []string
	for _, path := range paths {
		top, _, nested := strings.Cut(path, "/")
		if !nested {
			rootFiles = append(rootFiles, path)
			continue
		}
		if excludeNonSource && nonSourceDirs[top] {
			continue
		}
		if !excludeNonSource && nonTestDirs[top] {
			continue
		}
		dirs[top]++
	}
	names := make([]string, 0, len(dirs))
	for dir := range dirs {
		names = append(names, dir)
	}
	sort.Strings(names)
	sort.Strings(rootFiles)
	parts := make([]string, 0, len(names)+len(rootFiles))
	for _, dir := range names {
		parts = append(parts, dir+"/**")
	}
	for _, file := range rootFiles {
		if isEntryPoint(file) || len(names) == 0 {
			parts = append(parts, file)
		}
	}
	switch len(parts) {
	case 0:
		return "**"
	case 1:
		return parts[0]
	}
	return "{" + strings.Join(parts, ",") + "}"
}

// isEntryPoint says whether a root-level file is where a program starts rather
// than build tooling that happens to sit at the root.
func isEntryPoint(name string) bool {
	lower := strings.ToLower(name)
	for _, prefix := range []string{"index.", "main.", "app.", "server.", "cli.", "bin."} {
		if strings.HasPrefix(lower, prefix) {
			return true
		}
	}
	return false
}

// testShape is the filename shape a repository uses for a test file:
// `*.spec.ts`, `*_test.go`, `test_*.py`. A shape cannot match library source,
// which is what a suffix-only guess got wrong.
func testShape(path string) string {
	name := path
	if slash := strings.LastIndex(path, "/"); slash >= 0 {
		name = path[slash+1:]
	}
	suffix := ""
	if dot := strings.LastIndex(name, "."); dot >= 0 {
		suffix = name[dot+1:]
	}
	switch {
	case strings.Contains(name, ".spec.") && suffix != "":
		return "**/*.spec." + suffix
	case strings.Contains(name, ".test.") && suffix != "":
		return "**/*.test." + suffix
	case strings.HasPrefix(name, "test_") && suffix != "":
		return "**/test_*." + suffix
	case strings.HasSuffix(name, "_test.py"):
		return "**/*_test.py"
	case strings.HasSuffix(name, "_test.go"):
		return "**/*_test.go"
	case strings.HasSuffix(name, "_test.rs"):
		return "**/*_test.rs"
	}
	return ""
}

// testPatternsFor covers tests in two families: files named like tests, and
// files that live in a test directory. The schema carries one pattern plus a
// list, and a brace group cannot nest, so a nested suite becomes its own
// pattern.
func testPatternsFor(paths []string) (string, []string) {
	if len(paths) == 0 {
		return "tests/**", nil
	}
	shapes := map[string]bool{}
	atRoot := map[string]bool{}
	nested := map[string]map[string]bool{}
	for _, path := range paths {
		if shape := testShape(path); shape != "" {
			shapes[shape] = true
			continue
		}
		segments := strings.Split(path, "/")
		position := -1
		for i := len(segments) - 1; i >= 0; i-- {
			if testSegments[segments[i]] {
				position = i
				break
			}
		}
		if position < 0 {
			continue
		}
		segment := segments[position]
		if position == 0 {
			atRoot[segment] = true
			continue
		}
		if nested[segment] == nil {
			nested[segment] = map[string]bool{}
		}
		nested[segment][segments[0]] = true
	}
	var patterns []string
	for shape := range shapes {
		patterns = append(patterns, shape)
	}
	sort.Strings(patterns)
	roots := make([]string, 0, len(atRoot))
	for segment := range atRoot {
		roots = append(roots, segment)
	}
	sort.Strings(roots)
	for _, segment := range roots {
		patterns = append(patterns, segment+"/**")
	}
	segments := make([]string, 0, len(nested))
	for segment := range nested {
		segments = append(segments, segment)
	}
	sort.Strings(segments)
	for _, segment := range segments {
		tops := make([]string, 0, len(nested[segment]))
		for top := range nested[segment] {
			tops = append(tops, top)
		}
		sort.Strings(tops)
		patterns = append(patterns, "{"+strings.Join(tops, ",")+"}/**/"+segment+"/**")
	}
	if len(patterns) == 0 {
		return "tests/**", nil
	}
	return patterns[0], patterns[1:]
}

// configPatterns are the files this tree calls configuration: the build and
// container files a repository has whether or not it names them, plus every
// root-level file that is config by suffix or by name.
func configPatterns(paths []string) []string {
	// A glob is a claim about any file of that shape, so it stands whether or
	// not the tree holds one now. A literal name is a claim about a file, so it
	// is named only when the file is there: a reading that listed files nobody
	// has would report drift against itself.
	config := []string{"Dockerfile*", "docker-compose*"}
	for _, name := range []string{"compose.yaml", ".python-version", ".gitignore", ".dockerignore"} {
		if hasFile(paths, name) {
			config = append(config, name)
		}
	}
	// The build files a repository has are named by name: a glob over the root
	// would claim every file in it, and a repository whose manifest is not
	// called configuration reads a one-line version bump as an untested source
	// change.
	for _, name := range manifestFiles {
		if hasFile(paths, name) && !contains(config, name) {
			config = append(config, name)
		}
	}
	// Documentation and host configuration are trees, not files, and a change
	// that touches nothing but them is not a source change.
	for _, tree := range docTrees {
		if hasDir(paths, tree) && !contains(config, tree+"/**") {
			config = append(config, tree+"/**")
		}
	}
	for _, path := range paths {
		if strings.Contains(path, "/") || !isRootConfig(path) {
			continue
		}
		if !contains(config, path) {
			config = append(config, path)
		}
	}
	sort.Strings(config)
	return config
}

// manifestFiles are the build and dependency files a project states itself
// with. They are configuration whatever their suffix says, because a version
// bump in one of them changes no behaviour.
var manifestFiles = []string{
	"go.mod", "go.sum", "go.work",
	"Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "rust-toolchain",
	"pyproject.toml", "uv.lock", "requirements.txt", "setup.py", "setup.cfg",
	"package.json", "package-lock.json", "pnpm-lock.yaml", "yarn.lock",
	"tsconfig.json", "Makefile", "justfile",
}

// docTrees are the trees that hold what a project says about itself rather
// than what it does.
var docTrees = []string{"docs", ".github", ".vibe", ".vscode", ".devcontainer"}

// hasDir says whether any path sits under that top-level directory.
func hasDir(paths []string, dir string) bool {
	for _, path := range paths {
		if strings.HasPrefix(path, dir+"/") {
			return true
		}
	}
	return false
}

// isRootConfig says whether a root-level file is configuration by suffix or by
// name.
func isRootConfig(path string) bool {
	lower := strings.ToLower(path)
	for _, suffix := range []string{
		".toml", ".lock", ".yml", ".yaml", ".md", ".rst", ".txt", ".json", ".cfg", ".ini",
	} {
		if strings.HasSuffix(lower, suffix) {
			return true
		}
	}
	for _, name := range []string{
		"makefile", "dockerfile", "license", "changelog", ".gitignore",
		".dockerignore", ".editorconfig", "authors", "manifest.in",
	} {
		if strings.HasPrefix(lower, name) {
			return true
		}
	}
	return false
}

// otherPatterns are the trees this reading does not know about, by their top
// directory so drift can name them without listing every file. A path matching
// any known pattern is somebody else's business.
func otherPatterns(paths []string, source, tests string, extras, config []string) []string {
	var other []string
	for _, path := range paths {
		if extension(path) == "" {
			continue
		}
		known := GlobMatch(source, path) || GlobMatch(tests, path)
		for _, pattern := range extras {
			known = known || GlobMatch(pattern, path)
		}
		for _, pattern := range config {
			known = known || GlobMatch(pattern, path)
		}
		if known {
			continue
		}
		top, _, nested := strings.Cut(path, "/")
		pattern := path
		if nested {
			pattern = top + "/**"
		}
		if !contains(other, pattern) {
			other = append(other, pattern)
		}
	}
	sort.Strings(other)
	return other
}
