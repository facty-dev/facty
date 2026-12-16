package ops

import (
	"fmt"
	"path/filepath"

	"facty.dev/facty/internal/ontology"
)

// ObserveText is what a tree shows before any document exists: how much code,
// in what languages, where the tests are and which files carry the
// repository's written rules.
func ObserveText(root string) (string, error) {
	observation, err := ontology.Observe(root)
	if err != nil {
		return "", err
	}
	return jsonText(observation)
}

// DriftText says where a document has stopped describing the tree it was
// induced from. An empty report means it still does.
func DriftText(ontologyPath, root string) (string, error) {
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return "", fmt.Errorf("%s: %w", ontologyPath, err)
	}
	report, err := ontology.ReportDrift(onto, root)
	if err != nil {
		return "", err
	}
	return jsonText(report)
}

// ontologyFile is the document a checkout is judged by, named once.
func ontologyFile(args map[string]any) string {
	if given := text(args, "ontology"); given != "" {
		return given
	}
	return filepath.Join(root(args), ".facty", "ontology.json")
}
