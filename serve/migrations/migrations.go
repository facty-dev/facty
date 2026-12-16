// Package migrations is the projection's schema: one table per node type,
// flattened, because the dashboard owns the schema its pages read.
package migrations

import (
	"context"

	"go.laravel.com/db"
	"go.laravel.com/schema"
)

// All is every migration the application runs.
var All = []db.Migration{
	{Name: "2026_12_16_000001_create_users_table", Run: createUsers},
	{Name: "2026_12_16_000002_create_strategy_tables", Run: createStrategy},
}

func createUsers(ctx context.Context) error {
	return schema.Create(ctx, "users", func(t *schema.Blueprint) {
		t.ID()
		t.String("name")
		t.String("email").Unique()
		t.String("password")
		t.String("remember_token").Nullable()
		t.Timestamps()
	})
}

func createStrategy(ctx context.Context) error {
	tables := []struct {
		name  string
		build func(*schema.Blueprint)
	}{
		{"strategy_goals", func(t *schema.Blueprint) {
			t.ID()
			t.String("key").Unique().Default("")
			t.Text("statement")
			t.Text("measure").Default("")
			t.String("horizon").Default("")
			t.String("status").Default("")
			t.Timestamps()
		}},
		{"strategy_opportunities", func(t *schema.Blueprint) {
			t.ID()
			t.String("key").Unique().Default("")
			t.Text("statement")
			t.String("status").Default("")
			t.Timestamps()
		}},
		{"strategy_solutions", func(t *schema.Blueprint) {
			t.ID()
			t.String("key").Unique().Default("")
			t.String("opportunity").Index()
			t.Text("statement")
			t.Text("bet").Default("")
			t.String("status").Default("")
			t.Timestamps()
		}},
		{"strategy_experiments", func(t *schema.Blueprint) {
			t.ID()
			t.String("key").Unique().Default("")
			t.String("solution").Index()
			t.Text("statement")
			t.Text("journey").Default("")
			t.Text("measure").Default("")
			t.String("stage").Default("")
			t.String("mode").Default("")
			t.String("status").Default("")
			t.Timestamps()
		}},
		{"strategy_evidence", func(t *schema.Blueprint) {
			t.ID()
			t.String("node").Index()
			t.String("kind")
			t.String("reference")
			t.Text("note").Default("")
			t.Timestamps()
		}},
	}
	for _, table := range tables {
		if err := schema.Create(ctx, table.name, table.build); err != nil {
			return err
		}
	}
	return nil
}
