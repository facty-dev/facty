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
	"sort"
	"strings"

	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/sense"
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
