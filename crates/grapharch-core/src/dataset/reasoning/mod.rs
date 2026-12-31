//! The Reason stage: what follows from the collected subclass assertions.
//!
//! The rules run in `inference-engine`, with its own store. It gets the
//! statements that a rule can use and gives back the facts that follow, so
//! the dataset holds nothing but the result.
mod facts;
mod full;
mod issue;
mod machine;
mod nodes;
mod premises;
mod resources;
mod run;
mod stage;
pub use run::ReasoningReport;
pub(crate) use stage::ReasonStage;
#[cfg(test)]
mod machine_tests;
#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod tests;
