// Package selftest is the acceptance contract: every signed pack replays to
// its expected verdict, deterministically.
//
// The table below is the CLI's SELFTEST_CASES, mirroring the Python gate's.
// Rust and Go are judged by the same seven cases, so a port that reproduces it
// is the same engine by the only test that matters.
package selftest

import (
	"encoding/json"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"

	"facty.dev/facty/internal/engine"
	"facty.dev/facty/internal/model"
)

// Score is one hypothesis and the score the case pins for it.
type Score struct {
	Hypothesis string
	Score      float64
}

// Expect is what phase one must produce.
type Expect struct {
	Derived []string
	Pruned  []string
	Ranking []Score // in descending order, as the table states them
	Rec     string
}

// Expect2 is what phase two must produce, for the cases that have one.
type Expect2 struct {
	Winner string
	Score  float64
}

// Case is one pack and what replaying it must show.
type Case struct {
	Name     string
	Dir      string
	First    string // facts fixture for phase 1
	Second   string // facts fixture for phase 2, empty when there is none
	Want     Expect
	WantPair *Expect2
}

// Cases is the contract.
var Cases = []Case{
	{
		Name: "attribution-silver-blaze", Dir: "attribution-silver-blaze",
		First: "fixtures/facts.json", Second: "fixtures/facts-ledger.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3"},
			Pruned:  []string{"H1", "H4"},
			Ranking: []Score{{"H2", 0.740}, {"H3", 0.235}},
			Rec:     "q1",
		},
		WantPair: &Expect2{Winner: "H3", Score: 0.735},
	},
	{
		Name: "adjudication-phantom-invoice", Dir: "adjudication-phantom-invoice",
		First: "fixtures/facts.json", Second: "fixtures/facts-trail.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3", "d4"},
			Pruned:  []string{"H3", "H4"},
			Ranking: []Score{{"H2", 0.725}, {"H1", 0.535}},
			Rec:     "q1",
		},
		WantPair: &Expect2{Winner: "H1", Score: 0.935},
	},
	{
		Name: "causation-three-am-outage", Dir: "causation-three-am-outage",
		First: "fixtures/facts.json", Second: "fixtures/facts-postmortem.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3"},
			Pruned:  []string{"H2", "H4"},
			Ranking: []Score{{"H1", 0.535}, {"H3", 0.430}},
			Rec:     "q1",
		},
		WantPair: &Expect2{Winner: "H3", Score: 0.830},
	},
	{
		Name: "insurance-claim-fraud", Dir: "insurance-claim-fraud",
		First: "fixtures/facts-staged.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d2b", "d3", "d4"},
			Pruned:  []string{"H4"},
			Ranking: []Score{{"H2", 0.630}, {"H1", 0.625}, {"H3", 0.620}},
		},
	},
	{
		Name: "assembly-unpaid-invoice", Dir: "small-business-contract-claim",
		First: "fixtures/facts-initial.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3", "d4"},
			Pruned:  []string{"H2", "H3"},
			Ranking: []Score{{"H1", 0.750}},
			Rec:     "q-written-complaint",
		},
	},
	{
		Name: "verification-nobid-contracts", Dir: "public-corruption-dossier",
		First: "fixtures/facts-initial.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3", "d4", "d5", "d6"},
			Pruned:  []string{"H2", "H3"},
			Ranking: []Score{{"H1", 0.950}},
			Rec:     "q-emergency-declaration",
		},
	},
	{
		Name: "adjudication-epli-denial", Dir: "epli-coverage-demand",
		First: "fixtures/facts-initial.json",
		Want: Expect{
			Derived: []string{"d1", "d2", "d3", "d4"},
			Pruned:  []string{"H2", "H3"},
			Ranking: []Score{{"H1", 0.950}},
			Rec:     "q-insurer-notice-date",
		},
	},
}

// Replay runs one case and says what went wrong, or nil.
func Replay(packsRoot string, c Case) error {
	dir := filepath.Join(packsRoot, c.Dir)
	pack, err := packAt(dir)
	if err != nil {
		return err
	}
	state := engine.NewState()
	first, err := factsAt(filepath.Join(dir, c.First))
	if err != nil {
		return err
	}
	state.InsertFacts(first)
	one := engine.RunPhase(pack, state, c.Name, "1")

	derived := map[string]bool{}
	for _, id := range one.Derived {
		derived[id] = true
	}
	for _, want := range c.Want.Derived {
		if !derived[want] {
			return fmt.Errorf("phase 1 did not derive %s; it derived %v", want, one.Derived)
		}
	}
	var pruned []string
	scores := map[string]float64{}
	for _, r := range one.Ranking {
		scores[r.Hypothesis] = r.Score
		if r.Status == "pruned" {
			pruned = append(pruned, r.Hypothesis)
		}
	}
	sort.Strings(pruned)
	if got, want := pruned, sortedCopy(c.Want.Pruned); !equal(got, want) {
		return fmt.Errorf("phase 1 pruned %v, want %v", got, want)
	}
	for _, want := range c.Want.Ranking {
		got, ok := scores[want.Hypothesis]
		if !ok {
			return fmt.Errorf("phase 1 ranked no %s", want.Hypothesis)
		}
		if math.Abs(got-want.Score) > 0.001 {
			return fmt.Errorf("phase 1 scored %s at %.3f, want %.3f", want.Hypothesis, got, want.Score)
		}
	}
	for i := 1; i < len(c.Want.Ranking); i++ {
		before, after := c.Want.Ranking[i-1], c.Want.Ranking[i]
		if scores[before.Hypothesis] <= scores[after.Hypothesis] {
			return fmt.Errorf("phase 1 ranking is not descending: %s (%.3f) <= %s (%.3f)",
				before.Hypothesis, scores[before.Hypothesis], after.Hypothesis, scores[after.Hypothesis])
		}
	}
	if one.Recommended != c.Want.Rec {
		return fmt.Errorf("phase 1 recommends %q, want %q", one.Recommended, c.Want.Rec)
	}
	if c.WantPair == nil {
		return nil
	}
	second, err := factsAt(filepath.Join(dir, c.Second))
	if err != nil {
		return err
	}
	state.InsertFacts(second)
	two := engine.RunPhase(pack, state, c.Name, "2")
	if two.Winner != c.WantPair.Winner {
		return fmt.Errorf("phase 2 winner is %q, want %q", two.Winner, c.WantPair.Winner)
	}
	for _, r := range two.Ranking {
		if r.Hypothesis == c.WantPair.Winner && math.Abs(r.Score-c.WantPair.Score) > 0.001 {
			return fmt.Errorf("phase 2 scored the winner at %.3f, want %.3f", r.Score, c.WantPair.Score)
		}
	}
	return nil
}

// Outcome is one case, replayed.
type Outcome struct {
	Name string
	Err  error
}

// Run replays every case and reports each one, in the table's order.
func Run(packsRoot string) []Outcome {
	out := make([]Outcome, 0, len(Cases))
	for _, c := range Cases {
		out = append(out, Outcome{Name: c.Name, Err: Replay(packsRoot, c)})
	}
	return out
}

// packAt reads a pack's documents and builds the pack, the way the CLI loads
// a signed pack before replaying it.
func packAt(dir string) (engine.Pack, error) {
	raw, err := os.ReadFile(filepath.Join(dir, "bundle.json"))
	if err != nil {
		return engine.Pack{}, err
	}
	var docs []json.RawMessage
	if err := json.Unmarshal(raw, &docs); err != nil {
		return engine.Pack{}, fmt.Errorf("%s: bundle.json is not an array of documents: %w", dir, err)
	}
	return engine.PackFromDocs(docs)
}

func factsAt(path string) ([]model.Fact, error) {
	raw, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var facts []model.Fact
	if err := json.Unmarshal(raw, &facts); err != nil {
		return nil, fmt.Errorf("%s: %w", path, err)
	}
	return facts, nil
}

func sortedCopy(items []string) []string {
	out := append([]string{}, items...)
	sort.Strings(out)
	return out
}

func equal(a, b []string) bool {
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

// LoadPack reads a pack's documents and builds the engine's pack, the way the
// CLI loads one before replaying it.
func LoadPack(dir string) (engine.Pack, error) { return packAt(dir) }

// LoadFacts reads one facts fixture.
func LoadFacts(path string) ([]model.Fact, error) { return factsAt(path) }
