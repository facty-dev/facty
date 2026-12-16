package main

import (
	"bytes"
	"encoding/json"
	"strings"
	"testing"

	"facty.dev/facty/internal/mcp"
	"facty.dev/facty/internal/ops"
)

// The direction of the rule is one way: every operation a model may call is
// reachable from a terminal. The reverse is not required — merging would be on
// the tool list — so this pins only the direction that must hold.
func TestEveryModelCallableOperationIsReachableFromTheCLI(t *testing.T) {
	for _, op := range ops.Callable() {
		dispatched, ok := lookupOp(op.CLI)
		if !ok {
			t.Errorf("%s has a CLI path the dispatcher does not find: %v", op.Name, op.CLI)
			continue
		}
		if dispatched.Name != op.Name {
			t.Errorf("%v dispatches %s, not %s", op.CLI, dispatched.Name, op.Name)
		}
	}
}

// Both surfaces answer the same bytes for the same operation: the CLI prints
// what the MCP server returns, because one handler serves both.
func TestTheCLIAndTheMCPServerAnswerTheSameBytes(t *testing.T) {
	root := "../.."
	fromCLI := runCaptured(t, "cases", "--root", root)
	fromMCP := callMCP(t, "facty_cases", map[string]any{"root": root})
	if fromMCP != fromCLI {
		t.Fatalf("the two surfaces disagree:\nCLI: %q\nMCP: %q", fromCLI, fromMCP)
	}
}

// callMCP runs one tools/call through a session and returns its text.
func callMCP(t *testing.T, name string, arguments map[string]any) string {
	t.Helper()
	request, err := json.Marshal(map[string]any{
		"jsonrpc": "2.0", "id": 1, "method": "tools/call",
		"params": map[string]any{"name": name, "arguments": arguments},
	})
	if err != nil {
		t.Fatalf("marshal: %v", err)
	}
	var out bytes.Buffer
	server := &mcp.Server{In: strings.NewReader(string(request) + "\n"), Out: &out}
	if err := server.Serve(); err != nil {
		t.Fatalf("serve: %v", err)
	}
	var answer struct {
		Result struct {
			Content []struct {
				Text string `json:"text"`
			} `json:"content"`
		} `json:"result"`
		Error *struct {
			Message string `json:"message"`
		} `json:"error"`
	}
	if err := json.Unmarshal(bytes.TrimSpace(out.Bytes()), &answer); err != nil {
		t.Fatalf("answer %q: %v", out.String(), err)
	}
	if answer.Error != nil {
		t.Fatalf("the call was refused: %s", answer.Error.Message)
	}
	if len(answer.Result.Content) != 1 {
		t.Fatalf("the result carries %d entries: %s", len(answer.Result.Content), out.String())
	}
	return answer.Result.Content[0].Text + "\n"
}
