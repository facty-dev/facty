// Command facty is the review gate: it judges a changeset and says what the
// verdict obliges.
//
// One binary. The judgment is decided by mechanical facts first and by a
// reading only where a reading is needed, and the document it renders is the
// one every other surface reads.
package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
)

const version = "0.1.0-go"

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "facty:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	if len(args) == 0 {
		return usage()
	}
	switch args[0] {
	case "gate":
		return gateCommand(args[1:])
	case "--version", "-V", "version":
		fmt.Println(version)
		return nil
	case "--help", "-h", "help":
		return usage()
	}
	return fmt.Errorf("no such command %q; try `facty help`", args[0])
}

func usage() error {
	fmt.Println(`facty — the review gate

  facty gate <case-dir> --ontology <ontology.json>
      Judge one changeset and print the judgment document.

  facty version
      Say which build answered.

A case directory holds evidence/: diff.patch, title.txt and body.md. The
ontology names where the repository's source, tests and config live.`)
	return nil
}

// gateCommand judges one case directory.
func gateCommand(args []string) error {
	caseDir := ""
	ontologyPath := ""
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--ontology":
			if i+1 >= len(args) {
				return fmt.Errorf("--ontology needs a file")
			}
			ontologyPath = args[i+1]
			i++
		default:
			if strings.HasPrefix(args[i], "-") {
				return fmt.Errorf("unknown flag %q", args[i])
			}
			if caseDir != "" {
				return fmt.Errorf("one case directory at a time")
			}
			caseDir = args[i]
		}
	}
	if caseDir == "" {
		return fmt.Errorf("which case? `facty gate <case-dir> --ontology <ontology.json>`")
	}
	if ontologyPath == "" {
		ontologyPath = filepath.Join(".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return fmt.Errorf("%s: %w", ontologyPath, err)
	}
	evidence := filepath.Join(caseDir, "evidence")
	diff, err := os.ReadFile(filepath.Join(evidence, "diff.patch"))
	if err != nil {
		return fmt.Errorf("a case carries evidence/diff.patch: %w", err)
	}
	title, _ := os.ReadFile(filepath.Join(evidence, "title.txt"))
	body, _ := os.ReadFile(filepath.Join(evidence, "body.md"))

	decision := gate.Decide(string(diff), string(title), string(body), onto, judgment.DefaultPolicy())
	fmt.Print(judgment.RenderPlain(decision))
	return nil
}
