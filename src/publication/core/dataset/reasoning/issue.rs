//! A graph a build could not reason over is a quality issue: the build goes
//! on without that graph's inference, and the build policy decides what the
//! issue does to the run.
use {
    super::{Dataset, budget::ScratchExhausted, identity, term},
    crate::publication::core::{
        dataset::Stage,
        diagnostics::{Diagnostic, Severity},
        namespace::RDF_TYPE,
    },
    anyhow::Result,
    inference_engine::reasoning::{Limit, ReasoningError},
    oxrdf::{GraphName, Literal, NamedNode, Quad, Term},
    std::{fmt, io},
};

/// Owns each graph's reasoning issue, as Reason owns its inference.
pub(super) const PROCESSOR: &str = "urn:grapharch:reason-issues";

/// Why one graph has no inference in this build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReasoningIssue {
    /// A finite budget stopped the closure before its fixpoint.
    BudgetExhausted { graph: String, limit: &'static str },
    /// Reasoning failed for another reason.
    Failed { graph: String, cause: String },
}

impl ReasoningIssue {
    /// Classify a failed run over `graph`, spelled as in N-Quads.
    pub(super) fn of(graph: &GraphName, failure: &anyhow::Error) -> Self {
        let graph = graph.to_string();
        match Self::limit(failure) {
            Some(limit) => Self::BudgetExhausted { graph, limit },
            None => Self::Failed { graph, cause: format!("{failure:#}") },
        }
    }

    fn limit(failure: &anyhow::Error) -> Option<&'static str> {
        let scratch = |cause: &io::Error| {
            cause
                .get_ref()
                .is_some_and(|inner| inner.is::<ScratchExhausted>())
        };
        failure.chain().find_map(|cause| {
            if let Some(reasoning) =
                cause.downcast_ref::<ReasoningError<io::Error>>()
            {
                return match reasoning {
                    ReasoningError::LimitExceeded(Limit::Rounds) => {
                        Some("rounds")
                    },
                    ReasoningError::LimitExceeded(Limit::Inferred) => {
                        Some("inferred")
                    },
                    ReasoningError::LimitExceeded(Limit::Matches) => {
                        Some("matches")
                    },
                    ReasoningError::Storage(io) if scratch(io) => {
                        Some("scratch bytes")
                    },
                    _ => None,
                };
            }
            cause
                .downcast_ref::<io::Error>()
                .filter(|io| scratch(io))
                .map(|_| "scratch bytes")
        })
    }

    /// The stable diagnostic code.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::BudgetExhausted { .. } => "reasoning-budget-exhausted",
            Self::Failed { .. } => "reasoning-failed",
        }
    }

    fn suggestion(&self) -> &'static str {
        match self {
            Self::BudgetExhausted { .. } => {
                "Split the graph, or reason over it with `grapharch \
                 publication reason` and larger explicit limits"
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
        let literal =
            |value: &str| Term::from(Literal::new_simple_literal(value));
        // bounded: one diagnostic's six fields.
        let quads = [
            (
                NamedNode::new_unchecked(RDF_TYPE),
                term("Diagnostic").into(),
            ),
            (
                term("severity"),
                literal(diagnostic.severity.name()),
            ),
            (term("code"), literal(&diagnostic.code)),
            (term("message"), literal(&diagnostic.message)),
            (
                term("unresolvedReference"),
                literal(&diagnostic.reference),
            ),
            (
                term("suggestedFix"),
                literal(diagnostic.suggestion.as_deref().unwrap_or_default()),
            ),
        ]
        .into_iter()
        .map(|(predicate, object)| {
            Quad::new(
                id.clone(),
                predicate,
                object,
                GraphName::DefaultGraph,
            )
        })
        .collect();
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
            Self::BudgetExhausted { graph, limit } => {
                write!(
                    formatter,
                    "reasoning over graph {graph} exceeded its {limit} \
                     budget; the graph is published without inferred subclass \
                     generalizations"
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
