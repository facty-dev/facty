package mcp

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/ops"
)

func exchange(t *testing.T, server *Server, lines ...string) []map[string]any {
	t.Helper()
	server.In = strings.NewReader(strings.Join(lines, "\n") + "\n")
	var out strings.Builder
	server.Out = &out
	if err := server.Serve(); err != nil {
		t.Fatalf("serve: %v", err)
	}
	var answers []map[string]any
	for _, line := range strings.Split(strings.TrimSpace(out.String()), "\n") {
		if line == "" {
			continue
		}
		var answer map[string]any
		if err := json.Unmarshal([]byte(line), &answer); err != nil {
			t.Fatalf("answer is not JSON: %v: %s", err, line)
		}
		answers = append(answers, answer)
	}
	return answers
}

func corpus(name string) string {
	return filepath.Join("..", "..", "tests/gate-corpus", name)
}

func ontologyPath() string {
	return filepath.Join("..", "..", ".facty/ontologies/facty-dev-facty.corpus.json")
}

// The tool list is the registry's: every operation a model may call, and
// nothing else. A tool outside the table cannot be reached.
func TestTheToolListIsTheRegistrysModelCallableOperations(t *testing.T) {
	answers := exchange(t, &Server{},
		`{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}`,
		`{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}`)
	if len(answers) != 2 {
		t.Fatalf("got %d answers, want 2", len(answers))
	}
	result, _ := answers[1]["result"].(map[string]any)
	tools, _ := result["tools"].([]any)
	if len(tools) != len(ops.Callable()) {
		t.Fatalf("the tool list has %d entries, the registry has %d", len(tools), len(ops.Callable()))
	}
	for i, tool := range tools {
		entry, _ := tool.(map[string]any)
		want := "facty_" + ops.Callable()[i].Name
		if entry["name"] != want {
			t.Errorf("tool %d is %v, want %s", i, entry["name"], want)
		}
		if _, ok := entry["inputSchema"].(map[string]any); !ok {
			t.Errorf("tool %s has no schema", want)
		}
	}
}

// A call runs the operation and hands back the document it rendered.
func TestACallReturnsTheJudgment(t *testing.T) {
	call := `{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"facty_gate","arguments":{"case":"` +
		corpus("03-unparseable-diff") + `","ontology":"` + ontologyPath() + `"}}}`
	answers := exchange(t, &Server{}, call)
	result, _ := answers[0]["result"].(map[string]any)
	content, _ := result["content"].([]any)
	if len(content) != 1 {
		t.Fatalf("the result carries %d content entries", len(content))
	}
	body, _ := content[0].(map[string]any)
	text, _ := body["text"].(string)
	if !strings.Contains(text, "Merging is withheld") {
		t.Fatalf("the judgment does not carry the verdict:\n%s", text)
	}
}

// A tool nobody declared is refused, and an unknown method is a protocol error
// rather than a tool error.
func TestAnUnknownToolAndAnUnknownMethodAreRefused(t *testing.T) {
	answers := exchange(t, &Server{},
		`{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"facty_merge","arguments":{}}}`,
		`{"jsonrpc":"2.0","id":2,"method":"frobnicate","params":{}}`)
	for i, answer := range answers {
		if answer["error"] == nil {
			t.Errorf("answer %d was not refused: %v", i, answer)
		}
	}
	err0, _ := answers[0]["error"].(map[string]any)
	if !strings.Contains(err0["message"].(string), "no such tool") {
		t.Errorf("the refusal does not name the tool: %v", err0)
	}
	err1, _ := answers[1]["error"].(map[string]any)
	if err1["code"].(float64) != -32601 {
		t.Errorf("an unknown method answered with %v, want -32601", err1["code"])
	}
}

// A call that may spend is counted, and the count is checked before the handler
// runs: a refusal costs nothing.
func TestTheSpendCapRefusesBeforeTheOperationRuns(t *testing.T) {
	server := &Server{MaxSpend: 1}
	call := `{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"facty_gate","arguments":{"case":"` +
		corpus("06-config-only") + `","ontology":"` + ontologyPath() + `"}}}`
	call2 := strings.Replace(call, `"id":1`, `"id":2`, 1)
	answers := exchange(t, server, call, call2)
	if answers[0]["error"] != nil {
		t.Fatalf("the first call was refused: %v", answers[0]["error"])
	}
	if answers[1]["error"] == nil {
		t.Fatal("the second call spent past the cap")
	}
	message, _ := answers[1]["error"].(map[string]any)["message"].(string)
	if !strings.Contains(message, "may spend 1 model calls") {
		t.Fatalf("the refusal does not say why: %s", message)
	}
}

// A notification has no answer: the protocol has one-way messages, and
// answering one is noise.
func TestANotificationGetsNoAnswer(t *testing.T) {
	answers := exchange(t, &Server{}, `{"jsonrpc":"2.0","method":"notifications/initialized"}`)
	if len(answers) != 0 {
		t.Fatalf("a notification was answered: %v", answers)
	}
}
