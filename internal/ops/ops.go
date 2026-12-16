// Package ops is the operation registry: one operation declared once, with its
// CLI path, its parameters, whether a model may call it, and whether it spends.
//
// The CLI and the MCP server both read this table, so the two surfaces cannot
// disagree about what an operation is. The direction of the rule is one way: an
// operation a model may call must be reachable on the CLI, never the reverse.
// Merging is the capability a model must not call, and it is absent here rather
// than guarded somewhere else.
package ops

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	"facty.dev/facty/internal/adopt"
	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/interview"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/keys"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/pack"
	"facty.dev/facty/internal/sense"
	"facty.dev/facty/internal/strategy"
)

// Param is one argument an operation takes.
type Param struct {
	Name        string `json:"name"`
	Description string `json:"description"`
	Required    bool   `json:"required"`
	Kind        string `json:"kind"` // "string" | "boolean" | "number"
}

// Op is one operation.
type Op struct {
	Name    string   // the operation, and the MCP tool is facty_<name>
	CLI     []string // the path the CLI answers
	Summary string
	Params  []Param
	MCP     bool // whether a model may call it
	Run     func(args map[string]any) (string, error)

	spends bool
}

// Spends says whether calling this operation may reach a provider.
func (o Op) Spends() bool { return o.spends }

// Registry is the table. One entry today; the surface is written for the set.
var Registry = []Op{
	{
		Name:    "interview_answer",
		CLI:     []string{"interview", "answer"},
		Summary: "Answer one slot of the ontology interview. A tree's answers go through the operation that owns the edit.",
		Params: []Param{
			{Name: "slot", Description: "the slot the answer fills, as `facty interview` names it", Required: true, Kind: "string"},
			{Name: "value", Description: "the answer", Required: true, Kind: "string"},
			{Name: "kind", Description: "which interview: ost or ontology; ontology by default", Kind: "string"},
			{Name: "root", Description: "the checkout to write", Kind: "string"},
		},
		MCP: false, // intent enters from a person
		Run: func(args map[string]any) (string, error) {
			name := text(args, "kind")
			if name == "" {
				name = "ontology"
			}
			kind, err := interviewKind(name)
			if err != nil {
				return "", err
			}
			return interview.Answer(kind, root(args), text(args, "slot"), text(args, "value"))
		},
	},
	{
		Name:    "interview_guide",
		CLI:     []string{"interview", "guide"},
		Summary: "Conduct the interview at a terminal: ask, write the answer, ask what the write opened.",
		Params: []Param{
			{Name: "kind", Description: "which interview: ost or ontology; ost by default", Kind: "string"},
			{Name: "root", Description: "the checkout to read", Kind: "string"},
		},
		MCP: false, // typing the answers is a person's
		Run: func(args map[string]any) (string, error) {
			kind, err := interviewKind(text(args, "kind"))
			if err != nil {
				return "", err
			}
			if err := interview.Guide(kind, root(args), os.Stdin, os.Stdout); err != nil {
				return "", err
			}
			return "", nil
		},
	},
	{
		Name:    "interview_next",
		CLI:     []string{"interview"},
		Summary: "The interview's next question, as JSON: the slot still open, in the words a person reads.",
		Params: []Param{
			{Name: "kind", Description: "which interview: ost (the tree) or ontology (the shape of a repository)", Kind: "string"},
			{Name: "root", Description: "the checkout to read", Kind: "string"},
		},
		MCP: true, // a harness reads the feed and puts the question to a person
		Run: func(args map[string]any) (string, error) {
			kind, err := interviewKind(text(args, "kind"))
			if err != nil {
				return "", err
			}
			feed, err := interview.NextFeed(kind, root(args))
			if err != nil {
				return "", err
			}
			raw, err := json.MarshalIndent(feed, "", "  ")
			if err != nil {
				return "", err
			}
			return string(raw), nil
		},
	},
	{
		Name:    "adopt",
		CLI:     []string{"adopt"},
		Summary: "Induce an ontology from a checkout and write the report a maintainer reads.",
		Params: []Param{
			{Name: "checkout", Description: "the checkout to read", Required: true, Kind: "string"},
		},
		MCP: false, // adoption is a person's decision, and it writes into their checkout
		Run: func(args map[string]any) (string, error) {
			checkout := text(args, "checkout")
			induced, err := ontology.Induce(checkout)
			if err != nil {
				return "", err
			}
			adopted := adopt.Adopted{Dir: checkout, Ontology: induced}
			report, err := adopt.Write(adopted, checkout)
			if err != nil {
				return "", err
			}
			return adopted.Summary() + "\nreport: " + report, nil
		},
	},
	{
		Name:    "gate",
		CLI:     []string{"gate"},
		Summary: "Judge one changeset and return the judgment document.",
		Params: []Param{
			{Name: "case", Description: "the case directory, holding evidence/", Required: true, Kind: "string"},
			{Name: "ontology", Description: "the repository's ontology document", Required: true, Kind: "string"},
			{Name: "cache", Description: "a directory of pinned answers, so a reading replays", Kind: "string"},
		},
		MCP:    true,
		spends: true,
		Run:    runGate,
	},
	{
		Name:    "cases",
		CLI:     []string{"cases"},
		Summary: "List the signed packs under this checkout and verify each one.",
		Params: []Param{
			{Name: "root", Description: "the checkout to read", Kind: "string"},
		},
		MCP: true,
		Run: func(args map[string]any) (string, error) {
			root := text(args, "root")
			if root == "" {
				root = "."
			}
			return CasesText(Cases(root)), nil
		},
	},
	{
		Name:    "explain",
		CLI:     []string{"explain"},
		Summary: "Render a decision document: the verdict, the remedy and the trace.",
		Params: []Param{
			{Name: "decision", Description: "the path to a decision JSON file", Required: true, Kind: "string"},
		},
		MCP: true,
		Run: func(args map[string]any) (string, error) {
			raw, err := os.ReadFile(text(args, "decision"))
			if err != nil {
				return "", err
			}
			return ExplainText(raw)
		},
	},
	{
		Name:    "ost_goal_create",
		CLI:     []string{"strategy", "goal-create"},
		Summary: "State the outcome the tree serves: one per tree, and the first thing the interview asks for.",
		Params: []Param{
			{Name: "statement", Description: "the outcome, in one sentence", Required: true, Kind: "string"},
			{Name: "measure", Description: "how you would recognise that outcome", Kind: "string"},
			{Name: "horizon", Description: "when the outcome should hold", Kind: "string"},
			{Name: "root", Description: "the checkout holding the tree", Kind: "string"},
		},
		MCP: false, // intent enters from a person
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			statement := text(args, "statement")
			if statement == "" {
				return "", fmt.Errorf("goal-create needs a statement")
			}
			return tree.SetGoal(statement, text(args, "measure"), text(args, "horizon"))
		}),
	},
	{
		Name:    "ost_opportunity_create",
		CLI:     []string{"strategy", "opportunity-create"},
		Summary: "State a problem in the way of the outcome.",
		Params: []Param{
			{Name: "statement", Description: "the problem, in the words of whoever has it", Required: true, Kind: "string"},
			{Name: "parent", Description: "the problem this one sits under", Kind: "string"},
			{Name: "status", Description: "supported, validated or retired", Kind: "string"},
		},
		MCP: false, // intent enters from a person, and the tree's invariants are between nodes
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			return tree.AddOpportunity(text(args, "statement"), text(args, "parent"), text(args, "status"))
		}),
	},
	{
		Name:    "ost_solution_create",
		CLI:     []string{"strategy", "solution-create"},
		Summary: "State a bet: what would answer one problem.",
		Params: []Param{
			{Name: "opportunity", Description: "the problem the bet answers", Required: true, Kind: "string"},
			{Name: "statement", Description: "what you would do", Required: true, Kind: "string"},
			{Name: "bet", Description: "what the bet is", Kind: "string"},
		},
		MCP: true,
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			return tree.AddSolution(text(args, "opportunity"), text(args, "statement"), text(args, "bet"))
		}),
	},
	{
		Name:    "ost_experiment_create",
		CLI:     []string{"strategy", "experiment-create"},
		Summary: "State a slice: the smallest test of one bet, with the signal that would pass it.",
		Params: []Param{
			{Name: "solution", Description: "the bet this slice tests", Required: true, Kind: "string"},
			{Name: "statement", Description: "the hypothesis", Required: true, Kind: "string"},
			{Name: "measure", Description: "how the signal is read", Required: true, Kind: "string"},
			{Name: "source", Description: "where the reading comes from", Kind: "string"},
			{Name: "journey", Description: "the path a person walks", Kind: "string"},
		},
		MCP: true,
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			return tree.AddExperiment(text(args, "solution"), text(args, "statement"),
				text(args, "journey"), text(args, "measure"), text(args, "source"), 0)
		}),
	},
	{
		Name:    "ost_evidence_attach",
		CLI:     []string{"strategy", "evidence-attach"},
		Summary: "Record what was seen, on a node that has to exist.",
		Params: []Param{
			{Name: "node", Description: "the node the evidence is about", Required: true, Kind: "string"},
			{Name: "kind", Description: "what kind of evidence", Required: true, Kind: "string"},
			{Name: "reference", Description: "something a reader can follow", Required: true, Kind: "string"},
			{Name: "note", Description: "what it showed", Kind: "string"},
		},
		MCP: true,
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			return tree.AttachEvidence(text(args, "node"), text(args, "kind"), text(args, "reference"), text(args, "note"))
		}),
	},
	{
		Name:    "inbox",
		CLI:     []string{"inbox"},
		Summary: "List the questions waiting on a person, from .facty/questions.",
		Params: []Param{
			{Name: "root", Description: "the checkout to read", Kind: "string"},
		},
		MCP: true,
		Run: func(args map[string]any) (string, error) {
			root := text(args, "root")
			if root == "" {
				root = "."
			}
			return InboxText(root), nil
		},
	},
	{
		Name:    "keys_init",
		CLI:     []string{"keys", "init"},
		Summary: "Make an Ed25519 keypair in the key store and print its fingerprint.",
		Params: []Param{
			{Name: "dir", Description: "the key store; FACTY_KEYS_DIR or ~/.facty/keys by default", Kind: "string"},
		},
		MCP: false, // a model does not mint keys
		Run: func(args map[string]any) (string, error) {
			dir := text(args, "dir")
			if dir == "" {
				dir = keys.Dir()
			}
			fingerprint, err := keys.Create(dir)
			if err != nil {
				return "", err
			}
			return fingerprint, nil
		},
	},
	{
		Name:    "keys_list",
		CLI:     []string{"keys", "list"},
		Summary: "List the keys in the store, by fingerprint.",
		Params: []Param{
			{Name: "dir", Description: "the key store", Kind: "string"},
		},
		MCP: true,
		Run: func(args map[string]any) (string, error) {
			dir := text(args, "dir")
			if dir == "" {
				dir = keys.Dir()
			}
			fingerprints, err := keys.List(dir)
			if err != nil {
				return "", err
			}
			if len(fingerprints) == 0 {
				return "no key in " + dir + ": make one with `facty keys init`", nil
			}
			return strings.Join(fingerprints, "\n") + "\n", nil
		},
	},
	{
		Name:    "pack_sign",
		CLI:     []string{"pack", "sign"},
		Summary: "Sign a pack's canonical manifest with a key from the store, and name that key in the manifest.",
		Params: []Param{
			{Name: "dir", Description: "the pack directory", Required: true, Kind: "string"},
			{Name: "fingerprint", Description: "the key to sign with, as `facty keys list` names it", Required: true, Kind: "string"},
			{Name: "keys", Description: "the key store; FACTY_KEYS_DIR or ~/.facty/keys by default", Kind: "string"},
		},
		MCP: false, // a model does not sign packs
		Run: func(args map[string]any) (string, error) {
			dir, fingerprint := text(args, "dir"), text(args, "fingerprint")
			keysDir := text(args, "keys")
			if keysDir == "" {
				keysDir = keys.Dir()
			}
			if err := pack.Sign(dir, keysDir, fingerprint); err != nil {
				return "", err
			}
			return dir + ": signed by " + fingerprint, nil
		},
	},
	{
		Name:    "pack_verify",
		CLI:     []string{"pack", "verify"},
		Summary: "Verify a signed pack: the signature over the canonical manifest, and every contents hash.",
		Params: []Param{
			{Name: "dir", Description: "the pack directory", Required: true, Kind: "string"},
		},
		MCP: true,
		Run: func(args map[string]any) (string, error) {
			dir := text(args, "dir")
			if err := pack.Verify(dir); err != nil {
				return "", err
			}
			return dir + ": verified", nil
		},
	},
	{
		Name:    "ost_node_update",
		CLI:     []string{"strategy", "node-update"},
		Summary: "Restate a node, or record where it stands. A retired node stays in the tree.",
		Params: []Param{
			{Name: "node", Description: "the node, such as OPP-8", Required: true, Kind: "string"},
			{Name: "statement", Description: "the node in other words", Kind: "string"},
			{Name: "status", Description: "where it stands: supported, validated, retired", Kind: "string"},
		},
		MCP: false, // intent enters from a person
		Run: treeWrite(func(tree *strategy.Tree, args map[string]any) (string, error) {
			node := text(args, "node")
			statement, status := text(args, "statement"), text(args, "status")
			if statement == "" && status == "" {
				return "", fmt.Errorf("node-update needs a statement, a status, or both")
			}
			if statement != "" {
				if err := tree.SetStatement(node, statement); err != nil {
					return "", err
				}
			}
			if status != "" {
				if err := tree.SetStatus(node, status); err != nil {
					return "", err
				}
			}
			return node + " updated", nil
		}),
	},
}

// CasesRow is one signed pack as the catalog shows it: what it is and whether
// it verifies. A pack that fails is listed with the reason rather than hidden.
type CasesRow struct {
	ID       string `json:"id"`
	Version  string `json:"version"`
	Kind     string `json:"kind"`
	Verified bool   `json:"verified"`
	Reason   string `json:"reason,omitempty"`
}

// Cases lists every signed pack under a checkout and verifies each.
func Cases(root string) []CasesRow {
	dirs, err := pack.Packs(root)
	if err != nil {
		return nil
	}
	sort.Strings(dirs)
	rows := make([]CasesRow, 0, len(dirs))
	for _, dir := range dirs {
		raw, err := os.ReadFile(filepath.Join(dir, "manifest.json"))
		if err != nil {
			continue
		}
		var manifest struct {
			ID      string `json:"id"`
			Version string `json:"version"`
			Kind    string `json:"kind"`
		}
		if err := json.Unmarshal(raw, &manifest); err != nil {
			continue
		}
		row := CasesRow{ID: manifest.ID, Version: manifest.Version, Kind: manifest.Kind}
		if err := pack.Verify(dir); err != nil {
			row.Reason = err.Error()
		} else {
			row.Verified = true
		}
		rows = append(rows, row)
	}
	return rows
}

// CasesText is the catalog as a person reads it.
func CasesText(rows []CasesRow) string {
	var out strings.Builder
	for _, row := range rows {
		state := "verified"
		if !row.Verified {
			state = "NOT VERIFIED — " + row.Reason
		}
		fmt.Fprintf(&out, "%-32s %-8s %-8s %s\n", row.ID, row.Version, row.Kind, state)
	}
	return out.String()
}

// ExplainText renders a decision document the way the gate prints one.
func ExplainText(raw []byte) (string, error) {
	var decision judgment.Decision
	if err := json.Unmarshal(raw, &decision); err != nil {
		return "", fmt.Errorf("the file is not a decision document: %w", err)
	}
	return judgment.RenderPlain(&decision), nil
}

// InboxText lists the questions waiting on a person, from .facty/questions.
func InboxText(root string) string {
	entries, err := os.ReadDir(filepath.Join(root, ".facty", "questions"))
	if err != nil {
		return "nothing is waiting: no question needs a person\n"
	}
	var lines []string
	for _, entry := range entries {
		if entry.IsDir() || !strings.HasSuffix(entry.Name(), ".json") {
			continue
		}
		raw, err := os.ReadFile(filepath.Join(root, ".facty", "questions", entry.Name()))
		if err != nil {
			continue
		}
		var question struct {
			ID     string `json:"id"`
			Slot   string `json:"slot"`
			Status string `json:"status"`
			Text   string `json:"text"`
		}
		if err := json.Unmarshal(raw, &question); err != nil {
			continue
		}
		if question.Status == "" {
			question.Status = "open"
		}
		lines = append(lines, fmt.Sprintf("%s\t%s\t%s\t%s", question.ID, question.Slot, question.Status, question.Text))
	}
	sort.Strings(lines)
	if len(lines) == 0 {
		return "nothing is waiting: no question needs a person\n"
	}
	return strings.Join(lines, "\n") + "\n"
}

// treeWrite is one operating on the tree: load the document, call the
// operation, save it. A failed validation leaves the document untouched.
func treeWrite(op func(tree *strategy.Tree, args map[string]any) (string, error)) func(map[string]any) (string, error) {
	return func(args map[string]any) (string, error) {
		root := text(args, "root")
		if root == "" {
			root = "."
		}
		tree, err := strategy.Load(root)
		if err != nil {
			return "", err
		}
		id, err := op(tree, args)
		if err != nil {
			return "", err
		}
		if err := tree.Save(root); err != nil {
			return "", err
		}
		return id, nil
	}
}

func runGate(args map[string]any) (string, error) {
	caseDir := text(args, "case")
	if caseDir == "" {
		return "", fmt.Errorf("gate needs a case directory")
	}
	ontologyPath := text(args, "ontology")
	if ontologyPath == "" {
		ontologyPath = ".facty/ontology.json"
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return "", err
	}
	var cache *sense.Cache
	if dir := text(args, "cache"); dir != "" {
		cache = &sense.Cache{Dir: dir, Backend: "pydantic"}
	}
	decision, err := gate.Decide(caseDir, onto, judgment.DefaultPolicy(), cache)
	if err != nil {
		return "", err
	}
	return judgment.RenderPlain(decision), nil
}

func text(args map[string]any, key string) string {
	if value, ok := args[key].(string); ok {
		return value
	}
	return ""
}

// root is the checkout an operation reads, `.` when nobody names one.
func root(args map[string]any) string {
	if given := text(args, "root"); given != "" {
		return given
	}
	return "."
}

// interviewKind reads the kind a caller named, ost when nobody named one.
func interviewKind(name string) (interview.Kind, error) {
	if name == "" {
		return interview.Ost, nil
	}
	kind, ok := interview.ParseKind(name)
	if !ok {
		return "", fmt.Errorf("no interview kind %q: ost or ontology", name)
	}
	return kind, nil
}

// Find is the operation called name.
func Find(name string) (Op, bool) {
	for _, op := range Registry {
		if op.Name == name {
			return op, true
		}
	}
	return Op{}, false
}

// Callable is the operations a model may call, in the table's order.
func Callable() []Op {
	var out []Op
	for _, op := range Registry {
		if op.MCP {
			out = append(out, op)
		}
	}
	return out
}

// Schema is the JSON Schema of an operation's arguments: object, with the
// required names listed and each parameter typed.
func (o Op) Schema() map[string]any {
	properties := map[string]any{}
	var required []string
	for _, param := range o.Params {
		properties[param.Name] = map[string]any{
			"type":        param.Kind,
			"description": param.Description,
		}
		if param.Required {
			required = append(required, param.Name)
		}
	}
	sort.Strings(required)
	schema := map[string]any{"type": "object", "properties": properties}
	if len(required) > 0 {
		schema["required"] = required
	}
	return schema
}

// entry is one operation as it is written down: the handler is not data.
type entry struct {
	Name    string   `json:"name"`
	CLI     []string `json:"cli"`
	Summary string   `json:"summary"`
	Params  []Param  `json:"params"`
	MCP     bool     `json:"mcp"`
	Spends  bool     `json:"spends"`
}

// JSON is the registry as a document: every operation, its CLI path, its
// parameters, whether a model may call it and whether it may spend.
func JSON() ([]byte, error) {
	entries := make([]entry, 0, len(Registry))
	for _, op := range Registry {
		entries = append(entries, entry{
			Name: op.Name, CLI: op.CLI, Summary: op.Summary,
			Params: op.Params, MCP: op.MCP, Spends: op.Spends(),
		})
	}
	return json.MarshalIndent(entries, "", "  ")
}

// Table is the registry as a person reads it.
func Table() string {
	var out strings.Builder
	out.WriteString("name\tmcp\tspends\tcli\tsummary\n")
	for _, op := range Registry {
		fmt.Fprintf(&out, "%s\t%t\t%t\t%s\t%s\n",
			op.Name, op.MCP, op.Spends(), strings.Join(op.CLI, " "), op.Summary)
	}
	return out.String()
}
