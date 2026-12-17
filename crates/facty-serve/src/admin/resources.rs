//! The intent tree as resources: what the panel lists, and the one edit it makes.
//!
//! Every resource here reads a table that is a projection of
//! `strategy/tree.json`, and each says in its own form which fields open. Three
//! of them — problems, solutions and slices — carry a sentence the tree lets an
//! existing node change, so their save is `crate::admin::writes::restate`. The
//! outcome and evidence do not: the tree refuses to reword the outcome, and it
//! has no operation that rewrites an attachment, so their forms are locked with
//! the reason a person reads. Nothing here creates or deletes a node, because a
//! new node needs an id and a parent that only the tree can assign, so those are
//! the Strategy page's forms.
//!
//! The words are the tree's, not the schema's: the table is `strategy_opportunities`
//! and the screen says "problem", which is what the CLI, the interview and the
//! README call it.

use halogen::Icon;
use halogen::form::{Form, FormData, Operation, TextInput, Textarea};
use halogen::table::{Table, TextColumn};
use laravel::auth::{Access, policy};

use crate::admin::writes;
use crate::models::{StrategyEvidence, StrategyGoal, StrategyOpportunity, StrategySlice, StrategySolution, User};

/// The sentence a locked form carries, pointing at the page that owns the edit.
const ON_THE_STRATEGY_PAGE: &str = "the Strategy page holds the forms that change the tree";

// Why every field the tree assigns says `required_on(Create).disabled_on(Edit)`:
// a resource's boot refuses to start when a create page could not fill a column
// the model requires, and this panel offers no create page — an id and a parent
// are the tree's to assign. So the fields carry the shape a create page would
// need, and the edit page is where they show: read-only, because the save
// belongs to the tree operation beside them. Halogen 0.3.0 has no
// `without_create_page` on a model resource; the Go edition gets the same shape
// from `Required().DisabledOn(OperationEdit)`.

/// The outcomes the work serves.
///
/// The list is plural because that is how a company talks about them — an
/// organisation runs several at once. This tree holds one: `OstTree` has a single
/// `goal`, and `set_goal` refuses a different one, which is also why the form is
/// read-only. Several in one tree is a change to the artifact, not to this label.
///
/// Read-only, and not because a policy says so: `set_goal` refuses a different
/// outcome, so the tree itself is the lock and this form repeats its sentence
/// rather than inventing one.
#[halogen::resource(
    model = StrategyGoal,
    policy = OutcomePolicy,
    slug = "outcomes",
    model_label = "outcome",
    plural_model_label = "outcomes",
    navigation_label = "Outcomes",
    navigation_icon = Icon::Target,
    record_title_attribute = StrategyGoal::statement,
    view = true,
    without_version_check,
)]
impl OutcomeResource {
    fn form(form: Form<StrategyGoal>) -> Form<StrategyGoal> {
        form.components((
            Textarea::new(StrategyGoal::statement)
                .label("What the work serves")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategyGoal::measure)
                .label("How it is measured")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategyGoal::horizon)
                .label("By when")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategyGoal::status)
                .label("Status")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
        ))
    }

    fn table(table: Table<StrategyGoal>) -> Table<StrategyGoal> {
        table.columns((
            TextColumn::new(StrategyGoal::statement)
                .label("What the work serves")
                .searchable(),
            TextColumn::new(StrategyGoal::measure).label("How it is measured"),
            TextColumn::new(StrategyGoal::horizon).label("By when"),
            TextColumn::new(StrategyGoal::status).label("Status"),
        ))
    }

    fn form_locked(_record: &StrategyGoal, _user: &User) -> Option<String> {
        Some(
            "the outcome is said once, so rewording it is an edit to the tree itself; \
             changes to a problem, a solution or a slice are the forms here"
                .to_string(),
        )
    }
}

/// What is in the way of the outcome.
#[halogen::resource(
    model = StrategyOpportunity,
    policy = ProblemPolicy,
    slug = "problems",
    model_label = "problem",
    plural_model_label = "problems",
    navigation_label = "Problems",
    navigation_icon = Icon::Flag,
    record_title_attribute = StrategyOpportunity::statement,
    view = true,
    without_version_check,
)]
impl ProblemResource {
    fn form(form: Form<StrategyOpportunity>) -> Form<StrategyOpportunity> {
        form.components((
            TextInput::new(StrategyOpportunity::id)
                .label("Node")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            Textarea::new(StrategyOpportunity::statement)
                .label("What is in the way")
                .required(),
            TextInput::new(StrategyOpportunity::status)
                .label("Status")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
        ))
    }

    fn table(table: Table<StrategyOpportunity>) -> Table<StrategyOpportunity> {
        table.columns((
            TextColumn::new(StrategyOpportunity::id)
                .label("Node")
                .sortable()
                .searchable(),
            TextColumn::new(StrategyOpportunity::statement)
                .label("What is in the way")
                .searchable(),
            TextColumn::new(StrategyOpportunity::status).label("Status"),
        ))
    }

    fn mutate_before_save(
        data: &mut FormData<StrategyOpportunity>,
        stored: &StrategyOpportunity,
        _user: &User,
    ) -> laravel::Result<()> {
        let statement = data.get(StrategyOpportunity::statement).unwrap_or_default();
        writes::restate(&stored.id, &statement)
    }
}

/// A solution: what would answer one problem.
#[halogen::resource(
    model = StrategySolution,
    policy = SolutionPolicy,
    slug = "solutions",
    model_label = "solution",
    plural_model_label = "solutions",
    navigation_label = "Solutions",
    navigation_icon = Icon::Compass,
    record_title_attribute = StrategySolution::statement,
    view = true,
    without_version_check,
)]
impl SolutionResource {
    fn form(form: Form<StrategySolution>) -> Form<StrategySolution> {
        form.components((
            TextInput::new(StrategySolution::id)
                .label("Node")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategySolution::opportunity_id)
                .label("Answers")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            Textarea::new(StrategySolution::statement)
                .label("What we would do")
                .required(),
            Textarea::new(StrategySolution::bet)
                .label("Why it would work")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategySolution::status)
                .label("Status")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
        ))
    }

    fn table(table: Table<StrategySolution>) -> Table<StrategySolution> {
        table.columns((
            TextColumn::new(StrategySolution::id)
                .label("Node")
                .sortable()
                .searchable(),
            TextColumn::new(StrategySolution::opportunity_id)
                .label("Answers")
                .sortable(),
            TextColumn::new(StrategySolution::statement)
                .label("What we would do")
                .searchable(),
            TextColumn::new(StrategySolution::status).label("Status"),
        ))
    }

    fn mutate_before_save(
        data: &mut FormData<StrategySolution>,
        stored: &StrategySolution,
        _user: &User,
    ) -> laravel::Result<()> {
        let statement = data.get(StrategySolution::statement).unwrap_or_default();
        writes::restate(&stored.id, &statement)
    }
}

/// A slice: the smallest test of one solution, and its readable signal.
#[halogen::resource(
    model = StrategySlice,
    policy = SlicePolicy,
    slug = "slices",
    model_label = "slice",
    plural_model_label = "slices",
    navigation_label = "Slices",
    navigation_icon = Icon::Route,
    record_title_attribute = StrategySlice::statement,
    view = true,
    without_version_check,
)]
impl SliceResource {
    fn form(form: Form<StrategySlice>) -> Form<StrategySlice> {
        form.components((
            TextInput::new(StrategySlice::id)
                .label("Node")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategySlice::solution_id)
                .label("Tests the solution")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            Textarea::new(StrategySlice::statement)
                .label("What it tests")
                .required(),
            TextInput::new(StrategySlice::stage)
                .label("Rung")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategySlice::measure)
                .label("Its signal")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategySlice::status)
                .label("Status")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
        ))
    }

    fn table(table: Table<StrategySlice>) -> Table<StrategySlice> {
        table.columns((
            TextColumn::new(StrategySlice::id).label("Node").sortable().searchable(),
            TextColumn::new(StrategySlice::solution_id)
                .label("Tests the solution")
                .sortable(),
            TextColumn::new(StrategySlice::statement)
                .label("What it tests")
                .searchable(),
            TextColumn::new(StrategySlice::stage).label("Rung"),
            TextColumn::new(StrategySlice::status).label("Status"),
        ))
    }

    fn mutate_before_save(
        data: &mut FormData<StrategySlice>,
        stored: &StrategySlice,
        _user: &User,
    ) -> laravel::Result<()> {
        let statement = data.get(StrategySlice::statement).unwrap_or_default();
        writes::restate(&stored.id, &statement)
    }
}

/// What was attached to a node.
#[halogen::resource(
    model = StrategyEvidence,
    policy = EvidencePolicy,
    slug = "evidence",
    model_label = "piece of evidence",
    plural_model_label = "evidence",
    navigation_label = "Evidence",
    navigation_icon = Icon::Paperclip,
    record_title_attribute = StrategyEvidence::reference,
    view = true,
    without_version_check,
)]
impl EvidenceResource {
    fn form(form: Form<StrategyEvidence>) -> Form<StrategyEvidence> {
        form.components((
            TextInput::new(StrategyEvidence::owner_id)
                .label("Attached to")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategyEvidence::kind)
                .label("Kind")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            TextInput::new(StrategyEvidence::reference)
                .label("Reference")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
            Textarea::new(StrategyEvidence::note)
                .label("Why it is evidence")
                .required_on(Operation::Create)
                .disabled_on(Operation::Edit),
        ))
    }

    fn table(table: Table<StrategyEvidence>) -> Table<StrategyEvidence> {
        table.columns((
            TextColumn::new(StrategyEvidence::owner_id)
                .label("Attached to")
                .sortable(),
            TextColumn::new(StrategyEvidence::owner_type).label("Node type"),
            TextColumn::new(StrategyEvidence::kind).label("Kind"),
            TextColumn::new(StrategyEvidence::reference)
                .label("Reference")
                .searchable(),
            TextColumn::new(StrategyEvidence::note).label("Why it is evidence"),
        ))
    }

    fn form_locked(_record: &StrategyEvidence, _user: &User) -> Option<String> {
        Some(format!(
            "evidence is attached by an operation, and the tree has none that rewrites an \
             attachment: {ON_THE_STRATEGY_PAGE}"
        ))
    }
}

/// The panel's front door admits a person to read every resource, and the tree
/// decides what a save means. Each policy below says where an edit lives rather
/// than hiding the page that would show it.
/// Read for every admitted user; the lock is the tree's, not this policy's.
pub struct OutcomePolicy;

#[policy]
impl OutcomePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _record: &StrategyGoal) -> bool {
        true
    }

    pub fn create(_user: &User) -> Access {
        Access::deny("the outcome is stated once, by the interview or the Strategy page")
    }

    pub fn update(_user: &User, _record: &StrategyGoal) -> bool {
        true
    }

    pub fn delete(_user: &User, _record: &StrategyGoal) -> Access {
        Access::deny("an outcome is retired by changing its status in the tree, not by deleting it")
    }
}

/// Read for every admitted user; a save is a restatement of the problem.
pub struct ProblemPolicy;

#[policy]
impl ProblemPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _record: &StrategyOpportunity) -> bool {
        true
    }

    pub fn create(_user: &User) -> Access {
        Access::deny(format!(
            "a new problem takes an id and a parent that only the tree assigns: {ON_THE_STRATEGY_PAGE}"
        ))
    }

    pub fn update(_user: &User, _record: &StrategyOpportunity) -> bool {
        true
    }

    pub fn delete(_user: &User, _record: &StrategyOpportunity) -> Access {
        Access::deny(format!(
            "a problem leaves the tree by an edit to it, and no operation here deletes a node: \
             {ON_THE_STRATEGY_PAGE}"
        ))
    }
}

/// Read for every admitted user; a save is a restatement of the solution.
pub struct SolutionPolicy;

#[policy]
impl SolutionPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _record: &StrategySolution) -> bool {
        true
    }

    pub fn create(_user: &User) -> Access {
        Access::deny(format!(
            "a new solution names the problem it answers, which a row cannot say: {ON_THE_STRATEGY_PAGE}"
        ))
    }

    pub fn update(_user: &User, _record: &StrategySolution) -> bool {
        true
    }

    pub fn delete(_user: &User, _record: &StrategySolution) -> Access {
        Access::deny(format!(
            "a solution leaves the tree by an edit to it, and no operation here deletes a node: \
             {ON_THE_STRATEGY_PAGE}"
        ))
    }
}

/// Read for every admitted user; a save is a restatement of the slice.
pub struct SlicePolicy;

#[policy]
impl SlicePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _record: &StrategySlice) -> bool {
        true
    }

    pub fn create(_user: &User) -> Access {
        Access::deny(format!(
            "a new slice needs a pass signal and the solution it tests: {ON_THE_STRATEGY_PAGE}"
        ))
    }

    pub fn update(_user: &User, _record: &StrategySlice) -> bool {
        true
    }

    pub fn delete(_user: &User, _record: &StrategySlice) -> Access {
        Access::deny(format!(
            "a slice leaves the tree by an edit to it, and no operation here deletes a node: \
             {ON_THE_STRATEGY_PAGE}"
        ))
    }
}

/// Read for every admitted user; an attachment is written by an operation.
pub struct EvidencePolicy;

#[policy]
impl EvidencePolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }

    pub fn view(_user: &User, _record: &StrategyEvidence) -> bool {
        true
    }

    pub fn create(_user: &User) -> Access {
        Access::deny(format!(
            "evidence is attached to a node by an operation: {ON_THE_STRATEGY_PAGE}"
        ))
    }

    pub fn update(_user: &User, _record: &StrategyEvidence) -> bool {
        true
    }

    pub fn delete(_user: &User, _record: &StrategyEvidence) -> Access {
        Access::deny(format!(
            "an attachment is not deleted: the tree records what was attached: {ON_THE_STRATEGY_PAGE}"
        ))
    }
}
