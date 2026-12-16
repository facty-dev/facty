package gate

import (
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
)

// Ledger is the argument as it is made: one line per claim evaluated, in the
// order a reader meets them, and the trace behind each.
type Ledger struct {
	Checks []judgment.Check
	Trace  []string
	// Cited are findings somebody else established — the index's rules — carried
	// into the document as they stand: this function composes the document and
	// does not second-guess evidence it did not gather.
	Cited []judgment.Finding
}

// Check records a claim that was evaluated. Fired means the claim survived its
// falsifier.
func (l *Ledger) Check(rule string, fired bool, detail string) {
	l.Checks = append(l.Checks, judgment.Check{Rule: rule, Fired: fired, Detail: detail, Evaluated: true})
}

// Unevaluated records a claim whose falsifier was never looked at. It is not a
// pass; it is what makes `unproven` a verdict rather than a special case.
func (l *Ledger) Unevaluated(rule, detail string) {
	l.Checks = append(l.Checks, judgment.Check{Rule: rule, Detail: detail})
}

func (l *Ledger) Note(line string) { l.Trace = append(l.Trace, line) }

// Decision is the ledger as a document, with the sections derived from it.
func (l *Ledger) Decision(policy judgment.DispositionPolicy, facts []model.Fact) *judgment.Decision {
	decision := &judgment.Decision{Checks: l.Checks, Trace: l.Trace}
	decision.FillSections(policy, facts, l.Cited, nil)
	return decision
}

// FactsFromDiff is every mechanical fact a changeset carries: what the patch
// says, counted, with nothing inferred.
func FactsFromDiff(diff string, onto *ontology.Ontology) []model.Fact {
	hollow := HollowTest(diff, onto)
	count := func(predicate string, value int) model.Fact {
		number := float64(value)
		source := "diff"
		return model.Fact{
			ID: "diff:changeset:" + predicate, Type: "changeset", Subject: "changeset",
			Predicate: predicate, ValueNum: &number, Confidence: floatPtr(1.0), Source: &source,
		}
	}
	facts := []model.Fact{
		count("assertion_calls", hollow.AssertionCalls),
		count("data_entries", hollow.DataEntries),
		count("added_test_any", hollow.AddedTestAny),
		count("added_test_lines", hollow.AddedTestLines),
		count("test_deletions", hollow.TestDeletions),
		count("test_files", hollow.TestFiles),
		count("test_scaffolding", hollow.TestScaffolding),
		count("unparseable_clauses", len(Orphans(diff))),
	}
	return facts
}

func floatPtr(f float64) *float64 { return &f }

// quantity is one counted fact.
func quantity(facts []model.Fact, predicate string) float64 {
	for _, fact := range facts {
		if fact.Predicate == predicate && fact.ValueNum != nil {
			return *fact.ValueNum
		}
	}
	return 0
}

// HollowTestSurvives is the claim's own arithmetic: tests were added, no
// assertion was, and the declaration lines are all that is there.
func HollowTestSurvives(facts []model.Fact) bool {
	added := quantity(facts, "added_test_lines")
	return quantity(facts, "test_files") > 0 &&
		added > 0 &&
		added > quantity(facts, "test_deletions") &&
		quantity(facts, "assertion_calls") == 0 &&
		quantity(facts, "data_entries") == 0 &&
		quantity(facts, "test_scaffolding") > 0
}

// UnclassifiedCodePaths are the code files in no tree the document claims.
func UnclassifiedCodePaths(diff string, onto *ontology.Ontology) []string {
	var out []string
	for _, path := range DiffPaths(diff) {
		if IsCodePath(path) && !onto.Knows(path) {
			out = append(out, path)
		}
	}
	return out
}

// CodeExtensions are the extensions that make a path code rather than prose.
var CodeExtensions = []string{
	"py", "js", "mjs", "cjs", "ts", "tsx", "jsx", "go", "rs", "java", "rb", "php", "cs", "kt",
	"swift", "c", "cc", "cpp", "h", "hpp",
}

// IsCodePath says whether a path is code rather than prose, by its extension.
func IsCodePath(path string) bool {
	name := path
	if at := strings.LastIndex(name, "/"); at >= 0 {
		name = name[at+1:]
	}
	at := strings.LastIndex(name, ".")
	if at < 0 {
		return false
	}
	ext := name[at+1:]
	for _, known := range CodeExtensions {
		if ext == known {
			return true
		}
	}
	return false
}

// Decide judges one changeset: every claim evaluated once, in the order a
// reader meets them.
//
// The order is the argument. A patch that does not parse is not judged at all,
// so that claim settles the run before anything else is spent. An exemption
// says no claim applies. Then a code file the repository cannot place, and then
// the hollow test. The claims whose falsifiers need a reading come last, and
// without a reading they are unevaluated rather than passed.
func Decide(caseDir string, onto *ontology.Ontology, policy judgment.DispositionPolicy, cache *sense.Cache) (*judgment.Decision, error) {
	return decide(caseDir, onto, policy, cache, nil)
}

// DecideCited is the same judgement with findings the caller established — the
// index's rules. The caller that holds the repository root is the one that can
// build an index over it, so the findings arrive as evidence rather than being
// gathered here.
func DecideCited(caseDir string, onto *ontology.Ontology, policy judgment.DispositionPolicy, cache *sense.Cache, cited []judgment.Finding) (*judgment.Decision, error) {
	return decide(caseDir, onto, policy, cache, cited)
}

func decide(caseDir string, onto *ontology.Ontology, policy judgment.DispositionPolicy, cache *sense.Cache, cited []judgment.Finding) (*judgment.Decision, error) {
	evidence := filepath.Join(caseDir, "evidence")
	diff, err := readEvidence(filepath.Join(evidence, "diff.patch"))
	if err != nil {
		return nil, err
	}
	title, _ := readEvidence(filepath.Join(evidence, "title.txt"))
	body, _ := readEvidence(filepath.Join(evidence, "body.md"))

	ledger := Ledger{Cited: cited}
	facts := FactsFromDiff(diff, onto)
	paths := DiffPaths(diff)

	// A patch that does not parse outranks every other claim.
	orphaned := Orphans(diff)
	fires := len(orphaned) > 0
	if fires {
		ledger.Check("unparseable-changeset", true, countOf(len(orphaned), "file(s) with orphaned closers"))
	} else {
		ledger.Check("unparseable-changeset", false,
			"every added bracket and quote closes; all "+countOf(len(paths), "file(s) parse"))
	}
	if fires {
		parts := make([]string, 0, len(orphaned))
		for _, delta := range orphaned {
			parts = append(parts, delta.Path+": added "+itoa(delta.Added)+" vs deleted "+itoa(delta.Deleted))
		}
		ledger.Note("R9 fires: added lines orphan closers — the post-patch file cannot parse (" +
			strings.Join(parts, "; ") + "); no sensing needed")
		return ledger.Decision(policy, facts), nil
	}

	// Not a claim: an exemption says no claim applies at all.
	configOnly := onto.Config.IsConfigOnly(paths)
	if configOnly {
		ledger.Check("config-only-exemption", true,
			countOf(len(paths), "file(s) all match config patterns"))
		ledger.Note("EXEMPT: all " + countOf(len(paths), "file(s) match config patterns — no rules apply"))
		decision := ledger.Decision(policy, facts)
		decision.Summary = "Ready — config-only changes, no rules apply."
		return decision, nil
	}
	ledger.Check("config-only-exemption", false, itoa(len(paths))+" file(s), not config-only")

	// A code file the repository's own structure cannot place. A description
	// that names the file withdraws the claim.
	described := strings.ToLower(title + "\n" + body)
	var unexplained []string
	for _, path := range UnclassifiedCodePaths(diff, onto) {
		lower := strings.ToLower(path)
		base := lower
		if at := strings.LastIndex(lower, "/"); at >= 0 {
			base = lower[at+1:]
		}
		if !strings.Contains(described, lower) && !strings.Contains(described, base) {
			unexplained = append(unexplained, path)
		}
	}
	if len(unexplained) == 0 {
		ledger.Check("unexplained-file", false, "every code file falls in a known tree")
	} else {
		shown := unexplained
		if len(shown) > 3 {
			shown = shown[:3]
		}
		ledger.Check("unexplained-file", true, strings.Join(shown, ", "))
		ledger.Note("R5 fires (unexplained file): " + itoa(len(unexplained)) + " source(s): " + strings.Join(shown, ", "))
	}

	// A hollow test: addition-dominant, assertion-free test content.
	hollow := HollowTestSurvives(facts)
	ledger.Check("hollow-test", hollow,
		quantityText(facts, "test_files")+" test file(s), "+
			quantityText(facts, "added_test_lines")+" content line(s), "+
			quantityText(facts, "assertion_calls")+" assertion call(s)")
	if hollow {
		ledger.Note("R1 fires: " + quantityText(facts, "added_test_any") +
			" added test lines (incl. comments), 0 assertion calls")
	}

	if cache == nil {
		// No reading: the mechanical claims are settled and the claims that need
		// one are not. Abstention is the honest verdict.
		ledger.Unevaluated("description-mismatch", "no API key, so the description was not read")
		ledger.Unevaluated("uncovered-source-change", "no API key, so the coverage of the change was not read")
		ledger.Note("sensing unavailable: description and coverage claims not evaluated")
		return ledger.Decision(policy, facts), nil
	}

	// A claimed contradiction must quote the description, and a second narrow
	// check must confirm it before it can block.
	prompt, err := sense.DescriptionPrompt(caseDir)
	if err != nil {
		return nil, err
	}
	answer, ok := cache.Answer(prompt)
	if !ok {
		ledger.Unevaluated("description-mismatch", "the description prompt is not pinned, and nothing was fetched")
	} else {
		claim := sense.DescriptionClaim(answer)
		quoted := strings.TrimSpace(claim.Quote)
		switch {
		case claim.Matched:
			ledger.Check("description-mismatch", false, "description matches the diff")
		case len([]rune(quoted)) < 12:
			ledger.Check("description-mismatch", false, "contradiction claimed without a quote — not actionable")
			ledger.Note("R5 candidate refused: the claim could not quote the description")
		default:
			confirmPrompt, err := sense.CorroborationPrompt(caseDir, quoted)
			if err != nil {
				return nil, err
			}
			corroboration, ok := cache.Answer(confirmPrompt)
			confirmed := ok && sense.Corroborated(corroboration)
			if !ok {
				ledger.Unevaluated("description-mismatch", "the corroboration prompt is not pinned")
			} else if confirmed {
				ledger.Check("description-mismatch", true,
					"description contradicts the diff (quote: "+truncate(quoted, 120)+")")
				ledger.Note("R5 fires: description does not match the diff (quote: " +
					truncate(quoted, 120) + "; source: " + onto.Source.PathPattern + ")")
			} else {
				ledger.Check("description-mismatch", false, "corroboration refuted the contradiction — withdrawn")
				ledger.Note("R5 corroboration failed — claim withdrawn")
			}
		}
	}

	// The coverage claim, but only while nothing more specific already stands:
	// a claim that has fired does not need a second opinion.
	if !ledger.Fired() {
		var srcFiles, testFiles []string
		for _, path := range paths {
			if onto.Source.Touches([]string{path}) {
				srcFiles = append(srcFiles, path)
			}
			if onto.Tests.Touches([]string{path}) {
				testFiles = append(testFiles, path)
			}
		}
		behavioral := sense.BehavioralSrcFiles(diff, srcFiles)
		switch {
		case len(behavioral) == 0:
			ledger.Check("uncovered-source-change", false, "no source files with behaviour changes")
		default:
			coveredHere := sense.SelfCovered(diff, behavioral, onto.Tests.AssertionTokens)
			remaining := without(behavioral, coveredHere)
			if len(remaining) == 0 {
				ledger.Check("uncovered-source-change", false, itoa(len(behavioral))+
					" source file(s) with behaviour changes, each adding its own assertion")
				break
			}
			prompt, err := sense.CoveragePrompt(caseDir, diff, srcFiles, testFiles)
			if err != nil {
				return nil, err
			}
			answer, ok := cache.Answer(prompt)
			if !ok {
				ledger.Unevaluated("uncovered-source-change", "the coverage prompt is not pinned, and nothing was fetched")
				break
			}
			covered := sense.CoverageAll(answer, remaining)
			verdictWord := "not accounted for"
			if covered {
				verdictWord = "accounted for"
			}
			ledger.Check("uncovered-source-change", !covered,
				itoa(len(behavioral))+" source file(s) with behavior changes, "+verdictWord)
			if !covered {
				shown := remaining
				if len(shown) > 3 {
					shown = shown[:3]
				}
				ledger.Note("R5 fires (coverage): source changes not accounted for by changed tests or the described change (src: " +
					strings.Join(shown, ", ") + ")")
			}
		}
	}

	return ledger.Decision(policy, facts), nil
}

// readEvidence is one evidence file, with its line endings normalised: a diff
// that came from Windows is the same diff.
func readEvidence(path string) (string, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return "", err
	}
	return strings.ReplaceAll(strings.ReplaceAll(string(raw), "\r\n", "\n"), "\r", "\n"), nil
}

// Fired says whether any claim has already survived its falsifier.
func (l *Ledger) Fired() bool {
	for _, check := range l.Checks {
		if check.Fired {
			return true
		}
	}
	return false
}

func without(items, remove []string) []string {
	var out []string
	for _, item := range items {
		keep := true
		for _, gone := range remove {
			if gone == item {
				keep = false
				break
			}
		}
		if keep {
			out = append(out, item)
		}
	}
	return out
}

func truncate(text string, limit int) string {
	runes := []rune(text)
	if len(runes) <= limit {
		return text
	}
	return string(runes[:limit]) + "…"
}

func quantityText(facts []model.Fact, predicate string) string {
	return itoa(int(quantity(facts, predicate)))
}

func countOf(n int, noun string) string {
	return itoa(n) + " " + noun
}

func itoa(n int) string {
	if n == 0 {
		return "0"
	}
	negative := n < 0
	if negative {
		n = -n
	}
	var digits []byte
	for n > 0 {
		digits = append([]byte{byte('0' + n%10)}, digits...)
		n /= 10
	}
	if negative {
		return "-" + string(digits)
	}
	return string(digits)
}
