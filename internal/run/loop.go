package run

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/strategy"
)

// The two deadlines a loop runs under. A hang is not a failure: retrying one is
// how a run spends an hour learning nothing, so a timeout ends the attempt
// rather than feeding it back as one more thing to fix.
const (
	// DefaultProposerTimeout is FACTY_RUN_TIMEOUT when nobody sets one.
	DefaultProposerTimeout = 45 * time.Minute
	// DefaultTestTimeout is FACTY_TEST_TIMEOUT when nobody sets one.
	DefaultTestTimeout = 20 * time.Minute
)

// Options is one run of one slice.
type Options struct {
	// Root is the checkout the slice belongs to.
	Root string
	// Experiment is the slice, such as EXP-1.
	Experiment string
	// Proposer is the command that works the slice: the brief arrives on its
	// standard input, and it works in the run's worktree.
	Proposer string
	// Test is the command that judges the attempt. The ontology's runner is the
	// default, because the repository's own check is the one that decides.
	Test string
	// Ontology is where the repository's document lives.
	Ontology string
	// SkipGate judges an attempt by the tests alone: a run that can afford no
	// further reading still has the repository's own check to go by.
	SkipGate bool
	// MaxAttempts bounds the work. One attempt by default.
	MaxAttempts int
	// ProposerTimeout and TestTimeout bound one attempt.
	ProposerTimeout time.Duration
	TestTimeout     time.Duration
}

// Record is what a loop did, on disk so a person can read it after the fact.
type Record struct {
	Experiment string   `json:"experiment"`
	Branch     string   `json:"branch"`
	Worktree   string   `json:"worktree"`
	Attempts   int      `json:"attempts"`
	Green      bool     `json:"green"`
	Failures   []string `json:"failures,omitempty"`
	// Verdict is what the gate said about the last attempt: ready, blocked or
	// unproven. Empty when the gate was not asked.
	Verdict string `json:"verdict,omitempty"`
	// Stopped is why the loop ended when it did, when that was not the tests.
	Stopped string `json:"stopped,omitempty"`
}

// Run works one slice: it opens a worktree on the slice's branch, hands the
// brief to the proposer, judges what was written with the repository's own
// test command, and hands the failure back for the next attempt.
//
// The loop is bounded twice: by the number of attempts, and by a deadline per
// attempt. A proposer that hangs is killed rather than retried.
func Run(opts Options) (Record, error) {
	if strings.TrimSpace(opts.Proposer) == "" {
		return Record{}, fmt.Errorf("a run needs a proposer: a command that reads the brief on stdin")
	}
	if opts.MaxAttempts < 1 {
		opts.MaxAttempts = 1
	}
	if opts.ProposerTimeout == 0 {
		opts.ProposerTimeout = duration("FACTY_RUN_TIMEOUT", DefaultProposerTimeout)
	}
	if opts.TestTimeout == 0 {
		opts.TestTimeout = duration("FACTY_TEST_TIMEOUT", DefaultTestTimeout)
	}
	tree, err := loadTree(opts.Root)
	if err != nil {
		return Record{}, err
	}
	if findExperiment(tree, opts.Experiment) == nil {
		return Record{}, fmt.Errorf("%s is not a slice in this tree", opts.Experiment)
	}
	slice := findExperiment(tree, opts.Experiment)
	statement := slice.Statement
	brief, err := PrintPrompt(opts.Root, opts.Experiment, opts.Ontology)
	if err != nil {
		return Record{}, err
	}
	test := opts.Test
	if test == "" {
		test, err = testCommand(opts.Root, opts.Ontology)
		if err != nil {
			return Record{}, err
		}
	}
	worktree, err := openWorktree(opts.Root, opts.Experiment)
	if err != nil {
		return Record{}, err
	}
	record := Record{
		Experiment: opts.Experiment,
		Branch:     "facty/" + opts.Experiment,
		Worktree:   worktree,
	}
	var failures []string
	for attempt := 1; attempt <= opts.MaxAttempts; attempt++ {
		record.Attempts = attempt
		said := runBounded(opts.Proposer, worktree, brief, opts.ProposerTimeout, opts.Experiment)
		if said.hung {
			// A proposal that never finished is not a proposal: the tests would
			// pass because nothing changed, and the run would look like a success.
			failures = append(failures,
				fmt.Sprintf("attempt %d: the proposer was still running at its deadline and was stopped",
					attempt))
			record.Failures = failures
			continue
		}
		verdict := runBounded(test, worktree, "", opts.TestTimeout, opts.Experiment)
		if !verdict.ok {
			failures = append(failures, verdict.failure(attempt))
			record.Failures = failures
			continue
		}
		// The tests are the repository's own check. The gate is the second one,
		// and it is the verdict a reviewer gets: an attempt whose tests pass but
		// whose change is not explained is not a slice that shipped.
		if opts.SkipGate {
			record.Green = true
			break
		}
		judged, err := Judge(worktree, ontologyPath(opts), statement)
		if err != nil {
			return record, err
		}
		record.Verdict = judged.Name
		if Acceptable(judged.Name, false) {
			record.Green = true
			break
		}
		failures = append(failures,
			fmt.Sprintf("attempt %d: %s", attempt, JudgeText(judged)))
		record.Failures = failures
	}
	record.Stopped = stopReason(record)
	if err := saveRecord(opts.Root, record); err != nil {
		return record, err
	}
	return record, nil
}

// stopReason says why the loop ended, when the tests are not the reason.
func stopReason(record Record) string {
	if record.Green {
		return ""
	}
	return fmt.Sprintf("%d attempt(s) and the tests still fail", record.Attempts)
}

// outcome is one bounded command: whether it worked, and what it said.
type outcome struct {
	ok      bool
	output  string
	hung    bool
	command string
}

// Summary is the one line a run prints when it finishes: what happened, and
// where the rest of it is.
func Summary(record Record) string {
	if record.Green {
		return fmt.Sprintf("%s green after %d attempt(s), in %s",
			record.Experiment, record.Attempts, record.Worktree)
	}
	return fmt.Sprintf("%s not green: %s; read .facty/runs/%s.json",
		record.Experiment, record.Stopped, record.Experiment)
}

// failure is the line handed back to the next attempt.
func (o outcome) failure(attempt int) string {
	if o.hung {
		return fmt.Sprintf("attempt %d: %s was still running at its deadline and was stopped",
			attempt, o.command)
	}
	return fmt.Sprintf("attempt %d: %s failed\n%s", attempt, o.command, tail(o.output))
}

// runBounded runs one command in the worktree with a deadline, killing the
// whole process group at it: a child that outlives its parent is how a loop
// leaks the thing it was told to stop.
func runBounded(command, dir, stdin string, deadline time.Duration, slice string) outcome {
	ctx, cancel := context.WithTimeout(context.Background(), deadline)
	defer cancel()
	name, args := shell(command)
	cmd := exec.CommandContext(ctx, name, args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "FACTY_SLICE="+slice)
	if stdin != "" {
		cmd.Stdin = strings.NewReader(stdin)
	}
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Cancel = func() error {
		// The group, not the process: the command spawned the children.
		return syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	}
	var out bytes.Buffer
	cmd.Stdout = &out
	cmd.Stderr = &out
	err := cmd.Run()
	result := outcome{command: command, output: out.String(), ok: err == nil}
	if errors.Is(ctx.Err(), context.DeadlineExceeded) {
		result.hung = true
		result.ok = false
	}
	return result
}

// shell decides how a command string is run: through a shell, so a proposer is
// a shell line (`./scripts/vibe-harness.sh`) rather than a parsed argv.
func shell(command string) (string, []string) {
	return "/bin/sh", []string{"-c", command}
}

// tail is the last lines of an output: what the next attempt is told.
func tail(output string) string {
	lines := strings.Split(strings.TrimRight(output, "\n"), "\n")
	if len(lines) > 20 {
		lines = lines[len(lines)-20:]
	}
	return strings.Join(lines, "\n")
}

// duration reads a deadline from the environment, in seconds.
func duration(variable string, fallback time.Duration) time.Duration {
	given := strings.TrimSpace(os.Getenv(variable))
	if given == "" {
		return fallback
	}
	seconds, err := time.ParseDuration(given + "s")
	if err != nil || seconds <= 0 {
		return fallback
	}
	return seconds
}

// openWorktree is the run's directory: a branch of its own off the current one,
// in `.facty/worktrees/run-<slice>`.
//
// A worktree that is already there is reused rather than refused: one checkout
// per branch is the rule git enforces, and a stopped loop leaves its worktree
// behind, so refusing would turn every stopped run into manual cleanup.
func openWorktree(root, experiment string) (string, error) {
	name := "run-" + experiment
	dir := filepath.Join(root, ".facty", "worktrees", name)
	if _, err := os.Stat(dir); err == nil {
		return dir, nil
	}
	if err := os.MkdirAll(filepath.Dir(dir), 0o755); err != nil {
		return "", err
	}
	branch := "facty/" + experiment
	if err := git(root, "worktree", "add", "-b", branch, dir); err != nil {
		// The branch already has a worktree: attach to it.
		if attachErr := git(root, "worktree", "add", dir, branch); attachErr != nil {
			return "", fmt.Errorf("%w (and the branch %s could not be attached either)", err, branch)
		}
	}
	return dir, nil
}

// git runs one git command in the checkout.
func git(root string, args ...string) error {
	cmd := exec.Command("git", args...)
	cmd.Dir = root
	cmd.Env = gitEnv()
	out, err := cmd.CombinedOutput()
	if err != nil {
		return fmt.Errorf("git %s: %s", strings.Join(args, " "), strings.TrimSpace(string(out)))
	}
	return nil
}

// gitEnv keeps the user's global config out of a run, which is the same rule
// the repo's own commands follow.
func gitEnv() []string {
	env := os.Environ()
	if os.Getenv("GIT_CONFIG_GLOBAL") == "" {
		env = append(env, "GIT_CONFIG_GLOBAL=/dev/null")
	}
	if os.Getenv("GIT_CONFIG_SYSTEM") == "" {
		env = append(env, "GIT_CONFIG_SYSTEM=/dev/null")
	}
	return env
}

// saveRecord puts the record where a person can read it, beside the worktrees.
func saveRecord(root string, record Record) error {
	dir := filepath.Join(root, ".facty", "runs")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		return err
	}
	raw, err := json.MarshalIndent(record, "", "  ")
	if err != nil {
		return err
	}
	path := filepath.Join(dir, record.Experiment+".json")
	return os.WriteFile(path, append(raw, '\n'), 0o644)
}

// ontologyPath is the repository's document, named once.
func ontologyPath(opts Options) string {
	if opts.Ontology != "" {
		return opts.Ontology
	}
	return filepath.Join(opts.Root, ".facty", "ontology.json")
}

// loadTree reads the intent tree.
func loadTree(root string) (*strategy.Tree, error) { return strategy.Load(root) }

// testCommand is the command that runs the repository's tests: the ontology's,
// because the repository's own check is the one that decides what shipped.
func testCommand(root, ontologyPath string) (string, error) {
	if ontologyPath == "" {
		ontologyPath = filepath.Join(root, ".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return "", fmt.Errorf("%s could not be read: %w", ontologyPath, err)
	}
	command := strings.TrimSpace(onto.Build.TestCommand)
	if command == "" {
		return "", fmt.Errorf("%s names no test command: state build.test_command, or pass --test",
			ontologyPath)
	}
	return command, nil
}
