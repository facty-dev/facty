package ops

import (
	"fmt"
	"path/filepath"

	"facty.dev/facty/internal/engine"
	"facty.dev/facty/internal/render"
	"facty.dev/facty/internal/selftest"
)

// caseRun is one pack and one facts fixture, run in memory: nothing is written
// and the same inputs give the same state twice.
func caseRun(args map[string]any, phase string) (engine.Pack, *engine.State, engine.RunResult, error) {
	dir := text(args, "case")
	if dir == "" {
		return engine.Pack{}, nil, engine.RunResult{}, fmt.Errorf("which case? a pack directory")
	}
	pack, err := selftest.LoadPack(dir)
	if err != nil {
		return engine.Pack{}, nil, engine.RunResult{}, err
	}
	factsPath := text(args, "facts")
	if factsPath == "" {
		factsPath = filepath.Join(dir, "fixtures", "facts.json")
	}
	facts, err := selftest.LoadFacts(factsPath)
	if err != nil {
		return engine.Pack{}, nil, engine.RunResult{}, err
	}
	state := engine.NewState()
	state.InsertFacts(facts)
	result := engine.RunPhase(pack, state, filepath.Base(dir), phase)
	return pack, state, result, nil
}

// WhyText is the verdict, the chain that produced it and what is worth asking
// next: the reasoning the engine already reached, in sentences.
func WhyText(args map[string]any) (string, error) {
	phase := text(args, "phase")
	if phase == "" {
		phase = "1"
	}
	pack, state, result, err := caseRun(args, phase)
	if err != nil {
		return "", err
	}
	return render.Why(pack, state, result), nil
}

// DiagnoseText is why a rule never fired: per rule, how many facts matched each
// of its conditions.
func DiagnoseText(args map[string]any) (string, error) {
	pack, state, _, err := caseRun(args, "0")
	if err != nil {
		return "", err
	}
	return render.Diagnose(pack, state), nil
}
