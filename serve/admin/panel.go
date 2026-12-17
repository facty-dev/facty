// Package admin is the dashboard's admin panel: the OST the intent tree holds,
// as resources a person edits.
//
// A resource binds controls to a model's fields by pointer, so the compiler
// checks the field and the panel resolves it to its column when it registers.
// The rows are a projection of strategy/tree.json; the tree is the record, and
// the tree's operations are what change it.
package admin

import (
	"context"
	"os"

	"go.laravel.com/auth"
	"go.laravel.com/db"
	"halogenhq.dev/halogen"
	"halogenhq.dev/halogen/form"
	"halogenhq.dev/halogen/react"
	"halogenhq.dev/halogen/schema"
	"halogenhq.dev/halogen/table"

	"facty.dev/facty/internal/strategy"
	"facty.dev/facty/serve/models"
	"facty.dev/facty/serve/seeders"
)

// root is the checkout whose tree the panel writes: FACTY_ROOT, or here.
func root() string {
	if value := os.Getenv("FACTY_ROOT"); value != "" {
		return value
	}
	return "."
}

// projected is the sentence every locked form carries: the row is a projection
// and nothing writes one by hand (ADR-0025).
// restate is the edit the panel makes: a node's statement, its status, or
// both, written into the tree through the operation that owns them.
//
// The tree is the record (ADR-0025), so an edit goes there first and a refusal
// halts the save before the row is written. `strategy.SetStatement` and
// `strategy.SetStatus` are the same operations `facty strategy node-update`
// calls, so the panel and the terminal cannot disagree about what an edit
// means.
func restate(node, statement, status string) error {
	tree, err := strategy.Load(root())
	if err != nil {
		return err
	}
	if statement != "" {
		if err := tree.SetStatement(node, statement); err != nil {
			return err
		}
	}
	if status != "" {
		if err := tree.SetStatus(node, status); err != nil {
			return err
		}
	}
	return tree.Save(root())
}

// reproject re-derives the projection after a save, so the row the page shows
// is the tree's row again: the tree is the record, and the projection is
// replaced wholesale (ADR-0025).
func reproject[M any](ctx context.Context, _ *M) error {
	return seeders.ProjectIntentTree(ctx)
}

// lockedEv is the one row an edit cannot change by restating it: evidence is
// attached by an operation, and the tree has none that rewrites an attachment.
func lockedEv(context.Context, *models.Evidence) (string, error) { return projectionReason, nil }

const projectionReason = "this row is a projection of strategy/tree.json: the tree is the record, " +
	"and its operations are what change it. A new node is created here; changes to an existing " +
	"one go through the operation that owns them."

// everyone allows every user whom the panel admits. There is no team tier yet,
// so admission is the whole of the policy and the panel's own access check is
// where a person is decided.
func everyone(context.Context, *models.User) error { return nil }

// ViewPanel is the ability that lets a person open the panel.
func ViewPanel() auth.Ability[models.User] { return everyone }

// Panel is the application's admin panel, at /admin.
func Panel() *halogen.Panel[models.User] {
	return halogen.NewPanel("admin", ViewPanel).
		Renderer(react.New()).
		Resources(Goals(), Opportunities(), Solutions(), Experiments(), Evidence())
}

// Goals is the outcome the tree serves: one per tree.
func Goals() *halogen.Resource[models.Goal, models.User] {
	return halogen.NewResource[models.Goal, models.User]().
		RecordTitleAttribute(func(g *models.Goal) *string { return &g.Key }).
		Form(func(g *models.Goal) *form.Form {
			return form.New(
				form.NewTextInput(&g.Key).Disabled(),
				form.NewTextarea(&g.Statement).Required(),
				form.NewTextarea(&g.Measure).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&g.Horizon).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&g.Status),
			)
		}).
		Table(func(g *models.Goal) *table.Table {
			return table.New(
				table.NewTextColumn(&g.Key).Sortable().Searchable(),
				table.NewTextColumn(&g.Statement).Searchable(),
				table.NewTextColumn(&g.Measure),
				table.NewTextColumn(&g.Horizon),
				table.NewTextColumn(&g.Status),
			)
		}).
		CreateRecordFunc(func(ctx context.Context, record *models.Goal) (*models.Goal, error) {
			tree, err := strategy.Load(root())
			if err != nil {
				return nil, err
			}
			id, err := tree.SetGoal(record.Statement, record.Measure, record.Horizon)
			if err != nil {
				return nil, err
			}
			if err := tree.Save(root()); err != nil {
				return nil, err
			}
			if err := seeders.ProjectIntentTree(ctx); err != nil {
				return nil, err
			}
			row, err := db.SelectOne[models.Goal](ctx, "SELECT * FROM strategy_goals WHERE key = ?", id)
			if err != nil {
				return nil, err
			}
			return &row, nil
		}).
		MutateBeforeSave(func(_ context.Context, data *form.FormData[models.Goal], stored *models.Goal) error {
			// The node is named by the row being edited: the form's key field is
			// disabled on the edit page, so the form carries no key at all.
			next := data.Record()
			return restate(stored.Key, next.Statement, next.Status)
		}).
		AfterSave(reproject[models.Goal]).
		Policy(open[models.Goal]())
}

// Opportunities is the problems in the way of the goal.
func Opportunities() *halogen.Resource[models.Opportunity, models.User] {
	return halogen.NewResource[models.Opportunity, models.User]().
		RecordTitleAttribute(func(o *models.Opportunity) *string { return &o.Key }).
		Form(func(o *models.Opportunity) *form.Form {
			return form.New(
				form.NewTextInput(&o.Key).Disabled(),
				form.NewTextarea(&o.Statement).Required(),
				form.NewTextInput(&o.Status),
			)
		}).
		Table(func(o *models.Opportunity) *table.Table {
			return table.New(
				table.NewTextColumn(&o.Key).Sortable().Searchable(),
				table.NewTextColumn(&o.Statement).Searchable(),
				table.NewTextColumn(&o.Status),
			)
		}).
		CreateRecordFunc(func(ctx context.Context, record *models.Opportunity) (*models.Opportunity, error) {
			tree, err := strategy.Load(root())
			if err != nil {
				return nil, err
			}
			id, err := tree.AddOpportunity(record.Statement, "", record.Status)
			if err != nil {
				return nil, err
			}
			if err := tree.Save(root()); err != nil {
				return nil, err
			}
			if err := seeders.ProjectIntentTree(ctx); err != nil {
				return nil, err
			}
			row, err := db.SelectOne[models.Opportunity](ctx, "SELECT * FROM strategy_opportunities WHERE key = ?", id)
			if err != nil {
				return nil, err
			}
			return &row, nil
		}).
		MutateBeforeSave(func(_ context.Context, data *form.FormData[models.Opportunity], stored *models.Opportunity) error {
			// The node is named by the row being edited: the form's key field is
			// disabled on the edit page, so the form carries no key at all.
			next := data.Record()
			return restate(stored.Key, next.Statement, next.Status)
		}).
		AfterSave(reproject[models.Opportunity]).
		Policy(open[models.Opportunity]())
}

// Solutions is the bets: each answers one opportunity.
func Solutions() *halogen.Resource[models.Solution, models.User] {
	return halogen.NewResource[models.Solution, models.User]().
		RecordTitleAttribute(func(s *models.Solution) *string { return &s.Key }).
		Form(func(s *models.Solution) *form.Form {
			return form.New(
				form.NewTextInput(&s.Key).Disabled(),
				form.NewTextInput(&s.Opportunity).Required().DisabledOn(schema.OperationEdit),
				form.NewTextarea(&s.Statement).Required(),
				form.NewTextarea(&s.Bet).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&s.Status),
			)
		}).
		Table(func(s *models.Solution) *table.Table {
			return table.New(
				table.NewTextColumn(&s.Key).Sortable().Searchable(),
				table.NewTextColumn(&s.Opportunity).Sortable(),
				table.NewTextColumn(&s.Statement).Searchable(),
				table.NewTextColumn(&s.Status),
			)
		}).
		CreateRecordFunc(func(ctx context.Context, record *models.Solution) (*models.Solution, error) {
			tree, err := strategy.Load(root())
			if err != nil {
				return nil, err
			}
			id, err := tree.AddSolution(record.Opportunity, record.Statement, record.Bet)
			if err != nil {
				return nil, err
			}
			if err := tree.Save(root()); err != nil {
				return nil, err
			}
			if err := seeders.ProjectIntentTree(ctx); err != nil {
				return nil, err
			}
			row, err := db.SelectOne[models.Solution](ctx, "SELECT * FROM strategy_solutions WHERE key = ?", id)
			if err != nil {
				return nil, err
			}
			return &row, nil
		}).
		MutateBeforeSave(func(_ context.Context, data *form.FormData[models.Solution], stored *models.Solution) error {
			// The node is named by the row being edited: the form's key field is
			// disabled on the edit page, so the form carries no key at all.
			next := data.Record()
			return restate(stored.Key, next.Statement, next.Status)
		}).
		AfterSave(reproject[models.Solution]).
		Policy(open[models.Solution]())
}

// Experiments is the slices: each is the smallest test of one bet.
func Experiments() *halogen.Resource[models.Experiment, models.User] {
	return halogen.NewResource[models.Experiment, models.User]().
		RecordTitleAttribute(func(e *models.Experiment) *string { return &e.Key }).
		Form(func(e *models.Experiment) *form.Form {
			return form.New(
				form.NewTextInput(&e.Key).Disabled(),
				form.NewTextInput(&e.Solution).Required().DisabledOn(schema.OperationEdit),
				form.NewTextarea(&e.Statement).Required(),
				form.NewTextarea(&e.Journey).DisabledOn(schema.OperationEdit),
				form.NewTextarea(&e.Measure).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&e.Stage).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&e.Mode).DisabledOn(schema.OperationEdit),
				form.NewTextInput(&e.Status),
			)
		}).
		Table(func(e *models.Experiment) *table.Table {
			return table.New(
				table.NewTextColumn(&e.Key).Sortable().Searchable(),
				table.NewTextColumn(&e.Solution).Sortable(),
				table.NewTextColumn(&e.Statement).Searchable(),
				table.NewTextColumn(&e.Stage),
				table.NewTextColumn(&e.Status),
			)
		}).
		CreateRecordFunc(func(ctx context.Context, record *models.Experiment) (*models.Experiment, error) {
			tree, err := strategy.Load(root())
			if err != nil {
				return nil, err
			}
			id, err := tree.AddExperiment(record.Solution, record.Statement, record.Journey, record.Measure, "operator", 0)
			if err != nil {
				return nil, err
			}
			if err := tree.Save(root()); err != nil {
				return nil, err
			}
			if err := seeders.ProjectIntentTree(ctx); err != nil {
				return nil, err
			}
			row, err := db.SelectOne[models.Experiment](ctx, "SELECT * FROM strategy_experiments WHERE key = ?", id)
			if err != nil {
				return nil, err
			}
			return &row, nil
		}).
		MutateBeforeSave(func(_ context.Context, data *form.FormData[models.Experiment], stored *models.Experiment) error {
			// The node is named by the row being edited: the form's key field is
			// disabled on the edit page, so the form carries no key at all.
			next := data.Record()
			return restate(stored.Key, next.Statement, next.Status)
		}).
		AfterSave(reproject[models.Experiment]).
		Policy(open[models.Experiment]())
}

// Evidence is what was attached to a node.
func Evidence() *halogen.Resource[models.Evidence, models.User] {
	return halogen.NewResource[models.Evidence, models.User]().
		RecordTitleAttribute(func(e *models.Evidence) *string { return &e.Reference }).
		Form(func(e *models.Evidence) *form.Form {
			return form.New(
				form.NewTextInput(&e.Node).Required(),
				form.NewTextInput(&e.Kind).Required(),
				form.NewTextInput(&e.Reference).Required(),
				form.NewTextarea(&e.Note),
			)
		}).
		Table(func(e *models.Evidence) *table.Table {
			return table.New(
				table.NewTextColumn(&e.Node).Sortable().Searchable(),
				table.NewTextColumn(&e.Kind),
				table.NewTextColumn(&e.Reference).Searchable(),
			)
		}).
		CreateRecordFunc(func(ctx context.Context, record *models.Evidence) (*models.Evidence, error) {
			tree, err := strategy.Load(root())
			if err != nil {
				return nil, err
			}
			if _, err := tree.AttachEvidence(record.Node, record.Kind, record.Reference, record.Note); err != nil {
				return nil, err
			}
			if err := tree.Save(root()); err != nil {
				return nil, err
			}
			if err := seeders.ProjectIntentTree(ctx); err != nil {
				return nil, err
			}
			row, err := db.SelectOne[models.Evidence](ctx, "SELECT * FROM strategy_evidence WHERE reference = ? LIMIT 1", record.Reference)
			if err != nil {
				return nil, err
			}
			return &row, nil
		}).
		FormLockedFunc(lockedEv).
		Policy(open[models.Evidence]())
}

// open is the policy every resource shares while admission is the whole of it.
func open[M any]() halogen.Policy[M, models.User] {
	return halogen.Policy[M, models.User]{
		ViewAny: ViewPanel,
		Create:  ViewPanel,
		Update:  func(*M) auth.Ability[models.User] { return everyone },
		Delete:  func(*M) auth.Ability[models.User] { return everyone },
	}
}
