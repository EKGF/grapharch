//! Repository identity comes from the pinned project, never the template.
use {
    super::{
        super::{markup::html_escape as esc, model::Plan},
        theme::Theme,
    },
    anyhow::{Result, ensure},
    oxrdf::Term,
};

/// The header's source link; an EKGF project or site theme draws GitHub with
/// the outline mark of the ekgf.org header.
pub(super) async fn link(plan: &Plan, theme: Theme) -> Result<String> {
    let Some(repository) =
        plan.source.optional(&plan.project, "repository").await?
    else {
        return Ok(String::new());
    };
    let Term::NamedNode(repository) = repository else {
        anyhow::bail!("project repository must be an IRI")
    };
    let url = url::Url::parse(repository.as_str())?;
    ensure!(
        url.scheme() == "https" &&
            url.host_str().is_some() &&
            url.username().is_empty() &&
            url.password().is_none(),
        "repository must be an HTTPS web URL without credentials"
    );
    let (label, content) = if matches!(
        url.host_str(),
        Some("github.com" | "www.github.com")
    ) {
        (
            "View source on GitHub",
            if theme.outline_source_mark() {
                include_str!("project/icons/github.svg")
            } else {
                include_str!("icons/github.svg")
            },
        )
    } else {
        ("View source repository", "Source")
    };
    Ok(format!(
        "<a class=\"source-link\" href=\"{}\" aria-label=\"{label}\" \
         title=\"{label}\">{content}</a>",
        esc(repository.as_str())
    ))
}

/// Footer resources can use a declared repository even when the publication
/// collected no software-project metadata.
pub(super) async fn footer(
    plan: &Plan,
    software: Option<&super::software::Software>,
) -> Result<String> {
    if let Some(software) = software {
        return Ok(software.resource_links())
    }
    let Some(repository) =
        plan.source.optional(&plan.project, "repository").await?
    else {
        return Ok(String::new())
    };
    let Term::NamedNode(repository) = repository else {
        anyhow::bail!("project repository must be an IRI")
    };
    let mut source = super::software::Software::default();
    source.links.push(super::software::FactLink {
        label: "Repository".into(),
        url:   repository.into_string(),
    });
    Ok(source.resource_links())
}
