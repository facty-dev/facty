// Package senses is the mechanical half of sensing: an external analyzer as a
// subprocess, its JSON parsed into the artifact model.
//
// `internal/sense` is the probabilistic half — a model reads evidence and the
// engine gates the result. This is the other half: a parser counts, nothing is
// inferred, and confidence is 1.0 because a program produced the value. Facts
// from here and facts from a model land in the same artifact model, so a rule
// cannot tell them apart except by `confidence` and `source`, which is the
// point: the engine reasons over evidence whatever produced it.
//
// Four rules hold for everything here:
//
//   - No clock. `observedAt` stays empty, so two runs over the same tree
//     produce byte-identical facts.
//   - No guessing. An output that does not match the documented shape is an
//     error, never a default: a sensor that cannot read the tree must not
//     report it clean.
//   - Repo-relative subjects. An absolute path would make an artifact
//     machine-specific, so the analysed root is stripped from every subject.
//   - A census fact per run. Absence of a violation fact means "counted and
//     inside the threshold"; absence of the census fact means the sensor never
//     ran. Without the census the two look identical to a rule.
package senses

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/model"
)

// Pmat is the analyzer binary, plus the version string its facts cite.
//
// FACTY_PMAT_BIN overrides the lookup, so a pinned release can be used without
// touching PATH.
type Pmat struct {
	Bin     string
	version string
}

// NewPmat resolves the analyzer from the environment, without running it.
func NewPmat() *Pmat {
	bin := os.Getenv("FACTY_PMAT_BIN")
	if bin == "" {
		bin = "pmat"
	}
	pmat := &Pmat{Bin: pin(bin)}
	pmat.version = pmat.probeVersion()
	return pmat
}

// WithBin is the analyzer at an explicit path, for a test that ships a fake.
func WithBin(bin string) *Pmat {
	pmat := &Pmat{Bin: pin(bin)}
	pmat.version = pmat.probeVersion()
	return pmat
}

// Available says whether the binary answered `--version`.
func (p *Pmat) Available() bool { return p.version != "" }

// Version is what the binary called itself, empty when it did not answer.
func (p *Pmat) Version() string { return p.version }

// probeVersion asks the binary what it is. A binary that does not answer is
// unavailable, which the caller reports rather than treating as a clean tree.
func (p *Pmat) probeVersion() string {
	out, err := exec.Command(p.Bin, "--version").Output()
	if err != nil {
		return ""
	}
	line, _, _ := strings.Cut(string(out), "\n")
	return strings.TrimSpace(line)
}

// source is the string every fact from this run cites.
func (p *Pmat) source(analyzer string) string {
	if p.version != "" {
		return p.version + " " + analyzer
	}
	return "pmat unknown " + analyzer
}

// run calls the analyzer in the analysed directory.
func (p *Pmat) run(root string, args ...string) (string, error) {
	command := exec.Command(p.Bin, args...)
	command.Dir = root
	out, err := command.Output()
	if err != nil {
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			return "", fmt.Errorf("%s %s failed: %s", p.Bin, strings.Join(args, " "),
				strings.TrimSpace(string(exit.Stderr)))
		}
		return "", fmt.Errorf("%s is not runnable: %w", p.Bin, err)
	}
	return string(out), nil
}

// Facts is both analyzers, in a stable order: complexity, then self-admitted
// debt.
func (p *Pmat) Facts(root string) ([]model.Fact, error) {
	complexity, err := p.ComplexityFacts(root)
	if err != nil {
		return nil, err
	}
	debt, err := p.SatdFacts(root)
	if err != nil {
		return nil, err
	}
	return append(complexity, debt...), nil
}

// ComplexityFacts is function complexity over the tree, as facts.
//
// Only violations are facts. The thresholds are the analyzer's, so this answers
// "what is over the line", not "what regressed" — a rule that blocks on these
// has to be regression-shaped, or it blocks code the repository already merged.
func (p *Pmat) ComplexityFacts(root string) ([]model.Fact, error) {
	out, err := p.run(root, "analyze", "complexity", "--format", "json", "--top-files", "1000")
	if err != nil {
		return nil, err
	}
	return FactsFromComplexity(root, out, p.source("complexity"))
}

// SatdFacts is self-admitted debt comments under the tree, as facts.
//
// The analyzer's census is carried into the facts: files it declined to read
// become `unread_files`, so a rule can see that the absence of a debt fact over
// a tree is not proof the tree is clean.
func (p *Pmat) SatdFacts(root string) ([]model.Fact, error) {
	out, err := p.run(root, "analyze", "satd", "--format", "json")
	if err != nil {
		return nil, err
	}
	return FactsFromSatd(root, out, p.source("satd"))
}

// FactsFromComplexity maps what the analyzer printed to facts. It is split from
// the subprocess so the mapping is testable against a captured output, with no
// binary installed.
func FactsFromComplexity(root, text, source string) ([]model.Fact, error) {
	document, err := object(text)
	if err != nil {
		return nil, err
	}
	var facts []model.Fact
	if summary, ok := document["summary"].(map[string]any); ok {
		facts = append(facts, census("analysed_files", number(summary["total_files"]), source))
	}
	violations, ok := document["violations"].([]any)
	if !ok {
		return nil, fmt.Errorf("complexity output has no `violations` array")
	}
	for _, raw := range violations {
		violation, ok := raw.(map[string]any)
		if !ok {
			continue
		}
		predicate, known := complexityPredicate(stringOf(violation["rule"]))
		file, hasFile := violation["file"].(string)
		function, hasFunction := violation["function"].(string)
		value := number(violation["value"])
		if !known || !hasFile || !hasFunction || value == nil {
			continue // a rule this build does not know: ignore, never guess
		}
		subject := relative(root, file) + "#" + function
		facts = append(facts, model.Fact{
			Type:       "complexity",
			ID:         factID("complexity", subject, predicate),
			Subject:    subject,
			Predicate:  predicate,
			ValueNum:   value,
			Confidence: numberPtr(1.0),
			Source:     &source,
			ObservedAt: nil, // no clock: two runs are the same bytes
		})
	}
	return facts, nil
}

// FactsFromSatd maps the debt analyzer's output to facts, census included.
func FactsFromSatd(root, textValue, source string) ([]model.Fact, error) {
	document, err := object(textValue)
	if err != nil {
		return nil, err
	}
	facts := []model.Fact{census("analysed_files", number(document["files_analyzed"]), source)}
	if notRead, ok := document["files_not_read"].(map[string]any); ok {
		if total := number(notRead["total"]); total != nil {
			facts = append(facts, census("unread_files", total, source))
		}
	}
	violations, ok := document["violations"].([]any)
	if !ok {
		return nil, fmt.Errorf("satd output has no `violations` array")
	}
	for _, raw := range violations {
		violation, ok := raw.(map[string]any)
		if !ok {
			continue
		}
		file, ok := violation["file"].(string)
		if !ok {
			continue
		}
		line := int64(0)
		if given := number(violation["line"]); given != nil {
			line = int64(*given)
		}
		kind := stringOf(violation["type"])
		if kind == "" {
			kind = "Debt"
		}
		subject := fmt.Sprintf("%s:%d", relative(root, file), line)
		facts = append(facts, model.Fact{
			Type:        "debt-comment",
			ID:          factID("debt-comment", subject, "debt"),
			Subject:     subject,
			Predicate:   "debt",
			ValueString: &kind,
			Confidence:  numberPtr(1.0),
			Source:      &source,
		})
	}
	return facts, nil
}

// census is the fact that says the sensor ran, and over how many files. Without
// it, "counted and clean" and "never counted" look the same to a rule.
func census(predicate string, value *float64, source string) model.Fact {
	subject := "pmat"
	return model.Fact{
		Type:       "sensor-census",
		ID:         factID("sensor-census", subject, predicate),
		Subject:    subject,
		Predicate:  predicate,
		ValueNum:   value,
		Confidence: numberPtr(1.0),
		Source:     &source,
	}
}

// complexityPredicate is the artifact model's word for one analyzer rule, or
// false for a rule this build does not know.
func complexityPredicate(rule string) (string, bool) {
	switch rule {
	case "cyclomatic-complexity":
		return "cyclomatic", true
	case "cognitive-complexity":
		return "cognitive", true
	}
	return "", false
}

// factID is a stable key: the same evidence always produces the same id.
func factID(kind, subject, predicate string) string {
	return "pmat:" + kind + ":" + subject + ":" + predicate
}

// relative is the subject's path with the analysed root removed.
//
// The analyzer reports paths relative to the directory it ran in, and that
// directory is the root we gave it, so a leading `./` is the normal case. An
// absolute path is the other. Both reduce to the same repo-relative subject, so
// a fact does not depend on how the caller spelled the root.
func relative(root, file string) string {
	stripped := strings.TrimPrefix(file, "./")
	for _, candidate := range []string{absolute(root), root} {
		if candidate == "" {
			continue
		}
		if rest, ok := strings.CutPrefix(stripped, strings.TrimSuffix(candidate, "/")+"/"); ok {
			return rest
		}
	}
	return stripped
}

// absolute resolves the root when it can, so a canonical path in the analyzer's
// output still reduces.
func absolute(root string) string {
	resolved, err := filepath.Abs(root)
	if err != nil {
		return ""
	}
	if canonical, err := filepath.EvalSymlinks(resolved); err == nil {
		return canonical
	}
	return resolved
}

// pin makes a relative path with a directory component absolute: the analyzer
// runs in another directory, so `./bin/pmat` would resolve inside the analysed
// tree. A bare name is a PATH lookup and is left alone.
func pin(bin string) string {
	if strings.ContainsRune(bin, os.PathSeparator) && !filepath.IsAbs(bin) {
		if resolved, err := filepath.Abs(bin); err == nil {
			return resolved
		}
	}
	return bin
}

// object is the analyzer's JSON, with any log lines before it ignored: the first
// `{` starts the document and the last `}` ends it.
func object(text string) (map[string]any, error) {
	start := strings.Index(text, "{")
	end := strings.LastIndex(text, "}")
	if start < 0 || end < 0 {
		return nil, fmt.Errorf("analyzer produced no JSON object")
	}
	if end < start {
		return nil, fmt.Errorf("analyzer JSON is truncated")
	}
	var document map[string]any
	if err := json.Unmarshal([]byte(text[start:end+1]), &document); err != nil {
		return nil, fmt.Errorf("analyzer JSON did not parse: %w", err)
	}
	return document, nil
}

func stringOf(value any) string {
	given, _ := value.(string)
	return given
}

func number(value any) *float64 {
	given, ok := value.(float64)
	if !ok {
		return nil
	}
	return &given
}

func numberPtr(value float64) *float64 { return &value }
