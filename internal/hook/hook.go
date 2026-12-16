// Package hook is the harness hook handler: JSON on stdin, a decision on
// stdout, every turn.
//
// The hook is what keeps a long run grounded. A `pre_tool` edit is refused
// when it would orphan a closer, because the post-edit file could not parse and
// no later claim about it would mean anything. A whole-file write reports
// rather than refuses: a file being created is not a verdict, and a hook that
// denies progress is the one people turn off.
package hook

import (
	"fmt"

	"facty.dev/facty/internal/gate"
)

// Run answers one hook event. It never fails: a payload this build does not
// understand gets an empty answer, and the harness fail-opens.
func Run(stdin string) map[string]any {
	payload, err := decode(stdin)
	if err != nil {
		return map[string]any{}
	}
	switch payload.string("hook_event_name") {
	case "pre_tool":
		tool := payload.string("tool_name")
		switch {
		case contains(tool, "edit"):
			return preToolEdit(payload)
		case contains(tool, "write"):
			return preToolWrite(payload)
		}
	}
	return map[string]any{}
}

// preToolEdit refuses an edit whose new text carries more closers than openers
// the deleted text accounts for: the post-edit file cannot parse.
func preToolEdit(payload payload) map[string]any {
	path := toolPath(payload)
	if !gate.IsCodePath(path) {
		return allow()
	}
	old := payload.input("old_string")
	added := payload.input("new_string")
	if old == "" || added == "" || old == added {
		return allow()
	}
	lang := langFor(path)
	delta := gate.DelimiterBalance(lang, added)
	deleted := gate.DelimiterBalance(lang, old)
	if delta < 0 && delta != deleted {
		return map[string]any{
			"decision": "deny",
			"reason": fmt.Sprintf(
				"unparseable-changeset: the edit orphans closers in %s: delimiter delta %d vs %d — the post-edit file cannot parse. Fix the construct before writing it.",
				path, delta, deleted),
		}
	}
	return allow()
}

// preToolWrite reports a whole-file imbalance. It allows the write: the hook
// says what it noticed, and a person or the next turn decides what to do.
func preToolWrite(payload payload) map[string]any {
	path := toolPath(payload)
	if !gate.IsCodePath(path) {
		return allow()
	}
	content := payload.input("content")
	imbalance := gate.DelimiterBalance(langFor(path), content)
	if imbalance != 0 {
		return map[string]any{
			"decision": "allow",
			"system_message": fmt.Sprintf(
				"facty: %s has a delimiter imbalance of %d — this content probably does not parse.",
				path, imbalance),
		}
	}
	return allow()
}

func allow() map[string]any { return map[string]any{"decision": "allow"} }

func toolPath(p payload) string {
	if path := p.input("file_path"); path != "" {
		return path
	}
	return p.input("path")
}

func langFor(path string) string {
	switch {
	case endsWith(path, ".py"):
		return "py"
	case endsWith(path, ".rs"):
		return "rust"
	case endsWith(path, ".go"):
		return "go"
	}
	return "js"
}

func endsWith(text, suffix string) bool {
	return len(text) >= len(suffix) && text[len(text)-len(suffix):] == suffix
}

func contains(text, part string) bool {
	for i := 0; i+len(part) <= len(text); i++ {
		if text[i:i+len(part)] == part {
			return true
		}
	}
	return false
}
