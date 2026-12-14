// Package mcp probes how much code a harness-facing tool server costs in Go:
// line-delimited JSON-RPC over stdio, answering the two calls a client makes
// before it can use anything.
package mcp

import (
	"bufio"
	"bytes"
	"encoding/json"
	"io"
)

// Tool is one entry of tools/list. The schema is passed through untouched.
type Tool struct {
	Name        string         `json:"name"`
	Description string         `json:"description"`
	InputSchema map[string]any `json:"inputSchema"`
}

type request struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Method  string          `json:"method"`
}

type response struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      json.RawMessage `json:"id"`
	Result  any             `json:"result,omitempty"`
	Error   *rpcError       `json:"error,omitempty"`
}

type rpcError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

// Serve answers initialize and tools/list until the input ends.
func Serve(in io.Reader, out io.Writer, tools []Tool) error {
	encoder := json.NewEncoder(out)
	scanner := bufio.NewScanner(in)
	scanner.Buffer(make([]byte, 0, 1<<20), 1<<22)
	for scanner.Scan() {
		line := bytes.TrimSpace(scanner.Bytes())
		if len(line) == 0 {
			continue
		}
		var call request
		if err := json.Unmarshal(line, &call); err != nil {
			return err
		}
		reply := response{JSONRPC: "2.0", ID: call.ID}
		switch call.Method {
		case "initialize":
			reply.Result = map[string]any{
				"protocolVersion": "2025-06-18",
				"capabilities":    map[string]any{"tools": map[string]any{}},
				"serverInfo":      map[string]any{"name": "facty-spike", "version": "0.0.1"},
			}
		case "tools/list":
			reply.Result = map[string]any{"tools": tools}
		default:
			reply.Error = &rpcError{Code: -32601, Message: "method not found: " + call.Method}
		}
		if err := encoder.Encode(reply); err != nil {
			return err
		}
	}
	return scanner.Err()
}
