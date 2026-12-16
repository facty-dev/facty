package serve

import (
	"bytes"
	"context"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	laravel "go.laravel.com"
	"go.laravel.com/console"
	"go.laravel.com/db"

	"facty.dev/facty/serve/models"
)

type column struct {
	Name string `json:"name"`
}

// The projection's models and the schema are held together here: every field a
// model reads must have a column, flattened, because a field with no column is
// a page that cannot show it and a drift nobody notices.
func TestEveryModelFieldHasAColumn(t *testing.T) {
	dir := t.TempDir()
	t.Setenv("DATABASE_URL", "sqlite://"+filepath.Join(dir, "drift.sqlite"))
	t.Setenv("APP_ENV", "local")

	app, err := laravel.New(Options(root()))
	if err != nil {
		t.Fatalf("build: %v", err)
	}
	defer func() { _ = app.Close() }()

	ctx := app.Context(context.Background())
	var out, errs bytes.Buffer
	if err := app.Call(ctx, console.New(nil, &out, &errs), "migrate"); err != nil {
		t.Fatalf("migrate: %v\n%s%s", err, out.String(), errs.String())
	}

	for _, model := range []any{
		models.Goal{}, models.Opportunity{}, models.Solution{}, models.Experiment{}, models.Evidence{},
	} {
		table := tableOf(model)
		rows, err := db.Select[column](ctx, "select name from pragma_table_info(?)", table)
		if err != nil {
			t.Fatalf("%s: %v", table, err)
		}
		have := map[string]bool{}
		for _, row := range rows {
			have[row.Name] = true
		}
		kind := reflect.TypeOf(model)
		for i := 0; i < kind.NumField(); i++ {
			field := kind.Field(i)
			if !field.IsExported() {
				continue
			}
			column := db.ColumnName(field.Name)
			if !have[column] {
				t.Errorf("%s: field %s has no column %q: the model and the schema have drifted", table, field.Name, column)
			}
		}
		if len(have) == 0 {
			t.Errorf("%s has no columns at all", table)
		}
	}
}

// tableOf is the table a model names for itself.
func tableOf(model any) string {
	if namer, ok := model.(interface{ TableName() string }); ok {
		return namer.TableName()
	}
	return ""
}

// The tables the panel reads are the strategy projection, spelled as the models
// spell them: a rename in one place is a rename everywhere.
func TestTheProjectionTablesAreNamed(t *testing.T) {
	want := map[string]string{
		"Goal":        "strategy_goals",
		"Opportunity": "strategy_opportunities",
		"Solution":    "strategy_solutions",
		"Experiment":  "strategy_experiments",
		"Evidence":    "strategy_evidence",
	}
	got := map[string]string{
		"Goal":        tableOf(models.Goal{}),
		"Opportunity": tableOf(models.Opportunity{}),
		"Solution":    tableOf(models.Solution{}),
		"Experiment":  tableOf(models.Experiment{}),
		"Evidence":    tableOf(models.Evidence{}),
	}
	for name, table := range want {
		if got[name] != table {
			t.Errorf("%s names %q, want %q", name, got[name], table)
		}
		if !strings.HasPrefix(table, "strategy_") {
			t.Errorf("%s is not in the strategy projection", table)
		}
	}
}
