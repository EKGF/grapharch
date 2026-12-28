//! A graph a build could not reason over is a quality issue: the build goes
//! on without that graph's inference, and the build policy decides what the
//! issue does to the run.
use {
    super::resources::OutOfResources,
    crate::{
        dataset::{Dataset, Stage, identity},
        diagnostics::{Diagnostic, Severity},
        quality_result::QualityResult,
    },
    anyhow::Result,
    oxrdf::{GraphName, NamedNode},
    std::fmt,
};

/// Owns each graph's reasoning issue, as Reason owns its inference.
pub(super) const PROCESSOR: &str = "urn:grapharch:reason-issues";

/// Why one graph has no inference in this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReasoningIssue {
    /// The machine has too little memory and disk space for it.
    OutOfResources { graph: String, cause: OutOfResources },
    /// Reasoning failed for another reason.
    Failed { graph: String, cause: String },
}

impl ReasoningIssue {
    /// Classify a failed run over `graph`, spelled as in N-Quads.
    pub(super) fn of(graph: &GraphName, failure: &anyhow::Error) -> Self {
        let graph = graph.to_string();
        match failure.downcast_ref::<OutOfResources>() {
            Some(cause) => Self::OutOfResources { graph, cause: *cause },
            None => Self::Failed { graph, cause: format!("{failure:#}") },
        }
    }

    /// The stable diagnostic code.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::OutOfResources { .. } => "reasoning-out-of-resources",
            Self::Failed { .. } => "reasoning-failed",
        }
    }

    fn suggestion(&self) -> &'static str {
        match self {
            Self::OutOfResources { .. } => {
                "Build where more memory or temporary disk space is free, or \
                 split the graph into smaller ones"
            },
            Self::Failed { .. } => {
                "Correct the graph's subclass assertions, or report the failure"
            },
        }
    }

    /// The quality issue, reported against `project`. Content without its
    /// inferred generalizations is dropped content, so it is an error.
    pub(crate) fn diagnostic(&self, project: &NamedNode) -> Diagnostic {
        Diagnostic::new(
            Severity::Error,
            self.code(),
            self.to_string(),
            project.as_str(),
        )
        .suggest(self.suggestion())
    }

    /// Keep the issue as `project`'s quality finding for `input`, replacing
    /// the graph's earlier finding.
    pub(super) async fn record(
        &self,
        dataset: &Dataset,
        project: &NamedNode,
        selected: &str,
        input: &NamedNode,
    ) -> Result<()> {
        tracing::warn!(code = self.code(), "{self}");
        let diagnostic = self.diagnostic(project);
        let id = identity("reason-issue", &[
            project.as_str(),
            selected,
            input.as_str(),
        ]);
        // bounded: one result's at most twelve facts.
        let quads = QualityResult::new(id, &diagnostic)
            .quads(&GraphName::DefaultGraph)?;
        let attempt = dataset
            .begin_stage(
                project.as_str(),
                PROCESSOR,
                selected,
                input.as_str(),
                Stage::Document,
            )
            .await?;
        if let Err(failure) = attempt.push(quads).await {
            attempt.abort().await?;
            return Err(failure);
        }
        attempt.complete().await
    }
}

impl fmt::Display for ReasoningIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfResources { graph, cause } => {
                write!(
                    formatter,
                    "the machine has too little for reasoning over graph \
                     {graph}: {cause}; the graph is published without \
                     inferred subclass generalizations"
                )
            },
            Self::Failed { graph, cause } => {
                write!(
                    formatter,
                    "reasoning over graph {graph} failed: {cause}; the graph \
                     is published without inferred subclass generalizations"
                )
            },
        }
    }
}
