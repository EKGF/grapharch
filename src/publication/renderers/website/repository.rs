//! Repository identity comes from the pinned project, never the template.
use {
    super::theme::Theme,
    crate::publication::renderers::engine::{
        markup::html_escape as esc,
        model::Plan,
    },
    anyhow::{Result, ensure},
    oxrdf::Term,
};

/// The header's source link: the profile's `ga:headerSourceLink`, such as an
/// organization's account, else the project's repository. An EKGF project or
/// site theme draws GitHub with the outline mark of the ekgf.org header.
pub(super) async fn link(plan: &Plan, theme: Theme) -> Result<String> {
    let declared = plan
        .source
        .optional(&plan.profile, "headerSourceLink")
        .await?;
    let repository = match declared {
        Some(link) => Some(link),
        None => plan.source.optional(&plan.project, "repository").await?,
    };
    let Some(repository) = repository else {
        return Ok(String::new());
    };
    let Term::NamedNode(repository) = repository else {
        anyhow::bail!("header source link and repository must be IRIs")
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
