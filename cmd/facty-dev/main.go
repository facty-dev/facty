// Command facty-dev is the repository automation: the tasks a Makefile would
// hold, typed and checked, in Go.
//
// It replaces `cargo xtask`. The names are the ones the repository already
// uses, so a habit carries over.
package main

import (
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
)

func main() {
	if len(os.Args) < 2 {
		usage()
		os.Exit(1)
	}
	var err error
	switch os.Args[1] {
	case "build":
		err = run("go", "build", "-o", "bin/facty", "./cmd/facty")
	case "test":
		err = run("go", "test", "./...")
	case "fmt":
		err = gofmt()
	case "vet":
		err = run("go", "vet", "./...")
	case "lint":
		err = lint()
	case "info":
		err = run("go", "version")
	case "help", "--help", "-h":
		usage()
	default:
		fmt.Fprintf(os.Stderr, "facty-dev: no such task %q\n", os.Args[1])
		os.Exit(1)
	}
	if err != nil {
		fmt.Fprintln(os.Stderr, "facty-dev:", err)
		os.Exit(1)
	}
}

func usage() {
	fmt.Println(`facty-dev — repository automation

  build   build the binary at bin/facty
  test    run the module's tests
  fmt     report any file gofmt would change, and fail if it finds one
  vet     run go vet over the module
  lint    fmt, vet, and golangci-lint when it is installed
  info    the toolchain this checkout would build with`)
}

func run(name string, args ...string) error {
	cmd := exec.Command(name, args...)
	cmd.Stdout, cmd.Stderr = os.Stdout, os.Stderr
	return cmd.Run()
}

// gofmt reports rather than rewrites: a task that silently edits the tree is a
// task nobody trusts to run before a commit.
func gofmt() error {
	out, err := exec.Command("gofmt", "-l", ".").Output()
	if err != nil {
		return err
	}
	changed := strings.TrimSpace(string(out))
	if changed != "" {
		return fmt.Errorf("gofmt would change:\n%s", changed)
	}
	return nil
}

// lookTool finds a Go-installed tool: on PATH, or where `go install` puts
// binaries, which is often not on a shell's PATH.
func lookTool(name string) string {
	if path, err := exec.LookPath(name); err == nil {
		return path
	}
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	candidate := filepath.Join(home, "go", "bin", name)
	if info, err := os.Stat(candidate); err == nil && !info.IsDir() {
		return candidate
	}
	return ""
}

func lint() error {
	if err := gofmt(); err != nil {
		return err
	}
	if err := run("go", "vet", "./..."); err != nil {
		return err
	}
	if path := lookTool("golangci-lint"); path != "" {
		return run(path, "run", "./...")
	}
	fmt.Println("facty-dev: golangci-lint is not installed; fmt and vet are what ran")
	return nil
}
