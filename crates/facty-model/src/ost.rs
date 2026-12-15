//! The intent layer: goal, opportunity, solution, experiment.
//!
//! PRD-008 asks for one thing from the tree that a planning tool cannot give:
//! a checkable link from a change to the outcome it was meant to move. So the
//! model here is built around what can be *falsified* rather than what has
//! been promised.
//!
//! Two rules carry most of the weight.
//!
//! **Evidence before assertion.** Every node carries `evidence`, and a node
//! whose list is empty renders as `unproven` — the same word, and the same
//! treatment, the gate gives a pull request it could not sense. That is why
//! [`Opportunity::effective_status`] exists and [`Opportunity::status`] is only
//! what somebody claimed: a status that could be set without evidence would be
//! a status nobody has to earn.
//!
//! **A signal must be readable.** An experiment states a `pass_signal` naming a
//! measure, a threshold and the committed artifact that carries the value. The
//! evaluation is mechanical, so `met` and `missed` are properties of the
//! artifacts rather than of the person reporting them.
//!
//! A missed experiment is an outcome, not a failure. `missed` closes the
//! experiment and keeps it on the tree: the record of what did not move the
//! measure is the part worth having.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the tree is committed, relative to the repository it belongs to.
/// Named here so the store and the message a failed edit prints agree.
pub const TREE_PATH: &str = "strategy/tree.json";

/// Where a claim about the work came from.
///
/// `reference` is the address of the artifact in its own vocabulary, not a
/// path this module invents: a fact id, `owner/repo#42`, a decision document,
/// an incident ticket, a repository-relative document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    pub kind: EvidenceKind,
    pub reference: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// How much weight this piece of evidence carries. Sensed evidence is
    /// below 1.0 because a model read it; a committed artifact is 1.0.
    #[serde(default = "certain", skip_serializing_if = "is_certain")]
    pub confidence: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum EvidenceKind {
    /// A fact the sensing half extracted.
    Fact,
    /// A pull request, addressed `owner/repo#number`.
    PullRequest,
    /// A decision document the gate wrote.
    Decision,
    /// A post-incident note or ticket.
    Incident,
    /// A document in the repository.
    Document,
}

impl EvidenceKind {
    /// Parse the word a person or a model writes. The error names the whole
    /// vocabulary, because a caller that guessed wrong needs the list.
    pub fn parse(kind: &str) -> Result<EvidenceKind, String> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "fact" => Ok(EvidenceKind::Fact),
            "pull-request" | "pull_request" | "pr" => Ok(EvidenceKind::PullRequest),
            "decision" => Ok(EvidenceKind::Decision),
            "incident" => Ok(EvidenceKind::Incident),
            "document" | "doc" => Ok(EvidenceKind::Document),
            other => Err(format!(
                "{other:?} is not an evidence kind; use fact, pull-request, decision, incident or document"
            )),
        }
    }
}

impl Evidence {
    /// The pull request this evidence names, when it names one. The dashboard
    /// turns that into a link to the review card, which is what makes the
    /// evidence clickable rather than decorative.
    pub fn pull_request(&self) -> Option<(String, u64)> {
        if self.kind != EvidenceKind::PullRequest {
            return None;
        }
        let (repo, number) = self.reference.split_once('#')?;
        Some((repo.to_string(), number.parse().ok()?))
    }
}

fn certain() -> f64 {
    1.0
}

fn is_certain(value: &f64) -> bool {
    *value == 1.0
}

/// What an experiment measures, and what counts as passing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PassSignal {
    /// The measure, in words: "false rejections on merged pull requests".
    pub measure: String,
    pub threshold: Threshold,
    /// The committed artifact that carries the current value.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Threshold {
    /// At least this value passes.
    AtLeast(f64),
    /// At most this value passes.
    AtMost(f64),
    /// The value must equal this, for a signal that is a state rather than a
    /// number.
    Exactly(String),
}

impl Threshold {
    /// Does `measured` pass? A string comparison is exact, a numeric one is
    /// inclusive, and a value that will not parse does not pass — an
    /// unreadable signal is not a satisfied one.
    pub fn passes(&self, measured: &str) -> bool {
        match self {
            Threshold::Exactly(want) => measured.trim() == want,
            Threshold::AtLeast(want) => value(measured).is_some_and(|got| got >= *want),
            Threshold::AtMost(want) => value(measured).is_some_and(|got| got <= *want),
        }
    }

    /// The threshold in the words a person reads.
    pub fn wording(&self) -> String {
        match self {
            Threshold::AtLeast(want) => format!("at least {want}"),
            Threshold::AtMost(want) => format!("at most {want}"),
            Threshold::Exactly(want) => format!("exactly {want}"),
        }
    }
}

fn value(text: &str) -> Option<f64> {
    let cleaned = text.trim().trim_end_matches('%');
    let number: f64 = cleaned.parse().ok()?;
    match text.trim().ends_with('%') {
        true => Some(number / 100.0),
        false => Some(number),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// When the measurement was taken.
    pub at: String,
    /// What the signal read, verbatim, so the status can be rechecked.
    pub measured: String,
    pub status: ExperimentStatus,
    /// Where the measurement is recorded.
    pub artifact: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum GoalStatus {
    Active,
    Met,
    Paused,
    Dropped,
}

impl GoalStatus {
    /// The word the JSON carries and the screen shows. Kept here so a surface
    /// cannot spell a status differently from the artifact.
    pub fn as_str(&self) -> &'static str {
        match self {
            GoalStatus::Active => "active",
            GoalStatus::Met => "met",
            GoalStatus::Paused => "paused",
            GoalStatus::Dropped => "dropped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum OpportunityStatus {
    /// Nobody has evidence for it yet. Never stored: derived.
    Unproven,
    Supported,
    Validated,
    Retired,
}

impl OpportunityStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            OpportunityStatus::Unproven => "unproven",
            OpportunityStatus::Supported => "supported",
            OpportunityStatus::Validated => "validated",
            OpportunityStatus::Retired => "retired",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SolutionStatus {
    Proposed,
    Testing,
    Adopted,
    Abandoned,
}

impl SolutionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            SolutionStatus::Proposed => "proposed",
            SolutionStatus::Testing => "testing",
            SolutionStatus::Adopted => "adopted",
            SolutionStatus::Abandoned => "abandoned",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ExperimentStatus {
    Planned,
    Running,
    Met,
    /// The signal was read and it did not pass. Not a failure of the work: an
    /// answer about the bet, which is the reason to have made it.
    Missed,
    /// The signal could not be read. Distinct from `missed` on purpose.
    Inconclusive,
}

impl ExperimentStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            ExperimentStatus::Planned => "planned",
            ExperimentStatus::Running => "running",
            ExperimentStatus::Met => "met",
            ExperimentStatus::Missed => "missed",
            ExperimentStatus::Inconclusive => "inconclusive",
        }
    }
}

/// The outcome the work serves. One per tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    /// The outcome, in one sentence.
    pub statement: String,
    /// How the outcome would be recognised.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measure: Option<String>,
    /// When it should be true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub horizon: Option<String>,
    pub status: GoalStatus,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

/// A problem, as the person who has it would describe it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Opportunity {
    pub id: String,
    /// Sub-opportunities nest. The root opportunity is the one without a
    /// parent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub statement: String,
    /// What somebody claimed. What the screen shows is
    /// [`Self::effective_status`], which cannot be claimed past an empty
    /// evidence list.
    pub status: OpportunityStatus,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

impl Opportunity {
    /// The status a screen shows: `unproven` whenever nobody has attached
    /// evidence, whatever was claimed.
    pub fn effective_status(&self) -> OpportunityStatus {
        match self.evidence.is_empty() {
            true => OpportunityStatus::Unproven,
            false => self.status,
        }
    }

    pub fn unproven(&self) -> bool {
        self.evidence.is_empty()
    }
}

/// A bet about how to address an opportunity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Solution {
    pub id: String,
    pub opportunity: String,
    pub statement: String,
    /// What we are betting this changes. Absent is visible as a problem rather
    /// than silently treated as obvious.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bet: Option<String>,
    pub status: SolutionStatus,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

/// How far a slice has gone, from de-risking to production.
///
/// The rungs are the vocabulary product development already uses, in order. A
/// **spike** retires an unknown — a vendor, a dependency, a feasibility question
/// — with code meant to be thrown away. A **proof of principle** shows the
/// feasibility in a thin demonstration, without the user-facing tests. A
/// **proof of concept** adds the integration, deployability and testability a
/// user could exercise. A **minimum viable product** is the first version tested
/// in a production setting.
///
/// A rung is a claim about how far the work has gone, so it is set by a person
/// and justified by the slice's evidence. [`OstTree::stage`] reads the aggregate:
/// the product has reached the rung its least advanced slice has reached, because
/// a production claim with a spike still open is not one.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    /// An unknown being retired. Code here is allowed to be thrown away.
    #[default]
    Spike,
    /// Feasibility shown thinly, with no user-facing test yet.
    ProofOfPrinciple,
    /// Integrated enough to deploy, and testable by a user.
    ProofOfConcept,
    /// The first version in a production setting.
    Mvp,
}

impl Stage {
    /// The word the JSON carries. One spelling, so a file and a screen agree.
    pub fn as_str(&self) -> &'static str {
        match self {
            Stage::Spike => "spike",
            Stage::ProofOfPrinciple => "proof-of-principle",
            Stage::ProofOfConcept => "proof-of-concept",
            Stage::Mvp => "mvp",
        }
    }

    /// The rung in the words a person reads.
    pub fn wording(&self) -> &'static str {
        match self {
            Stage::Spike => "Spike",
            Stage::ProofOfPrinciple => "Proof of principle",
            Stage::ProofOfConcept => "Proof of concept",
            Stage::Mvp => "Minimum viable product",
        }
    }

    /// The rung above this one, or this one at the top. Climbing stops at the
    /// last rung instead of inventing a next one.
    pub fn next(&self) -> Stage {
        match self {
            Stage::Spike => Stage::ProofOfPrinciple,
            Stage::ProofOfPrinciple => Stage::ProofOfConcept,
            Stage::ProofOfConcept | Stage::Mvp => Stage::Mvp,
        }
    }

    /// Parse the word a person or a script writes. The error lists the
    /// vocabulary, because a caller that guessed needs the options.
    pub fn parse(text: &str) -> Result<Stage, String> {
        match text.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "spike" => Ok(Stage::Spike),
            "proof-of-principle" | "pop" | "principle" => Ok(Stage::ProofOfPrinciple),
            "proof-of-concept" | "poc" | "concept" => Ok(Stage::ProofOfConcept),
            "mvp" | "minimum-viable-product" => Ok(Stage::Mvp),
            other => Err(format!(
                "{other:?} is not a stage; use spike, proof-of-principle, proof-of-concept or mvp"
            )),
        }
    }
}

/// Which half of the loop a slice is in.
///
/// Every rung on the ladder is a diamond, not a step: the work first opens out
/// (options, vendors, approaches, unknowns) and then closes down (this one, on
/// this evidence). A slice that reports a stage without reporting which half it
/// is in hides the half where the cost is — an open spike and a converging spike
/// are different conversations.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Opening out: options, alternatives, unknowns worth retiring.
    #[default]
    Diverge,
    /// Closing down: the one that survives the evidence.
    Converge,
}

impl Mode {
    /// The word the JSON carries.
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Diverge => "diverge",
            Mode::Converge => "converge",
        }
    }

    /// The half in the words a person reads.
    pub fn wording(&self) -> &'static str {
        match self {
            Mode::Diverge => "Diverging",
            Mode::Converge => "Converging",
        }
    }

    /// The other half. A loop that cannot turn is a queue.
    pub fn other(&self) -> Mode {
        match self {
            Mode::Diverge => Mode::Converge,
            Mode::Converge => Mode::Diverge,
        }
    }

    /// Parse the word a person or a script writes.
    pub fn parse(text: &str) -> Result<Mode, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "diverge" | "diverging" | "explore" | "exploring" => Ok(Mode::Diverge),
            "converge" | "converging" | "exploit" | "exploiting" => Ok(Mode::Converge),
            other => Err(format!(
                "{other:?} is not a half of the loop; use diverge or converge"
            )),
        }
    }
}

/// One vertical slice, stated so that it can fail.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    pub id: String,
    pub solution: String,
    /// The hypothesis. A sentence that could be shown false by a test.
    pub statement: String,
    /// The happy path a person walks, in their words. This is the slice the
    /// contract test asserts, and the reason a spec can be derived from here
    /// rather than from a ticket.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journey: Option<String>,
    pub pass_signal: PassSignal,
    /// How far this slice has gone on the ladder from spike to production. A
    /// slice is born a spike: the first thing a slice does is retire an unknown.
    #[serde(default)]
    pub stage: Stage,
    /// Which half of the loop the slice is in, at that rung.
    #[serde(default)]
    pub mode: Mode,
    /// The derived code spec, once one exists. Absent means nobody has turned
    /// this experiment into work yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<String>,
    pub status: ExperimentStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Outcome>,
    /// When the work reached the trunk. A merge is an event the tree records, because
    /// it is the one lifecycle state no other artifact implies: a passing review says a
    /// decision, not that somebody merged it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed_at: Option<String>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

/// The tree: one outcome, the problems under it, the bets, the slices.
///
/// Held in one document rather than one file per node because the invariants
/// that matter are between nodes — a solution points at an opportunity that
/// has to exist, ids have to be unique — and those can only be checked against
/// the whole tree at once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OstTree {
    pub goal: Goal,
    #[serde(default)]
    pub opportunities: Vec<Opportunity>,
    #[serde(default)]
    pub solutions: Vec<Solution>,
    #[serde(default)]
    pub experiments: Vec<Experiment>,
}

/// A broken reference or a node that cannot answer for itself. Reported by
/// node so the screen can point at the line that needs attention.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub node: String,
    pub detail: String,
}

impl OstTree {
    /// Every opportunity, parents before children, in the order the document
    /// lists them. A cycle would recurse forever, so the walk carries the ids
    /// it has already emitted and stops at a repeat.
    pub fn ordered(&self) -> Vec<(&Opportunity, usize)> {
        fn walk<'a>(
            tree: &'a OstTree,
            parent: Option<&str>,
            depth: usize,
            out: &mut Vec<(&'a Opportunity, usize)>,
            emitted: &mut Vec<&'a str>,
        ) {
            for opportunity in tree
                .opportunities
                .iter()
                .filter(|o| o.parent.as_deref() == parent)
            {
                if emitted.contains(&opportunity.id.as_str()) {
                    continue;
                }
                emitted.push(&opportunity.id);
                out.push((opportunity, depth));
                walk(tree, Some(&opportunity.id), depth + 1, out, emitted);
            }
        }

        let mut out = Vec::new();
        let mut emitted = Vec::new();
        walk(self, None, 0, &mut out, &mut emitted);

        // An opportunity whose parent does not exist is never reached from a
        // root. Show it at the top rather than hiding it: `problems` says the
        // parent is missing, and a hidden node is a node nobody fixes.
        for opportunity in &self.opportunities {
            if !emitted.contains(&opportunity.id.as_str()) {
                emitted.push(&opportunity.id);
                out.push((opportunity, 0));
                walk(self, Some(&opportunity.id), 1, &mut out, &mut emitted);
            }
        }
        out
    }

    /// The experiments under one solution.
    pub fn experiments_for(&self, solution: &str) -> impl Iterator<Item = &Experiment> {
        self.experiments
            .iter()
            .filter(move |e| e.solution == solution)
    }

    /// The solutions addressing one opportunity.
    pub fn solutions_for(&self, opportunity: &str) -> impl Iterator<Item = &Solution> {
        self.solutions
            .iter()
            .filter(move |s| s.opportunity == opportunity)
    }

    /// Everything wrong with the tree, in the order a person would read it.
    ///
    /// These are the checks that make the tree an artifact rather than prose:
    /// unique ids, references that resolve, a bet that was named, a signal
    /// that can be read. An opportunity with no evidence is *not* listed —
    /// that is the `unproven` state, which is honest, not broken.
    pub fn problems(&self) -> Vec<Problem> {
        let mut problems = Vec::new();
        let mut seen: Vec<&str> = Vec::new();

        for (node, id) in [("goal", self.goal.id.as_str())]
            .into_iter()
            .chain(
                self.opportunities
                    .iter()
                    .map(|o| ("opportunity", o.id.as_str())),
            )
            .chain(self.solutions.iter().map(|s| ("solution", s.id.as_str())))
            .chain(
                self.experiments
                    .iter()
                    .map(|e| ("experiment", e.id.as_str())),
            )
        {
            if seen.contains(&id) {
                problems.push(Problem {
                    node: id.to_string(),
                    detail: format!("that id is used twice ({node})"),
                });
            }
            seen.push(id);
        }

        if self.goal.statement.trim().is_empty() {
            problems.push(Problem {
                node: self.goal.id.clone(),
                detail: "the goal states no outcome".into(),
            });
        }

        let opportunity_ids: Vec<&str> = self.opportunities.iter().map(|o| o.id.as_str()).collect();
        for opportunity in &self.opportunities {
            if let Some(parent) = &opportunity.parent
                && !opportunity_ids.contains(&parent.as_str())
            {
                problems.push(Problem {
                    node: opportunity.id.clone(),
                    detail: format!("it sits under {parent}, which does not exist"),
                });
            }
        }

        let solution_ids: Vec<&str> = self.solutions.iter().map(|s| s.id.as_str()).collect();
        for solution in &self.solutions {
            if !opportunity_ids.contains(&solution.opportunity.as_str()) {
                problems.push(Problem {
                    node: solution.id.clone(),
                    detail: format!(
                        "it answers opportunity {}, which does not exist",
                        solution.opportunity
                    ),
                });
            }
            if solution.bet.as_deref().unwrap_or("").trim().is_empty() {
                problems.push(Problem {
                    node: solution.id.clone(),
                    detail: "it does not say what it is betting will change".into(),
                });
            }
        }

        for experiment in &self.experiments {
            if !solution_ids.contains(&experiment.solution.as_str()) {
                problems.push(Problem {
                    node: experiment.id.clone(),
                    detail: format!(
                        "it tests solution {}, which does not exist",
                        experiment.solution
                    ),
                });
            }
            if experiment.pass_signal.measure.trim().is_empty() {
                problems.push(Problem {
                    node: experiment.id.clone(),
                    detail: "its pass signal names no measure".into(),
                });
            }
            if experiment.pass_signal.source.trim().is_empty() {
                problems.push(Problem {
                    node: experiment.id.clone(),
                    detail: "its pass signal names no artifact to read".into(),
                });
            }
            if experiment.statement.trim().is_empty() {
                problems.push(Problem {
                    node: experiment.id.clone(),
                    detail: "it states no hypothesis".into(),
                });
            }
        }

        problems
    }

    /// The next free id for a prefix, so a caller does not invent one.
    ///
    /// Ids are trace keys, not labels (rule 10): they exist to be referred to,
    /// which is why they are never renumbered and never reused.
    pub fn next_id(&self, prefix: &str) -> String {
        let taken: Vec<u64> = [self.goal.id.as_str()]
            .into_iter()
            .chain(self.opportunities.iter().map(|o| o.id.as_str()))
            .chain(self.solutions.iter().map(|s| s.id.as_str()))
            .chain(self.experiments.iter().map(|e| e.id.as_str()))
            .filter_map(|id| id.strip_prefix(prefix)?.strip_prefix('-')?.parse().ok())
            .collect();
        format!("{prefix}-{}", taken.iter().max().copied().unwrap_or(0) + 1)
    }

    /// State the outcome. One goal per tree, so this fails when one is already
    /// stated rather than quietly replacing the outcome the work serves.
    pub fn set_goal(
        &mut self,
        statement: &str,
        measure: Option<String>,
        horizon: Option<String>,
    ) -> Result<String, String> {
        // Stating a different outcome is refused: an outcome is not a comment,
        // and rewriting it silently would move every problem's ground. Filling
        // in what the same outcome left blank is not a rewrite — the interview
        // asks for a measure as its own question, and without this the question
        // could be asked and never answered.
        if !self.goal.statement.trim().is_empty() {
            let same = self.goal.statement.trim() == statement.trim();
            if !same {
                return Err(format!(
                    "the tree already states an outcome ({}); edit {} to change it",
                    self.goal.id,
                    crate::ost::TREE_PATH
                ));
            }
            if measure.is_some() {
                self.goal.measure = measure;
            }
            if horizon.is_some() {
                self.goal.horizon = horizon;
            }
            return Ok(self.goal.id.clone());
        }
        if statement.trim().is_empty() {
            return Err("an outcome needs a statement".into());
        }
        self.goal.statement = statement.trim().to_string();
        self.goal.measure = measure;
        self.goal.horizon = horizon;
        Ok(self.goal.id.clone())
    }

    pub fn add_opportunity(
        &mut self,
        statement: &str,
        parent: Option<&str>,
        status: OpportunityStatus,
    ) -> Result<String, String> {
        if statement.trim().is_empty() {
            return Err("a problem needs a statement, in the words of whoever has it".into());
        }
        if let Some(parent) = parent
            && !self.opportunities.iter().any(|o| o.id == parent)
        {
            return Err(format!("{parent} is not a problem in this tree"));
        }
        let id = self.next_id("OPP");
        self.opportunities.push(Opportunity {
            id: id.clone(),
            parent: parent.map(str::to_string),
            statement: statement.trim().to_string(),
            status,
            evidence: Vec::new(),
        });
        Ok(id)
    }

    pub fn add_solution(
        &mut self,
        opportunity: &str,
        statement: &str,
        bet: Option<String>,
    ) -> Result<String, String> {
        if !self.opportunities.iter().any(|o| o.id == opportunity) {
            return Err(format!("{opportunity} is not a problem in this tree"));
        }
        if statement.trim().is_empty() {
            return Err("a solution needs a statement".into());
        }
        let id = self.next_id("SOL");
        self.solutions.push(Solution {
            id: id.clone(),
            opportunity: opportunity.to_string(),
            statement: statement.trim().to_string(),
            bet,
            status: SolutionStatus::Proposed,
            evidence: Vec::new(),
        });
        Ok(id)
    }

    pub fn add_experiment(
        &mut self,
        solution: &str,
        statement: &str,
        journey: Option<String>,
        pass_signal: PassSignal,
    ) -> Result<String, String> {
        if !self.solutions.iter().any(|s| s.id == solution) {
            return Err(format!("{solution} is not a solution in this tree"));
        }
        if statement.trim().is_empty() {
            return Err("an experiment needs a hypothesis, stated so it can fail".into());
        }
        if pass_signal.measure.trim().is_empty() {
            return Err("an experiment needs a measure".into());
        }
        if pass_signal.source.trim().is_empty() {
            return Err("a measure needs an artifact to read the value from".into());
        }
        let id = self.next_id("EXP");
        self.experiments.push(Experiment {
            id: id.clone(),
            solution: solution.to_string(),
            statement: statement.trim().to_string(),
            journey,
            pass_signal,
            stage: Stage::Spike,
            mode: Mode::Diverge,
            spec: None,
            status: ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        });
        Ok(id)
    }

    /// Attach evidence to any node by id. The node has to exist: evidence that
    /// lands nowhere would leave the tree claiming support it does not have.
    pub fn attach_evidence(&mut self, node: &str, evidence: Evidence) -> Result<(), String> {
        if evidence.reference.trim().is_empty() {
            return Err("evidence needs a reference to point at".into());
        }
        if self.goal.id == node {
            self.goal.evidence.push(evidence);
            return Ok(());
        }
        if let Some(opportunity) = self.opportunities.iter_mut().find(|o| o.id == node) {
            opportunity.evidence.push(evidence);
            return Ok(());
        }
        if let Some(solution) = self.solutions.iter_mut().find(|s| s.id == node) {
            solution.evidence.push(evidence);
            return Ok(());
        }
        if let Some(experiment) = self.experiments.iter_mut().find(|e| e.id == node) {
            experiment.evidence.push(evidence);
            return Ok(());
        }
        Err(format!("{node} is not a node in this tree"))
    }

    /// Correct the wording of a node the tree already holds.
    ///
    /// The sentence changes and nothing else. The id stays, because ids are what
    /// every other node, every review record and every run record refer to; the
    /// evidence stays, because it is evidence about the thing, not about the
    /// sentence that describes it; and the node keeps its place in the tree.
    ///
    /// The outcome is not restated here. It is stated once ([`OstTree::set_goal`]),
    /// and a screen that could reword the ground under every problem would let
    /// the work drift from its goal without a commit saying so.
    pub fn restate(&mut self, node: &str, statement: &str) -> Result<(), String> {
        let statement = statement.trim();
        if statement.is_empty() {
            return Err("a statement needs words; an empty one says nothing".into());
        }
        if node == self.goal.id {
            return Err(format!(
                "{node} states the outcome, which is said once: rewording it is an edit to the tree itself"
            ));
        }
        let target = if let Some(opportunity) = self.opportunities.iter_mut().find(|o| o.id == node)
        {
            &mut opportunity.statement
        } else if let Some(solution) = self.solutions.iter_mut().find(|s| s.id == node) {
            &mut solution.statement
        } else if let Some(experiment) = self.experiments.iter_mut().find(|e| e.id == node) {
            &mut experiment.statement
        } else {
            return Err(format!("{node} is not a node in this tree"));
        };
        *target = statement.to_string();
        Ok(())
    }

    /// Parse a threshold the way a person or a model would write it:
    /// `at most 0`, `at least 80%`, `exactly clean`. The form is stated in
    /// every help text that takes one.
    pub fn parse_threshold(text: &str) -> Result<Threshold, String> {
        let text = text.trim();
        let lower = text.to_ascii_lowercase();
        let rest = |at: usize| text[at..].trim();
        let number = |value: &str| -> Result<f64, String> {
            let percent = value.ends_with('%');
            let cleaned = value.trim_end_matches('%');
            let parsed: f64 = cleaned
                .parse()
                .map_err(|_| format!("{value:?} is not a number"))?;
            Ok(match percent {
                true => parsed / 100.0,
                false => parsed,
            })
        };

        // Two words before one: `at most` is one comparison, not a comparison
        // called `at`.
        for (prefix, kind) in [
            ("at most ", "most"),
            ("atmost ", "most"),
            ("at least ", "least"),
            ("atleast ", "least"),
            ("exactly ", "exact"),
            ("is ", "exact"),
        ] {
            if lower.starts_with(prefix) {
                let value = rest(prefix.len());
                return match kind {
                    "most" => Ok(Threshold::AtMost(number(value)?)),
                    "least" => Ok(Threshold::AtLeast(number(value)?)),
                    _ => Ok(Threshold::Exactly(value.to_string())),
                };
            }
        }
        Err(format!(
            "{text:?} is not a comparison; use `at most 0`, `at least 0.8` or `exactly clean`"
        ))
    }

    /// Read the signal and move the experiment to what the reading says.
    ///
    /// Three outcomes, not two: a value that passes is `met`, a value that does
    /// not is `missed`, and a signal nobody could read is `inconclusive`.
    /// Reporting an unreadable signal as missed would blame the work for a
    /// missing file.
    pub fn evaluate(
        &mut self,
        experiment: &str,
        measured: Option<&str>,
        at: &str,
        artifact: &str,
    ) -> Result<ExperimentStatus, String> {
        let target = self
            .experiments
            .iter_mut()
            .find(|e| e.id == experiment)
            .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;

        let (status, value) = match measured {
            Some(value) if target.pass_signal.threshold.passes(value) => {
                (ExperimentStatus::Met, value.to_string())
            }
            Some(value) => (ExperimentStatus::Missed, value.to_string()),
            None => (ExperimentStatus::Inconclusive, String::new()),
        };

        target.status = status;
        target.outcome = Some(Outcome {
            at: at.to_string(),
            measured: value,
            status,
            artifact: artifact.to_string(),
        });
        Ok(status)
    }

    /// Move a slice to a rung of the ladder.
    ///
    /// The edit is a person's, not a rule's: a stage is a claim about how far the
    /// work has gone, and moving it is worth a commit. Moving down is allowed
    /// and recorded, because a proof of concept that fails integration is back
    /// at a proof of principle, and a tree that could not say so would lie.
    pub fn set_stage(&mut self, experiment: &str, stage: Stage) -> Result<Stage, String> {
        let target = self
            .experiments
            .iter_mut()
            .find(|e| e.id == experiment)
            .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;
        target.stage = stage;
        Ok(stage)
    }

    /// Turn the loop at the slice's current rung: diverging becomes converging
    /// and back. This is what "each rung has two halves" means in the artifact.
    pub fn turn_mode(&mut self, experiment: &str) -> Result<Mode, String> {
        let target = self
            .experiments
            .iter_mut()
            .find(|e| e.id == experiment)
            .ok_or_else(|| format!("{experiment} is not an experiment in this tree"))?;
        target.mode = target.mode.other();
        Ok(target.mode)
    }

    /// How many slices are opening out and how many are closing down.
    pub fn modes(&self) -> (usize, usize) {
        let diverging = self
            .experiments
            .iter()
            .filter(|e| e.mode == Mode::Diverge)
            .count();
        (diverging, self.experiments.len() - diverging)
    }

    /// The rung the product has reached: the lowest one any slice has reached.
    ///
    /// This is deliberately the floor rather than the average or the best slice:
    /// a production claim with a spike still open is a claim nobody can defend.
    /// `None` when the tree states no slices at all, which is not the same as a
    /// tree whose slices are all spikes.
    pub fn stage(&self) -> Option<Stage> {
        self.experiments.iter().map(|e| e.stage).min()
    }

    /// How many slices sit on each rung, spike first, with the empty rungs left
    /// out so a screen shows what exists rather than a row of zeroes.
    pub fn stages(&self) -> Vec<(Stage, usize)> {
        let rungs = [
            Stage::Spike,
            Stage::ProofOfPrinciple,
            Stage::ProofOfConcept,
            Stage::Mvp,
        ];
        rungs
            .into_iter()
            .map(|rung| {
                (
                    rung,
                    self.experiments.iter().filter(|e| e.stage == rung).count(),
                )
            })
            .filter(|(_, count)| *count > 0)
            .collect()
    }

    /// The committed artifact shape: `@type` on the tree and on every node,
    /// matching the rest of the artifact model. Attached at the boundary, so
    /// the structs carry content and the discriminator is written once, here.
    pub fn to_doc(&self) -> Value {
        let mut doc = serde_json::to_value(self).expect("tree serializes");
        tag(&mut doc, "OpportunitySolutionTree");
        for (field, node_type) in [
            ("opportunities", "Opportunity"),
            ("solutions", "Solution"),
            ("experiments", "Experiment"),
        ] {
            if let Some(nodes) = doc.get_mut(field).and_then(Value::as_array_mut) {
                for node in nodes {
                    tag(node, node_type);
                }
            }
        }
        if let Some(goal) = doc.get_mut("goal") {
            tag(goal, "Goal");
        }
        doc
    }
}

fn tag(value: &mut Value, node_type: &str) {
    if let Some(object) = value.as_object_mut() {
        object.insert("@type".into(), Value::String(node_type.into()));
    }
}

/// An empty tree for a repository that has not stated a goal yet. Not a valid
/// tree — `problems()` will say the goal states no outcome — but a document a
/// person can be shown and a first edit can be made against.
impl Default for OstTree {
    fn default() -> Self {
        OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: String::new(),
                measure: None,
                horizon: None,
                status: GoalStatus::Active,
                evidence: Vec::new(),
            },
            opportunities: Vec::new(),
            solutions: Vec::new(),
            experiments: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn evidence(kind: EvidenceKind, reference: &str) -> Evidence {
        Evidence {
            kind,
            reference: reference.into(),
            note: None,
            confidence: 1.0,
        }
    }

    fn opportunity(id: &str, parent: Option<&str>, evidence: Vec<Evidence>) -> Opportunity {
        Opportunity {
            id: id.into(),
            parent: parent.map(str::to_string),
            statement: format!("the problem {id} describes"),
            status: OpportunityStatus::Validated,
            evidence,
        }
    }

    fn signal() -> PassSignal {
        PassSignal {
            measure: "false rejections on merged pull requests".into(),
            threshold: Threshold::AtMost(0.0),
            source: "calibration report".into(),
        }
    }

    fn experiment(id: &str, solution: &str) -> Experiment {
        Experiment {
            id: id.into(),
            solution: solution.into(),
            statement: "a change that adds a test is judged cleanly".into(),
            journey: Some("open a pull request, see a verdict".into()),
            pass_signal: signal(),
            stage: Stage::Spike,
            mode: Mode::Diverge,
            spec: None,
            status: ExperimentStatus::Planned,
            outcome: None,
            landed_at: None,
            evidence: Vec::new(),
        }
    }

    /// A slice is born a spike: the first thing it does is retire an unknown, so
    /// a new one cannot claim more than that.
    #[test]
    fn a_new_slice_is_a_spike() {
        let mut tree = tree();
        let id = tree
            .add_experiment("SOL-1", "a slice can be stated", None, signal())
            .expect("a slice");
        let experiment = tree
            .experiments
            .iter()
            .find(|e| e.id == id)
            .expect("it exists");
        assert_eq!(experiment.stage, Stage::Spike);
    }

    /// The aggregate is the floor, not the best slice: a production claim with a
    /// spike still open is one nobody can defend.
    #[test]
    fn the_product_reaches_only_as_far_as_its_least_advanced_slice() {
        let mut tree = tree();
        let added = tree
            .add_experiment("SOL-1", "the second slice", None, signal())
            .expect("a slice");

        // The fixture's own slice climbs, and the new one does not.
        tree.set_stage("EXP-1", Stage::ProofOfConcept).expect("set");
        tree.set_stage(&added, Stage::ProofOfPrinciple)
            .expect("set");

        assert_eq!(tree.stage(), Some(Stage::ProofOfPrinciple));
        assert_eq!(
            tree.stages(),
            vec![(Stage::ProofOfPrinciple, 1), (Stage::ProofOfConcept, 1)],
            "the rungs with slices, in order"
        );
    }

    /// A tree with no slices states no stage. That is not the same answer as a
    /// tree whose slices are all spikes.
    #[test]
    fn a_tree_with_no_slices_has_no_stage() {
        let tree = OstTree::default();
        assert_eq!(tree.stage(), None);
        assert_eq!(tree.stages(), Vec::new());
    }

    /// Old trees predate the ladder, and a missing stage reads as the rung
    /// everything starts on rather than as a parse failure.
    #[test]
    fn a_tree_without_a_stage_reads_as_a_spike() {
        let json = r#"{"id":"EXP-1","solution":"SOL-1","statement":"s","passSignal":{"measure":"m","threshold":{"atLeast":1.0},"source":"a"},"status":"planned"}"#;
        let experiment: Experiment = serde_json::from_str(json).expect("it parses");
        assert_eq!(experiment.stage, Stage::Spike);
    }

    /// A missed rung is recorded, not silently undone: moving a slice down the
    /// ladder is an edit, and the tree keeps it.
    #[test]
    fn a_slice_can_come_back_down_the_ladder() {
        let mut tree = tree();
        tree.set_stage("EXP-1", Stage::Mvp).expect("up");
        assert_eq!(tree.stage(), Some(Stage::Mvp));
        tree.set_stage("EXP-1", Stage::ProofOfPrinciple)
            .expect("down");
        assert_eq!(tree.stage(), Some(Stage::ProofOfPrinciple));
    }

    /// Every rung is a diamond: the loop turns at the rung, and turning twice
    /// comes back rather than getting stuck.
    #[test]
    fn a_rung_has_two_halves_and_they_turn() {
        let mut tree = tree();
        assert_eq!(tree.modes(), (1, 0), "a new slice is opening out");
        assert_eq!(tree.turn_mode("EXP-1"), Ok(Mode::Converge));
        assert_eq!(tree.modes(), (0, 1));
        assert_eq!(tree.turn_mode("EXP-1"), Ok(Mode::Diverge));
    }

    /// A tree written before the halves existed reads as diverging, which is the
    /// half every slice starts in.
    #[test]
    fn a_tree_without_a_mode_reads_as_diverging() {
        let json = r#"{"id":"EXP-1","solution":"SOL-1","statement":"s","passSignal":{"measure":"m","threshold":{"atLeast":1.0},"source":"a"},"status":"planned"}"#;
        let experiment: Experiment = serde_json::from_str(json).expect("it parses");
        assert_eq!(experiment.mode, Mode::Diverge);
    }

    /// The words a screen reads and the word the JSON carries are one source.
    #[test]
    fn every_stage_parses_from_its_own_word() {
        for stage in [
            Stage::Spike,
            Stage::ProofOfPrinciple,
            Stage::ProofOfConcept,
            Stage::Mvp,
        ] {
            assert_eq!(Stage::parse(stage.as_str()).as_ref(), Ok(&stage));
            assert!(!stage.wording().is_empty());
        }
        assert!(Stage::parse("production").is_err());
    }

    fn tree() -> OstTree {
        OstTree {
            goal: Goal {
                id: "GOAL-1".into(),
                statement: "every merge names the experiment it serves".into(),
                measure: Some("share of merges with an experiment".into()),
                horizon: Some("2027-Q1".into()),
                status: GoalStatus::Active,
                evidence: vec![evidence(EvidenceKind::Document, "docs/discovery/ost.md")],
            },
            opportunities: vec![
                opportunity(
                    "OPP-1",
                    None,
                    vec![evidence(EvidenceKind::Document, "a.md")],
                ),
                opportunity("OPP-2", Some("OPP-1"), Vec::new()),
            ],
            solutions: vec![Solution {
                id: "SOL-1".into(),
                opportunity: "OPP-1".into(),
                statement: "carry the experiment on the turn".into(),
                bet: Some("a merge that names its experiment is reviewable later".into()),
                status: SolutionStatus::Testing,
                evidence: vec![],
            }],
            experiments: vec![experiment("EXP-1", "SOL-1")],
        }
    }

    #[test]
    fn an_opportunity_without_evidence_is_unproven_however_it_was_claimed() {
        let claimed = opportunity("OPP-9", None, Vec::new());
        assert_eq!(claimed.status, OpportunityStatus::Validated);
        assert_eq!(claimed.effective_status(), OpportunityStatus::Unproven);
        assert!(claimed.unproven());

        let supported = opportunity("OPP-8", None, vec![evidence(EvidenceKind::Fact, "f01")]);
        assert_eq!(supported.effective_status(), OpportunityStatus::Validated);
    }

    #[test]
    fn a_clean_tree_has_nothing_to_report() {
        assert_eq!(tree().problems(), Vec::new());
    }

    #[test]
    fn a_reference_that_does_not_resolve_is_reported_against_its_node() {
        let mut broken = tree();
        broken.solutions[0].opportunity = "OPP-404".into();
        broken.experiments[0].solution = "SOL-404".into();

        let problems = broken.problems();
        assert!(
            problems
                .iter()
                .any(|p| p.node == "SOL-1" && p.detail.contains("OPP-404")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|p| p.node == "EXP-1" && p.detail.contains("SOL-404")),
            "{problems:?}"
        );
    }

    #[test]
    fn an_unsignalled_experiment_is_reported_but_an_unproven_opportunity_is_not() {
        let mut tree = tree();
        tree.experiments[0].pass_signal.source = "  ".into();

        let problems = tree.problems();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0].node, "EXP-1");
        assert!(
            !problems.iter().any(|p| p.node == "OPP-2"),
            "an unproven opportunity is a state, not a defect"
        );
    }

    #[test]
    fn a_repeated_id_is_reported_once() {
        let mut tree = tree();
        tree.opportunities[1].id = "OPP-1".into();

        let problems = tree.problems();
        assert!(
            problems.iter().any(|p| p.detail.contains("twice")),
            "{problems:?}"
        );
    }

    #[test]
    fn the_tree_walks_parents_before_children() {
        let tree = tree();
        let order: Vec<(&str, usize)> = tree
            .ordered()
            .into_iter()
            .map(|(o, depth)| (o.id.as_str(), depth))
            .collect();
        assert_eq!(order, vec![("OPP-1", 0), ("OPP-2", 1)]);
    }

    #[test]
    fn the_walk_follows_the_document_rather_than_a_stack() {
        let mut tree = tree();
        tree.opportunities = vec![
            opportunity("OPP-A", None, Vec::new()),
            opportunity("OPP-B", None, Vec::new()),
            opportunity("OPP-C", Some("OPP-A"), Vec::new()),
        ];

        let ids: Vec<&str> = tree
            .ordered()
            .iter()
            .map(|(opportunity, _)| opportunity.id.as_str())
            .collect();
        // Roots in the order the file lists them, and a child directly after
        // its parent. A stack would answer B, A, C.
        assert_eq!(ids, vec!["OPP-A", "OPP-C", "OPP-B"]);
    }

    #[test]
    fn an_orphan_is_shown_at_the_top_rather_than_hidden() {
        let mut tree = tree();
        tree.opportunities[1].parent = Some("OPP-404".into());

        let shown: Vec<&str> = tree
            .ordered()
            .into_iter()
            .map(|(o, _)| o.id.as_str())
            .collect();
        assert!(shown.contains(&"OPP-2"), "{shown:?}");
    }

    #[test]
    fn a_cycle_terminates() {
        let mut tree = tree();
        tree.opportunities[0].parent = Some("OPP-2".into());

        let shown = tree.ordered();
        assert!(
            shown.len() <= tree.opportunities.len(),
            "the walk must not loop"
        );
    }

    #[test]
    fn a_threshold_reads_the_value_it_is_given() {
        assert!(Threshold::AtMost(0.0).passes("0"));
        assert!(!Threshold::AtMost(0.0).passes("1"));
        assert!(Threshold::AtLeast(0.8).passes("0.81"));
        assert!(Threshold::AtLeast(0.8).passes("85%"));
        assert!(!Threshold::AtLeast(0.8).passes("not measured"));
        assert!(Threshold::Exactly("clean".into()).passes(" clean "));
    }

    #[test]
    fn a_pull_request_reference_parses_into_its_parts() {
        let evidence = evidence(EvidenceKind::PullRequest, "facty-dev/facty#42");
        assert_eq!(
            evidence.pull_request(),
            Some(("facty-dev/facty".to_string(), 42))
        );

        let wrong_kind = evidence_of(EvidenceKind::Document, "facty-dev/facty#42");
        assert_eq!(wrong_kind.pull_request(), None);
        let no_number = evidence_of(EvidenceKind::PullRequest, "facty-dev/facty#");
        assert_eq!(no_number.pull_request(), None);
    }

    fn evidence_of(kind: EvidenceKind, reference: &str) -> Evidence {
        evidence(kind, reference)
    }

    #[test]
    fn a_new_node_gets_the_next_free_id() {
        let mut tree = tree();
        assert_eq!(tree.next_id("OPP"), "OPP-3");
        assert_eq!(tree.next_id("SOL"), "SOL-2");
        assert_eq!(tree.next_id("EXP"), "EXP-2");
        assert_eq!(tree.next_id("GOAL"), "GOAL-2");

        let id = tree
            .add_opportunity("the queue is invisible", None, OpportunityStatus::Supported)
            .unwrap();
        assert_eq!(id, "OPP-3");
        assert_eq!(tree.next_id("OPP"), "OPP-4");
    }

    #[test]
    fn an_edit_that_would_leave_a_dangling_reference_is_refused() {
        let mut tree = tree();

        let no_parent =
            tree.add_opportunity("orphan", Some("OPP-404"), OpportunityStatus::Supported);
        assert!(no_parent.is_err(), "{no_parent:?}");

        let no_opportunity = tree.add_solution("OPP-404", "a bet", None);
        assert!(no_opportunity.is_err(), "{no_opportunity:?}");

        let no_solution = tree.add_experiment("SOL-404", "a claim", None, signal());
        assert!(no_solution.is_err(), "{no_solution:?}");

        // Nothing was half-added.
        assert_eq!(tree, self::tree());
    }

    #[test]
    fn an_experiment_without_a_readable_signal_is_refused() {
        let mut tree = tree();
        let mut sourceless = signal();
        sourceless.source = "  ".into();

        let refused = tree.add_experiment("SOL-1", "a claim", None, sourceless);
        assert!(refused.is_err(), "{refused:?}");
        assert_eq!(tree.experiments.len(), 1);
    }

    #[test]
    fn evidence_lands_on_the_node_it_names_and_nowhere_else() {
        let mut tree = tree();
        tree.attach_evidence("OPP-2", evidence(EvidenceKind::Fact, "f01"))
            .unwrap();
        tree.attach_evidence("SOL-1", evidence(EvidenceKind::PullRequest, "o/r#4"))
            .unwrap();

        assert_eq!(tree.opportunities[1].evidence.len(), 1);
        assert_eq!(tree.solutions[0].evidence.len(), 1);
        assert!(
            tree.opportunities[0].evidence.len() == 1,
            "others untouched"
        );

        let nowhere = tree.attach_evidence("OPP-404", evidence(EvidenceKind::Fact, "f02"));
        assert!(nowhere.is_err());
    }

    #[test]
    fn an_opportunity_stops_being_unproven_once_evidence_lands_on_it() {
        let mut tree = tree();
        assert!(tree.opportunities[1].unproven());

        tree.attach_evidence("OPP-2", evidence(EvidenceKind::Incident, "INC-7"))
            .unwrap();

        assert!(!tree.opportunities[1].unproven());
        assert_eq!(
            tree.opportunities[1].effective_status(),
            OpportunityStatus::Validated
        );
    }

    #[test]
    fn the_outcome_is_stated_once_and_then_it_is_the_projects_to_change() {
        let mut fresh = OstTree::default();
        let id = fresh
            .set_goal("the maintainer trusts the merge", Some("m".into()), None)
            .expect("the first statement is accepted");
        assert_eq!(id, "GOAL-1");
        assert_eq!(fresh.goal.measure.as_deref(), Some("m"));

        let again = fresh.set_goal("something else", None, None);
        assert!(
            again.is_err(),
            "replacing the outcome silently would let the work drift from its goal"
        );
        assert_eq!(fresh.goal.statement, "the maintainer trusts the merge");
    }

    /// A correction changes the sentence, not the node: the id is what the rest
    /// of the tree and the review records refer to, and the evidence is about
    /// the problem rather than about the words it was first written in.
    #[test]
    fn a_statement_typed_wrong_is_corrected_without_moving_the_node() {
        let mut tree = tree();

        tree.restate("OPP-1", "  the verdict cannot be found afterwards  ")
            .expect("a correction is accepted");
        tree.restate("SOL-1", "carry the experiment on the review")
            .expect("a bet can be reworded too");
        tree.restate("EXP-1", "a merge names the slice it serves")
            .expect("a slice can be reworded too");

        assert_eq!(tree.opportunities[0].id, "OPP-1");
        assert_eq!(
            tree.opportunities[0].statement, "the verdict cannot be found afterwards",
            "the wording is trimmed and replaced"
        );
        assert_eq!(
            tree.opportunities[0].evidence.len(),
            1,
            "the evidence stays on the node it was attached to"
        );
        assert_eq!(
            tree.solutions[0].statement,
            "carry the experiment on the review"
        );
        assert_eq!(
            tree.experiments[0].statement,
            "a merge names the slice it serves"
        );
        assert_eq!(
            tree.problems(),
            Vec::new(),
            "a correction leaves a valid tree valid"
        );
    }

    /// Three refusals, and none of them writes anything: an empty sentence, a
    /// node that is not in the tree, and the outcome — which is stated once.
    #[test]
    fn a_correction_that_cannot_land_leaves_the_tree_alone() {
        let mut tree = tree();
        let before = tree.clone();

        assert!(
            tree.restate("OPP-1", "   ").is_err(),
            "an empty statement says nothing"
        );
        assert!(
            tree.restate("OPP-404", "anything").is_err(),
            "a typo is not a node"
        );
        assert!(
            tree.restate("GOAL-1", "a different outcome").is_err(),
            "the outcome is not reworded from a node's edit"
        );

        assert_eq!(tree, before);
    }

    #[test]
    fn a_threshold_parses_from_the_way_it_is_written() {
        assert_eq!(
            OstTree::parse_threshold("at most 0").unwrap(),
            Threshold::AtMost(0.0)
        );
        assert_eq!(
            OstTree::parse_threshold("at least 80%").unwrap(),
            Threshold::AtLeast(0.8)
        );
        assert_eq!(
            OstTree::parse_threshold("exactly clean").unwrap(),
            Threshold::Exactly("clean".into())
        );
        assert_eq!(
            OstTree::parse_threshold("AT MOST 3").unwrap(),
            Threshold::AtMost(3.0)
        );
        assert!(OstTree::parse_threshold("most 3").is_err());
        assert!(OstTree::parse_threshold("at most").is_err());
        assert!(OstTree::parse_threshold("at most lots").is_err());
    }

    #[test]
    fn a_reading_moves_the_experiment_and_is_recorded_with_what_it_read() {
        let mut tree = tree();
        tree.experiments[0].pass_signal.threshold = Threshold::AtMost(0.0);

        let met = tree
            .evaluate(
                "EXP-1",
                Some("0"),
                "2026-12-11T10:00:00Z",
                "json:report.json#/misses",
            )
            .unwrap();
        assert_eq!(met, ExperimentStatus::Met);
        let outcome = tree.experiments[0].outcome.as_ref().unwrap();
        assert_eq!(outcome.measured, "0");
        assert_eq!(outcome.artifact, "json:report.json#/misses");

        let missed = tree
            .evaluate(
                "EXP-1",
                Some("3"),
                "2026-12-11T10:01:00Z",
                "json:report.json#/misses",
            )
            .unwrap();
        assert_eq!(missed, ExperimentStatus::Missed);
    }

    #[test]
    fn a_signal_nobody_could_read_is_inconclusive_rather_than_missed() {
        let mut tree = tree();

        let status = tree
            .evaluate("EXP-1", None, "2026-12-11T10:00:00Z", "json:gone.json#/x")
            .unwrap();

        assert_eq!(status, ExperimentStatus::Inconclusive);
        assert_eq!(
            tree.experiments[0].outcome.as_ref().unwrap().status,
            ExperimentStatus::Inconclusive
        );
    }

    #[test]
    fn evaluating_something_that_is_not_an_experiment_is_refused() {
        let mut tree = tree();
        assert!(
            tree.evaluate("EXP-404", Some("0"), "now", "x").is_err(),
            "a typo must not write an outcome onto nothing"
        );
    }

    #[test]
    fn the_committed_document_tags_every_node() {
        let doc = tree().to_doc();
        assert_eq!(doc["@type"], "OpportunitySolutionTree");
        assert_eq!(doc["goal"]["@type"], "Goal");
        assert_eq!(doc["opportunities"][0]["@type"], "Opportunity");
        assert_eq!(doc["solutions"][0]["@type"], "Solution");
        assert_eq!(doc["experiments"][0]["@type"], "Experiment");
    }

    #[test]
    fn a_tree_round_trips_through_its_document() {
        let original = tree();
        let doc = original.to_doc();
        let back: OstTree = serde_json::from_value(doc).expect("round trip");
        assert_eq!(back, original);
    }

    #[test]
    fn the_schema_is_derivable_from_the_same_types() {
        let schema = schemars::schema_for!(OstTree);
        let json = serde_json::to_value(&schema).unwrap();
        assert!(json["properties"].get("experiments").is_some());
        // A variant with a doc comment is rendered as `oneOf`/`const` rather
        // than an `enum` list, so the vocabulary is read from the constants.
        let kinds: Vec<&str> = json["$defs"]["EvidenceKind"]["oneOf"]
            .as_array()
            .expect("EvidenceKind is defined")
            .iter()
            .filter_map(|variant| variant["const"].as_str())
            .collect();
        assert_eq!(
            kinds,
            ["fact", "pull-request", "decision", "incident", "document"]
        );
    }
}
