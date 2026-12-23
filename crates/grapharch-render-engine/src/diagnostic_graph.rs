use {
    super::job_subject::JobSubject,
    anyhow::Result,
    grapharch_core::{
        diagnostic_graph::{
            Context,
            {self},
        },
        diagnostics::Diagnostic,
    },
    oxrdf::{NamedNode, Quad},
};
/// The quality report of publication job `job`, and its issue count.
pub fn quads(
    plan: &JobSubject,
    job: &str,
    errors: &[Diagnostic],
) -> Result<Vec<Quad>> {
    let context = Context {
        graph:     NamedNode::new_unchecked("urn:grapharch:publications"),
        id:        NamedNode::new(format!("urn:grapharch:publication:{job}"))?,
        project:   plan.project.clone(),
        about:     plan.target.clone(),
        revision:  plan.revision.clone(),
        processor: NamedNode::new(format!(
            "urn:grapharch:renderer:{}",
            plan.renderer.as_str()
        ))?,
        source:    plan.handle.id.as_str().to_owned(),
    };
    diagnostic_graph::report(&context, job, errors)
}
