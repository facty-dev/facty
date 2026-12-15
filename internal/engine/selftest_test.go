package engine

import (
	"encoding/json"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"
	"testing"

	"facty.dev/facty/internal/model"
)

// The acceptance contract, mirrored from the CLI's SELFTEST_CASES: every signed
// bundle replays to its expected verdict. The table is the oracle the Rust
// implementation is judged by, so a Go engine that reproduces it is the same
// engine by the only test that matters.
type expect struct {
	derived []string
	pruned  []string
	ranking []score // in descending order, as the table states them
	rec     string
}

type score struct {
	hypothesis string
	score      float64
}

type expect2 struct {
	winner string
	score  float64
}

type selftestCase struct {
	name    string
	dir     string
	first   string // facts fixture for phase 1
	second  string // facts fixture for phase 2, empty when there is none
	want    expect
	wantTwo *expect2
}

var selftestCases = []selftestCase{
	{
		name: "attribution-silver-blaze", dir: "attribution-silver-blaze",
		first: "fixtures/facts.json", second: "fixtures/facts-ledger.json",
		want: expect{
			derived: []string{"d1", "d2", "d3"},
			pruned:  []string{"H1", "H4"},
			ranking: []score{{"H2", 0.740}, {"H3", 0.235}},
			rec:     "q1",
		},
		wantTwo: &expect2{winner: "H3", score: 0.735},
	},
	{
		name: "adjudication-phantom-invoice", dir: "adjudication-phantom-invoice",
		first: "fixtures/facts.json", second: "fixtures/facts-trail.json",
		want: expect{
			derived: []string{"d1", "d2", "d3", "d4"},
			pruned:  []string{"H3", "H4"},
			ranking: []score{{"H2", 0.725}, {"H1", 0.535}},
			rec:     "q1",
		},
		wantTwo: &expect2{winner: "H1", score: 0.935},
	},
	{
		name: "causation-three-am-outage", dir: "causation-three-am-outage",
		first: "fixtures/facts.json", second: "fixtures/facts-postmortem.json",
		want: expect{
			derived: []string{"d1", "d2", "d3"},
			pruned:  []string{"H2", "H4"},
			ranking: []score{{"H1", 0.535}, {"H3", 0.430}},
			rec:     "q1",
		},
		wantTwo: &expect2{winner: "H3", score: 0.830},
	},
	{
		name: "insurance-claim-fraud", dir: "insurance-claim-fraud",
		first: "fixtures/facts-staged.json",
		want: expect{
			derived: []string{"d1", "d2", "d2b", "d3", "d4"},
			pruned:  []string{"H4"},
			ranking: []score{{"H2", 0.630}, {"H1", 0.625}, {"H3", 0.620}},
		},
	},
	{
		name: "assembly-unpaid-invoice", dir: "small-business-contract-claim",
		first: "fixtures/facts-initial.json",
		want: expect{
			derived: []string{"d1", "d2", "d3", "d4"},
			pruned:  []string{"H2", "H3"},
			ranking: []score{{"H1", 0.750}},
			rec:     "q-written-complaint",
		},
	},
	{
		name: "verification-nobid-contracts", dir: "public-corruption-dossier",
		first: "fixtures/facts-initial.json",
		want: expect{
			derived: []string{"d1", "d2", "d3", "d4", "d5", "d6"},
			pruned:  []string{"H2", "H3"},
			ranking: []score{{"H1", 0.950}},
			rec:     "q-emergency-declaration",
		},
	},
	{
		name: "adjudication-epli-denial", dir: "epli-coverage-demand",
		first: "fixtures/facts-initial.json",
		want: expect{
			derived: []string{"d1", "d2", "d3", "d4"},
			pruned:  []string{"H2", "H3"},
			ranking: []score{{"H1", 0.950}},
			rec:     "q-insurer-notice-date",
		},
	},
}

func bundlesRoot() string { return filepath.Join("..", "..", "bundles") }

func TestEverySignedBundleReplaysToItsExpectedVerdict(t *testing.T) {
	if len(selftestCases) != 7 {
		t.Fatalf("the contract is seven cases, this table has %d", len(selftestCases))
	}
	for _, c := range selftestCases {
		t.Run(c.name, func(t *testing.T) { replay(t, c) })
	}
}

func replay(t *testing.T, c selftestCase) {
	t.Helper()
	dir := filepath.Join(bundlesRoot(), c.dir)
	pack, err := packAt(dir)
	if err != nil {
		t.Fatalf("load pack: %v", err)
	}
	state := NewState()
	state.InsertFacts(factsAt(t, filepath.Join(dir, c.first)))

	first := RunPhase(pack, state, c.name, "1")

	derived := set(first.Derived)
	for _, want := range c.want.derived {
		if !derived[want] {
			t.Errorf("phase 1 did not derive %s; it derived %v", want, first.Derived)
		}
	}
	pruned := map[string]bool{}
	for _, r := range first.Ranking {
		if r.Status == "pruned" {
			pruned[r.Hypothesis] = true
		}
	}
	if got := keys(pruned); !equalStrings(got, sorted(c.want.pruned)) {
		t.Errorf("phase 1 pruned %v, want %v", got, sorted(c.want.pruned))
	}
	scores := map[string]float64{}
	for _, r := range first.Ranking {
		scores[r.Hypothesis] = r.Score
	}
	for _, want := range c.want.ranking {
		got, ok := scores[want.hypothesis]
		if !ok {
			t.Errorf("phase 1 ranked no %s", want.hypothesis)
			continue
		}
		if math.Abs(got-want.score) > 0.001 {
			t.Errorf("phase 1 scored %s at %.3f, want %.3f", want.hypothesis, got, want.score)
		}
	}
	for i := 1; i < len(c.want.ranking); i++ {
		before, after := c.want.ranking[i-1], c.want.ranking[i]
		if scores[before.hypothesis] <= scores[after.hypothesis] {
			t.Errorf("phase 1 ranking is not descending: %s (%.3f) <= %s (%.3f)",
				before.hypothesis, scores[before.hypothesis], after.hypothesis, scores[after.hypothesis])
		}
	}
	if first.Recommended != c.want.rec {
		t.Errorf("phase 1 recommends %q, want %q", first.Recommended, c.want.rec)
	}

	if c.wantTwo == nil {
		return
	}
	state.InsertFacts(factsAt(t, filepath.Join(dir, c.second)))
	second := RunPhase(pack, state, c.name, "2")
	if second.Winner != c.wantTwo.winner {
		t.Errorf("phase 2 winner is %q, want %q", second.Winner, c.wantTwo.winner)
	}
	for _, r := range second.Ranking {
		if r.Hypothesis == c.wantTwo.winner {
			if math.Abs(r.Score-c.wantTwo.score) > 0.001 {
				t.Errorf("phase 2 scored the winner at %.3f, want %.3f", r.Score, c.wantTwo.score)
			}
		}
	}
}

// packAt reads a bundle's documents and builds the pack, the way the CLI loads
// a signed bundle before replaying it.
func packAt(dir string) (Pack, error) {
	raw, err := os.ReadFile(filepath.Join(dir, "bundle.json"))
	if err != nil {
		return Pack{}, err
	}
	var docs []json.RawMessage
	if err := json.Unmarshal(raw, &docs); err != nil {
		return Pack{}, fmt.Errorf("%s: bundle.json is not an array of documents: %w", dir, err)
	}
	return PackFromDocs(docs)
}

func factsAt(t *testing.T, path string) []model.Fact {
	t.Helper()
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("read %s: %v", path, err)
	}
	var facts []model.Fact
	if err := json.Unmarshal(raw, &facts); err != nil {
		t.Fatalf("%s: %v", path, err)
	}
	return facts
}

func set(items []string) map[string]bool {
	out := map[string]bool{}
	for _, item := range items {
		out[item] = true
	}
	return out
}

func keys(m map[string]bool) []string {
	out := make([]string, 0, len(m))
	for key := range m {
		out = append(out, key)
	}
	sort.Strings(out)
	return out
}

func sorted(items []string) []string {
	out := append([]string{}, items...)
	sort.Strings(out)
	return out
}

func equalStrings(a, b []string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}
