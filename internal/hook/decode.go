package hook

import (
	"encoding/json"
	"strings"
)

// payload is a hook event, read loosely: the harness sends fields this build
// does not know, and a typed struct would refuse a payload it could answer.
type payload map[string]any

func decode(stdin string) (payload, error) {
	var p payload
	if err := json.Unmarshal([]byte(strings.TrimSpace(stdin)), &p); err != nil {
		return nil, err
	}
	return p, nil
}

func (p payload) string(key string) string {
	if value, ok := p[key].(string); ok {
		return value
	}
	return ""
}

// input is one field of the tool call's arguments.
func (p payload) input(key string) string {
	arguments, ok := p["tool_input"].(map[string]any)
	if !ok {
		return ""
	}
	if value, ok := arguments[key].(string); ok {
		return value
	}
	return ""
}
