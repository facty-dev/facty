package hook

import (
	"strings"
	"testing"
)

func edit(path, old, added string) string {
	return `{"hook_event_name":"pre_tool","tool_name":"edit_file","tool_input":{` +
		`"file_path":"` + path + `","old_string":"` + old + `","new_string":"` + added + `"}}`
}

// An edit that orphans a closer is refused: the post-edit file could not parse,
// so nothing claimed about it later would mean anything.
func TestAnEditThatOrphansACloserIsRefused(t *testing.T) {
	answer := Run(edit("internal/gate/x.go", "x := f(a)", ")"))
	if answer["decision"] != "deny" {
		t.Fatalf("the edit was not refused: %v", answer)
	}
	reason, _ := answer["reason"].(string)
	if !strings.Contains(reason, "unparseable-changeset") || !strings.Contains(reason, "internal/gate/x.go") {
		t.Fatalf("the refusal does not say what and where: %s", reason)
	}
}

// A balanced edit is allowed, and so is one on a file that is not code.
func TestABalancedEditAndANonCodeFileAreAllowed(t *testing.T) {
	if answer := Run(edit("internal/gate/x.go", "x := f(a)", "x := f(b)")); answer["decision"] != "allow" {
		t.Fatalf("a balanced edit was refused: %v", answer)
	}
	if answer := Run(edit("docs/notes.md", "a", ")))")); answer["decision"] != "allow" {
		t.Fatalf("a markdown file was refused: %v", answer)
	}
}

// A whole-file write reports an imbalance and still allows it: a file being
// created is not a verdict, and a hook that denies progress gets turned off.
func TestAWriteWithAnImbalanceReportsAndAllows(t *testing.T) {
	payload := `{"hook_event_name":"pre_tool","tool_name":"write_file","tool_input":{` +
		`"file_path":"internal/x.go","content":"func f() {"}}`
	answer := Run(payload)
	if answer["decision"] != "allow" {
		t.Fatalf("a write was refused: %v", answer)
	}
	message, _ := answer["system_message"].(string)
	if !strings.Contains(message, "delimiter imbalance of 1") {
		t.Fatalf("the report says %q", message)
	}
	if balanced := Run(`{"hook_event_name":"pre_tool","tool_name":"write_file","tool_input":` +
		`{"file_path":"internal/x.go","content":"func f() {}"}}`); balanced["system_message"] != nil {
		t.Fatalf("a balanced write reported an imbalance: %v", balanced)
	}
}

// A payload this build does not understand gets an empty answer: the hook
// fail-opens rather than stopping a turn over its own confusion.
func TestAnUnknownOrUnreadablePayloadGetsAnEmptyAnswer(t *testing.T) {
	if answer := Run("not json at all"); len(answer) != 0 {
		t.Fatalf("an unreadable payload got %v", answer)
	}
	if answer := Run(`{"hook_event_name":"post_agent","tool_input":{}}`); len(answer) != 0 {
		t.Fatalf("an event this build does not answer got %v", answer)
	}
}
