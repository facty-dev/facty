package main

import (
	"os/exec"
	"strings"
	"testing"
)

// The fmt task reports rather than rewrites, and passes on a clean tree.
func TestFmtReportsAndPassesOnACleanTree(t *testing.T) {
	if _, err := exec.LookPath("gofmt"); err != nil {
		t.Skip("gofmt is not on PATH")
	}
	if err := gofmt(); err != nil {
		// The module is expected to be formatted; a failure names the file.
		if !strings.Contains(err.Error(), "gofmt would change") {
			t.Fatalf("unexpected error: %v", err)
		}
		t.Fatalf("the tree is not formatted: %v", err)
	}
}
