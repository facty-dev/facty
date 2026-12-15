package engine

import (
	"encoding/json"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"facty.dev/facty/internal/model"
)

// What the engine may not reach for. A clock, a socket, a random source or a
// context (which carries a deadline, and therefore a clock) would make two runs
// of the same artifacts disagree, and a verdict that cannot be replayed is not
// a verdict. The Rust build enforced this with a dependency test; Go has no
// such gate, so it is a test over the imports of this package.
var forbidden = []string{
	"net", "net/http", "net/url",
	"os/exec",
	"time",
	"math/rand", "crypto/rand",
	"context",
}

func TestTheEngineMayNotReachForAClockASocketOrRandomness(t *testing.T) {
	files, err := filepath.Glob("*.go")
	if err != nil || len(files) == 0 {
		t.Fatalf("no source files: %v", err)
	}
	scanned := 0
	for _, file := range files {
		if strings.HasSuffix(file, "_test.go") {
			continue
		}
		fset := token.NewFileSet()
		parsed, err := parser.ParseFile(fset, file, nil, parser.ImportsOnly)
		if err != nil {
			t.Fatalf("%s: %v", file, err)
		}
		scanned++
		for _, imported := range parsed.Imports {
			path := strings.Trim(imported.Path.Value, `"`)
			for _, banned := range forbidden {
				if path == banned || strings.HasPrefix(path, banned+"/") {
					t.Errorf("%s imports %q; the engine may not reach for %s", file, path, banned)
				}
			}
		}
	}
	if scanned < 1 {
		t.Fatal("scanned no source files, so the check proved nothing")
	}
}

// The insertion order of the same facts must not reach the verdict. Go
// randomises map iteration, so a reader that walked one would answer
// differently on the next run of the same binary; this is what would catch it.
func TestTheOrderFactsArriveInDoesNotReachTheVerdict(t *testing.T) {
	dir := filepath.Join(bundlesRoot(), "triage-alert-flood")
	pack, err := packAt(dir)
	if err != nil {
		t.Fatalf("pack: %v", err)
	}
	facts := factsAt(t, filepath.Join(dir, "fixtures/facts-initial.json"))
	if len(facts) < 10 {
		t.Fatalf("the fixture holds %d facts, too few to shuffle", len(facts))
	}

	forward := NewState()
	forward.InsertFacts(facts)
	reversed := NewState()
	for i := len(facts) - 1; i >= 0; i-- {
		reversed.InsertFacts([]model.Fact{facts[i]})
	}

	first, err := model.Canonical(RunPhase(pack, forward, "triage", "1").Verdict)
	if err != nil {
		t.Fatalf("canonical: %v", err)
	}
	second, err := model.Canonical(RunPhase(pack, reversed, "triage", "1").Verdict)
	if err != nil {
		t.Fatalf("canonical: %v", err)
	}
	if string(first) != string(second) {
		t.Fatalf("the verdict depends on the order the facts arrived in:\n%s\n%s", first, second)
	}
}

// Two runs of one state produce the same bytes, and a second phase over an
// already-converged state derives nothing new.
func TestAPhaseIsIdempotentOverAConvergedState(t *testing.T) {
	dir := filepath.Join(bundlesRoot(), "insurance-claim-fraud")
	pack, err := packAt(dir)
	if err != nil {
		t.Fatalf("pack: %v", err)
	}
	state := NewState()
	state.InsertFacts(factsAt(t, filepath.Join(dir, "fixtures/facts-staged.json")))
	first := RunPhase(pack, state, "fraud", "1")
	second := RunPhase(pack, state, "fraud", "1")
	if len(second.Derived) != 0 {
		t.Fatalf("replaying the phase derived %v again", second.Derived)
	}
	if len(first.Ranking) != len(second.Ranking) {
		t.Fatalf("the ranking changed on replay: %v then %v", first.Ranking, second.Ranking)
	}
	for i := range first.Ranking {
		if first.Ranking[i] != second.Ranking[i] {
			t.Fatalf("ranking entry %d changed on replay: %v then %v", i, first.Ranking[i], second.Ranking[i])
		}
	}
}

func TestAnUnknownComparisonOperatorIsRefusedAtLoad(t *testing.T) {
	docs := []byte(`[{"@type":"Rule","id":"r1","when":[{"@type":"Condition","subject":"a","predicate":"p","cmp":"about","valueNum":1}],"then":[]}]`)
	var raw []json.RawMessage
	if err := json.Unmarshal(docs, &raw); err != nil {
		t.Fatalf("decode fixture: %v", err)
	}
	if _, err := PackFromDocs(raw); err == nil {
		t.Fatal("an unknown cmp operator was accepted")
	} else if !strings.Contains(err.Error(), "about") {
		t.Fatalf("the refusal does not name the operator: %v", err)
	}
}

func TestTheBundlesDirectoryIsWhereTheTestsLookForIt(t *testing.T) {
	if _, err := os.Stat(bundlesRoot()); err != nil {
		t.Fatalf("the corpus is not where the tests read it: %v", err)
	}
}
