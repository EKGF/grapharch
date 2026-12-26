//! The name of the PDF that a website publishes of its own pages.
use {
    super::software::Software,
    anyhow::Result,
    grapharch_core::view::RevisionView,
    grapharch_render_engine::{model::title, pdf_download},
    oxrdf::{NamedNode, Term},
};

/// The file name, made from the repository or the title of `project` and the
/// version of its software. The website is placed
/// with it, and the renderer reads it from there.
pub async fn file_name(
    view: &RevisionView,
    project: &NamedNode,
    target: &NamedNode,
) -> Result<String> {
    let version = match view.optional(project, "softwareProject").await? {
        Some(Term::NamedNode(software)) => {
            Software::version(view, &software).await?
        },
        _ => None,
    };
    let title = title(view, project).await?;
    pdf_download::website_name(
        view,
        project,
        target,
        &title,
        version.as_deref(),
    )
    .await
}
