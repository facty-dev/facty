package hook

import (
	"os"
	"os/exec"
	"path/filepath"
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
	// An event this build has never heard of gets the empty answer, and the
	// harness fail-opens.
	if answer := Run(`{"hook_event_name":"something_else","tool_input":{}}`); len(answer) != 0 {
		t.Fatalf("an event this build does not answer got %v", answer)
	}
}

// A repository in a temporary directory, with one committed file.
func repoWith(t *testing.T, content string) string {
	t.Helper()
	dir := t.TempDir()
	git := func(args ...string) {
		cmd := exec.Command("git", append([]string{"-C", dir, "-c", "user.email=t@example.com", "-c", "user.name=T"}, args...)...)
		cmd.Env = append(os.Environ(), "GIT_CONFIG_GLOBAL=/dev/null", "GIT_CONFIG_SYSTEM=/dev/null")
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
	}
	git("init", "-q")
	if err := os.WriteFile(filepath.Join(dir, "x.go"), []byte(content), 0o644); err != nil {
		t.Fatal(err)
	}
	git("add", ".")
	git("commit", "-q", "-m", "start")
	return dir
}

// The gate over the turn's cumulative diff: a working tree that orphans a
// closer cannot parse, so the turn is denied and the file is named.
func TestATurnThatOrphansACloserIsDenied(t *testing.T) {
	dir := repoWith(t, "package x\n\nfunc f() {\n\tprintln(1)\n}\n")
	if err := os.WriteFile(filepath.Join(dir, "x.go"),
		[]byte("package x\n\nfunc f() {\n\tprintln(1)\n\n)\n}\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	answer := Run(`{"hook_event_name":"post_agent","cwd":"` + dir + `"}`)
	if answer["decision"] != "deny" {
		t.Fatalf("the turn was not denied: %v", answer)
	}
	reason, _ := answer["reason"].(string)
	if !strings.Contains(reason, "x.go") || !strings.Contains(reason, "cannot parse") {
		t.Fatalf("the refusal does not name the file: %s", reason)
	}
}

// A turn that leaves the tree balanced is allowed, and an empty diff too.
func TestABalancedTurnIsAllowed(t *testing.T) {
	dir := repoWith(t, "package x\n\nfunc f() {}\n")
	if answer := Run(`{"hook_event_name":"post_agent","cwd":"` + dir + `"}`); answer["decision"] != "allow" {
		t.Fatalf("a clean tree was denied: %v", answer)
	}
	if err := os.WriteFile(filepath.Join(dir, "x.go"), []byte("package x\n\nfunc f() { println(2) }\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if answer := Run(`{"hook_event_name":"post_agent","cwd":"` + dir + `"}`); answer["decision"] != "allow" {
		t.Fatalf("a balanced change was denied: %v", answer)
	}
}

// A session opens with the checkout, the slice and the commands in front of it:
// a session that is told nothing has to find all three first.
func TestTheSessionStartSaysWhatThisCheckoutIs(t *testing.T) {
	t.Setenv("FACTY_SLICE", "EXP-7")
	answer := Run(`{"hook_event_name":"session_start","cwd":"."}`)
	output, _ := answer["hook_specific_output"].(map[string]any)
	context, _ := output["additional_context"].(string)
	for _, want := range []string{"facty", "EXP-7", "go test ./..."} {
		if !strings.Contains(context, want) {
			t.Errorf("the session context is missing %q:\n%s", want, context)
		}
	}
}

// A session working a slice is reminded what the gate judges.
func TestThePreAgentReminderNamesTheSlice(t *testing.T) {
	t.Setenv("FACTY_SLICE", "EXP-2")
	answer := Run(`{"hook_event_name":"pre_agent","cwd":"."}`)
	output, _ := answer["hook_specific_output"].(map[string]any)
	context, _ := output["additional_context"].(string)
	if !strings.Contains(context, "EXP-2") || !strings.Contains(context, "judges your diff") {
		t.Fatalf("the reminder is %v", answer)
	}
	t.Setenv("FACTY_SLICE", "")
	if answer := Run(`{"hook_event_name":"pre_agent","cwd":"` + t.TempDir() + `"}`); len(answer) != 0 && answer["decision"] != "allow" {
		t.Fatalf("a session with no slice got %v", answer)
	}
}
