// Package judgment is the decision document: ten named sections, and the
// renderings every surface reads rather than composing its own prose.
//
// A judgement is a document a person reads. The machine fields (`reasons`,
// `checks`) are the same data seen twice, and the one rule that keeps them from
// drifting is that a renderer reads the sections and never the machine index.
package judgment

import (
	"fmt"
	"sort"
	"strings"

	"facty.dev/facty/internal/model"
	"facty.dev/facty/internal/reasons"
)

// SectionDef is one section: its key, what a reader sees, and the question it
// answers.
type SectionDef struct {
	Key      string
	Heading  string
	Question string
}

// SectionTable is the document, in the order a judgment reads.
var SectionTable = [10]SectionDef{
	{"summary", "Summary", "What happened, and what was decided"},
	{"findings", "What I found", "The facts, one by one"},
	{"issues", "What I had to decide", "The claims that had to hold"},
	{"analysis", "The reasoning", "For each claim, the test applied and what the evidence did"},
	{"credibility", "What I believed", "Which sources were believed, and why"},
	{"authorities", "What came before", "Settled work products, and the weight each was given"},
	{"verdict", "The verdict", "The conclusion, and what it obliges"},
	{"order", "What follows", "The actions the conclusion licensed"},
	{"costs", "What it cost", "What reaching the decision spent"},
	{"trace", "The trace", "The derivation behind each finding"},
}

// The sentence an empty section carries. An empty section is a sentence, never
// an absent key: a reader must not have to tell "nothing here" from "we forgot".
const (
	NothingFound   = "No fact was materialised for this change, so there is nothing to report."
	NoClaim        = "No claim applied to this change."
	NoReasoning    = "No claim needed reasoning."
	NoSource       = "No source was weighed, because nothing was found."
	NoneCited      = "none cited"
	NothingFollows = "Nothing follows: no action was derived."
	NoTrace        = "The trace is empty, which means the decision was formed without one."
	NoSummary      = "The decision carries no summary."
	NoVerdict      = "The decision reached no verdict."
	NoCost         = "The decision recorded no cost."
)

// PackLicence is the one layer in force today.
const PackLicence = "pack:review-gate"

// Tone is how a line came out, so a surface may show it at a glance. The text
// says it too, so a surface that renders only Text is still telling the truth.
type Tone string

// The tones a line can wear; the text says the same thing.
const (
	Plain    Tone = ""
	Held     Tone = "held"
	Failed   Tone = "failed"
	Unopened Tone = "unopened"
	Note     Tone = "note"
)

// Line is one line of a section.
type Line struct {
	Text string `json:"text"`
	Tone Tone   `json:"tone,omitempty"`
}

func plainLine(text string) Line { return Line{Text: text} }
func tonedLine(text string, tone Tone) Line {
	return Line{Text: text, Tone: tone}
}

// Section is one of the ten, filled.
type Section struct {
	Key      string
	Heading  string
	Question string
	Lines    []Line
	Empty    string
}

// Kind is what a finding obliges. hard is an invariant that did not hold,
// soft is worth knowing, richness is evidence nobody could read, note is a
// counted fact with no consequence.
type Kind string

// The four kinds of finding: what one obliges is the policy's answer.
const (
	KindHard     Kind = "hard"
	KindSoft     Kind = "soft"
	KindRichness Kind = "richness"
	KindNote     Kind = "note"
)

// Disposition is what a finding of some kind obliges.
type Disposition string

// The four dispositions a finding of some kind can oblige.
const (
	Withhold Disposition = "withhold"
	Ask      Disposition = "ask"
	Comment  Disposition = "comment"
	Nothing  Disposition = "nothing"
)

// DispositionPolicy maps a kind to its disposition. The defaults are hard
// withholds, richness asks, soft comments, and a note needs no order.
type DispositionPolicy struct {
	pairs map[string]Disposition
}

// DefaultPolicy is the documented default: hard withholds, richness asks,
// soft comments, and a note needs no order.
func DefaultPolicy() DispositionPolicy {
	return DispositionPolicy{pairs: map[string]Disposition{
		string(KindHard):     Withhold,
		string(KindRichness): Ask,
		string(KindSoft):     Comment,
		string(KindNote):     Nothing,
	}}
}

// PolicyFromPairs reads the ontology's stated dispositions over the defaults.
// hard cannot be moved: a falsified invariant is not a risk appetite.
func PolicyFromPairs(pairs map[string]string) DispositionPolicy {
	policy := DefaultPolicy()
	for kind, disposition := range pairs {
		if kind == string(KindHard) {
			continue
		}
		policy.pairs[kind] = Disposition(disposition)
	}
	return policy
}

// Of is the disposition for one kind of finding.
func (p DispositionPolicy) Of(kind Kind) Disposition {
	if p.pairs == nil {
		return DefaultPolicy().Of(kind)
	}
	if disposition, ok := p.pairs[string(kind)]; ok {
		return disposition
	}
	return DefaultPolicy().Of(kind)
}

// Check is one claim the gate evaluated. A check that was never evaluated
// settles nothing: it is not a pass and it is not a refusal.
type Check struct {
	Rule      string `json:"rule"`
	Fired     bool   `json:"fired"`
	Detail    string `json:"detail"`
	Evaluated bool   `json:"evaluated"`
}

// Finding is what the decision found: the claims that did not hold, the claims
// that could not be read, and the counted facts worth knowing.
type Finding struct {
	Kind      Kind   `json:"kind"`
	Statement string `json:"statement"`
	Source    string `json:"source"`
	Claim     string `json:"claim,omitempty"`
	Fact      string `json:"fact,omitempty"`
}

// Issue is one claim the decision had to settle, and what became of it.
type Issue struct {
	Claim   string `json:"claim"`
	Outcome string `json:"outcome"`
}

// Analysis is the reasoning behind one issue: the claim, what would retire it,
// what the evidence did, and what was counted.
type Analysis struct {
	Issue     int    `json:"issue"`
	Rule      string `json:"rule"`
	Falsifier string `json:"falsifier"`
	Result    string `json:"result"`
	Evidence  string `json:"evidence"`
}

// Credibility is one source, weighed.
type Credibility struct {
	Source       string `json:"source"`
	Class        string `json:"class"`
	Corroborated bool   `json:"corroborated"`
	Discount     string `json:"discount,omitempty"`
}

// Authority is a settled work product, cited with the weight it was given.
type Authority struct {
	Work     string `json:"work"`
	Settled  string `json:"settled"`
	Class    string `json:"class"`
	AgeDays  *int   `json:"ageDays,omitempty"`
	Discount string `json:"discount,omitempty"`
}

// OrderElement is one action a verdict licensed. It is derived and never
// performed here.
type OrderElement struct {
	Verb           string            `json:"verb"`
	Target         string            `json:"target,omitempty"`
	Params         map[string]string `json:"params,omitempty"`
	Reason         string            `json:"reason"`
	Licence        string            `json:"licence"`
	IdempotencyKey string            `json:"idempotencyKey,omitempty"`
}

// Decision is the document: the machine fields and the sections they fill.
type Decision struct {
	ID          string         `json:"id,omitempty"`
	Verdict     string         `json:"verdict"`
	Reasons     []string       `json:"reasons"`
	Summary     string         `json:"summary,omitempty"`
	Checks      []Check        `json:"checks"`
	Trace       []string       `json:"trace"`
	Findings    []Finding      `json:"findings"`
	Issues      []Issue        `json:"issues"`
	Analysis    []Analysis     `json:"analysis"`
	Credibility []Credibility  `json:"credibility"`
	Authorities []Authority    `json:"authorities"`
	Order       []OrderElement `json:"order"`
	Calls       int            `json:"calls"`
	Tokens      int            `json:"tokens"`
}

// claimSlugs are the claims this gate makes. A check outside this set is a
// finding of the index layer, not a claim the changeset was judged by.
func claimSlugs() map[string]bool {
	return map[string]bool{
		"unparseable-changeset":   true,
		"unexplained-file":        true,
		"hollow-test":             true,
		"description-mismatch":    true,
		"uncovered-source-change": true,
	}
}

// Count is a count and its noun, agreeing. `1 claim`, `2 claims`: a document a
// person reads does not hedge with `claim(s)`.
func Count(n int, one, many string) string {
	if n == 1 {
		return "1 " + one
	}
	return fmt.Sprintf("%d %s", n, many)
}

// ClaimOf is the registry's plain-language condition, or a name for a check the
// registry does not know — an unregistered slug must not become the sentence a
// person reads.
func ClaimOf(slug string) string {
	said := reasons.Condition(slug)
	if said == slug {
		return fmt.Sprintf("An unregistered check (%s)", slug)
	}
	return said
}

func outcomeWord(kind Kind) string {
	switch kind {
	case KindHard:
		return "did not hold"
	case KindSoft:
		return "worth knowing"
	case KindRichness:
		return "not established"
	}
	return ""
}

func rank(kind Kind) int {
	switch kind {
	case KindHard:
		return 0
	case KindSoft:
		return 1
	case KindRichness:
		return 2
	}
	return 3
}

func toneOf(kind Kind) Tone {
	switch kind {
	case KindHard:
		return Failed
	case KindSoft:
		return Note
	case KindRichness:
		return Unopened
	}
	return Plain
}

func toneOfOutcome(outcome string) Tone {
	switch outcome {
	case "held":
		return Held
	case "did not hold":
		return Failed
	case "not evaluated":
		return Unopened
	}
	return Plain
}

func toneOfAnalysis(result string) Tone {
	switch result {
	case "did not fire":
		return Held
	case "fired":
		return Failed
	case "not evaluated":
		return Unopened
	}
	return Plain
}

func toneOfVerdict(verdict string) Tone {
	switch verdict {
	case "blocked":
		return Failed
	case "unproven":
		return Unopened
	}
	return Held
}

// Sentence is one mechanical fact as a sentence.
func Sentence(predicate string, value float64) string {
	n := value
	switch predicate {
	case "test_files":
		return fmt.Sprintf("%v test file(s) are touched", n)
	case "test_scaffolding":
		return fmt.Sprintf("%v test declaration(s) are present", n)
	case "test_deletions":
		return fmt.Sprintf("%v line(s) are removed from tests", n)
	case "added_test_any":
		return fmt.Sprintf("%v line(s) are added to tests, comments included", n)
	case "added_test_lines":
		return fmt.Sprintf("%v line(s) of test content are added", n)
	case "assertion_calls":
		return fmt.Sprintf("%v assertion call(s) are added", n)
	case "data_entries":
		return fmt.Sprintf("%v data entr(y/ies) are added", n)
	case "unparseable_clauses":
		return fmt.Sprintf("%v file(s) have orphaned closers", n)
	}
	return fmt.Sprintf("%s = %v", predicate, n)
}

// FindingsFrom turns the checks into findings, then adds the counted facts.
func FindingsFrom(checks []Check, facts []model.Fact) []Finding {
	claims := claimSlugs()
	findings := make([]Finding, 0, len(checks))
	for _, check := range checks {
		if !claims[check.Rule] {
			continue
		}
		statement := ClaimOf(check.Rule)
		if strings.TrimSpace(check.Detail) != "" {
			statement = statement + ": " + check.Detail
		}
		switch {
		case check.Evaluated && check.Fired:
			findings = append(findings, Finding{
				Kind: KindHard, Statement: statement, Source: "diff", Claim: check.Rule,
			})
		case !check.Evaluated:
			// A claim the gate could not read asks for the evidence; it does
			// not refuse and it does not pass.
			findings = append(findings, Finding{
				Kind: KindRichness, Statement: statement, Source: "gate", Claim: check.Rule,
			})
		}
	}
	for _, fact := range facts {
		if fact.ValueNum == nil || *fact.ValueNum == 0 {
			continue
		}
		source := ""
		if fact.Source != nil {
			source = *fact.Source
		}
		findings = append(findings, Finding{
			Kind: KindNote, Statement: Sentence(fact.Predicate, *fact.ValueNum),
			Source: source, Fact: fact.ID,
		})
	}
	return findings
}

// FailedClaims are the claims that did not hold, in a settled order.
func FailedClaims(findings []Finding) []string {
	var out []string
	for _, finding := range findings {
		if finding.Kind == KindHard && finding.Claim != "" {
			out = append(out, finding.Claim)
		}
	}
	sort.Strings(out)
	return dedupe(out)
}

// VerdictOf is what the findings oblige. A withholding finding decides it
// alone; an asking one makes the decision unproven unless something worse holds.
func VerdictOf(findings []Finding, policy DispositionPolicy) string {
	ask := false
	for _, finding := range findings {
		switch policy.Of(finding.Kind) {
		case Withhold:
			return "blocked"
		case Ask:
			ask = true
		}
	}
	if ask {
		return "unproven"
	}
	return "ready"
}

// OrderFor is the actions a verdict licenses. Deriving is not performing.
func OrderFor(verdict string, failed []string) []OrderElement {
	reason := "no claim fired; the comment records what was checked"
	switch verdict {
	case "blocked":
		reason = Count(len(failed), "claim", "claims") + " did not hold; the comment names the evidence and the remedy"
	case "unproven":
		reason = "a claim was never evaluated, so the comment says what could not be read"
	}
	order := []OrderElement{
		{Verb: "comment", Reason: reason, Licence: PackLicence},
		{
			Verb:    "add_label",
			Params:  map[string]string{"label": "facty:" + verdict},
			Reason:  fmt.Sprintf("so the review queue shows the verdict `%s` without opening the comment", verdict),
			Licence: PackLicence,
		},
	}
	// A pack may always conclude that a merge is recommended; only a policy
	// layer may license the merge itself, and that is not a pack's to grant.
	if verdict != "blocked" && verdict != "unproven" {
		order = append(order, OrderElement{
			Verb:    "recommend_merge",
			Reason:  "no claim fired, so the change is eligible to merge under the policy in force",
			Licence: PackLicence,
		})
	}
	return order
}

// Summarise is the summary section's sentence.
func Summarise(verdict string, failed []string) string {
	switch verdict {
	case "blocked":
		titles := make([]string, 0, len(failed))
		for _, slug := range failed {
			titles = append(titles, reasons.Title(slug))
		}
		return fmt.Sprintf("Block — %s: %s. The reasoning below names the evidence and what would change it.",
			Count(len(failed), "claim did not hold", "claims did not hold"),
			strings.Join(titles, "; "))
	case "unproven":
		return "Not proven — the mechanical claims were settled, but a claim that needs a reading was never evaluated. Nothing merges on an unevaluated claim."
	}
	return "Pass — no claim fired, and every source named below was believed. The change is eligible to merge under the policy in force."
}

// FillSections composes the document from what the decision already knows.
// The verdict is not passed in: it is what the findings oblige, through the
// policy.
func (d *Decision) FillSections(policy DispositionPolicy, facts []model.Fact, cited []Finding, authorities []Authority) {
	d.Findings = append(FindingsFrom(d.Checks, facts), cited...)
	sort.SliceStable(d.Findings, func(i, j int) bool {
		return rank(d.Findings[i].Kind) < rank(d.Findings[j].Kind)
	})
	claims := claimSlugs()
	d.Issues = nil
	for _, check := range d.Checks {
		if !claims[check.Rule] {
			continue
		}
		outcome := "held"
		switch {
		case !check.Evaluated:
			outcome = "not evaluated"
		case check.Fired:
			outcome = "did not hold"
		}
		d.Issues = append(d.Issues, Issue{Claim: ClaimOf(check.Rule), Outcome: outcome})
	}
	d.Analysis = nil
	issue := 0
	for _, check := range d.Checks {
		if !claims[check.Rule] {
			continue
		}
		result := "did not fire"
		switch {
		case !check.Evaluated:
			result = "not evaluated"
		case check.Fired:
			result = "fired"
		}
		d.Analysis = append(d.Analysis, Analysis{
			Issue: issue, Rule: check.Rule, Falsifier: reasons.Falsifier(check.Rule),
			Result: result, Evidence: check.Detail,
		})
		issue++
	}
	d.Credibility = credibility(facts, cited, authorities)
	d.Authorities = append([]Authority{}, authorities...)
	d.Verdict = VerdictOf(d.Findings, policy)
	d.Reasons = FailedClaims(d.Findings)
	d.Order = OrderFor(d.Verdict, d.Reasons)
	d.Summary = Summarise(d.Verdict, d.Reasons)
}

// StaleAfterDays is thirty days: a declared number, not a hidden one.
const StaleAfterDays = 30

// IsStale says whether a precedent is old enough to be read as history rather
// than as current practice.
func (a Authority) IsStale() bool {
	return a.AgeDays != nil && *a.AgeDays > StaleAfterDays
}

// credibility is the sources the decision read, weighed: one row per source,
// because the section answers "which sources did I believe", not "how many".
//
// Every source named by a fact is direct here — a mechanical fact is the thing
// itself, and the evidence classes that discriminate between sources arrive
// with the credibility work. Two sources get their own rows because they are
// not the same kind: the index is a parsed structure, and settled history is
// custom, and weighing both as direct is the flattening the classes prevent.
func credibility(facts []model.Fact, cited []Finding, authorities []Authority) []Credibility {
	var seen []string
	weigh := func(source string) {
		if source == "" || source == "index" || source == "history" {
			return
		}
		for _, known := range seen {
			if known == source {
				return
			}
		}
		seen = append(seen, source)
	}
	for _, fact := range facts {
		if fact.Source != nil {
			weigh(*fact.Source)
		}
	}
	for _, finding := range cited {
		weigh(finding.Source)
	}
	var rows []Credibility
	for _, finding := range cited {
		if finding.Source == "index" {
			rows = append(rows, Credibility{Source: "index", Class: "direct"})
			break
		}
	}
	if len(authorities) > 0 {
		discount := ""
		for _, authority := range authorities {
			if authority.IsStale() {
				discount = "age"
				break
			}
		}
		rows = append(rows, Credibility{
			Source: "settled history", Class: "custom",
			Corroborated: len(authorities) > 1, Discount: discount,
		})
	}
	for _, source := range seen {
		rows = append(rows, Credibility{Source: source, Class: "direct"})
	}
	return rows
}

// Sections is the document as sections, ready for either rendering.
func (d *Decision) Sections() []Section {
	findings := make([]Line, 0, len(d.Findings))
	for _, finding := range d.Findings {
		var text string
		if finding.Kind == KindNote {
			text = fmt.Sprintf("%s (%s)", finding.Statement, finding.Source)
		} else {
			text = fmt.Sprintf("%s — %s", finding.Statement, outcomeWord(finding.Kind))
		}
		findings = append(findings, tonedLine(text, toneOf(finding.Kind)))
	}
	issues := make([]Line, 0, len(d.Issues))
	for _, i := range d.Issues {
		issues = append(issues, tonedLine(fmt.Sprintf("%s — %s", i.Claim, i.Outcome), toneOfOutcome(i.Outcome)))
	}
	analysis := make([]Line, 0, len(d.Analysis))
	for _, a := range d.Analysis {
		observed := a.Evidence
		if observed == "" {
			observed = a.Result
		}
		text := fmt.Sprintf("%s — %s. It would have been retired by %s.", ClaimOf(a.Rule), observed, a.Falsifier)
		analysis = append(analysis, tonedLine(text, toneOfAnalysis(a.Result)))
	}
	cred := make([]Line, 0, len(d.Credibility))
	for _, c := range d.Credibility {
		corroboration := "not corroborated"
		if c.Corroborated {
			corroboration = "corroborated"
		}
		discount := ""
		if c.Discount != "" {
			discount = ", discounted for " + c.Discount
		}
		cred = append(cred, plainLine(fmt.Sprintf("%s — %s, %s%s", c.Source, c.Class, corroboration, discount)))
	}
	authorities := make([]Line, 0, len(d.Authorities))
	for _, a := range d.Authorities {
		age := ""
		if a.AgeDays != nil {
			age = fmt.Sprintf(", %d days old", *a.AgeDays)
		}
		discount := ""
		if a.Discount != "" {
			discount = ", discounted for " + a.Discount
		}
		authorities = append(authorities, plainLine(fmt.Sprintf("%s (%s, %s%s%s)", a.Work, a.Settled, a.Class, age, discount)))
	}
	order := make([]Line, 0, len(d.Order))
	for _, o := range d.Order {
		if o.Target == "" {
			order = append(order, plainLine(fmt.Sprintf("%s: %s", o.Verb, o.Reason)))
		} else {
			order = append(order, plainLine(fmt.Sprintf("%s on %s: %s", o.Verb, o.Target, o.Reason)))
		}
	}
	trace := make([]Line, 0, len(d.Trace))
	for _, line := range d.Trace {
		trace = append(trace, plainLine(line))
	}
	return []Section{
		{Key: "summary", Heading: SectionTable[0].Heading, Question: SectionTable[0].Question,
			Lines: nonEmpty(d.Summary), Empty: NoSummary},
		{Key: "findings", Heading: SectionTable[1].Heading, Question: SectionTable[1].Question,
			Lines: findings, Empty: NothingFound},
		{Key: "issues", Heading: SectionTable[2].Heading, Question: SectionTable[2].Question,
			Lines: issues, Empty: NoClaim},
		{Key: "analysis", Heading: SectionTable[3].Heading, Question: SectionTable[3].Question,
			Lines: analysis, Empty: NoReasoning},
		{Key: "credibility", Heading: SectionTable[4].Heading, Question: SectionTable[4].Question,
			Lines: cred, Empty: NoSource},
		{Key: "authorities", Heading: SectionTable[5].Heading, Question: SectionTable[5].Question,
			Lines: authorities, Empty: NoneCited},
		{Key: "verdict", Heading: SectionTable[6].Heading, Question: SectionTable[6].Question,
			Lines: verdictLines(d), Empty: NoVerdict},
		{Key: "order", Heading: SectionTable[7].Heading, Question: SectionTable[7].Question,
			Lines: order, Empty: NothingFollows},
		{Key: "costs", Heading: SectionTable[8].Heading, Question: SectionTable[8].Question,
			Lines: costLines(d.Calls, d.Tokens), Empty: NoCost},
		{Key: "trace", Heading: SectionTable[9].Heading, Question: SectionTable[9].Question,
			Lines: trace, Empty: NoTrace},
	}
}

func verdictLines(d *Decision) []Line {
	var head string
	switch d.Verdict {
	case "blocked":
		head = fmt.Sprintf("Block — %s. Merging is withheld until every claim holds.",
			Count(len(d.Reasons), "claim did not hold", "claims did not hold"))
	case "unproven":
		head = "Not proven — a claim was never evaluated. Merging is withheld until it is."
	default:
		head = "Pass — every claim held or was explained. The change is eligible to merge."
	}
	lines := []Line{tonedLine(head, toneOfVerdict(d.Verdict))}
	for _, slug := range d.Reasons {
		lines = append(lines, tonedLine(
			fmt.Sprintf("%s — the remedy: %s", ClaimOf(slug), reasons.Remedy(slug)), Failed))
	}
	return lines
}

func costLines(calls, tokens int) []Line {
	var head string
	switch calls {
	case 0:
		head = "No model call: every claim was settled mechanically."
	case 1:
		head = fmt.Sprintf("One claim was read from the model (%d tokens), and is pinned so the same change replays.", tokens)
	default:
		head = fmt.Sprintf("%d claims were read from the model (%d tokens), and are pinned so the same change replays.", calls, tokens)
	}
	lines := []Line{plainLine(head)}
	if calls > 0 {
		lines = append(lines, plainLine(fmt.Sprintf("Model spend: %d call(s), %d token(s).", calls, tokens)))
	}
	return lines
}

func nonEmpty(text string) []Line {
	if strings.TrimSpace(text) == "" {
		return nil
	}
	return []Line{plainLine(text)}
}

// RenderComment is the pull-request comment: the same sections, formatted for a
// reader with a merge button in front of them. The footer is context the caller
// has and the document does not, and it never joins a section.
func RenderComment(d *Decision, footer string) string {
	var out strings.Builder
	for i, section := range d.Sections() {
		fmt.Fprintf(&out, "## %d %s\n\n", i+1, section.Heading)
		body := sectionBody(section)
		if section.Key == "trace" {
			out.WriteString("<details><summary>Full trace</summary>\n\n")
			out.WriteString(body)
			out.WriteString("\n</details>\n\n")
		} else {
			out.WriteString(body)
			out.WriteString("\n\n")
		}
	}
	if footer != "" {
		fmt.Fprintf(&out, "\n<sub>%s</sub>\n", footer)
	}
	return out.String()
}

// RenderPlain is the command-line rendering: the same sections, unadorned, so a
// terminal and a pull request cannot tell different stories.
func RenderPlain(d *Decision) string {
	var out strings.Builder
	for i, section := range d.Sections() {
		fmt.Fprintf(&out, "%d %s\n", i+1, section.Heading)
		fmt.Fprintf(&out, "%s\n\n", sectionBody(section))
	}
	return strings.TrimRight(out.String(), "\n") + "\n"
}

// sectionBody is one section's lines as bullets, or its empty sentence.
func sectionBody(section Section) string {
	if len(section.Lines) == 0 {
		return section.Empty
	}
	texts := make([]string, 0, len(section.Lines))
	for _, line := range section.Lines {
		texts = append(texts, "- "+line.Text)
	}
	return strings.Join(texts, "\n")
}

func dedupe(items []string) []string {
	out := make([]string, 0, len(items))
	for i, item := range items {
		if i == 0 || item != items[i-1] {
			out = append(out, item)
		}
	}
	return out
}
