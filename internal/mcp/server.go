// Package mcp is the model-facing surface: the registry's model-callable
// operations over newline-delimited JSON-RPC on stdio.
//
// Four methods, no dependency. What it does not decide is which operations
// exist: that is the registry's table, and this server serves it. The one thing
// it adds is a ceiling: a call that may spend is counted, and the count is
// checked before the handler runs, so a refusal costs nothing.
package mcp

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"strconv"

	"facty.dev/facty/internal/ops"
)

// ProtocolVersion is the version this server answers for.
const ProtocolVersion = "2025-06-18"

// DefaultMaxSpends is the ceiling on calls that may reach a provider.
const DefaultMaxSpends = 32

// Server answers one session's requests.
type Server struct {
	In       io.Reader
	Out      io.Writer
	MaxSpend int

	spent int
}

type request struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      any             `json:"id"`
	Method  string          `json:"method"`
	Params  json.RawMessage `json:"params"`
}

type response struct {
	JSONRPC string `json:"jsonrpc"`
	ID      any    `json:"id"`
	Result  any    `json:"result,omitempty"`
	Error   *code  `json:"error,omitempty"`
}

type code struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

// Serve reads requests until the stream ends.
func (s *Server) Serve() error {
	if s.MaxSpend == 0 {
		s.MaxSpend = DefaultMaxSpends
	}
	scanner := bufio.NewScanner(s.In)
	scanner.Buffer(make([]byte, 0, 64*1024), 4*1024*1024)
	encoder := json.NewEncoder(s.Out)
	for scanner.Scan() {
		line := scanner.Bytes()
		if len(line) == 0 {
			continue
		}
		var req request
		if err := json.Unmarshal(line, &req); err != nil {
			if err := encoder.Encode(response{
				JSONRPC: "2.0", Error: &code{Code: -32700, Message: "parse error"},
			}); err != nil {
				return err
			}
			continue
		}
		answer, reply := s.handle(req)
		if !reply {
			continue // a notification has no answer
		}
		if err := encoder.Encode(answer); err != nil {
			return err
		}
	}
	return scanner.Err()
}

func (s *Server) handle(req request) (response, bool) {
	switch req.Method {
	case "initialize":
		return ok(req.ID, map[string]any{
			"protocolVersion": ProtocolVersion,
			"capabilities":    map[string]any{"tools": map[string]any{}},
			"serverInfo":      map[string]any{"name": "facty", "version": "go"},
		}), true
	case "notifications/initialized":
		return response{}, false
	case "tools/list":
		tools := make([]map[string]any, 0, len(ops.Callable()))
		for _, op := range ops.Callable() {
			tools = append(tools, map[string]any{
				"name":        "facty_" + op.Name,
				"description": op.Summary,
				"inputSchema": op.Schema(),
			})
		}
		return ok(req.ID, map[string]any{"tools": tools}), true
	case "tools/call":
		return s.call(req), true
	}
	return fail(req.ID, -32601, fmt.Sprintf("no such method %q", req.Method)), true
}

func (s *Server) call(req request) response {
	var params struct {
		Name      string         `json:"name"`
		Arguments map[string]any `json:"arguments"`
	}
	if err := json.Unmarshal(req.Params, &params); err != nil {
		return fail(req.ID, -32602, "tools/call needs a name and arguments")
	}
	name := params.Name
	if len(name) > 6 && name[:6] == "facty_" {
		name = name[6:]
	}
	op, known := ops.Find(name)
	if !known {
		return fail(req.ID, -32602, fmt.Sprintf("no such tool %q", params.Name))
	}
	if op.Spends() {
		if s.spent >= s.MaxSpend {
			return fail(req.ID, -32603, fmt.Sprintf(
				"this session may spend %d model calls, and it has: %s was refused before it ran",
				s.MaxSpend, op.Name))
		}
		s.spent++
	}
	out, err := op.Run(params.Arguments)
	if err != nil {
		return fail(req.ID, -32603, err.Error())
	}
	return ok(req.ID, map[string]any{
		"content": []map[string]any{{"type": "text", "text": out}},
	})
}

func ok(id any, result any) response {
	return response{JSONRPC: "2.0", ID: id, Result: result}
}

func fail(id any, number int, message string) response {
	return response{JSONRPC: "2.0", ID: id, Error: &code{Code: number, Message: message}}
}

// MaxSpendsFromEnv reads the ceiling from FACTY_MAX_MODEL_CALLS, defaulting to
// DefaultMaxSpends when it is unset or unreadable.
func MaxSpendsFromEnv(value string) int {
	if value == "" {
		return DefaultMaxSpends
	}
	n, err := strconv.Atoi(value)
	if err != nil || n < 0 {
		return DefaultMaxSpends
	}
	return n
}
