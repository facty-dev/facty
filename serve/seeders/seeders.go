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

	laravel "go.laravel.com"
	"go.laravel.com/db"

	"facty.dev/facty/serve/models"
)

// All is every seeder the application registers.
var All = []laravel.Seeder{{Name: "ProjectIntentTree", Run: ProjectIntentTree}}

type tree struct {
	Goal struct {
		ID        string `json:"id"`
		Statement string `json:"statement"`
		Measure   string `json:"measure"`
		Horizon   string `json:"horizon"`
		Status    string `json:"status"`
	} `json:"goal"`
	Opportunities []struct {
		ID        string `json:"id"`
		Statement string `json:"statement"`
		Status    string `json:"status"`
	} `json:"opportunities"`
	Solutions []struct {
		ID          string `json:"id"`
		Opportunity string `json:"opportunity"`
		Statement   string `json:"statement"`
		Bet         string `json:"bet"`
		Status      string `json:"status"`
	} `json:"solutions"`
	Experiments []struct {
		ID        string `json:"id"`
		Solution  string `json:"solution"`
		Statement string `json:"statement"`
		Journey   string `json:"journey"`
		Stage     string `json:"stage"`
		Mode      string `json:"mode"`
		Status    string `json:"status"`
	} `json:"experiments"`
}

// ProjectIntentTree rewrites the projection from the tree.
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

	// Replaced wholesale: the rows are a projection and nothing writes one by hand.
	for _, table := range []string{
		"strategy_goals", "strategy_opportunities", "strategy_solutions",
		"strategy_experiments", "strategy_evidence",
	} {
		if _, err := db.Exec(ctx, "DELETE FROM "+table); err != nil {
			return err
		}
	}

	insert := func(query string, args ...any) error {
		_, err := db.Exec(ctx, query, args...)
		return err
	}

	err = insert(`INSERT INTO strategy_goals (key, statement, measure, horizon, status, created_at, updated_at)
		VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`,
		doc.Goal.ID, doc.Goal.Statement, doc.Goal.Measure, doc.Goal.Horizon, doc.Goal.Status)
	if err != nil {
		return err
	}
	for _, o := range doc.Opportunities {
		err := insert(`INSERT INTO strategy_opportunities (key, statement, status, created_at, updated_at)
			VALUES (?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`, o.ID, o.Statement, o.Status)
		if err != nil {
			return err
		}
	}
	for _, s := range doc.Solutions {
		err := insert(`INSERT INTO strategy_solutions (key, opportunity, statement, bet, status, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`,
			s.ID, s.Opportunity, s.Statement, s.Bet, s.Status)
		if err != nil {
			return err
		}
	}
	for _, e := range doc.Experiments {
		err := insert(`INSERT INTO strategy_experiments (key, solution, statement, journey, measure, stage, mode, status, created_at, updated_at)
			VALUES (?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)`,
			e.ID, e.Solution, e.Statement, e.Journey, "", e.Stage, e.Mode, e.Status)
		if err != nil {
			return err
		}
	}
	return nil
}

// _ keeps the models import honest: the projection's row types live there.
var _ = models.Goal{}
