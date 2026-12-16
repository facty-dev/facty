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
	"os"
	"os/exec"
	"strings"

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
		case strings.Contains(tool, "edit"):
			return preToolEdit(payload)
		case strings.Contains(tool, "write"):
			return preToolWrite(payload)
		}
	case "post_agent":
		return postAgent(payload)
	case "pre_agent":
		return preAgent(payload)
	case "session_start":
		return sessionStart(payload)
	}
	return map[string]any{}
}

// postAgent judges the turn's cumulative diff: the gate over what the turn
// actually changed, rather than over the agent's summary of it. A changeset
// that orphans closers cannot parse, so the turn is denied and the files are
// named.
func postAgent(payload payload) map[string]any {
	cwd := payload.string("cwd")
	if cwd == "" {
		cwd = "."
	}
	diff := gitDiffHead(cwd)
	if strings.TrimSpace(diff) == "" {
		return allow()
	}
	broken := gate.Orphans(diff)
	if len(broken) == 0 {
		return allow()
	}
	parts := make([]string, 0, len(broken))
	for _, delta := range broken {
		parts = append(parts, fmt.Sprintf("%s: added %d vs deleted %d", delta.Path, delta.Added, delta.Deleted))
	}
	return map[string]any{
		"decision": "deny",
		"reason": "the changeset orphans closers and cannot parse (" + strings.Join(parts, "; ") +
			"). Fix these files before finishing the turn.",
	}
}

// preAgent is the reminder that opens every model call in a session working a
// slice: the gate judges the diff, not the summary of it.
func preAgent(payload payload) map[string]any {
	cwd := payload.string("cwd")
	if id := sliceID(cwd); id != "" {
		return map[string]any{
			"hook_specific_output": map[string]any{
				"additional_context": "Still working " + id +
					". The gate judges your diff, not your summary of it.",
			},
		}
	}
	return map[string]any{}
}

// sessionStart is what a session is told before it reads a line of the task: the
// slice it is working and the command that runs the tests. A session that opens
// with the goal in front of it does not have to find it.
func sessionStart(payload payload) map[string]any {
	cwd := payload.string("cwd")
	lines := []string{"This checkout is facty: Go, one module at the repository root."}
	if id := sliceID(cwd); id != "" {
		lines = append(lines, "Working "+id+": the gate judges the diff, not the summary of it.")
	}
	lines = append(lines,
		"Build with `go build -o bin/ ./cmd/...`; test with `go test ./...`; lint with `go run ./cmd/facty-dev lint`.")
	return map[string]any{
		"hook_specific_output": map[string]any{"additional_context": strings.Join(lines, "\n")},
	}
}

// sliceID is the slice a session is working: FACTY_SLICE when a run sets it,
// otherwise a facty/EXP-n branch.
func sliceID(cwd string) string {
	if id := os.Getenv("FACTY_SLICE"); id != "" {
		return id
	}
	out, err := exec.Command("git", "-C", cwd, "rev-parse", "--abbrev-ref", "HEAD").Output()
	if err != nil {
		return ""
	}
	branch := strings.TrimSpace(string(out))
	if rest, ok := strings.CutPrefix(branch, "facty/"); ok {
		return rest
	}
	return ""
}

// gitDiffHead is the turn's cumulative diff. A working tree that is not a
// repository, or a git that will not answer, is no diff at all: the hook
// fail-opens rather than stopping a turn over its own confusion.
func gitDiffHead(cwd string) string {
	out, err := exec.Command("git", "-C", cwd, "diff", "HEAD").Output()
	if err != nil {
		return ""
	}
	return string(out)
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
	case strings.HasSuffix(path, ".py"):
		return "py"
	case strings.HasSuffix(path, ".rs"):
		return "rust"
	case strings.HasSuffix(path, ".go"):
		return "go"
	}
	return "js"
}
