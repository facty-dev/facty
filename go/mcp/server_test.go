package mcp

import (
	"encoding/json"
	"strings"
	"testing"
)

func sampleTools() []Tool {
	return []Tool{{
		Name:        "gate",
		Description: "judge a changeset and return the verdict",
		InputSchema: map[string]any{
			"type":       "object",
			"properties": map[string]any{"case": map[string]any{"type": "string"}},
			"required":   []any{"case"},
		},
	}}
}

// TestServeAnswersTheHandshake drives the server the way a harness does.
func TestServeAnswersTheHandshake(t *testing.T) {
	input := strings.NewReader(
		`{"jsonrpc":"2.0","id":1,"method":"initialize"}` + "\n" +
			`{"jsonrpc":"2.0","id":2,"method":"tools/list"}` + "\n",
	)
	var out strings.Builder
	if err := Serve(input, &out, sampleTools()); err != nil {
		t.Fatal(err)
	}

	lines := strings.Split(strings.TrimSpace(out.String()), "\n")
	if len(lines) != 2 {
		t.Fatalf("expected two replies, got %d: %s", len(lines), out.String())
	}

	var initReply struct {
		Result struct {
			ProtocolVersion string `json:"protocolVersion"`
			ServerInfo      struct {
				Name string `json:"name"`
			} `json:"serverInfo"`
		} `json:"result"`
	}
	if err := json.Unmarshal([]byte(lines[0]), &initReply); err != nil {
		t.Fatal(err)
	}
	if initReply.Result.ServerInfo.Name != "facty-spike" {
		t.Fatalf("unexpected server info: %+v", initReply.Result)
	}

	var listReply struct {
		Result struct {
			Tools []Tool `json:"tools"`
		} `json:"result"`
	}
	if err := json.Unmarshal([]byte(lines[1]), &listReply); err != nil {
		t.Fatal(err)
	}
	if len(listReply.Result.Tools) != 1 || listReply.Result.Tools[0].Name != "gate" {
		t.Fatalf("unexpected tools: %+v", listReply.Result.Tools)
	}
}

// TestUnknownMethodIsAnError checks the server refuses rather than guessing.
func TestUnknownMethodIsAnError(t *testing.T) {
	var out strings.Builder
	if err := Serve(strings.NewReader(`{"jsonrpc":"2.0","id":3,"method":"tools/call"}`+"\n"), &out, sampleTools()); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(out.String(), "method not found") {
		t.Fatalf("expected a method-not-found error, got %s", out.String())
	}
}
