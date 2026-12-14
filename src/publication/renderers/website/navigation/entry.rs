//! One navigation entry: a page, an anchor on it, a URL, or a section.
use {
    super::super::{
        catalog::Catalog,
        site_link::{NAVIGATION_SCHEMES, SiteLink},
    },
    crate::publication::renderers::engine::model::{Plan, node},
    anyhow::{Result, ensure},
    oxrdf::{NamedNode, Term},
};

pub(super) struct Entry {
    pub(super) label:  String,
    pub(super) parent: Option<String>,
    pub(super) order:  u32,
    pub(super) href:   Option<SiteLink>,
    pub(super) page:   Option<String>,
}
impl Entry {
    pub(super) async fn read(
        plan: &Plan,
        catalog: &Catalog,
        id: &NamedNode,
    ) -> Result<Self> {
        let page = plan.source.optional(id, "page").await?;
        let url = plan.source.optional(id, "url").await?;
        ensure!(
            page.is_none() || url.is_none(),
            "navigation entry cannot specify both page and URL"
        );
        let anchor = optional_text(plan, id, "headingAnchor").await?;
        let explicit_label = label(plan, id).await?;
        let (href, page, label) = if let Some(value) = page {
            let page = catalog.page(node(&value)?)?;
            ensure!(
                !page.asset,
                "navigation page must not be an asset"
            );
            if let Some(anchor) = &anchor {
                ensure!(
                    page.headings.contains(anchor),
                    "navigation anchor {anchor} does not exist on {}",
                    page.id
                );
            }
            (
                Some(SiteLink::page(format!(
                    "{}{}",
                    page.route,
                    anchor.map(|a| format!("#{a}")).unwrap_or_default()
                ))),
                Some(page.id.as_str().into()),
                explicit_label.unwrap_or_else(|| page.title.clone()),
            )
        } else {
            ensure!(
                anchor.is_none(),
                "navigation anchor requires a page"
            );
            let href = if let Some(value) = url {
                let Term::Literal(value) = value else {
                    anyhow::bail!("navigation URL must be a literal")
                };
                // A registered target's IRI resolves to its entry file, so a
                // PDF entry follows the build's edition name.
                let value = match catalog
                    .targets
                    .resolve(value.value(), "index.html")?
                {
                    Some(resolved) => resolved,
                    None => value.value().to_owned(),
                };
                Some(SiteLink::authored(
                    &value,
                    NAVIGATION_SCHEMES,
                    "navigation",
                    &catalog.bases,
                )?)
            } else {
                None
            };
            (
                href,
                None,
                explicit_label.ok_or_else(|| {
                    anyhow::anyhow!(
                        "navigation section or URL entry requires a title"
                    )
                })?,
            )
        };
        let parent = plan
            .source
            .optional(id, "parentEntry")
            .await?
            .map(|value| node(&value).map(|node| node.as_str().to_owned()))
            .transpose()?;
        let order = crate::publication::core::validation::unsigned(
            &plan.source.optional(id, "order").await?.ok_or_else(|| {
                anyhow::anyhow!("navigation entry requires order")
            })?,
            "navigation order",
        )?;
        Ok(Self { label, parent, order, href, page })
    }
}
pub(super) async fn label(
    plan: &Plan,
    id: &NamedNode,
) -> Result<Option<String>> {
    match plan
        .source
        .optional_by(
            id,
            &NamedNode::new_unchecked("http://purl.org/dc/terms/title"),
        )
        .await?
    {
        None => Ok(None),
        Some(Term::Literal(value)) if !value.value().trim().is_empty() => {
            Ok(Some(value.value().into()))
        },
        _ => anyhow::bail!("navigation title must be a nonempty literal"),
    }
}
pub(super) async fn optional_text(
    plan: &Plan,
    id: &NamedNode,
    field: &str,
) -> Result<Option<String>> {
    match plan.source.optional(id, field).await? {
        None => Ok(None),
        Some(Term::Literal(value)) => Ok(Some(value.value().into())),
        _ => anyhow::bail!("{field} must be a literal"),
    }
}
