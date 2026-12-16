// Package index is the code index: what a repository is made of, as facts.
//
// Three families, because a rule reads them: structure (what a file declares
// and where), imports (what reaches what), and tests (what asserts). The index
// parses rather than guesses — a regex that misses a symbol turns into "nothing
// untested here", which is the most dangerous inference this system can make.
// So a file the parser cannot read produces no symbols and a census entry:
// silence is recorded, never assumed.
//
// Rust indexed with syn; this is a Go tree and go/parser is in the standard
// library. Two runs over one tree produce the same bytes: facts are sorted, no
// clock is read, nothing about the machine enters a value.
package index

import (
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"io/fs"
	"path/filepath"
	"sort"
	"strings"

	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/ontology"
)

// Source names the parser, so a fact says what read it.
const Source = "go/ast"

// Gap is a file the index could not read, and why. Recorded so a rule can tell
// "measured and clean" from "not measured".
type Gap struct {
	Path string `json:"path"`
	Why  string `json:"why"`
}

// Census is what the index measured, and what it could not.
type Census struct {
	Files             int   `json:"files"`
	Parsed            int   `json:"parsed"`
	Unread            []Gap `json:"unread,omitempty"`
	UnresolvedImports int   `json:"unresolved_imports"`
}

// Index is what one run produced.
type Index struct {
	Facts  []model.Fact `json:"facts"`
	Census Census       `json:"census"`
}

// Build walks the tree, parses every Go file the ontology calls source or a
// test tree, and reports what it found and what it could not.
func Build(root string, onto *ontology.Ontology) (Index, error) {
	var built Index
	var paths []string
	err := filepath.WalkDir(root, func(path string, entry fs.DirEntry, err error) error {
		if err != nil {
			return err
		}
		if entry.IsDir() {
			switch entry.Name() {
			case ".git", "target", "bin", "vendor", "node_modules", ".facty":
				return filepath.SkipDir
			}
			return nil
		}
		if !strings.HasSuffix(entry.Name(), ".go") {
			return nil
		}
		rel, err := filepath.Rel(root, path)
		if err != nil {
			return err
		}
		rel = filepath.ToSlash(rel)
		if onto.Source.Touches([]string{rel}) || onto.Tests.Touches([]string{rel}) {
			paths = append(paths, rel)
		}
		return nil
	})
	if err != nil {
		return built, err
	}
	sort.Strings(paths)
	built.Census.Files = len(paths)

	resolvable := map[string]bool{}
	for _, rel := range paths {
		resolvable[strings.TrimSuffix(rel, ".go")] = true
	}

	for _, rel := range paths {
		full := filepath.Join(root, filepath.FromSlash(rel))
		fset := token.NewFileSet()
		file, err := parser.ParseFile(fset, full, nil, parser.ParseComments)
		if err != nil {
			built.Census.Unread = append(built.Census.Unread, Gap{Path: rel, Why: err.Error()})
			continue
		}
		built.Census.Parsed++
		built.Facts = append(built.Facts, fact("package", rel, text(file.Name.Name), nil))

		isTest := strings.HasSuffix(rel, "_test.go")
		if isTest {
			built.Facts = append(built.Facts, fact("test", rel, nil, flag(true)))
		}
		for _, imported := range file.Imports {
			target := strings.Trim(imported.Path.Value, `"`)
			suffix, ok := strings.CutPrefix(target, "facty.dev/facty/")
			if !ok {
				continue
			}
			if !resolvable[suffix] && !anyUnder(resolvable, suffix) {
				built.Census.UnresolvedImports++
			}
			built.Facts = append(built.Facts, fact("imports", rel, text(suffix), nil))
		}
		for _, decl := range file.Decls {
			switch node := decl.(type) {
			case *ast.FuncDecl:
				symbol := rel + ":" + node.Name.Name
				span := fmt.Sprintf("%d-%d", fset.Position(node.Pos()).Line, fset.Position(node.End()).Line)
				built.Facts = append(built.Facts, fact("span", symbol, text(span), nil))
				kind := "fn"
				if node.Recv != nil {
					kind = "method"
				}
				built.Facts = append(built.Facts, fact("kind", symbol, text(kind), nil))
				if isTest && asserts(node, onto.Tests.AssertionTokens) {
					built.Facts = append(built.Facts, fact("asserts", symbol, nil, nil))
				}
			case *ast.GenDecl:
				for _, spec := range node.Specs {
					typed, ok := spec.(*ast.TypeSpec)
					if !ok {
						continue
					}
					kind := ""
					switch typed.Type.(type) {
					case *ast.StructType:
						kind = "struct"
					case *ast.InterfaceType:
						kind = "interface"
					}
					if kind == "" {
						continue
					}
					symbol := rel + ":" + typed.Name.Name
					span := fmt.Sprintf("%d-%d", fset.Position(typed.Pos()).Line, fset.Position(typed.End()).Line)
					built.Facts = append(built.Facts, fact("span", symbol, text(span), nil))
					built.Facts = append(built.Facts, fact("kind", symbol, text(kind), nil))
				}
			}
		}
	}

	// The census is the difference between "measured and clean" and "not
	// measured", so it travels with the index rather than being recomputed.
	built.Facts = append(built.Facts,
		fact("files", "census", text(fmt.Sprint(built.Census.Files)), nil),
		fact("parsed", "census", text(fmt.Sprint(built.Census.Parsed)), nil),
		fact("unread", "census", text(fmt.Sprint(len(built.Census.Unread))), nil),
		fact("unresolved_imports", "census", text(fmt.Sprint(built.Census.UnresolvedImports)), nil),
	)
	sort.SliceStable(built.Facts, func(i, j int) bool {
		a, b := built.Facts[i], built.Facts[j]
		if a.Predicate != b.Predicate {
			return a.Predicate < b.Predicate
		}
		if a.Subject != b.Subject {
			return a.Subject < b.Subject
		}
		return a.ID < b.ID
	})
	return built, nil
}

func anyUnder(resolvable map[string]bool, prefix string) bool {
	for path := range resolvable {
		if strings.HasPrefix(path, prefix+"/") {
			return true
		}
	}
	return false
}

// asserts says whether a test function calls something that can fail: the
// ontology names the assertion spelling for this language.
func asserts(fn *ast.FuncDecl, tokens []string) bool {
	found := false
	ast.Inspect(fn, func(node ast.Node) bool {
		if found {
			return false
		}
		call, ok := node.(*ast.CallExpr)
		if !ok {
			return true
		}
		selector, ok := call.Fun.(*ast.SelectorExpr)
		if !ok {
			return true
		}
		ident, ok := selector.X.(*ast.Ident)
		if !ok {
			return true
		}
		name := ident.Name + "." + selector.Sel.Name
		for _, token := range tokens {
			if strings.HasPrefix(name, strings.TrimSuffix(token, "(")) {
				found = true
				return false
			}
		}
		return true
	})
	return found
}

func text(value string) *string { return &value }
func flag(value bool) *bool     { return &value }

// fact is one record, with the id convention `producer:predicate:subject`.
func fact(predicate, subject string, value *string, boolean *bool) model.Fact {
	id := "index:" + predicate + ":" + subject
	if value != nil {
		id += "->" + *value
	}
	confidence := 1.0
	source := Source
	return model.Fact{
		ID: id, Type: "index", Subject: subject, Predicate: predicate,
		ValueString: value, ValueBool: boolean,
		Confidence: &confidence, Source: &source,
	}
}
