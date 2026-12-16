// Command facty is the review gate: it judges a changeset and says what the
// verdict obliges.
//
// One binary. The judgment is decided by mechanical facts first and by a
// reading only where a reading is needed, and the document it renders is the
// one every other surface reads.
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"time"

	"facty.dev/facty/internal/forge"
	"facty.dev/facty/internal/gate"
	"facty.dev/facty/internal/hook"
	"facty.dev/facty/internal/index"
	"facty.dev/facty/internal/judgment"
	"facty.dev/facty/internal/mcp"
	"facty.dev/facty/internal/ontology"
	"facty.dev/facty/internal/ops"
	"facty.dev/facty/internal/prgate"
	"facty.dev/facty/internal/questions"
	"facty.dev/facty/internal/rules"
	slicerun "facty.dev/facty/internal/run"
	"facty.dev/facty/internal/selftest"
	"facty.dev/facty/internal/sense"
)

const version = "0.1.0-go"

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "facty:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	if len(args) == 0 {
		return usage()
	}
	switch args[0] {
	case "gate":
		return gateCommand(args[1:])
	case "selftest":
		return selftestCommand(args[1:])
	case "ops":
		return opsCommand(args[1:])
	case "hook":
		return hookCommand()
	case "index":
		return indexCommand(args[1:])
	case "run":
		return runCommand(args[1:])
	case "gate-pr":
		return gatePrCommand(args[1:])
	case "calibrate-prs":
		return calibrateCommand(args[1:])
	case "mcp":
		server := &mcp.Server{
			In: os.Stdin, Out: os.Stdout,
			MaxSpend: mcp.MaxSpendsFromEnv(os.Getenv("FACTY_MAX_MODEL_CALLS")),
		}
		return server.Serve()
	case "--version", "-V", "version":
		fmt.Println(version)
		return nil
	case "--help", "-h", "help":
		return usage()
	}
	// An operation the registry declares is dispatched from the table: one
	// declaration, and the CLI and the MCP server answer the same set.
	if op, ok := lookupOp(args); ok {
		return callOp(op, args[len(op.CLI):])
	}
	return fmt.Errorf("no such command %q; try `facty help`", args[0])
}

// lookupOp finds the registry entry whose CLI path the arguments start with.
func lookupOp(args []string) (ops.Op, bool) {
	for _, op := range ops.Registry {
		if len(args) < len(op.CLI) {
			continue
		}
		match := true
		for i, part := range op.CLI {
			if args[i] != part {
				match = false
				break
			}
		}
		if match {
			return op, true
		}
	}
	return ops.Op{}, false
}

// callOp turns the remaining arguments into the operation's map: a flag
// (`--name value`) by name, a bare word into the next required parameter the
// registry lists, so `strategy opportunity-create "a problem"` reads the way a
// person would say it.
func callOp(op ops.Op, rest []string) error {
	arguments := map[string]any{}
	next := 0
	required := []string{}
	for _, param := range op.Params {
		if param.Required {
			required = append(required, param.Name)
		}
	}
	for i := 0; i < len(rest); i++ {
		arg := rest[i]
		if strings.HasPrefix(arg, "--") {
			name := strings.TrimPrefix(arg, "--")
			if i+1 >= len(rest) {
				return fmt.Errorf("--%s needs a value", name)
			}
			arguments[name] = rest[i+1]
			i++
			continue
		}
		if next >= len(required) {
			return fmt.Errorf("%s takes no more positional arguments", op.Name)
		}
		arguments[required[next]] = arg
		next++
	}
	out, err := op.Run(arguments)
	if err != nil {
		return err
	}
	fmt.Println(out)
	return nil
}

func usage() error {
	fmt.Println(`facty — the review gate

  facty gate <case-dir> --ontology <ontology.json> [--cache <dir>] [--live] [--root <repo>] [--queue <dir>] [--json]
      Judge one changeset and print the judgment document. With --cache the
      claims that need a reading are answered from pinned answers; --live (or
      FACTY_SENSE=live) lets a miss be paid for instead of refused. --root
      builds the code index over that repository and adds what it says about
      the change: an untested symbol, a blast radius, a repository with no
      suite. --queue writes the questions this decision leaves behind into that
      checkout's queue, where facty inbox lists them and facty answer settles
      them.

  facty answer <question> <true|false> --by <name> [--because <why>] [--root <dir>]
      Settle a question the gate could not. The answer becomes a fact that names
      the person who gave it.

  facty decline <question> --because <why> [--root <dir>]
      Say a question cannot be answered, and why. A decline is visible on the
      page and settles nothing.

  facty inbox [--root <dir>]
      The questions waiting on a person, from .facty/questions.

  facty selftest [--packs <dir>]
      Replay every signed pack to its expected verdict. This is the
      acceptance contract, and it never reaches a provider.

  facty ops [--json]
      The operation registry: every operation, its CLI path, whether a model may
      call it, and whether it may spend.

  facty adopt <checkout>
      Read a checkout and propose the document that says where its source, tests
      and config live. Writes .facty/ontology.json and the report a maintainer
      reads; it is a reading until a person edits it.

  facty interview [--kind ost|ontology] [--root <dir>]
      The next question of the interview, as JSON: the one slot still open, in
      the words a person reads. The order comes from the engine, not from a
      script, so every surface asks the same question.

  facty interview answer <slot> <value> [--kind ontology] [--root <dir>]
      Answer one slot of the ontology interview. The tree's answers go through
      the strategy operations, which the feed names in its answer_with field.

  facty interview guide [--kind ost|ontology] [--root <dir>]
      The same conversation at a terminal: ask, write the answer, ask again.

  facty mcp
      Serve the model-callable operations on stdio. tools/list and tools/call
      are the registry's, and a call that may spend is capped per session.

  facty <operation> [args]
      Every operation the registry declares is dispatched from the table, so
      the CLI and the MCP server answer the same set: facty ops lists them.

  facty index [--root <dir>] [--json]
      Parse every Go file the ontology calls source or a test tree, and say
      what the index measured: files, parsed, and what it could not read.

  facty hook
      Answer one harness hook event: JSON on stdin, a decision on stdout. A
      pre_tool edit that orphans a closer is denied; a whole-file write reports
      an imbalance and is allowed.

  facty gate-pr <owner/repo> <number> --ontology <file> [--cache <dir>] [--live] [--comment] [--label] [--merge] [--repo-dir <dir>]
      Judge one pull request where it lives: the forge holds the title, the body
      and the diff, and the same gate a terminal asks reaches the verdict. With
      --comment the judgment is posted as a comment, with --label a label names
      the verdict. --merge merges, and only when the repository wrote
      .facty/auto-merge.json, the verdict is ready and the repository's own
      checks are green: the flag is not the permission, the file is.

  facty calibrate-prs <owner/repo> --ontology <file> [--cache <dir>] [--live] [--limit N] [--out <file>]
      Measure the gate against the repository's own merged pull requests. Every
      one of them shipped, so any blocked verdict is a false rejection, and that
      number is what makes turning merging on defensible. Writes
      .facty/calibration.json and nothing back to the forge.

  facty run <EXP-id> --print-prompt [--repo-dir <dir>] [--ontology <file>]
      Print the brief a proposer would work the slice from: where the slice sits
      in the tree, the spec it entails, and which attempt this is. Nothing is
      started and nothing is written.

  facty run <EXP-id> --proposer <command> [--test <command>] [--attempts N] [--no-gate]
      Work the slice: a worktree on the branch facty/<EXP-id>, the brief on the
      proposer's stdin, then the repository's own test command judges the
      attempt, and the gate judges what was written. A failure is handed back
      for the next attempt; a proposer that hangs is stopped at FACTY_RUN_TIMEOUT
      rather than retried. --no-gate judges by the tests alone. The record is at
      .facty/runs/<EXP-id>.json.

  facty version
      Say which build answered.

A case directory holds evidence/: diff.patch, title.txt and body.md. The
ontology names where the repository's source, tests and config live.`)
	return nil
}

// indexCommand builds the code index over a checkout.
func indexCommand(args []string) error {
	root := "."
	asJSON := false
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--json":
			asJSON = true
		case "--root":
			if i+1 >= len(args) {
				return fmt.Errorf("--root needs a directory")
			}
			root = args[i+1]
			i++
		}
	}
	onto, err := ontology.Load(filepath.Join(root, ".facty", "ontology.json"))
	if err != nil {
		return err
	}
	built, err := index.Build(root, onto)
	if err != nil {
		return err
	}
	if asJSON {
		encoded, err := json.MarshalIndent(built, "", "  ")
		if err != nil {
			return err
		}
		fmt.Println(string(encoded))
		return nil
	}
	counts := map[string]int{}
	for _, f := range built.Facts {
		counts[f.Predicate]++
	}
	fmt.Printf("files %d, parsed %d, unread %d, unresolved imports %d\n",
		built.Census.Files, built.Census.Parsed, len(built.Census.Unread), built.Census.UnresolvedImports)
	fmt.Printf("facts: span %d, asserts %d, imports %d, packages %d\n",
		counts["span"], counts["asserts"], counts["imports"], counts["package"])
	return nil
}

// hookCommand is one harness event: the payload is the whole of stdin, and the
// answer is one JSON object.
func hookCommand() error {
	payload, err := io.ReadAll(os.Stdin)
	if err != nil {
		return err
	}
	answer := hook.Run(string(payload))
	encoded, err := json.Marshal(answer)
	if err != nil {
		return err
	}
	fmt.Println(string(encoded))
	return nil
}

// opsCommand prints the operation registry.
func opsCommand(args []string) error {
	for _, arg := range args {
		if arg == "--json" {
			encoded, err := ops.JSON()
			if err != nil {
				return err
			}
			fmt.Println(string(encoded))
			return nil
		}
	}
	fmt.Print(ops.Table())
	return nil
}

// selftestCommand replays the signed packs: every one, deterministically.
func selftestCommand(args []string) error {
	packs := "packs"
	for i := 0; i < len(args); i++ {
		if args[i] == "--packs" && i+1 < len(args) {
			packs = args[i+1]
			i++
		}
	}
	failures := 0
	for _, outcome := range selftest.Run(packs) {
		if outcome.Err != nil {
			failures++
			fmt.Printf("FAIL %s: %v\n", outcome.Name, outcome.Err)
			continue
		}
		fmt.Printf("PASS %s\n", outcome.Name)
	}
	if failures > 0 {
		return fmt.Errorf("SELFTEST FAIL — %d case(s) did not replay", failures)
	}
	fmt.Println("SELFTEST PASS — every signed pack replays to its expected verdict, deterministically")
	return nil
}

// gateCommand judges one case directory.
// gatePrCommand judges one pull request where it lives: it reads the pull
// request through the forge, asks the same gate a terminal asks, and writes back
// what the caller allowed — a comment, a label. Merging is not a flag here at
// all: it is the one thing a gate may not do for you.
func gatePrCommand(args []string) error {
	repo := ""
	number := 0
	ontologyPath := ""
	cacheDir := ""
	live := false
	comment := false
	label := false
	merge := false
	experiment := ""
	repoDir := "."
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--ontology":
			if i+1 >= len(args) {
				return fmt.Errorf("--ontology needs a file")
			}
			ontologyPath = args[i+1]
			i++
		case "--cache":
			if i+1 >= len(args) {
				return fmt.Errorf("--cache needs a directory")
			}
			cacheDir = args[i+1]
			i++
		case "--live":
			live = true
		case "--comment":
			comment = true
		case "--label":
			label = true
		case "--merge":
			merge = true
		case "--experiment":
			if i+1 >= len(args) {
				return fmt.Errorf("--experiment needs a slice, such as EXP-1")
			}
			experiment = args[i+1]
			i++
		case "--repo-dir":
			if i+1 >= len(args) {
				return fmt.Errorf("--repo-dir needs a directory")
			}
			repoDir = args[i+1]
			i++
		default:
			if strings.HasPrefix(args[i], "-") {
				return fmt.Errorf("unknown flag %q", args[i])
			}
			if repo == "" {
				repo = args[i]
				continue
			}
			parsed, err := forge.Number(args[i])
			if err != nil {
				return err
			}
			number = parsed
		}
	}
	if repo == "" || number == 0 {
		return fmt.Errorf("which pull request? `facty gate-pr <owner/repo> <number> --ontology <file>`")
	}
	if ontologyPath == "" {
		ontologyPath = filepath.Join(".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return fmt.Errorf("%s: %w", ontologyPath, err)
	}
	client, err := forge.FromEnv()
	if err != nil {
		return err
	}
	if base := os.Getenv("FACTY_FORGE_BASE"); base != "" {
		client.Base = base
	}
	var cache *sense.Cache
	if cacheDir != "" {
		cache = &sense.Cache{
			Dir: cacheDir, Backend: "pydantic",
			Live:     live || os.Getenv("FACTY_SENSE") == "live",
			Endpoint: os.Getenv("FACTY_PROVIDER_BASE_URL"),
			APIKey:   os.Getenv("MISTRAL_API_KEY"),
		}
	}
	result, err := prgate.Gate(context.Background(), client, repo, number, onto,
		prgate.Options{Comment: comment, Label: label, Cache: cache,
			Record: repoDir, Experiment: experiment})
	if err != nil {
		return err
	}
	fmt.Println(prgate.Summary(result))
	if merge {
		// Merging is the one action that cannot be taken back, so it is refused
		// unless the repository's licence, the verdict and the repository's own
		// checks all allow it, and the refusal is printed rather than swallowed.
		pull, err := client.Pull(context.Background(), repo, number)
		if err != nil {
			return err
		}
		if err := prgate.Merge(context.Background(), client, client, repo, number, pull,
			repoDir, result.Verdict); err != nil {
			return err
		}
		fmt.Println("merged " + repo + "#" + strconv.Itoa(number))
	}
	return nil
}

// calibrateCommand measures the gate against a repository's own merged history.
//
// Every pull request in the sample shipped, so a blocked verdict is a false
// rejection; that number is what makes turning merging on defensible, and the
// calibration is what makes it visible before anybody does.
func calibrateCommand(args []string) error {
	repo := ""
	ontologyPath := ""
	cacheDir := ""
	outPath := ""
	limit := 20
	live := false
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--ontology":
			if i+1 >= len(args) {
				return fmt.Errorf("--ontology needs a file")
			}
			ontologyPath = args[i+1]
			i++
		case "--cache":
			if i+1 >= len(args) {
				return fmt.Errorf("--cache needs a directory")
			}
			cacheDir = args[i+1]
			i++
		case "--out":
			if i+1 >= len(args) {
				return fmt.Errorf("--out needs a file")
			}
			outPath = args[i+1]
			i++
		case "--limit":
			if i+1 >= len(args) {
				return fmt.Errorf("--limit needs a number")
			}
			count, err := strconv.Atoi(args[i+1])
			if err != nil || count < 1 {
				return fmt.Errorf("--limit needs a positive number, not %q", args[i+1])
			}
			limit = count
			i++
		case "--live":
			live = true
		default:
			if strings.HasPrefix(args[i], "-") {
				return fmt.Errorf("unknown flag %q", args[i])
			}
			if repo != "" {
				return fmt.Errorf("one repository at a time")
			}
			repo = args[i]
		}
	}
	if repo == "" {
		return fmt.Errorf("which repository? `facty calibrate-prs <owner/repo> --ontology <file>`")
	}
	if ontologyPath == "" {
		ontologyPath = filepath.Join(".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return fmt.Errorf("%s: %w", ontologyPath, err)
	}
	client, err := forge.FromEnv()
	if err != nil {
		return err
	}
	if base := os.Getenv("FACTY_FORGE_BASE"); base != "" {
		client.Base = base
	}
	var cache *sense.Cache
	if cacheDir != "" {
		cache = &sense.Cache{
			Dir: cacheDir, Backend: "pydantic",
			Live:     live || os.Getenv("FACTY_SENSE") == "live",
			Endpoint: os.Getenv("FACTY_PROVIDER_BASE_URL"),
			APIKey:   os.Getenv("MISTRAL_API_KEY"),
		}
	}
	calibration, err := prgate.Calibrate(context.Background(), client, repo, limit, onto,
		prgate.Options{Cache: cache})
	if err != nil {
		return err
	}
	if outPath == "" {
		outPath = prgate.CalibrationPath(".")
	}
	written, err := prgate.SaveCalibration(outPath, calibration)
	if err != nil {
		return err
	}
	fmt.Println(calibration.Headline())
	fmt.Println("calibration: " + written)
	return nil
}

// runCommand is the slice harness: what the proposer would be told, and the
// loop that hands it the brief.
//
// Only the brief is built here. The loop needs a proposer command to run and a
// worktree to run it in, and neither is part of this build yet, so the command
// says so rather than pretending to have worked the slice.
func runCommand(args []string) error {
	experiment := ""
	rootDir := "."
	ontologyPath := ""
	proposer := ""
	testCommand := ""
	attempts := 1
	skipGate := false
	printPrompt := false
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--repo-dir":
			if i+1 >= len(args) {
				return fmt.Errorf("--repo-dir needs a directory")
			}
			rootDir = args[i+1]
			i++
		case "--ontology":
			if i+1 >= len(args) {
				return fmt.Errorf("--ontology needs a file")
			}
			ontologyPath = args[i+1]
			i++
		case "--print-prompt":
			printPrompt = true
		case "--no-gate":
			skipGate = true
		case "--proposer":
			if i+1 >= len(args) {
				return fmt.Errorf("--proposer needs a command")
			}
			proposer = args[i+1]
			i++
		case "--test":
			if i+1 >= len(args) {
				return fmt.Errorf("--test needs a command")
			}
			testCommand = args[i+1]
			i++
		case "--attempts":
			if i+1 >= len(args) {
				return fmt.Errorf("--attempts needs a number")
			}
			count, err := strconv.Atoi(args[i+1])
			if err != nil || count < 1 {
				return fmt.Errorf("--attempts needs a positive number, not %q", args[i+1])
			}
			attempts = count
			i++
		default:
			if strings.HasPrefix(args[i], "-") {
				return fmt.Errorf("unknown flag %q", args[i])
			}
			if experiment != "" {
				return fmt.Errorf("one slice at a time")
			}
			experiment = args[i]
		}
	}
	if experiment == "" {
		return fmt.Errorf("which slice? `facty run <EXP-id> --print-prompt`")
	}
	if printPrompt {
		brief, err := slicerun.PrintPrompt(rootDir, experiment, ontologyPath)
		if err != nil {
			return err
		}
		fmt.Println(brief)
		return nil
	}
	if proposer == "" {
		return fmt.Errorf("a run needs a proposer: --proposer <command> reads the brief on stdin, " +
			"or --print-prompt prints what it would be given")
	}
	record, err := slicerun.Run(slicerun.Options{
		Root: rootDir, Experiment: experiment, Proposer: proposer,
		Test: testCommand, Ontology: ontologyPath, MaxAttempts: attempts, SkipGate: skipGate,
	})
	if err != nil {
		return err
	}
	fmt.Println(slicerun.Summary(record))
	return nil
}

func gateCommand(args []string) error {
	caseDir := ""
	ontologyPath := ""
	cacheDir := ""
	rootDir := ""
	queueDir := ""
	live := false
	asJSON := false
	for i := 0; i < len(args); i++ {
		switch args[i] {
		case "--ontology":
			if i+1 >= len(args) {
				return fmt.Errorf("--ontology needs a file")
			}
			ontologyPath = args[i+1]
			i++
		case "--cache":
			if i+1 >= len(args) {
				return fmt.Errorf("--cache needs a directory")
			}
			cacheDir = args[i+1]
			i++
		case "--live":
			live = true
		case "--json":
			asJSON = true
		case "--root":
			if i+1 >= len(args) {
				return fmt.Errorf("--root needs a directory")
			}
			rootDir = args[i+1]
			i++
		case "--queue":
			if i+1 >= len(args) {
				return fmt.Errorf("--queue needs a directory")
			}
			queueDir = args[i+1]
			i++
		default:
			if strings.HasPrefix(args[i], "-") {
				return fmt.Errorf("unknown flag %q", args[i])
			}
			if caseDir != "" {
				return fmt.Errorf("one case directory at a time")
			}
			caseDir = args[i]
		}
	}
	if caseDir == "" {
		return fmt.Errorf("which case? `facty gate <case-dir> --ontology <ontology.json>`")
	}
	if ontologyPath == "" {
		ontologyPath = filepath.Join(".facty", "ontology.json")
	}
	onto, err := ontology.Load(ontologyPath)
	if err != nil {
		return fmt.Errorf("%s: %w", ontologyPath, err)
	}
	// A cache is what turns a reading into a replay. Without one the two claims
	// that need a reading stay unevaluated rather than being guessed.
	var cache *sense.Cache
	if cacheDir != "" {
		cache = &sense.Cache{
			Dir: cacheDir, Backend: "pydantic",
			Live:     live || os.Getenv("FACTY_SENSE") == "live",
			Endpoint: os.Getenv("FACTY_PROVIDER_BASE_URL"),
			APIKey:   os.Getenv("MISTRAL_API_KEY"),
		}
	}
	// The index's findings need the repository root, so they are gathered here
	// and handed to the gate as evidence it did not gather itself.
	var cited []judgment.Finding
	if rootDir != "" {
		diff, err := os.ReadFile(filepath.Join(caseDir, "evidence", "diff.patch"))
		if err != nil {
			return err
		}
		built, err := index.Build(rootDir, onto)
		if err != nil {
			return err
		}
		cited = rules.Findings(string(diff), built, onto)
	}
	decision, err := gate.DecideCited(caseDir, onto, judgment.DefaultPolicy(), cache, cited)
	if err != nil {
		return err
	}
	// A claim nobody evaluated is a question. The queue is where it waits for a
	// person, and the answer becomes a fact the next decision reads.
	if queueDir != "" {
		raised := questions.RaisedBy(decision, time.Now().UTC().Format(time.RFC3339))
		for _, question := range raised {
			if err := questions.Save(queueDir, question); err != nil {
				return err
			}
		}
		fmt.Fprintf(os.Stderr, "raised %d question(s) in %s\n", len(raised), questions.Dir(queueDir))
	}
	if asJSON {
		encoded, err := json.MarshalIndent(decision, "", "  ")
		if err != nil {
			return err
		}
		fmt.Println(string(encoded))
		return nil
	}
	fmt.Print(judgment.RenderPlain(decision))
	return nil
}
