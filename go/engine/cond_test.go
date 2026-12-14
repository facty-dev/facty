package engine

import (
	"go/ast"
	"go/parser"
	"go/token"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

// TestUnknownKindFailsAtRuntime is the whole point of the probe: a call naming
// a kind that has no branch compiles cleanly and fails at run time.
func TestUnknownKindFailsAtRuntime(t *testing.T) {
	_, err := Eval(Cond{Kind: "kind-added-tomorrow", Field: "f", Value: "v"}, nil)
	if err == nil {
		t.Fatal("expected a runtime error for an unknown kind")
	}
	if !strings.Contains(err.Error(), "unknown condition kind") {
		t.Fatalf("unexpected error: %v", err)
	}
	t.Logf("a missing branch surfaces here, at run time: %v", err)
}

// TestEveryDeclaredKindHasABranch buys back the exhaustiveness the compiler does
// not give, by reading this package's own source. It is the mitigation and its
// limit: a constant declared in any other file escapes the scan.
func TestEveryDeclaredKindHasABranch(t *testing.T) {
	kinds := declaredKinds(t)
	if len(kinds) < 3 {
		t.Fatalf("expected at least three kinds, the scan found %d: %v", len(kinds), kinds)
	}
	for _, kind := range kinds {
		_, err := Eval(Cond{Kind: kind, Field: "f", Value: "v"}, map[string]string{})
		if err != nil && strings.Contains(err.Error(), "unknown condition kind") {
			t.Errorf("kind %q has no branch in Eval", kind)
		}
	}
	t.Logf("scanned %d declared kinds; exhaustiveness is a test, not a compile error", len(kinds))
}

// declaredKinds parses cond.go and returns every string constant typed Kind.
func declaredKinds(t *testing.T) []Kind {
	t.Helper()
	_, source, _, ok := runtime.Caller(0)
	if !ok {
		t.Fatal("cannot locate this file")
	}
	file := filepath.Join(filepath.Dir(source), "cond.go")
	parsed, err := parser.ParseFile(token.NewFileSet(), file, nil, 0)
	if err != nil {
		t.Fatalf("cannot parse %s: %v", file, err)
	}
	var kinds []Kind
	ast.Inspect(parsed, func(node ast.Node) bool {
		spec, ok := node.(*ast.ValueSpec)
		if !ok {
			return true
		}
		if named, ok := spec.Type.(*ast.Ident); !ok || named.Name != "Kind" {
			return true
		}
		for _, value := range spec.Values {
			literal, ok := value.(*ast.BasicLit)
			if !ok || literal.Kind != token.STRING {
				continue
			}
			kinds = append(kinds, Kind(strings.Trim(literal.Value, `"`)))
		}
		return true
	})
	return kinds
}
