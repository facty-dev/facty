// Package engine is the deterministic engine: chain, prune, rank, verdict.
//
// Pure functions over committed documents. There is no model call, no clock and
// no random source here, and a test fails the build if this package grows one:
// the same artifacts in produce the same verdict out, which is what makes a
// replay a replay rather than a re-run.
//
// Every iteration over a map is sorted first. Go randomises map order, so a
// loop that walked one would give a different `via` list, a different
// derivation order and a different trace on the next run of the same binary.
package engine

import (
	"crypto/sha1"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"math"
	"sort"

	"facty.dev/facty/internal/model"
)

// The ranking weights. They are arithmetic on stated inputs, and a port may
// choose differently, but a port that chooses differently does not reproduce
// the pinned scores.
const (
	WClaims  = 0.6
	WSupport = 0.3
	WPrior   = 0.1
)

// Pack is the knowledge base a run reads.
type Pack struct {
	Rules       []model.Rule
	Hypotheses  []model.Hypothesis
	Constraints []model.Constraint
	Questions   []model.Question
}

// Derivation is the lineage edge: this fact, from this rule, over these
// premises.
type Derivation struct {
	ID   string   `json:"id"`
	Fact string   `json:"fact"`
	Rule string   `json:"rule"`
	Via  []string `json:"via"`
}

// Ranking is one hypothesis as the engine scores it: the arithmetic written
// down, not just its result.
type Ranking struct {
	Hypothesis   string  `json:"hypothesis"`
	Status       string  `json:"status"`
	Score        float64 `json:"score"`
	ClaimsProven float64 `json:"claimsProven"`
	Support      float64 `json:"support"`
	Prior        float64 `json:"prior"`
}

// Verdict is the judged result of one phase.
type Verdict struct {
	ID              string    `json:"id"`
	Case            string    `json:"case"`
	Phase           string    `json:"phase"`
	Winner          string    `json:"winner,omitempty"`
	Ranking         []Ranking `json:"ranking"`
	Questions       []string  `json:"questions"`
	RecommendedTest string    `json:"recommendedTest,omitempty"`
	Trace           []string  `json:"trace"`
}

// RunResult is one completed pass, with the parts the verdict is rendered from.
type RunResult struct {
	Verdict     Verdict
	Ranking     []Ranking
	Derived     []string
	Events      []string
	Recommended string
	Winner      string
	Questions   []model.Question
}

// State is the run state: committed facts, plus what this run derived.
type State struct {
	Facts         map[string]model.Fact
	Derivations   map[string]Derivation
	OpenQuestions map[string]model.Question
	Raises        map[string]bool
}

// NewState is a run state with nothing in it yet.
func NewState() *State {
	return &State{
		Facts:         map[string]model.Fact{},
		Derivations:   map[string]Derivation{},
		OpenQuestions: map[string]model.Question{},
		Raises:        map[string]bool{},
	}
}

// InsertFacts adds the evidence a run starts from.
func (s *State) InsertFacts(facts []model.Fact) {
	for _, fact := range facts {
		s.Facts[fact.ID] = fact
	}
}

// factIDs is the order everything else reads the facts in.
func (s *State) factIDs() []string {
	ids := make([]string, 0, len(s.Facts))
	for id := range s.Facts {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	return ids
}

// ── the condition vocabulary ────────────────────────────────────────────────

// value is the one value a fact or a condition carries. A document may state
// one of three, never two, and the order they are read in is the order the
// artifacts were written in: string, then bool, then number.
type value struct {
	kind string // "valueString" | "valueBool" | "valueNum"
	text string
	flag bool
	num  float64
}

func factValue(f model.Fact) (value, bool) {
	switch {
	case f.ValueString != nil:
		return value{kind: "valueString", text: *f.ValueString}, true
	case f.ValueBool != nil:
		return value{kind: "valueBool", flag: *f.ValueBool}, true
	case f.ValueNum != nil:
		return value{kind: "valueNum", num: *f.ValueNum}, true
	}
	return value{}, false
}

func condValue(c model.Condition) (value, bool) {
	switch {
	case c.ValueString != nil:
		return value{kind: "valueString", text: *c.ValueString}, true
	case c.ValueBool != nil:
		return value{kind: "valueBool", flag: *c.ValueBool}, true
	case c.ValueNum != nil:
		return value{kind: "valueNum", num: *c.ValueNum}, true
	}
	return value{}, false
}

func (v value) equal(o value) bool {
	if v.kind != o.kind {
		return false
	}
	switch v.kind {
	case "valueString":
		return v.text == o.text
	case "valueBool":
		return v.flag == o.flag
	case "valueNum":
		return v.num == o.num
	}
	return false
}

// compareValues is numeric, boolean or lexicographic, and only between two
// values of the same kind: a string is not "less than" a number, and a
// comparison that says otherwise is not a comparison.
func compareValues(op string, left, right value) bool {
	if left.kind != right.kind {
		return false
	}
	var ord int
	switch left.kind {
	case "valueNum":
		ord = compareFloat(left.num, right.num)
	case "valueString":
		ord = compareString(left.text, right.text)
	case "valueBool":
		ord = compareBool(left.flag, right.flag)
	default:
		return false
	}
	switch op {
	case "lt":
		return ord < 0
	case "le":
		return ord <= 0
	case "gt":
		return ord > 0
	case "ge":
		return ord >= 0
	}
	return false
}

func compareFloat(a, b float64) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

func compareString(a, b string) int {
	switch {
	case a < b:
		return -1
	case a > b:
		return 1
	}
	return 0
}

func compareBool(a, b bool) int {
	switch {
	case a == b:
		return 0
	case !a:
		return -1
	default:
		return 1
	}
}

// fieldValue reads the named value column of a fact.
func fieldValue(f model.Fact, field string) (value, bool) {
	switch field {
	case "valueString":
		if f.ValueString != nil {
			return value{kind: field, text: *f.ValueString}, true
		}
	case "valueBool":
		if f.ValueBool != nil {
			return value{kind: field, flag: *f.ValueBool}, true
		}
	case "valueNum":
		if f.ValueNum != nil {
			return value{kind: field, num: *f.ValueNum}, true
		}
	}
	return value{}, false
}

// ConditionMatches says whether one condition holds for one fact. The fact map
// is needed for the comparisons between two facts.
func ConditionMatches(cond model.Condition, fact model.Fact, facts map[string]model.Fact) bool {
	if fact.Subject != cond.Subject || fact.Predicate != cond.Predicate {
		return false
	}
	if cond.Cmp == nil {
		// A `var` binds the clause to its siblings and matches any value;
		// without one the clause is a typed equality.
		if cond.Var != nil {
			return true
		}
		want, ok := condValue(cond)
		if !ok {
			return false
		}
		got, ok := factValue(fact)
		return ok && got.equal(want)
	}
	op := *cond.Cmp
	var field string
	var literal value
	var hasLiteral bool
	if cond.CompareToSubject != nil {
		field = "valueNum"
		if cond.ValueField != nil {
			field = *cond.ValueField
		}
	} else {
		want, ok := condValue(cond)
		if !ok {
			return false
		}
		literal, hasLiteral, field = want, true, want.kind
	}
	left, ok := fieldValue(fact, field)
	if !ok {
		return false
	}
	if hasLiteral {
		return compareValues(op, left, literal)
	}
	if cond.CompareToSubject == nil || cond.CompareToPredicate == nil {
		return false
	}
	ids := make([]string, 0, len(facts))
	for id := range facts {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	for _, id := range ids {
		other := facts[id]
		if other.Subject != *cond.CompareToSubject || other.Predicate != *cond.CompareToPredicate {
			continue
		}
		if right, ok := fieldValue(other, field); ok && compareValues(op, left, right) {
			return true
		}
	}
	return false
}

// Exists is "some fact matches this condition": the shape a claim and a
// constraint both ask.
func Exists(facts map[string]model.Fact, cond model.Condition) bool {
	for _, fact := range facts {
		if ConditionMatches(cond, fact, facts) {
			return true
		}
	}
	return false
}

// candidateIDs is the facts a condition matches, in id order.
func candidateIDs(cond model.Condition, state *State) []string {
	var ids []string
	for _, id := range state.factIDs() {
		if ConditionMatches(cond, state.Facts[id], state.Facts) {
			ids = append(ids, id)
		}
	}
	return ids
}

// ── forward chaining ────────────────────────────────────────────────────────

// derivationID is the lineage edge's own identity: the rule and its premises,
// in a settled order. Two runs that reach a fact the same way reach the same
// id, so a trace cites an edge rather than an accident of iteration order.
func derivationID(ruleID string, premises []string) string {
	sorted := append([]string{}, premises...)
	sort.Strings(sorted)
	sum := sha1.Sum([]byte(ruleID + ":" + join(sorted, ",")))
	digest := hex.EncodeToString(sum[:])
	return "der-" + digest[:12]
}

func join(parts []string, sep string) string {
	out := ""
	for i, part := range parts {
		if i > 0 {
			out += sep
		}
		out += part
	}
	return out
}

func factFromTemplate(template model.FactTemplate, ruleID string) model.Fact {
	kind := "derived"
	if template.Type != "" {
		kind = template.Type
	}
	confidence := 1.0
	if template.Confidence != nil {
		confidence = *template.Confidence
	}
	source := "rule:" + ruleID
	return model.Fact{
		JSONType:    "Fact",
		ID:          template.ID,
		Type:        kind,
		Subject:     template.Subject,
		Predicate:   template.Predicate,
		ValueBool:   template.ValueBool,
		ValueNum:    template.ValueNum,
		ValueString: template.ValueString,
		Confidence:  &confidence,
		Source:      &source,
	}
}

// expandMatches is the cartesian product of each condition's candidates: a
// rule row binds one fact per condition.
func expandMatches(rule model.Rule, state *State) [][]string {
	combos := [][]string{{}}
	for _, cond := range whenOf(rule) {
		ids := candidateIDs(cond, state)
		if len(ids) == 0 {
			return nil
		}
		next := make([][]string, 0, len(combos)*len(ids))
		for _, combo := range combos {
			for _, id := range ids {
				extended := append(append([]string{}, combo...), id)
				next = append(next, extended)
			}
		}
		combos = next
	}
	return combos
}

type effects struct {
	derived []string
	events  []string
	changed bool
}

// applyAction applies one action of a firing rule. Only a new fact advances the
// fixpoint: re-deriving a fact that is already there changes nothing.
func applyAction(action model.Action, rule model.Rule, premises []string, state *State, done *effects) {
	switch action.Op {
	case "derive":
		if action.Fact == nil {
			return
		}
		if _, exists := state.Facts[action.Fact.ID]; exists {
			return
		}
		state.Facts[action.Fact.ID] = factFromTemplate(*action.Fact, rule.ID)
		id := derivationID(rule.ID, premises)
		if _, exists := state.Derivations[id]; !exists {
			state.Derivations[id] = Derivation{
				ID: id, Fact: action.Fact.ID, Rule: rule.ID, Via: append([]string{}, premises...),
			}
		}
		done.derived = append(done.derived, action.Fact.ID)
		done.changed = true
	case "raise":
		names := ""
		if action.Hypotheses != nil {
			names = join(*action.Hypotheses, ",")
		}
		done.events = append(done.events, fmt.Sprintf("raise %s by %s", names, rule.ID))
	case "open":
		if action.Question == nil {
			return
		}
		question := *action.Question
		priority := 99.0
		if question.Priority != nil {
			priority = *question.Priority
		}
		status := "open"
		raisedBy := "rule:" + rule.ID
		if question.RaisedBy != nil {
			raisedBy = *question.RaisedBy
		}
		question.Priority = &priority
		question.Status = &status
		question.RaisedBy = &raisedBy
		state.OpenQuestions[question.ID] = question
		done.events = append(done.events, fmt.Sprintf("open %s by %s", question.ID, rule.ID))
	}
}

func forwardChain(pack Pack, state *State) ([]string, []string) {
	var done effects
	rounds := 0
	for {
		done.changed = false
		rounds++
		if rounds > 1000 {
			break // a valid pack converges far sooner
		}
		for _, rule := range pack.Rules {
			for _, premises := range expandMatches(rule, state) {
				for _, action := range thenOf(rule) {
					applyAction(action, rule, premises, state, &done)
				}
			}
		}
		if !done.changed {
			break
		}
	}
	return done.derived, done.events
}

// ── prune, rank, verdict ────────────────────────────────────────────────────

// candidate is a hypothesis with the runtime facts the pack does not carry.
type candidate struct {
	hypothesis model.Hypothesis
	status     string
	prunedBy   string
	support    float64
}

func applyConstraints(pack Pack, state *State) ([]candidate, map[string]float64, []string) {
	hyps := make([]candidate, 0, len(pack.Hypotheses))
	for _, hypothesis := range pack.Hypotheses {
		hyps = append(hyps, candidate{hypothesis: hypothesis, status: "open"})
	}
	support := map[string]float64{}
	var events []string
	for _, constraint := range pack.Constraints {
		index := -1
		for i := range hyps {
			if hyps[i].hypothesis.ID == constraint.Hypothesis {
				index = i
				break
			}
		}
		if index < 0 || hyps[index].status == "pruned" {
			continue
		}
		hit := true
		for _, cond := range derefConditions(constraint.When) {
			if !Exists(state.Facts, cond) {
				hit = false
				break
			}
		}
		if !hit {
			continue
		}
		switch constraint.Type {
		case "eliminate":
			hyps[index].status = "pruned"
			hyps[index].prunedBy = constraint.ID
			events = append(events, fmt.Sprintf("pruned %s by %s", hyps[index].hypothesis.ID, constraint.ID))
		case "support":
			if constraint.Field != nil {
				want, ok := constraintValue(constraint)
				if !ok || !hypothesisField(hyps[index].hypothesis, *constraint.Field).equal(want) {
					continue
				}
			}
			support[hyps[index].hypothesis.ID]++
			hyps[index].support = support[hyps[index].hypothesis.ID]
			events = append(events, fmt.Sprintf("support %s by %s", hyps[index].hypothesis.ID, constraint.ID))
		}
	}
	return hyps, support, events
}

func constraintValue(c model.Constraint) (value, bool) {
	switch {
	case c.ValueString != nil:
		return value{kind: "valueString", text: *c.ValueString}, true
	case c.ValueNum != nil:
		return value{kind: "valueNum", num: *c.ValueNum}, true
	}
	return value{}, false
}

// hypothesisField is the hypothesis's own attributes as a comparison target:
// what a support constraint may name.
func hypothesisField(h model.Hypothesis, field string) value {
	switch field {
	case "prior":
		if h.Prior != nil {
			return value{kind: "valueNum", num: *h.Prior}
		}
	case "killer":
		if h.Killer != nil {
			return value{kind: "valueString", text: *h.Killer}
		}
	case "horse_fate":
		if h.HorseFate != nil {
			return value{kind: "valueString", text: *h.HorseFate}
		}
	case "mechanism":
		if h.Mechanism != nil {
			return value{kind: "valueString", text: *h.Mechanism}
		}
	case "status":
		return value{kind: "valueString", text: h.Status}
	}
	return value{}
}

func round6(x float64) float64 {
	return math.Round(x*1_000_000) / 1_000_000
}

func rank(state *State, hyps []candidate, support map[string]float64) []Ranking {
	ranking := make([]Ranking, 0, len(hyps))
	for _, h := range hyps {
		sup := support[h.hypothesis.ID]
		prior := 0.0
		if h.hypothesis.Prior != nil {
			prior = *h.hypothesis.Prior
		}
		if h.status == "pruned" {
			ranking = append(ranking, Ranking{
				Hypothesis: h.hypothesis.ID, Status: "pruned", Score: 0, ClaimsProven: 0,
				Support: sup, Prior: prior,
			})
			continue
		}
		claims := derefConditions(h.hypothesis.Claims)
		proven := 0
		for _, claim := range claims {
			if Exists(state.Facts, claim) {
				proven++
			}
		}
		ratio := 0.0
		if len(claims) > 0 {
			ratio = float64(proven) / float64(len(claims))
		}
		score := WClaims*ratio + WSupport*math.Min(sup, 3.0)/3.0 + WPrior*prior
		ranking = append(ranking, Ranking{
			Hypothesis: h.hypothesis.ID, Status: "open", Score: score,
			ClaimsProven: ratio, Support: sup, Prior: prior,
		})
	}
	sort.SliceStable(ranking, func(i, j int) bool {
		if ranking[i].Score != ranking[j].Score {
			return ranking[i].Score > ranking[j].Score
		}
		return ranking[i].Hypothesis < ranking[j].Hypothesis
	})
	return ranking
}

// settleQuestions is slot filling: a question is answered once a fact carries
// its slot's predicate, and moot once every hypothesis it discriminates is
// gone. Both are recomputed every pass, so answering one can retire several.
func settleQuestions(state *State, alive map[string]bool) {
	ids := make([]string, 0, len(state.OpenQuestions))
	for id := range state.OpenQuestions {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	for _, id := range ids {
		question := state.OpenQuestions[id]
		if question.Status != nil && *question.Status != "open" {
			continue
		}
		answered := false
		if question.Slot != "" {
			for _, fact := range state.Facts {
				if fact.Predicate == question.Slot {
					answered = true
					break
				}
			}
		}
		status := "open"
		if answered {
			status = "answered"
		} else if question.Discriminates != nil && len(*question.Discriminates) > 0 {
			stillAlive := false
			for _, hypothesis := range *question.Discriminates {
				if alive[hypothesis] {
					stillAlive = true
					break
				}
			}
			if !stillAlive {
				status = "moot"
			}
		}
		question.Status = &status
		state.OpenQuestions[id] = question
	}
}

// rankQuestions orders what is left: what still splits the survivors, then
// priority, then id.
func rankQuestions(state *State, alive map[string]bool) []model.Question {
	type scored struct {
		alive    int
		priority float64
		question model.Question
	}
	var questions []scored
	ids := make([]string, 0, len(state.OpenQuestions))
	for id := range state.OpenQuestions {
		ids = append(ids, id)
	}
	sort.Strings(ids)
	for _, id := range ids {
		question := state.OpenQuestions[id]
		if question.Status == nil || *question.Status != "open" {
			continue
		}
		discriminates := 0
		if question.Discriminates != nil {
			for _, hypothesis := range *question.Discriminates {
				if alive[hypothesis] {
					discriminates++
				}
			}
		}
		priority := 99.0
		if question.Priority != nil {
			priority = *question.Priority
		}
		questions = append(questions, scored{discriminates, priority, question})
	}
	sort.SliceStable(questions, func(i, j int) bool {
		if questions[i].alive != questions[j].alive {
			return questions[i].alive > questions[j].alive
		}
		if questions[i].priority != questions[j].priority {
			return questions[i].priority < questions[j].priority
		}
		return questions[i].question.ID < questions[j].question.ID
	})
	out := make([]model.Question, 0, len(questions))
	for _, q := range questions {
		out = append(out, q.question)
	}
	return out
}

// RunPhase is one deterministic pass: chain, prune, rank, questions, verdict.
func RunPhase(pack Pack, state *State, name, phase string) RunResult {
	derived, raiseEvents := forwardChain(pack, state)
	hyps, support, constraintEvents := applyConstraints(pack, state)
	for _, event := range raiseEvents {
		state.Raises[event] = true
	}
	ranking := rank(state, hyps, support)
	alive := map[string]bool{}
	for _, r := range ranking {
		if r.Status == "open" {
			alive[r.Hypothesis] = true
		}
	}
	settleQuestions(state, alive)
	questions := rankQuestions(state, alive)
	recommended := ""
	if len(questions) > 0 {
		recommended = questions[0].ID
	}
	winner := ""
	if len(alive) == 1 && len(ranking) > 0 {
		winner = ranking[0].Hypothesis
	}

	trace := make([]string, 0, len(state.Derivations))
	for id := range state.Derivations {
		trace = append(trace, id)
	}
	sort.Strings(trace)
	var prunedEvents []string
	for _, event := range constraintEvents {
		if len(event) > 7 && event[:7] == "pruned " {
			prunedEvents = append(prunedEvents, event)
		}
	}
	sort.Strings(prunedEvents)
	prunedEvents = dedupe(prunedEvents)
	trace = append(trace, prunedEvents...)
	raises := make([]string, 0, len(state.Raises))
	for event := range state.Raises {
		raises = append(raises, event)
	}
	sort.Strings(raises)
	trace = append(trace, raises...)

	rounded := make([]Ranking, 0, len(ranking))
	for _, r := range ranking {
		r.Score, r.ClaimsProven, r.Support, r.Prior =
			round6(r.Score), round6(r.ClaimsProven), round6(r.Support), round6(r.Prior)
		rounded = append(rounded, r)
	}
	questionIDs := make([]string, 0, len(questions))
	for _, q := range questions {
		questionIDs = append(questionIDs, q.ID)
	}
	verdict := Verdict{
		ID:              "verdict-" + name + "-" + phase,
		Case:            name,
		Phase:           phase,
		Winner:          winner,
		Ranking:         rounded,
		Questions:       questionIDs,
		RecommendedTest: recommended,
		Trace:           trace,
	}
	return RunResult{
		Verdict:     verdict,
		Ranking:     ranking,
		Derived:     derived,
		Events:      constraintEvents,
		Recommended: recommended,
		Winner:      winner,
		Questions:   questions,
	}
}

func dedupe(items []string) []string {
	out := items[:0]
	for i, item := range items {
		if i == 0 || item != items[i-1] {
			out = append(out, item)
		}
	}
	return out
}

// ── the pack ────────────────────────────────────────────────────────────────

func whenOf(rule model.Rule) []model.Condition { return derefConditions(rule.When) }
func thenOf(rule model.Rule) []model.Action    { return derefActions(rule.Then) }
func derefConditions(c *[]model.Condition) []model.Condition {
	if c == nil {
		return nil
	}
	return *c
}

func derefActions(a *[]model.Action) []model.Action {
	if a == nil {
		return nil
	}
	return *a
}

var cmpOps = map[string]bool{"lt": true, "le": true, "gt": true, "ge": true}

// PackFromDocs builds a pack from bundle documents, ignoring the artifact
// types the engine does not read. The comparison vocabulary is closed: an
// unknown operator is refused here rather than treated as "no match" forever.
func PackFromDocs(docs []json.RawMessage) (Pack, error) {
	var pack Pack
	for _, raw := range docs {
		var probe struct {
			Type string `json:"@type"`
		}
		if err := json.Unmarshal(raw, &probe); err != nil {
			return Pack{}, err
		}
		var err error
		switch probe.Type {
		case "Rule":
			var doc model.Rule
			err = json.Unmarshal(raw, &doc)
			pack.Rules = append(pack.Rules, doc)
		case "Hypothesis":
			var doc model.Hypothesis
			err = json.Unmarshal(raw, &doc)
			pack.Hypotheses = append(pack.Hypotheses, doc)
		case "Constraint":
			var doc model.Constraint
			err = json.Unmarshal(raw, &doc)
			pack.Constraints = append(pack.Constraints, doc)
		case "Question":
			var doc model.Question
			err = json.Unmarshal(raw, &doc)
			pack.Questions = append(pack.Questions, doc)
		}
		if err != nil {
			return Pack{}, fmt.Errorf("invalid %s document: %w", probe.Type, err)
		}
	}
	if err := checkCmp(&pack); err != nil {
		return Pack{}, err
	}
	sortByRuleID(&pack)
	return pack, nil
}

func checkCmp(pack *Pack) error {
	check := func(owner string, conditions []model.Condition) error {
		for _, c := range conditions {
			if c.Cmp != nil && !cmpOps[*c.Cmp] {
				return fmt.Errorf("%s: unknown cmp operator %q — use lt|le|gt|ge", owner, *c.Cmp)
			}
		}
		return nil
	}
	for _, rule := range pack.Rules {
		if err := check("Rule "+rule.ID, whenOf(rule)); err != nil {
			return err
		}
	}
	for _, hypothesis := range pack.Hypotheses {
		if err := check("Hypothesis "+hypothesis.ID, derefConditions(hypothesis.Claims)); err != nil {
			return err
		}
	}
	for _, constraint := range pack.Constraints {
		if err := check("Constraint "+constraint.ID, derefConditions(constraint.When)); err != nil {
			return err
		}
	}
	return nil
}

func sortByRuleID(pack *Pack) {
	sort.Slice(pack.Rules, func(i, j int) bool { return pack.Rules[i].ID < pack.Rules[j].ID })
	sort.Slice(pack.Hypotheses, func(i, j int) bool { return pack.Hypotheses[i].ID < pack.Hypotheses[j].ID })
	sort.Slice(pack.Constraints, func(i, j int) bool {
		return pack.Constraints[i].ID < pack.Constraints[j].ID
	})
	sort.Slice(pack.Questions, func(i, j int) bool { return pack.Questions[i].ID < pack.Questions[j].ID })
}
