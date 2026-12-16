// Package adopt takes a checkout from "never seen by facty" to "the gate has a
// document to judge with".
//
// Two outputs, both on disk so a person can read and diff them: the induced
// document (`.facty/ontology.json`) and the report a maintainer reads
// (`.facty/adopt-report.md`). Adopt never enables merging: the opt-in is a file
// the maintainer writes, after watching the gate comment on real changes.
package adopt

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/prgate"
)

// Adopted is what a run of adopt found, before anything is written.
type Adopted struct {
	// Dir is the checkout as the person named it.
	Dir string
	// Ontology is the induced document.
	Ontology *ontology.Ontology
	// Calibration is the gate measured against the repository's merged history,
	// when the caller asked for it. Nil says nobody measured it.
	Calibration *prgate.Calibration
}

// Summary is the one line adopt prints when it finishes.
func (a Adopted) Summary() string {
	if a.Calibration != nil {
		return "adopted " + a.Dir + " — " + a.Calibration.Headline()
	}
	return "adopted " + a.Dir + " — ontology induced, not yet measured: pass --remote owner/repo " +
		"to measure the gate against merged pull requests."
}

// Report is the markdown a maintainer reads. Deterministic: the same inputs
// render the same bytes.
func (a Adopted) Report() string {
	onto := a.Ontology
	var lines []string
	lines = append(lines,
		"# Facty adoption report",
		"",
		"Repository: `"+a.Dir+"`",
		"",
		"## What facty found",
		"",
		"- source: `"+onto.Source.PathPattern+"`",
		"- language: "+onto.Source.Language,
		"- tests: `"+onto.Tests.PathPattern+"`",
	)
	if len(onto.Tests.ExtraPatterns) > 0 {
		lines = append(lines, "- more test patterns: "+codeList(onto.Tests.ExtraPatterns))
	}
	if len(onto.Tests.AssertionTokens) > 0 {
		lines = append(lines, "- what a test that can fail says: "+codeList(onto.Tests.AssertionTokens))
	}
	if onto.Tests.Framework != "" {
		lines = append(lines, "- runner: "+onto.Tests.Framework)
	}
	if len(onto.Other) > 0 {
		lines = append(lines, "- other trees it knows: "+codeList(onto.Other))
	}
	lines = append(lines, "")

	lines = append(lines, "## What this reading does not know", "")
	if issues := onto.Problems(); len(issues) > 0 {
		for _, issue := range issues {
			lines = append(lines, "- `"+issue.Field+"`: "+issue.Detail)
		}
	} else {
		lines = append(lines, "Nothing is missing from the document and nothing in it contradicts itself. "+
			"That is soundness, not omniscience: habits and exemptions come from merge history, "+
			"and this reading has not looked at any.")
	}
	lines = append(lines, "")

	lines = append(lines, "## How the gate did on this repository's merged pull requests", "")
	if a.Calibration == nil {
		lines = append(lines, "No calibration was run. Pass --remote owner/repo to measure the gate "+
			"against the repository's merged history; that number is what makes enabling merging defensible.")
	} else {
		lines = append(lines,
			fmt.Sprintf("- sample: %d merged pull requests", a.Calibration.Sampled),
			fmt.Sprintf("- passed: %d", a.Calibration.Ready),
			fmt.Sprintf("- not proven: %d", a.Calibration.Unproven),
			fmt.Sprintf("- false rejections: %d", len(a.Calibration.FalseRejections)),
		)
		for _, rejection := range a.Calibration.FalseRejections {
			lines = append(lines, fmt.Sprintf("  - #%d: %s", rejection.Number, rejection.Why))
		}
		if !a.Calibration.Clean() {
			lines = append(lines, "",
				"A merged pull request the gate would block is a false rejection. Do not enable merging "+
					"on this repository until that number is zero, or until the rule that fired is "+
					"narrowed and the calibration re-run.")
		}
	}
	lines = append(lines, "")

	lines = append(lines, "## What to do next", "")
	document := filepath.ToSlash(filepath.Join(a.Dir, ".facty", "ontology.json"))
	licence := filepath.ToSlash(filepath.Join(a.Dir, ".facty", "auto-merge.json"))
	lines = append(lines,
		"1. Read `"+document+"` and edit anything the reading got wrong. It is a reading "+
			"until a person accepts it, and the file is where accepting it happens. "+
			"`.facty/` is ignored by git, so the file has to be added by hand:",
		"",
		"   ```",
		"   git add -f "+document,
		"   ```",
		"",
		"2. Judge a changeset against it, before any pull request is opened:",
		"",
		"   ```",
		"   facty gate <case-dir> --ontology "+document,
		"   ```",
		"",
		"3. Merging stays off. Turning it on is a file, written by the person who decides:",
		"",
		"   ```",
		"   echo '{\"enabled\": true, \"by\": \"<you>\"}' > "+licence,
		"   ```",
		"",
		"   No file means no licence. Turning it off again is deleting that file.",
		"",
	)
	return strings.Join(lines, "\n")
}

// Write puts the induced document and the report under `<dir>/.facty` and
// returns the report's path.
func Write(a Adopted, dir string) (string, error) {
	factyDir := filepath.Join(dir, ".facty")
	if err := os.MkdirAll(factyDir, 0o755); err != nil {
		return "", err
	}
	document, err := json.MarshalIndent(a.Ontology, "", "  ")
	if err != nil {
		return "", err
	}
	ontologyPath := filepath.Join(factyDir, "ontology.json")
	if err := os.WriteFile(ontologyPath, append(document, '\n'), 0o644); err != nil {
		return "", err
	}
	reportPath := filepath.Join(factyDir, "adopt-report.md")
	if err := os.WriteFile(reportPath, []byte(a.Report()), 0o644); err != nil {
		return "", err
	}
	return reportPath, nil
}

// codeList renders paths and tokens as inline code, separated by commas.
func codeList(values []string) string {
	quoted := make([]string, 0, len(values))
	for _, value := range values {
		quoted = append(quoted, "`"+value+"`")
	}
	return strings.Join(quoted, ", ")
}
