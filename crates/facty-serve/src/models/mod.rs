mod judgement;
mod ontology;
mod strategy;
mod user;

pub use judgement::JudgementRun;
pub use ontology::Ontology;
pub use strategy::{StrategyEvidence, StrategyGoal, StrategyOpportunity, StrategySlice, StrategySolution};
pub use user::{User, UserFactory};
