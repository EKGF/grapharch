//! A full run that does not end is a quality issue, never silence.
use {
    super::super::resources::OutOfResources,
    crate::diagnostics::{Diagnostic, Severity},
    oxrdf::NamedNode,
};

const PUBLISHED: &str = "everything is published, but the RDF sources are not \
                         checked and what follows from them is not in the \
                         knowledge graph";

/// The issue of a run over `project` that ended with `failure`. Nothing is
/// missing from the pages, so it is a warning.
pub(super) fn unfinished(
    project: &NamedNode,
    failure: &anyhow::Error,
) -> Diagnostic {
    let (code, message, fix) = match failure.downcast_ref::<OutOfResources>() {
        Some(cause) => {
            (
                "inference-out-of-resources",
                format!(
                    "The machine has too little for reasoning over the RDF \
                     sources: {cause}; {PUBLISHED}"
                ),
                "Build where more memory or temporary disk space is free, or \
                 turn the check off with ga:inference false",
            )
        },
        None => {
            (
                "inference-failed",
                format!(
                    "Reasoning over the RDF sources failed: {failure:#}; \
                     {PUBLISHED}"
                ),
                "Correct the statement that the message names, or report the \
                 failure",
            )
        },
    };
    tracing::warn!(code, "{message}");
    Diagnostic::new(Severity::Warning, code, message, project.as_str())
        .suggest(fix)
}
