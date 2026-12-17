// Package seeders projects strategy/tree.json into the rows the admin panel
// reads.
//
// The projection is replaced wholesale: it is derived from the document, never
// the other way round. A row whose document does not exist is a bug, because
// from that point on a replay cannot reproduce it.
package seeders

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"

	laravel "go.laravel.com"
	"go.laravel.com/db"

	"facty.dev/facty/serve/models"
)

// All is every seeder the application registers.
var All = []laravel.Seeder{{Name: "ProjectIntentTree", Run: ProjectIntentTree}}

type evidence struct {
	Kind      string `json:"kind"`
	Reference string `json:"reference"`
	Note      string `json:"note"`
}

type tree struct {
	Goal struct {
		ID        string `json:"id"`
		Statement string `json:"statement"`
		Measure   string `json:"measure"`
		Horizon   string `json:"horizon"`
		Status    string `json:"status"`
		Evidence  []any  `json:"evidence"`
	} `json:"goal"`
	Opportunities []struct {
		ID        string `json:"id"`
		Statement string `json:"statement"`
		Status    string `json:"status"`
		Evidence  []any  `json:"evidence"`
	} `json:"opportunities"`
	Solutions []struct {
		ID          string `json:"id"`
		Opportunity string `json:"opportunity"`
		Statement   string `json:"statement"`
		Bet         string `json:"bet"`
		Status      string `json:"status"`
		Evidence    []any  `json:"evidence"`
	} `json:"solutions"`
	Experiments []struct {
		ID        string `json:"id"`
		Solution  string `json:"solution"`
		Statement string `json:"statement"`
		Journey   string `json:"journey"`
		Stage     string `json:"stage"`
		Mode      string `json:"mode"`
		Status    string `json:"status"`
		Evidence  []any  `json:"evidence"`
	} `json:"experiments"`
}

// ProjectIntentTree rewrites the projection from the tree.
//
// The rows are the document's rows, so a key the document dropped is deleted.
// A key it still holds is updated in place: the row keeps its id, which is what
// an edit page is opened by and what a bookmark remembers.
func ProjectIntentTree(ctx context.Context) error {
	root := os.Getenv("FACTY_ROOT")
	if root == "" {
		root = "."
	}
	raw, err := os.ReadFile(filepath.Join(root, "strategy", "tree.json"))
	if err != nil {
		return fmt.Errorf("strategy/tree.json: %w", err)
	}
	var doc tree
	if err := json.Unmarshal(raw, &doc); err != nil {
		return fmt.Errorf("strategy/tree.json: %w", err)
	}

	keys := map[string][]string{}
	keys["strategy_goals"] = []string{doc.Goal.ID}
	keys["strategy_opportunities"] = []string{}
	for _, o := range doc.Opportunities {
		keys["strategy_opportunities"] = append(keys["strategy_opportunities"], o.ID)
	}
	keys["strategy_solutions"] = []string{}
	for _, s := range doc.Solutions {
		keys["strategy_solutions"] = append(keys["strategy_solutions"], s.ID)
	}
	keys["strategy_experiments"] = []string{}
	for _, e := range doc.Experiments {
		keys["strategy_experiments"] = append(keys["strategy_experiments"], e.ID)
	}

	if err := upsert(ctx, `INSERT INTO strategy_goals (key, statement, measure, horizon, status, created_at, updated_at)
		VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
		ON CONFLICT(key) DO UPDATE SET
			statement = excluded.statement, measure = excluded.measure,
			horizon = excluded.horizon, status = excluded.status,
			updated_at = CURRENT_TIMESTAMP`,
		doc.Goal.ID, doc.Goal.Statement, doc.Goal.Measure, doc.Goal.Horizon, doc.Goal.Status); err != nil {
		return err
	}
	for _, o := range doc.Opportunities {
		if err := upsert(ctx, `INSERT INTO strategy_opportunities (key, statement, status, created_at, updated_at)
			VALUES (?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
			ON CONFLICT(key) DO UPDATE SET
				statement = excluded.statement, status = excluded.status,
				updated_at = CURRENT_TIMESTAMP`,
			o.ID, o.Statement, o.Status); err != nil {
			return err
		}
	}
	for _, s := range doc.Solutions {
		if err := upsert(ctx, `INSERT INTO strategy_solutions (key, opportunity, statement, bet, status, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
			ON CONFLICT(key) DO UPDATE SET
				opportunity = excluded.opportunity, statement = excluded.statement,
				bet = excluded.bet, status = excluded.status,
				updated_at = CURRENT_TIMESTAMP`,
			s.ID, s.Opportunity, s.Statement, s.Bet, s.Status); err != nil {
			return err
		}
	}
	for _, e := range doc.Experiments {
		if err := upsert(ctx, `INSERT INTO strategy_experiments (key, solution, statement, journey, measure, stage, mode, status, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
			ON CONFLICT(key) DO UPDATE SET
				solution = excluded.solution, statement = excluded.statement,
				journey = excluded.journey, stage = excluded.stage, mode = excluded.mode,
				status = excluded.status, updated_at = CURRENT_TIMESTAMP`,
			e.ID, e.Solution, e.Statement, e.Journey, "", e.Stage, e.Mode, e.Status); err != nil {
			return err
		}
	}
	for table, kept := range keys {
		if err := prune(ctx, table, kept); err != nil {
			return err
		}
	}
	return projectEvidence(ctx, doc)
}

// projectEvidence rewrites the evidence rows from what the tree's nodes carry:
// an attachment lives on the node that holds it, so a row that is not there
// anymore is not evidence.
func projectEvidence(ctx context.Context, doc tree) error {
	if _, err := db.Exec(ctx, "DELETE FROM strategy_evidence"); err != nil {
		return err
	}
	attach := func(node string, given []any) error {
		for _, raw := range given {
			encoded, err := json.Marshal(raw)
			if err != nil {
				return err
			}
			var entry evidence
			if err := json.Unmarshal(encoded, &entry); err != nil {
				continue
			}
			if strings.TrimSpace(entry.Reference) == "" {
				continue
			}
			if _, err := db.Exec(ctx,
				`INSERT INTO strategy_evidence (node, kind, reference, note, created_at, updated_at)
				 VALUES (?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`,
				node, entry.Kind, entry.Reference, entry.Note); err != nil {
				return err
			}
		}
		return nil
	}
	if err := attach(doc.Goal.ID, doc.Goal.Evidence); err != nil {
		return err
	}
	for _, o := range doc.Opportunities {
		if err := attach(o.ID, o.Evidence); err != nil {
			return err
		}
	}
	for _, s := range doc.Solutions {
		if err := attach(s.ID, s.Evidence); err != nil {
			return err
		}
	}
	for _, e := range doc.Experiments {
		if err := attach(e.ID, e.Evidence); err != nil {
			return err
		}
	}
	return nil
}

func upsert(ctx context.Context, query string, args ...any) error {
	_, err := db.Exec(ctx, query, args...)
	return err
}

// prune deletes the rows of one table whose key the document no longer holds.
func prune(ctx context.Context, table string, kept []string) error {
	type row struct {
		ID  int64  `json:"id"`
		Key string `json:"key"`
	}
	rows, err := db.Select[row](ctx, "SELECT id, key FROM "+table)
	if err != nil {
		return err
	}
	wanted := map[string]bool{}
	for _, key := range kept {
		wanted[key] = true
	}
	var gone []int64
	for _, found := range rows {
		if !wanted[found.Key] {
			gone = append(gone, found.ID)
		}
	}
	sort.Slice(gone, func(i, j int) bool { return gone[i] < gone[j] })
	for _, id := range gone {
		if _, err := db.Exec(ctx, "DELETE FROM "+table+" WHERE id = ?", id); err != nil {
			return err
		}
	}
	return nil
}

// _ keeps the models import honest: the projection's row types live there.
var _ = models.Goal{}
