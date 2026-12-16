// Package strategy is the intent tree: one committed document whose invariants
// are between nodes.
//
// A solution names a problem that has to exist; an experiment names a solution
// that has to exist; evidence names a node that has to exist. That is why the
// tree is one document and not a set of rows: the invariants are between a
// node and its parent, and a row would let one half of a pair be written.
//
// The operations here are the only writers. The dashboard's admin panel creates
// rows by calling them and re-projecting, never by writing a row itself.
package strategy

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// TreePath is where the document lives, relative to a checkout's root.
const TreePath = "strategy/tree.json"

// Threshold is the stated line a slice is judged against: at least this, or at
// most that. One of the two, in the tree's own words.
type Threshold struct {
	AtLeast *float64 `json:"atLeast,omitempty"`
	AtMost  *float64 `json:"atMost,omitempty"`
}

// PassSignal is what the slice's threshold is read from and where the reading
// comes from.
type PassSignal struct {
	Measure   string    `json:"measure"`
	Threshold Threshold `json:"threshold"`
	Source    string    `json:"source"`
}

// Goal is the outcome the tree serves: one per tree.
type Goal struct {
	Type      string `json:"@type,omitempty"`
	ID        string `json:"id,omitempty"`
	Statement string `json:"statement"`
	Measure   string `json:"measure,omitempty"`
	Horizon   string `json:"horizon,omitempty"`
	Status    string `json:"status,omitempty"`
	Evidence  []any  `json:"evidence,omitempty"`
}

// Opportunity is a problem in the way of the goal.
type Opportunity struct {
	Type      string `json:"@type,omitempty"`
	ID        string `json:"id"`
	Parent    string `json:"parent,omitempty"`
	Statement string `json:"statement"`
	Status    string `json:"status,omitempty"`
	Evidence  []any  `json:"evidence,omitempty"`
}

// Solution is a bet: what would answer one opportunity.
type Solution struct {
	Type        string `json:"@type,omitempty"`
	ID          string `json:"id"`
	Opportunity string `json:"opportunity"`
	Statement   string `json:"statement"`
	Bet         string `json:"bet,omitempty"`
	Status      string `json:"status,omitempty"`
	Evidence    []any  `json:"evidence,omitempty"`
}

// Experiment is a slice: the smallest test of one bet.
type Experiment struct {
	Type       string     `json:"@type,omitempty"`
	ID         string     `json:"id"`
	Solution   string     `json:"solution"`
	Statement  string     `json:"statement"`
	Journey    string     `json:"journey,omitempty"`
	PassSignal PassSignal `json:"passSignal"`
	Stage      string     `json:"stage,omitempty"`
	Mode       string     `json:"mode,omitempty"`
	// Spec is where the spec derived from this slice lives, relative to the
	// checkout: the document a person works from, derived and never hand-edited.
	Spec string `json:"spec,omitempty"`
	// Outcome is what the last evaluation read and concluded, when one ran.
	Outcome  *Outcome `json:"outcome,omitempty"`
	Status   string   `json:"status,omitempty"`
	Evidence []any    `json:"evidence,omitempty"`
}

// Tree is the document.
type Tree struct {
	Type          string        `json:"@type,omitempty"`
	Goal          Goal          `json:"goal"`
	Opportunities []Opportunity `json:"opportunities"`
	Solutions     []Solution    `json:"solutions"`
	Experiments   []Experiment  `json:"experiments"`
}

// Load reads the tree from a checkout.
func Load(root string) (*Tree, error) {
	path := filepath.Join(root, TreePath)
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", TreePath, err)
	}
	var tree Tree
	if err := json.Unmarshal(raw, &tree); err != nil {
		return nil, fmt.Errorf("%s: %w", TreePath, err)
	}
	return &tree, nil
}

// Save writes the tree back, and is the last thing an operation does: the
// document is the record, and a row that is not in it is a bug. A tree saved
// where there was none is a checkout's first answer, so the directory is made.
func (t *Tree) Save(root string) error {
	raw, err := json.MarshalIndent(t, "", "  ")
	if err != nil {
		return err
	}
	path := filepath.Join(root, TreePath)
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		return err
	}
	return os.WriteFile(path, append(raw, '\n'), 0o644)
}

// NextID is the next free identifier for a kind of node: the highest number
// taken across the whole tree, plus one.
func (t *Tree) NextID(prefix string) string {
	highest := 0
	consider := func(id string) {
		rest, ok := strings.CutPrefix(id, prefix+"-")
		if !ok {
			return
		}
		if n, err := strconv.Atoi(rest); err == nil && n > highest {
			highest = n
		}
	}
	consider(t.Goal.ID)
	for _, o := range t.Opportunities {
		consider(o.ID)
	}
	for _, s := range t.Solutions {
		consider(s.ID)
	}
	for _, e := range t.Experiments {
		consider(e.ID)
	}
	return fmt.Sprintf("%s-%d", prefix, highest+1)
}

// SetGoal states the outcome. One goal per tree, so this refuses when one is
// already stated with different words rather than quietly replacing the outcome
// the work serves.
//
// The same statement again is a fill, not a rewrite: an outcome that arrived
// without a measure can be completed, and nothing else about it can be moved.
func (t *Tree) SetGoal(statement, measure, horizon string) (string, error) {
	statement = strings.TrimSpace(statement)
	if strings.TrimSpace(statement) == "" {
		return "", fmt.Errorf("an outcome needs a statement")
	}
	if strings.TrimSpace(t.Goal.ID) != "" {
		if t.Goal.Statement != statement {
			return "", fmt.Errorf("the tree already states an outcome: %s", t.Goal.ID)
		}
		if strings.TrimSpace(t.Goal.Measure) != "" {
			return "", fmt.Errorf("%s already states how that outcome is recognised", t.Goal.ID)
		}
		if strings.TrimSpace(measure) == "" {
			return "", fmt.Errorf("%s is stated: the fill has to name a measure", t.Goal.ID)
		}
		t.Goal.Measure = strings.TrimSpace(measure)
		return t.Goal.ID, nil
	}
	t.Goal = Goal{
		Type: "Goal", ID: "GOAL-1", Statement: statement,
		Measure: strings.TrimSpace(measure), Horizon: strings.TrimSpace(horizon),
		Status: "active",
	}
	return t.Goal.ID, nil
}

// AddOpportunity states a problem. A parent must be a problem in this tree.
func (t *Tree) AddOpportunity(statement, parent, status string) (string, error) {
	if strings.TrimSpace(statement) == "" {
		return "", fmt.Errorf("a problem needs a statement, in the words of whoever has it")
	}
	if parent != "" && !t.hasOpportunity(parent) {
		return "", fmt.Errorf("%s is not a problem in this tree", parent)
	}
	if status == "" {
		status = "supported"
	}
	id := t.NextID("OPP")
	t.Opportunities = append(t.Opportunities, Opportunity{
		Type: "Opportunity", ID: id, Parent: parent,
		Statement: strings.TrimSpace(statement), Status: status,
	})
	return id, nil
}

// AddSolution states a bet. It names an opportunity, and that opportunity has
// to exist: a solution to nothing is not a bet, it is a sentence.
func (t *Tree) AddSolution(opportunity, statement, bet string) (string, error) {
	if !t.hasOpportunity(opportunity) {
		return "", fmt.Errorf("%s is not a problem in this tree", opportunity)
	}
	if strings.TrimSpace(statement) == "" {
		return "", fmt.Errorf("a solution needs a statement")
	}
	id := t.NextID("SOL")
	t.Solutions = append(t.Solutions, Solution{
		Type: "Solution", ID: id, Opportunity: opportunity,
		Statement: strings.TrimSpace(statement), Bet: strings.TrimSpace(bet), Status: "proposed",
	})
	return id, nil
}

// AddExperiment states a slice against a solution. It carries the signal that
// would pass it, because a slice with nothing that could fail it is not a test.
func (t *Tree) AddExperiment(solution, statement, journey, measure, source string, atMost float64) (string, error) {
	if !t.hasSolution(solution) {
		return "", fmt.Errorf("%s is not a solution in this tree", solution)
	}
	if strings.TrimSpace(statement) == "" {
		return "", fmt.Errorf("a slice needs a statement")
	}
	if strings.TrimSpace(measure) == "" {
		return "", fmt.Errorf("a slice needs a measure: how the signal is read")
	}
	limit := atMost
	id := t.NextID("EXP")
	t.Experiments = append(t.Experiments, Experiment{
		Type: "Experiment", ID: id, Solution: solution,
		Statement: strings.TrimSpace(statement), Journey: strings.TrimSpace(journey),
		PassSignal: PassSignal{
			Measure: strings.TrimSpace(measure), Threshold: Threshold{AtMost: &limit},
			Source: strings.TrimSpace(source),
		},
		Stage: "spike", Mode: "diverge", Status: "planned",
	})
	return id, nil
}

// SetStatus records where a node stands. A node that was in force and no longer
// is stays in the tree: a verdict that relied on it must still be able to
// explain itself, so retiring is a status and never a removal.
func (t *Tree) SetStatus(node, status string) error {
	if strings.TrimSpace(status) == "" {
		return fmt.Errorf("a status says where the node stands; an empty one says nothing")
	}
	if !t.hasNode(node) {
		return fmt.Errorf("%s is not a node in this tree", node)
	}
	changed := false
	for i := range t.Opportunities {
		if t.Opportunities[i].ID == node {
			t.Opportunities[i].Status = status
			changed = true
		}
	}
	for i := range t.Solutions {
		if t.Solutions[i].ID == node {
			t.Solutions[i].Status = status
			changed = true
		}
	}
	for i := range t.Experiments {
		if t.Experiments[i].ID == node {
			t.Experiments[i].Status = status
			changed = true
		}
	}
	if node == t.Goal.ID {
		t.Goal.Status = status
		changed = true
	}
	if !changed {
		return fmt.Errorf("%s is not a node in this tree", node)
	}
	return nil
}

// SetStatement states a node in other words. It is not a new decision: the id,
// the parent and everything the node is evidence for stay where they are.
func (t *Tree) SetStatement(node, statement string) error {
	if strings.TrimSpace(statement) == "" {
		return fmt.Errorf("a node needs a statement; an empty one says nothing")
	}
	if !t.hasNode(node) {
		return fmt.Errorf("%s is not a node in this tree", node)
	}
	for i := range t.Opportunities {
		if t.Opportunities[i].ID == node {
			t.Opportunities[i].Statement = strings.TrimSpace(statement)
			return nil
		}
	}
	for i := range t.Solutions {
		if t.Solutions[i].ID == node {
			t.Solutions[i].Statement = strings.TrimSpace(statement)
			return nil
		}
	}
	for i := range t.Experiments {
		if t.Experiments[i].ID == node {
			t.Experiments[i].Statement = strings.TrimSpace(statement)
			return nil
		}
	}
	if node == t.Goal.ID {
		t.Goal.Statement = strings.TrimSpace(statement)
		return nil
	}
	return fmt.Errorf("%s is not a node in this tree", node)
}

// AttachEvidence records what was seen, on a node that has to exist.
func (t *Tree) AttachEvidence(node, kind, reference, note string) (string, error) {
	if !t.hasNode(node) {
		return "", fmt.Errorf("%s is not a node in this tree", node)
	}
	if strings.TrimSpace(reference) == "" {
		return "", fmt.Errorf("evidence needs a reference: something a reader can follow")
	}
	entry := map[string]any{"kind": kind, "reference": reference, "note": note}
	switch {
	case node == t.Goal.ID:
		t.Goal.Evidence = append(t.Goal.Evidence, entry)
	case strings.HasPrefix(node, "OPP-"):
		for i := range t.Opportunities {
			if t.Opportunities[i].ID == node {
				t.Opportunities[i].Evidence = append(t.Opportunities[i].Evidence, entry)
			}
		}
	case strings.HasPrefix(node, "SOL-"):
		for i := range t.Solutions {
			if t.Solutions[i].ID == node {
				t.Solutions[i].Evidence = append(t.Solutions[i].Evidence, entry)
			}
		}
	case strings.HasPrefix(node, "EXP-"):
		for i := range t.Experiments {
			if t.Experiments[i].ID == node {
				t.Experiments[i].Evidence = append(t.Experiments[i].Evidence, entry)
			}
		}
	}
	return node, nil
}

func (t *Tree) hasOpportunity(id string) bool {
	for _, o := range t.Opportunities {
		if o.ID == id {
			return true
		}
	}
	return false
}

func (t *Tree) hasSolution(id string) bool {
	for _, s := range t.Solutions {
		if s.ID == id {
			return true
		}
	}
	return false
}

func (t *Tree) hasNode(id string) bool {
	if id == t.Goal.ID && id != "" {
		return true
	}
	if t.hasOpportunity(id) || t.hasSolution(id) {
		return true
	}
	for _, e := range t.Experiments {
		if e.ID == id {
			return true
		}
	}
	return false
}
