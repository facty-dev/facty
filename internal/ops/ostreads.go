package ops

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"

	"facty.dev/facty/internal/signal"
	"facty.dev/facty/internal/strategy"
)

// TreeText is the whole intent tree as a harness reads it: the outcome, the
// problems, the bets, the slices. Read-only and deterministic.
func TreeText(root string) (string, error) {
	tree, err := strategy.Load(root)
	if err != nil {
		return "", err
	}
	return jsonText(tree)
}

// SliceDoc is why one slice exists: the chain from the outcome to the change.
//
// Every field is read from an artifact — the tree for the chain, the run records
// for what has been tried, the review records for the pull requests that served
// it. Nothing here judges; `facty gate` and `facty explain` do that.
func SliceDoc(root, id string) (string, error) {
	tree, err := strategy.Load(root)
	if err != nil {
		return "", fmt.Errorf("this repository has no strategy tree yet: %w", err)
	}
	slice := -1
	for i := range tree.Experiments {
		if tree.Experiments[i].ID == id {
			slice = i
			break
		}
	}
	if slice < 0 {
		return "", fmt.Errorf("%s is not a slice in this tree", id)
	}
	current := tree.Experiments[slice]
	var bet *strategy.Solution
	for i := range tree.Solutions {
		if tree.Solutions[i].ID == current.Solution {
			bet = &tree.Solutions[i]
			break
		}
	}
	if bet == nil {
		return "", fmt.Errorf("%s names %s, which is not a bet in this tree",
			id, current.Solution)
	}
	problems, err := problemChain(tree, bet.Opportunity)
	if err != nil {
		return "", err
	}
	document := map[string]any{
		"slice": map[string]any{
			"id": current.ID, "statement": current.Statement, "journey": current.Journey,
			"status": current.Status, "stage": current.Stage, "mode": current.Mode,
			"spec": current.Spec,
			"passSignal": map[string]any{
				"measure":   current.PassSignal.Measure,
				"threshold": current.PassSignal.Threshold.Wording(),
				"source":    current.PassSignal.Source,
			},
			"outcome": current.Outcome,
		},
		"serves": map[string]any{
			"goal": map[string]any{
				"id": tree.Goal.ID, "statement": tree.Goal.Statement, "measure": tree.Goal.Measure,
			},
			"problems": problems,
			"bet": map[string]any{
				"id": bet.ID, "statement": bet.Statement, "changes": bet.Bet,
			},
		},
		"evidence": current.Evidence,
		"runs":     runRecords(root, id),
		"reviews":  reviewRecords(root, id),
	}
	return jsonText(document)
}

// problemChain is the problems between the goal and the bet, outermost first.
func problemChain(tree *strategy.Tree, from string) ([]map[string]any, error) {
	var chain []map[string]any
	cursor := from
	for cursor != "" {
		found := false
		for i := range tree.Opportunities {
			if tree.Opportunities[i].ID != cursor {
				continue
			}
			problem := tree.Opportunities[i]
			chain = append(chain, map[string]any{
				"id": problem.ID, "statement": problem.Statement, "status": problem.Status,
			})
			cursor = problem.Parent
			found = true
			break
		}
		if !found {
			if cursor == from {
				return nil, fmt.Errorf("%s is not a problem in this tree", from)
			}
			break
		}
	}
	for i, j := 0, len(chain)-1; i < j; i, j = i+1, j-1 {
		chain[i], chain[j] = chain[j], chain[i]
	}
	return chain, nil
}

// runRecords is what has been tried on one slice, from the run store.
func runRecords(root, experiment string) []map[string]any {
	record, err := readRunRecord(root, experiment)
	if err != nil {
		return []map[string]any{}
	}
	return []map[string]any{{
		"outcome":  runOutcome(record),
		"attempts": record["attempts"],
		"at":       record["at"],
	}}
}

// reviewRecords is what the pull requests that served one slice decided.
func reviewRecords(root, experiment string) []map[string]any {
	records, err := signal.Records(root)
	if err != nil {
		return []map[string]any{}
	}
	out := []map[string]any{}
	for _, record := range records {
		if record.Experiment != experiment {
			continue
		}
		out = append(out, map[string]any{
			"pullRequest": fmt.Sprintf("%s#%d", record.Repo, record.Number),
			"verdict":     record.Verdict,
			"at":          record.At,
		})
	}
	return out
}

// readRunRecord is the last run record for one slice, as the run store wrote it.
func readRunRecord(root, experiment string) (map[string]any, error) {
	raw, err := os.ReadFile(filepath.Join(root, ".facty", "runs", experiment+".json"))
	if err != nil {
		return nil, err
	}
	var record map[string]any
	if err := json.Unmarshal(raw, &record); err != nil {
		return nil, err
	}
	return record, nil
}

// runOutcome is what one run came to, in one word.
func runOutcome(record map[string]any) string {
	if green, _ := record["green"].(bool); green {
		return "green"
	}
	return "not green"
}

// jsonText is a document as a harness reads it: indented, and without the HTML
// escaping a URL or an angle bracket in a proposal would pick up.
func jsonText(document any) (string, error) {
	var out bytes.Buffer
	encoder := json.NewEncoder(&out)
	encoder.SetEscapeHTML(false)
	encoder.SetIndent("", "  ")
	if err := encoder.Encode(document); err != nil {
		return "", err
	}
	return strings.TrimRight(out.String(), "\n"), nil
}
