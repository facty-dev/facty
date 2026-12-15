package ontology

import "testing"

// The document says where each tree is with one pattern, so the matcher is what
// makes a brace set mean two roots and a `**` mean a subtree.
func TestGlobMatchIsPathAware(t *testing.T) {
	cases := []struct {
		pattern string
		path    string
		want    bool
	}{
		{"crates/**", "crates/facty-gate/src/lib.rs", true},
		{"crates/**/tests/**", "crates/facty-gate/tests/go_layer.rs", true},
		{"crates/**/tests/**", "crates/facty-gate/src/go_layer.rs", false},
		{"**/*_test.go", "internal/engine/engine_test.go", true},
		{"**/*_test.go", "internal/engine/engine.go", false},
		{"{.agents/**,crates/**}", "crates/facty-model/src/lib.rs", true},
		{"{.agents/**,crates/**,cmd/**,internal/**}", "internal/model/canonical.go", true},
		{"*.md", "README.md", true},
		{"*.md", "docs/stack.md", false},
		{"src/*.rs", "src/a/b.rs", false},
		{"src/*.rs", "src/a.rs", true},
		{"", "anything", false},
	}
	for _, c := range cases {
		if got := GlobMatch(c.pattern, c.path); got != c.want {
			t.Errorf("GlobMatch(%q, %q) = %v, want %v", c.pattern, c.path, got, c.want)
		}
	}
}

// A condition written as prose names its path first and explains itself after.
func TestAPatternFromProseNamesItsPathFirst(t *testing.T) {
	if !GlobMatch("src/** (plus the fixtures)", "src/a/b.py") {
		t.Fatal("a prose pattern did not match the path it names")
	}
}

// A document that states nothing claims nothing: an empty tree is not a guess.
func TestAnEmptyDocumentClaimsNoPath(t *testing.T) {
	var empty Ontology
	if empty.Knows("src/a.py") {
		t.Fatal("an empty document claimed a path")
	}
	if empty.KnowsTheShape() {
		t.Fatal("an empty document said it knew the shape")
	}
}

// Config is a claim about the whole changeset, not about one path.
func TestConfigOnlyIsAStatementAboutEveryPath(t *testing.T) {
	config := ConfigTree{PathPatterns: []string{"*.md", "docs/**", "go.mod"}}
	if !config.IsConfigOnly([]string{"go.mod", "docs/port.md"}) {
		t.Fatal("a config-only changeset was not called one")
	}
	if config.IsConfigOnly([]string{"go.mod", "internal/model/x.go"}) {
		t.Fatal("a changeset with source in it was called config-only")
	}
}
