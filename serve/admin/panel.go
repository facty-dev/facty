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

	"go.laravel.com/auth"
	"halogenhq.dev/halogen"
	"halogenhq.dev/halogen/form"
	"halogenhq.dev/halogen/react"
	"halogenhq.dev/halogen/table"

	"facty.dev/facty/serve/models"
)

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
				form.NewTextInput(&g.Key).Required(),
				form.NewTextarea(&g.Statement).Required(),
				form.NewTextarea(&g.Measure),
				form.NewTextInput(&g.Horizon),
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
		Policy(open[models.Goal]())
}

// Opportunities is the problems in the way of the goal.
func Opportunities() *halogen.Resource[models.Opportunity, models.User] {
	return halogen.NewResource[models.Opportunity, models.User]().
		RecordTitleAttribute(func(o *models.Opportunity) *string { return &o.Key }).
		Form(func(o *models.Opportunity) *form.Form {
			return form.New(
				form.NewTextInput(&o.Key).Required(),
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
		Policy(open[models.Opportunity]())
}

// Solutions is the bets: each answers one opportunity.
func Solutions() *halogen.Resource[models.Solution, models.User] {
	return halogen.NewResource[models.Solution, models.User]().
		RecordTitleAttribute(func(s *models.Solution) *string { return &s.Key }).
		Form(func(s *models.Solution) *form.Form {
			return form.New(
				form.NewTextInput(&s.Key).Required(),
				form.NewTextInput(&s.Opportunity).Required(),
				form.NewTextarea(&s.Statement).Required(),
				form.NewTextarea(&s.Bet),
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
		Policy(open[models.Solution]())
}

// Experiments is the slices: each is the smallest test of one bet.
func Experiments() *halogen.Resource[models.Experiment, models.User] {
	return halogen.NewResource[models.Experiment, models.User]().
		RecordTitleAttribute(func(e *models.Experiment) *string { return &e.Key }).
		Form(func(e *models.Experiment) *form.Form {
			return form.New(
				form.NewTextInput(&e.Key).Required(),
				form.NewTextInput(&e.Solution).Required(),
				form.NewTextarea(&e.Statement).Required(),
				form.NewTextarea(&e.Journey),
				form.NewTextarea(&e.Measure),
				form.NewTextInput(&e.Stage),
				form.NewTextInput(&e.Mode),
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
