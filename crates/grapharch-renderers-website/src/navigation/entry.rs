//! One navigation entry: a page, an anchor on it, a URL, or a section.
use {
    super::super::{
        catalog::{Catalog, Page},
        site_link::{NAVIGATION_SCHEMES, SiteLink},
    },
    anyhow::{Result, ensure},
    grapharch_render_engine::model::{Plan, node},
    oxrdf::{NamedNode, Term},
    std::path::Path,
};

const TITLE: &str = "http://purl.org/dc/terms/title";

pub(super) struct Entry {
    pub(super) label:  String,
    pub(super) parent: Option<String>,
    pub(super) order:  u32,
    pub(super) href:   Option<SiteLink>,
    pub(super) page:   Option<String>,
}
/// The page that an entry names, on this website.
enum EntryPage<'a> {
    Published(&'a Page),
    /// Its file is a copy of this page.
    Copy(&'a Page),
    /// It has no address on this website, which a quality issue reports.
    LeftOut,
}

impl<'a> EntryPage<'a> {
    async fn find(
        plan: &Plan,
        catalog: &'a Catalog,
        id: &NamedNode,
    ) -> Result<Self> {
        if let Some(page) = catalog.pages.get(id.as_str()) {
            return Ok(Self::Published(page));
        }
        ensure!(
            plan.source.has_type(id, "Page").await?,
            "website owner not selected: {id}"
        );
        let path = plan.source.text(id, "sourcePath").await?;
        Ok(catalog
            .sources
            .get(&path)
            .and_then(|kept| catalog.pages.get(kept))
            .map_or(Self::LeftOut, Self::Copy))
    }
}

/// What an entry of a navigation shows.
pub(super) enum Shown {
    /// The entry as it is declared.
    Declared(Entry),
    /// An entry for a copy of the page it leads to. That page may have an
    /// entry of its own.
    Copy(Entry),
    /// An entry without its page.
    LeftOut(Entry),
}

impl Entry {
    pub(super) async fn read(
        plan: &Plan,
        catalog: &Catalog,
        id: &NamedNode,
    ) -> Result<Shown> {
        let page = plan.source.optional(id, "page").await?;
        let url = plan.source.optional(id, "url").await?;
        ensure!(
            page.is_none() || url.is_none(),
            "navigation entry cannot specify both page and URL"
        );
        let anchor = optional_text(plan, id, "headingAnchor").await?;
        let explicit_label = label(plan, id).await?;
        let mut shown: fn(Self) -> Shown = Shown::Declared;
        let found = match &page {
            Some(value) => {
                Some(EntryPage::find(plan, catalog, node(value)?).await?)
            },
            None => None,
        };
        let (href, page, label) = if let Some(EntryPage::LeftOut) = found {
            shown = Shown::LeftOut;
            let title = match (explicit_label, &page) {
                (Some(title), _) => title,
                (None, Some(value)) => {
                    plan.source
                        .page_text(
                            node(value)?,
                            &NamedNode::new_unchecked(TITLE),
                        )
                        .await?
                        .map(|title| title.value().to_owned())
                        .unwrap_or_default()
                },
                (None, None) => String::new(),
            };
            (None, None, title)
        } else if let Some(EntryPage::Published(page) | EntryPage::Copy(page)) =
            &found
        {
            if matches!(found, Some(EntryPage::Copy(_))) {
                shown = Shown::Copy;
            }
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
        } else if url.is_none() &&
            let Some(path) = optional_text(plan, id, "sourcePath").await?
        {
            // The file of its page could not be read, which a quality issue
            // reports.
            shown = Shown::LeftOut;
            let title = explicit_label.unwrap_or_else(|| {
                grapharch_core::page::default_title("", Path::new(&path))
            });
            (None, None, title)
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
        let order = grapharch_core::validation::unsigned(
            &plan.source.optional(id, "order").await?.ok_or_else(|| {
                anyhow::anyhow!("navigation entry requires order")
            })?,
            "navigation order",
        )?;
        Ok(shown(Self { label, parent, order, href, page }))
    }
}
pub(super) async fn label(
    plan: &Plan,
    id: &NamedNode,
) -> Result<Option<String>> {
    match plan
        .source
        .optional_by(id, &NamedNode::new_unchecked(TITLE))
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
